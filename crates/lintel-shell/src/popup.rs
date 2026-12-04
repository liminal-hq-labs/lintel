// Popup surfaces: what the shell does when a widget asks for a popup (UIK-210).
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Popup surfaces: what the shell does when a widget asks for a popup (UIK-210).
//!
//! Core hands the shell the popups the frame asks for ([`PopupFrame`]); [`Popups`] keeps the
//! surfaces that match: it opens one for a popup that is new, closes one that is gone or whose
//! anchor or size changed, and draws each frame into its surface. The surfaces are a platform's
//! ([`PopupHost`]: an `xdg_popup` on Wayland, an override-redirect window on X11, a layered window
//! on Windows). What a platform tells back arrives as [`PopupInput`].
//!
//! [`PopupComposer`] is the picture every platform shows: the content with a small menu shadow
//! around it, in a transparent margin of the surface.

use lintel_core::event::Event;
use lintel_core::geometry::{Point, Rect, Vec2};
use lintel_core::popup::{PopupFrame, PopupKey, PopupPointer, PopupSpec};
use lintel_render::Target;
use lintel_render::shadow::{ShadowCache, ShadowSpec};
use lintel_scene::{Brush, Colour, DisplayList};
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::WindowId;

/// The transparent margin round a popup's content, in logical pixels, where its shadow is drawn.
pub const MARGIN: u32 = 12;

/// One layer of the menu shadow: offset down, blur, spread and an alpha, as CSS writes it.
struct Layer {
	down: f64,
	blur: f32,
	spread: f64,
	alpha: u8,
}

/// libadwaita's popover shadow, which is small and close: `0 1px 3px` at .2 under `0 2px 8px` at .2.
const SHADOW: [Layer; 2] = [
	Layer {
		down: 2.0,
		blur: 8.0,
		spread: 0.0,
		alpha: 51,
	},
	Layer {
		down: 1.0,
		blur: 3.0,
		spread: 0.0,
		alpha: 51,
	},
];

/// What a platform tells the shell about a popup, from whichever thread it hears it on.
#[derive(Clone, Debug, PartialEq)]
pub enum PopupInput {
	/// The compositor placed the popup (its content's rectangle, in window coordinates).
	Placed {
		/// Which popup.
		key: PopupKey,
		/// Where it is.
		rect: Rect,
	},
	/// The pointer did something over the popup, at `pos` in window coordinates.
	Pointer {
		/// Which popup.
		key: PopupKey,
		/// What it did.
		what: PopupPointer,
		/// Where, in window coordinates.
		pos: Point,
	},
	/// The compositor dismissed the popup (a click outside the app, say).
	Done {
		/// Which popup.
		key: PopupKey,
	},
}

/// What a popup is drawn with, from the window it belongs to.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct PopupLook {
	/// Physical pixels per logical pixel.
	pub scale: f64,
	/// The colour behind content, for a surface that cannot show a transparent margin.
	pub ground: [u8; 3],
	/// Whether to draw on the GPU (the window does) or the CPU.
	pub gpu: bool,
}

/// The surfaces of one platform.
pub trait PopupHost {
	/// Opens the surface for `spec`. `parent` is where its parent popup really is, in window
	/// coordinates. Returns where the popup really is, which the compositor may have moved from
	/// what was asked. `event_loop` is there for a platform that makes its popups with winit.
	fn open(
		&mut self,
		event_loop: Option<&ActiveEventLoop>,
		spec: &PopupSpec,
		parent: Option<Rect>,
		look: &PopupLook,
	) -> Result<Rect, String>;

	/// What the platform has heard since the last call. Called once each time the loop is about
	/// to wait.
	fn poll(&mut self) -> Vec<PopupInput> {
		Vec::new()
	}

	/// A winit window event for a window the host made itself; true when it was the host's.
	fn window_event(&mut self, _id: WindowId, _event: &WindowEvent) -> Option<Vec<PopupInput>> {
		None
	}

	/// Draws `frame` in the surface of its popup. `Ok(false)` means the surface could not take the
	/// frame yet (a GPU swap chain that is not visible until the first one is shown); the shell
	/// asks again after its next frame.
	fn present(&mut self, frame: &PopupFrame, look: &PopupLook) -> Result<bool, String>;

	/// Closes the surface of `key`.
	fn close(&mut self, key: PopupKey);
}

/// The popups a window has open, and what it takes to keep them as the frame asks.
pub struct Popups {
	host: Box<dyn PopupHost>,
	live: Vec<Live>,
}

struct Live {
	spec: PopupSpec,
	placed: Rect,
	/// Times the surface could not take a frame yet.
	waits: u32,
}

/// How many frames a surface may take to show its first one before the shell stops asking.
const MAX_WAITS: u32 = 120;

/// What a sync did.
#[derive(Debug, Default)]
pub struct Synced {
	/// Events for the runtime: where popups landed, which were taken down.
	pub events: Vec<Event>,
	/// A popup waits for the runtime to see where its parent landed; sync again after the next
	/// frame.
	pub again: bool,
}

/// Whether two specs would give the same surface, to within half a pixel.
fn same_shape(a: &PopupSpec, b: &PopupSpec) -> bool {
	let near = |x: f64, y: f64| (x - y).abs() < 0.5;
	a.parent == b.parent
		&& a.kind == b.kind
		&& a.hook == b.hook
		&& a.gravity == b.gravity
		&& a.adjust == b.adjust
		&& near(a.size.width, b.size.width)
		&& near(a.size.height, b.size.height)
		&& near(a.anchor.x0, b.anchor.x0)
		&& near(a.anchor.y0, b.anchor.y0)
		&& near(a.anchor.x1, b.anchor.x1)
		&& near(a.anchor.y1, b.anchor.y1)
}

fn near_origin(a: Rect, b: Rect) -> bool {
	(a.x0 - b.x0).abs() < 1.0 && (a.y0 - b.y0).abs() < 1.0
}

impl Popups {
	/// Popups on `host`.
	pub fn new(host: Box<dyn PopupHost>) -> Popups {
		Popups {
			host,
			live: Vec::new(),
		}
	}

	/// Whether any popup is open.
	pub fn is_open(&self) -> bool {
		!self.live.is_empty()
	}

	/// The platform's surfaces.
	pub fn host_mut(&mut self) -> &mut dyn PopupHost {
		&mut *self.host
	}

	fn close_tree(&mut self, key: PopupKey, events: &mut Vec<Event>) {
		let children: Vec<PopupKey> = self
			.live
			.iter()
			.filter(|live| live.spec.parent == Some(key))
			.map(|live| live.spec.key)
			.collect();
		for child in children {
			self.close_tree(child, events);
		}
		if let Some(at) = self.live.iter().position(|live| live.spec.key == key) {
			self.live.remove(at);
			self.host.close(key);
			events.push(Event::PopupRetired { key });
		}
	}

	/// Brings the surfaces to what `frames` ask for and draws them.
	pub fn sync(
		&mut self,
		event_loop: Option<&ActiveEventLoop>,
		frames: &[PopupFrame],
		look: &PopupLook,
	) -> Synced {
		let mut synced = Synced::default();
		// Gone, or changed in a way that needs a new surface.
		let stale: Vec<PopupKey> = self
			.live
			.iter()
			.filter(|live| {
				frames
					.iter()
					.find(|frame| frame.spec.key == live.spec.key)
					.is_none_or(|frame| !same_shape(&frame.spec, &live.spec))
			})
			.map(|live| live.spec.key)
			.collect();
		for key in stale {
			if crate::app::logging() {
				eprintln!("shell: popup {} closed", key.slot);
			}
			self.close_tree(key, &mut synced.events);
		}
		// Another widget's popup opening takes the place of the open ones: a menu does not stay open
		// under a dropdown.
		let opening: Vec<PopupKey> = frames
			.iter()
			.filter(|frame| {
				frame.spec.parent.is_none()
					&& !self.live.iter().any(|live| live.spec.key == frame.spec.key)
			})
			.map(|frame| frame.spec.key)
			.collect();
		for key in opening {
			let others: Vec<PopupKey> = self
				.live
				.iter()
				.filter(|live| live.spec.parent.is_none() && live.spec.key.owner != key.owner)
				.map(|live| live.spec.key)
				.collect();
			for other in others {
				self.close_tree(other, &mut synced.events);
			}
		}
		for frame in frames {
			let key = frame.spec.key;
			if !self.live.iter().any(|live| live.spec.key == key) {
				let parent = match frame.spec.parent {
					None => None,
					Some(parent) => {
						let seen = self.live.iter().find(|live| live.spec.key == parent);
						let wanted = frames.iter().find(|other| other.spec.key == parent);
						match (seen, wanted) {
							// The parent is where the frame thought it would be.
							(Some(live), Some(other))
								if near_origin(live.placed, other.content) =>
							{
								Some(live.placed)
							}
							_ => {
								synced.again = true;
								continue;
							}
						}
					}
				};
				match self.host.open(event_loop, &frame.spec, parent, look) {
					Ok(placed) => {
						if crate::app::logging() {
							eprintln!(
								"shell: popup {} opened at {:.0},{:.0} (asked {:.0},{:.0}), {:.0}x{:.0}",
								frame.spec.key.slot,
								placed.x0,
								placed.y0,
								frame.content.x0,
								frame.content.y0,
								frame.spec.size.width,
								frame.spec.size.height
							);
						}
						self.live.push(Live {
							spec: frame.spec.clone(),
							placed,
							waits: 0,
						});
						synced.events.push(Event::PopupPlaced { key, rect: placed });
						if !near_origin(placed, frame.content) {
							synced.again = true;
						}
					}
					Err(error) => {
						if crate::app::logging() {
							eprintln!("shell: popup {key:?} did not open: {error}");
						}
						continue;
					}
				}
			}
			match self.host.present(frame, look) {
				Ok(true) => {
					if let Some(live) = self.live.iter_mut().find(|live| live.spec.key == key) {
						live.waits = 0;
					}
				}
				Ok(false) => {
					if let Some(live) = self.live.iter_mut().find(|live| live.spec.key == key)
						&& live.waits < MAX_WAITS
					{
						live.waits += 1;
						synced.again = true;
					}
				}
				Err(error) => {
					if crate::app::logging() {
						eprintln!("shell: popup {key:?} did not draw: {error}");
					}
				}
			}
		}
		synced
	}

	/// The platform says the popup is placed at `rect`.
	pub fn placed(&mut self, key: PopupKey, rect: Rect) -> Option<Event> {
		let live = self.live.iter_mut().find(|live| live.spec.key == key)?;
		live.placed = rect;
		Some(Event::PopupPlaced { key, rect })
	}

	/// The compositor dismissed the popup: it and what opened from it go, and the owner is told.
	pub fn done(&mut self, key: PopupKey) -> Vec<Event> {
		let mut events = Vec::new();
		if self.live.iter().any(|live| live.spec.key == key) {
			self.close_tree(key, &mut events);
			events.push(Event::PopupClosed { key });
		}
		events
	}

	/// Closes every popup, as when the window moved or lost the focus. The runtime is told with
	/// [`Event::WindowDisturbed`] by the caller.
	pub fn close_all(&mut self) -> Vec<Event> {
		let mut events = Vec::new();
		let roots: Vec<PopupKey> = self
			.live
			.iter()
			.filter(|live| live.spec.parent.is_none())
			.map(|live| live.spec.key)
			.collect();
		for key in roots {
			self.close_tree(key, &mut events);
		}
		events
	}
}

/// Draws a popup: the shadow, then the content, in a surface with a transparent margin.
#[derive(Default)]
pub struct PopupComposer {
	shadows: ShadowCache,
	/// What the composer filled last.
	pub scratch: DisplayList,
}

/// The size of a popup's surface in logical pixels: its content, rounded up, and the margin.
pub fn surface_size(content: Rect, margin: u32) -> (u32, u32) {
	(
		content.width().ceil() as u32 + 2 * margin,
		content.height().ceil() as u32 + 2 * margin,
	)
}

impl PopupComposer {
	/// Fills [`scratch`](PopupComposer::scratch) for `frame` and says where it lands. `margin` is 0
	/// for a surface that cannot show a transparent margin (then the list sits on `ground`).
	pub fn compose(
		&mut self,
		frame: &PopupFrame,
		scale: f64,
		margin: u32,
		ground: [u8; 3],
	) -> Target {
		self.scratch.clear();
		let (width, height) = surface_size(frame.content, margin);
		let content = frame.content;
		if margin > 0 {
			for layer in &SHADOW {
				let spec = ShadowSpec::new(
					(frame.spec.radius + layer.spread) as f32,
					layer.blur,
					Colour::from_rgba8(0, 0, 0, layer.alpha),
				);
				self.shadows.draw(
					&mut self.scratch,
					content.inflate(layer.spread, layer.spread),
					spec,
					Vec2::new(0.0, layer.down),
				);
			}
		} else {
			self.scratch.fill(
				Rect::new(
					content.x0.floor(),
					content.y0.floor(),
					content.x0.floor() + f64::from(width),
					content.y0.floor() + f64::from(height),
				),
				Brush::Solid(Colour::from_rgba8(ground[0], ground[1], ground[2], 255)),
			);
		}
		for item in frame.list.items() {
			self.scratch.push(item.clone());
		}
		let m = f64::from(margin);
		Target {
			width: (f64::from(width) * scale).round() as u32,
			height: (f64::from(height) * scale).round() as u32,
			scale: scale as f32,
			origin: [
				((m - content.x0) * scale) as f32,
				((m - content.y0) * scale) as f32,
			],
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use lintel_core::geometry::Size;
	use lintel_core::id::WidgetId;
	use lintel_core::popup::{Adjust, Hook, PopupKind};
	use std::cell::RefCell;
	use std::rc::Rc;

	#[derive(Default)]
	struct Log {
		opened: Vec<PopupKey>,
		closed: Vec<PopupKey>,
		presented: usize,
	}

	struct Fake {
		log: Rc<RefCell<Log>>,
		/// Where it puts everything: the preferred place, moved by this.
		shift: f64,
	}

	impl PopupHost for Fake {
		fn open(
			&mut self,
			_event_loop: Option<&ActiveEventLoop>,
			spec: &PopupSpec,
			_parent: Option<Rect>,
			_look: &PopupLook,
		) -> Result<Rect, String> {
			self.log.borrow_mut().opened.push(spec.key);
			Ok(spec.preferred() + Vec2::new(self.shift, 0.0))
		}
		fn present(&mut self, _frame: &PopupFrame, _look: &PopupLook) -> Result<bool, String> {
			self.log.borrow_mut().presented += 1;
			Ok(true)
		}
		fn close(&mut self, key: PopupKey) {
			self.log.borrow_mut().closed.push(key);
		}
	}

	fn key(slot: u32) -> PopupKey {
		PopupKey {
			owner: WidgetId::ROOT,
			slot,
		}
	}

	fn frame(slot: u32, parent: Option<u32>, anchor_x: f64) -> PopupFrame {
		let spec = PopupSpec {
			key: key(slot),
			parent: parent.map(key),
			kind: PopupKind::Menu,
			anchor: Rect::new(anchor_x, 10.0, anchor_x + 20.0, 30.0),
			hook: Hook::BottomLeft,
			gravity: Hook::BottomRight,
			size: Size::new(100.0, 60.0),
			adjust: Adjust::MENU,
			radius: 6.0,
		};
		PopupFrame {
			content: spec.preferred(),
			spec,
			list: DisplayList::new(),
		}
	}

	fn look() -> PopupLook {
		PopupLook {
			scale: 1.0,
			ground: [0, 0, 0],
			gpu: false,
		}
	}

	fn popups(shift: f64) -> (Popups, Rc<RefCell<Log>>) {
		let log = Rc::new(RefCell::new(Log::default()));
		let host = Fake {
			log: Rc::clone(&log),
			shift,
		};
		(Popups::new(Box::new(host)), log)
	}

	#[test]
	fn a_new_popup_opens_once_and_is_drawn_every_frame() {
		let (mut popups, log) = popups(0.0);
		let frames = [frame(0, None, 10.0)];
		popups.sync(None, &frames, &look());
		popups.sync(None, &frames, &look());
		assert_eq!(log.borrow().opened, vec![key(0)]);
		assert_eq!(log.borrow().presented, 2);
	}

	#[test]
	fn a_popup_the_app_no_longer_asks_for_is_closed_and_forgotten() {
		let (mut popups, log) = popups(0.0);
		popups.sync(None, &[frame(0, None, 10.0)], &look());
		let synced = popups.sync(None, &[], &look());
		assert_eq!(log.borrow().closed, vec![key(0)]);
		assert!(matches!(synced.events[0], Event::PopupRetired { .. }));
		assert!(!popups.is_open());
	}

	#[test]
	fn a_moved_anchor_makes_a_new_surface() {
		let (mut popups, log) = popups(0.0);
		popups.sync(None, &[frame(0, None, 10.0)], &look());
		popups.sync(None, &[frame(0, None, 80.0)], &look());
		assert_eq!(log.borrow().opened.len(), 2);
		assert_eq!(log.borrow().closed.len(), 1);
	}

	#[test]
	fn a_submenu_waits_until_its_parent_is_where_the_frame_thought() {
		let (mut popups, log) = popups(40.0);
		let frames = [frame(0, None, 10.0), frame(1, Some(0), 60.0)];
		let synced = popups.sync(None, &frames, &look());
		assert!(synced.again);
		assert_eq!(log.borrow().opened, vec![key(0)]);
		// The runtime saw the parent land, and the frame now has its content there.
		let mut moved = frames.clone();
		moved[0].content = moved[0].content + Vec2::new(40.0, 0.0);
		popups.sync(None, &moved, &look());
		assert_eq!(log.borrow().opened, vec![key(0), key(1)]);
	}

	#[test]
	fn closing_a_popup_closes_what_opened_from_it_first() {
		let (mut popups, log) = popups(0.0);
		popups.sync(
			None,
			&[frame(0, None, 10.0), frame(1, Some(0), 60.0)],
			&look(),
		);
		let events = popups.done(key(0));
		assert_eq!(log.borrow().closed, vec![key(1), key(0)]);
		assert!(matches!(events.last(), Some(Event::PopupClosed { .. })));
	}

	#[test]
	fn a_popup_of_another_widget_opening_closes_the_open_ones() {
		let (mut popups, log) = popups(0.0);
		popups.sync(None, &[frame(0, None, 10.0)], &look());
		let mut other = frame(0, None, 10.0);
		other.spec.key.owner = WidgetId::ROOT.part(7);
		popups.sync(None, std::slice::from_ref(&other), &look());
		assert_eq!(log.borrow().closed, vec![key(0)]);
		assert_eq!(log.borrow().opened.len(), 2);
	}

	#[test]
	fn the_shadow_margin_puts_the_content_inside_the_surface() {
		let mut composer = PopupComposer::default();
		let target = composer.compose(&frame(0, None, 100.0), 1.25, MARGIN, [0, 0, 0]);
		assert_eq!(target.width, ((100.0 + 24.0) * 1.25_f64).round() as u32);
		let content = frame(0, None, 100.0).content;
		assert!((f64::from(target.origin[0]) - (12.0 - content.x0) * 1.25).abs() < 0.01);
	}
}
