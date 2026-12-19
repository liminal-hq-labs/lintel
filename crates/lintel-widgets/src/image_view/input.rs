// The image viewer's pointer and wheel handling, its drags and its cursors.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The image viewer's pointer and wheel handling, its drags and its cursors.
//!
//! A drag lives in the widget's state, not the app's: the proposed rectangles are drawn from it
//! while the pointer moves, [`MarqueeEvent::Changing`] reports them, and one
//! [`MarqueeEvent::Changed`] (or [`MarqueeEvent::Create`]) goes out on release. Escape puts
//! everything back. A pan is the opposite, because the view is the app's: each move sends the new
//! [`View`].

use lintel_core::cursor::{CursorCx, CursorShape};
use lintel_core::event::{PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Vec2};
use lintel_core::widget::EventCx;

use super::paint::{Axis, Layout, chip_outside, gutter, thumb, tick_content};
use super::{EmptyDrag, ImageView, MarqueeEvent, View, Zoom};
use crate::marquee::{self, ChipPlacement, Drag, Handle, Hit, MarqueeId, MarqueeRect};

/// How far the pointer must move, in logical pixels, before a press becomes a drag.
const DRAG_START: f64 = 3.0;

/// A wheel notch's worth of logical pixels: one zoom step.
const NOTCH: f64 = 40.0;

/// What kind of marquee drag is in progress.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(super) enum Kind {
	Body,
	Handle(Handle, f64),
	Create,
}

/// A drag of a marquee, or of a new rectangle.
#[derive(Clone, Debug)]
pub(super) struct MarqueeDrag {
	drag: Drag,
	kind: Kind,
	button: PointerButton,
	start: Point,
	moved: bool,
	proposal: Vec<(MarqueeId, MarqueeRect)>,
	/// A press on a marquee in the selection activates it only if no drag follows.
	collapse: Option<MarqueeId>,
}

/// A pan of the picture.
#[derive(Copy, Clone, Debug)]
pub(super) struct PanDrag {
	button: PointerButton,
	start: Point,
	centre: Point,
	zoom: f64,
	scale: f64,
	moved: bool,
	/// A press on empty content that does not move clears the active marquee.
	deselect: bool,
}

/// A drag of a scroll indicator's thumb.
#[derive(Copy, Clone, Debug)]
pub(super) struct ThumbDrag {
	axis: Axis,
	/// How far into the thumb the pointer took hold, along the axis.
	grab: f64,
}

/// The drag in progress.
#[derive(Clone, Debug)]
pub(super) enum Active {
	Marquee(MarqueeDrag),
	Pan(PanDrag),
	Thumb(ThumbDrag),
}

/// What the viewer remembers between events.
#[derive(Clone, Debug, Default)]
pub(super) struct Interact {
	pub drag: Option<Active>,
	/// Space is down: a primary drag pans.
	pub space: bool,
	/// A pan or drag happened while Space was down, so its release does not toggle.
	pub space_used: bool,
	/// The last content point sent to `on_pointer`.
	reported: Option<Option<Point>>,
	/// A tick pressed and not yet released.
	tick: Option<MarqueeId>,
	/// The chips as the last paint drew them, in window coordinates, so a pointer move can tell
	/// which one it is over without measuring text.
	pub chips: std::cell::RefCell<Vec<(MarqueeId, lintel_core::geometry::Rect)>>,
	/// The pointer's window position while it is over the viewer and no button is down, kept for
	/// the paint that decides which chip it rests on.
	pointer: Option<Point>,
	/// The chip the pointer rests on and when it arrived, on the frame clock. Set by the paint.
	pub chip_hover: std::cell::Cell<Option<(MarqueeId, std::time::Duration)>>,
}

impl Interact {
	/// Where the pointer is over the viewer, for the tooltip of a chip.
	pub fn pointer(&self) -> Option<Point> {
		self.pointer
	}

	/// The rectangles a marquee drag proposes now.
	pub fn proposal(&self) -> &[(MarqueeId, MarqueeRect)] {
		match &self.drag {
			Some(Active::Marquee(drag)) if drag.moved => &drag.proposal,
			_ => &[],
		}
	}
}

/// The resize cursor nearest a direction in degrees clockwise from straight up.
fn resize_cursor(direction: f64) -> CursorShape {
	match ((direction + 22.5) / 45.0).floor() as i64 % 8 {
		0 | 4 => CursorShape::ResizeNs,
		1 | 5 => CursorShape::ResizeNesw,
		2 | 6 => CursorShape::ResizeEw,
		_ => CursorShape::ResizeNwse,
	}
}

impl<Msg: 'static> ImageView<Msg> {
	fn layout_in(&self, rect: lintel_core::geometry::Rect) -> Layout {
		self.layout(rect)
	}

	pub(super) fn emit_marquee(&self, cx: &mut EventCx<'_, Msg>, event: MarqueeEvent) {
		if let Some(f) = &self.on_marquee {
			cx.emit(f(event));
		}
	}

	pub(super) fn emit_view(&self, cx: &mut EventCx<'_, Msg>, view: View) {
		if let Some(f) = &self.on_view {
			cx.emit(f(view));
		}
	}

	/// The active marquee and every selected one, in the order given.
	pub(super) fn selection(&self) -> Vec<MarqueeId> {
		self.marquees
			.iter()
			.map(|marquee| marquee.id)
			.filter(|id| Some(*id) == self.active || self.selected.contains(id))
			.collect()
	}

	/// What is under a window point, as the model reports it, with two differences: the tick sits
	/// at the top start corner in the reading direction, and the rotate handle is not there when
	/// the rules do not allow rotation.
	pub(super) fn hit_at(&self, layout: &Layout, at: Point, rtl: bool) -> Hit {
		if !self.show_marquees {
			return Hit::Nothing;
		}
		let p = layout.content_at(at);
		let slop = layout.slop();
		let found = marquee::hit(&self.marquees, self.active, p, slop);
		match found {
			Hit::Handle(_, Handle::Rotate) if !self.rules.rotatable => Hit::Nothing,
			Hit::Handle(..) => found,
			_ if rtl || self.chip_placement != ChipPlacement::Inside => {
				self.hit_mirrored(p, slop, rtl)
			}
			_ => found,
		}
	}

	/// The hit order of the model with the tick boxes moved to the top right corner.
	fn hit_mirrored(&self, p: Point, slop: f64, rtl: bool) -> Hit {
		let order = || {
			self.marquees
				.iter()
				.filter(|marquee| Some(marquee.id) == self.active)
				.chain(
					self.marquees
						.iter()
						.rev()
						.filter(|marquee| Some(marquee.id) != self.active),
				)
		};
		for marquee in order() {
			if marquee.checked.is_some() {
				let outside = chip_outside(&marquee.rect, slop, self.chip_placement);
				let centre = tick_content(&marquee.rect, slop, rtl, outside);
				if (p.x - centre.x).abs() <= slop && (p.y - centre.y).abs() <= slop {
					return Hit::Tick(marquee.id);
				}
			}
		}
		order()
			.find(|marquee| marquee.rect.contains(p))
			.map_or(Hit::Nothing, |marquee| Hit::Body(marquee.id))
	}

	pub(super) fn handle(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown { pos, button } => self.pointer_down(cx, *pos, *button),
			WidgetEvent::PointerMove { pos } => self.pointer_move(cx, *pos),
			WidgetEvent::PointerUp { pos, button } => self.pointer_up(cx, *pos, *button),
			WidgetEvent::PointerLeave => {
				self.track_chips(cx, None);
				self.report_pointer(cx, None);
			}
			WidgetEvent::Click {
				pos,
				button: PointerButton::Secondary,
			} => {
				let layout = self.layout_in(cx.rect());
				let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
				let id = match self.hit_at(&layout, *pos, rtl) {
					Hit::Body(id) | Hit::Handle(id, _) | Hit::Tick(id) => Some(id),
					Hit::Nothing => None,
				};
				if let Some(f) = &self.on_context {
					let content = layout.content_at(*pos);
					cx.emit(f(id, *pos, content));
				}
				cx.consume();
			}
			WidgetEvent::Wheel { delta } => self.wheel(cx, *delta),
			WidgetEvent::Key(key) => self.key(cx, key),
			WidgetEvent::FocusLost => {
				cx.state_mut::<Interact>().space = false;
			}
			_ => {}
		}
	}

	fn report_pointer(&self, cx: &mut EventCx<'_, Msg>, content: Option<Point>) {
		let Some(f) = &self.on_pointer else {
			return;
		};
		let state = cx.state_mut::<Interact>();
		if state.reported == Some(content) {
			return;
		}
		state.reported = Some(content);
		cx.emit(f(content));
	}

	/// Tells the next paint where the pointer is (`None` when it left or pressed), and asks for
	/// one when what the chips show may change: the first time (the paint has not recorded the
	/// chips yet), when the pointer enters or leaves a chip, or when a tooltip must go.
	fn track_chips(&self, cx: &mut EventCx<'_, Msg>, pointer: Option<Point>) {
		if self.chip_tip.is_none() {
			return;
		}
		let state = cx.state_mut::<Interact>();
		state.pointer = pointer;
		let over = pointer.and_then(|pos| {
			state
				.chips
				.borrow()
				.iter()
				.rev()
				.find(|(_, chip)| chip.contains(pos))
				.map(|(id, _)| *id)
		});
		let shown = state.chip_hover.get().map(|(id, _)| id);
		let unknown = state.chips.borrow().is_empty();
		if over != shown || (unknown && pointer.is_some()) {
			cx.request_repaint();
		}
	}

	fn pointer_down(&self, cx: &mut EventCx<'_, Msg>, pos: Point, button: PointerButton) {
		self.track_chips(cx, None);
		let rect = cx.rect();
		let layout = self.layout_in(rect);
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		cx.consume();
		if button == PointerButton::Secondary {
			return;
		}
		if button == PointerButton::Primary
			&& let Some(drag) = self.start_thumb(&layout, pos, rtl)
		{
			cx.state_mut::<Interact>().drag = Some(Active::Thumb(drag));
			self.drag_thumb(cx, pos, drag);
			return;
		}
		let space = cx.state_mut::<Interact>().space;
		if button == PointerButton::Middle || (button == PointerButton::Primary && space) {
			if space {
				cx.state_mut::<Interact>().space_used = true;
			}
			self.start_pan(cx, &layout, pos, button, false);
			return;
		}
		if button != PointerButton::Primary {
			return;
		}
		let hit = self.hit_at(&layout, pos, rtl);
		if cx.click_count() == 2 {
			match hit {
				Hit::Body(id) | Hit::Handle(id, _) => {
					self.emit_marquee(cx, MarqueeEvent::Open(Some(id)));
				}
				Hit::Nothing => self.emit_marquee(cx, MarqueeEvent::Open(None)),
				Hit::Tick(_) => {}
			}
			return;
		}
		let mods = cx.modifiers();
		let at = layout.content_at(pos);
		match hit {
			Hit::Tick(id) => cx.state_mut::<Interact>().tick = Some(id),
			Hit::Body(id) if mods.ctrl || mods.shift => {
				let mut chosen = self.selection();
				if let Some(index) = chosen.iter().position(|chosen| *chosen == id) {
					chosen.remove(index);
				} else {
					chosen.push(id);
				}
				self.emit_marquee(cx, MarqueeEvent::Select(chosen));
			}
			Hit::Body(id) | Hit::Handle(id, _) => {
				let chosen = self.selection();
				let collapse = if chosen.contains(&id) {
					(Some(id) != self.active || chosen.len() > 1).then_some(id)
				} else {
					self.emit_marquee(cx, MarqueeEvent::Activate(Some(id)));
					None
				};
				let kind = match hit {
					Hit::Handle(_, handle) => {
						let angle = self
							.marquees
							.iter()
							.find(|marquee| marquee.id == id)
							.map_or(0.0, |marquee| marquee.rect.angle);
						Kind::Handle(handle, angle)
					}
					_ => Kind::Body,
				};
				if let Some(drag) = Drag::begin(hit, at, &self.marquees, &chosen) {
					cx.state_mut::<Interact>().drag = Some(Active::Marquee(MarqueeDrag {
						drag,
						kind,
						button,
						start: pos,
						moved: false,
						proposal: Vec::new(),
						collapse,
					}));
				} else if let Some(id) = collapse {
					self.emit_marquee(cx, MarqueeEvent::Activate(Some(id)));
				}
			}
			Hit::Nothing => match self.effective_empty_drag() {
				EmptyDrag::Draw => {
					cx.state_mut::<Interact>().drag = Some(Active::Marquee(MarqueeDrag {
						drag: Drag::create(at),
						kind: Kind::Create,
						button,
						start: pos,
						moved: false,
						proposal: Vec::new(),
						collapse: None,
					}));
				}
				EmptyDrag::Pan => self.start_pan(cx, &layout, pos, button, true),
				EmptyDrag::Nothing => {
					if self.active.is_some() && !(mods.ctrl || mods.shift) {
						self.emit_marquee(cx, MarqueeEvent::Activate(None));
					}
				}
			},
		}
	}

	/// What a drag on empty content does now: nothing drawn while the marquees are hidden.
	fn effective_empty_drag(&self) -> EmptyDrag {
		match self.empty_drag {
			EmptyDrag::Draw if !self.show_marquees => EmptyDrag::Nothing,
			other => other,
		}
	}

	fn start_pan(
		&self,
		cx: &mut EventCx<'_, Msg>,
		layout: &Layout,
		pos: Point,
		button: PointerButton,
		deselect: bool,
	) {
		let middle = Point::new(layout.rect.width() / 2.0, layout.rect.height() / 2.0);
		cx.state_mut::<Interact>().drag = Some(Active::Pan(PanDrag {
			button,
			start: pos,
			centre: layout.transform.to_content(middle),
			zoom: layout.transform.zoom(),
			scale: layout.transform.scale(),
			moved: false,
			deselect,
		}));
	}

	fn start_thumb(&self, layout: &Layout, pos: Point, rtl: bool) -> Option<ThumbDrag> {
		for axis in [Axis::Horizontal, Axis::Vertical] {
			let (Some(strip), Some(found)) = (gutter(layout, axis, rtl), thumb(layout, axis, rtl))
			else {
				continue;
			};
			if !strip.contains(pos) {
				continue;
			}
			let (along, start, length) = match axis {
				Axis::Horizontal => (pos.x, found.x0, found.width()),
				Axis::Vertical => (pos.y, found.y0, found.height()),
			};
			let grab = if (start..=start + length).contains(&along) {
				along - start
			} else {
				length / 2.0
			};
			return Some(ThumbDrag { axis, grab });
		}
		None
	}

	fn drag_thumb(&self, cx: &mut EventCx<'_, Msg>, pos: Point, drag: ThumbDrag) {
		let layout = self.layout_in(cx.rect());
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		let Some(found) = thumb(&layout, drag.axis, rtl) else {
			return;
		};
		let scale = layout.transform.scale();
		let (along, origin, track, length, extent) = match drag.axis {
			Axis::Horizontal => (
				pos.x,
				layout.rect.x0,
				layout.rect.width(),
				found.width(),
				layout.content.width,
			),
			Axis::Vertical => (
				pos.y,
				layout.rect.y0,
				layout.rect.height(),
				found.height(),
				layout.content.height,
			),
		};
		let room = (track - length).max(f64::EPSILON);
		let fraction = ((along - drag.grab - origin) / room).clamp(0.0, 1.0);
		let visible = track / scale;
		let centre_along = visible / 2.0 + fraction * (extent - visible).max(0.0);
		let middle = Point::new(layout.rect.width() / 2.0, layout.rect.height() / 2.0);
		let mut centre = layout.transform.to_content(middle);
		match drag.axis {
			Axis::Horizontal => centre.x = centre_along,
			Axis::Vertical => centre.y = centre_along,
		}
		let view = View {
			zoom: Zoom::Scale(layout.transform.zoom()),
			centre: Some(centre),
		};
		self.send_view_if_changed(cx, &layout, view);
	}

	/// Sends `view` when it shows something other than the current one.
	pub(super) fn send_view_if_changed(
		&self,
		cx: &mut EventCx<'_, Msg>,
		layout: &Layout,
		view: View,
	) {
		let geometry = self.geometry(layout.rect.size());
		if view.resolve(&geometry) != layout.transform {
			self.emit_view(cx, view);
		}
	}

	fn pointer_move(&self, cx: &mut EventCx<'_, Msg>, pos: Point) {
		let layout = self.layout_in(cx.rect());
		self.report_pointer(cx, Some(layout.content_at(pos)));
		let dragging = cx.state_mut::<Interact>().drag.is_some();
		self.track_chips(cx, (!dragging).then_some(pos));
		let mods = cx.modifiers();
		let Some(active) = cx.state_mut::<Interact>().drag.clone() else {
			return;
		};
		match active {
			Active::Thumb(drag) => self.drag_thumb(cx, pos, drag),
			Active::Pan(mut pan) => {
				let delta = Vec2::new(pos.x - pan.start.x, pos.y - pan.start.y);
				if !pan.moved && delta.hypot() < DRAG_START {
					return;
				}
				pan.moved = true;
				cx.state_mut::<Interact>().drag = Some(Active::Pan(pan));
				let view = View {
					zoom: Zoom::Scale(pan.zoom),
					centre: Some(Point::new(
						pan.centre.x - delta.x / pan.scale,
						pan.centre.y - delta.y / pan.scale,
					)),
				};
				self.send_view_if_changed(cx, &layout, view);
			}
			Active::Marquee(mut drag) => {
				let away = Vec2::new(pos.x - drag.start.x, pos.y - drag.start.y).hypot();
				if !drag.moved && away < DRAG_START {
					return;
				}
				drag.moved = true;
				drag.proposal = drag.drag.update(layout.content_at(pos), mods, &self.rules);
				let proposal = drag.proposal.clone();
				cx.state_mut::<Interact>().drag = Some(Active::Marquee(drag));
				self.emit_marquee(cx, MarqueeEvent::Changing(proposal));
				cx.request_repaint();
			}
		}
	}

	fn pointer_up(&self, cx: &mut EventCx<'_, Msg>, pos: Point, button: PointerButton) {
		let layout = self.layout_in(cx.rect());
		let mods = cx.modifiers();
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		let tick = cx.state_mut::<Interact>().tick.take();
		if let Some(id) = tick
			&& button == PointerButton::Primary
			&& self.hit_at(&layout, pos, rtl) == Hit::Tick(id)
		{
			self.emit_marquee(cx, MarqueeEvent::Toggle(id));
		}
		let Some(active) = cx.state_mut::<Interact>().drag.clone() else {
			return;
		};
		match active {
			Active::Thumb(_) if button == PointerButton::Primary => {
				cx.state_mut::<Interact>().drag = None;
			}
			Active::Pan(pan) if pan.button == button => {
				cx.state_mut::<Interact>().drag = None;
				if !pan.moved && pan.deselect && self.active.is_some() {
					self.emit_marquee(cx, MarqueeEvent::Activate(None));
				}
			}
			Active::Marquee(drag) if drag.button == button => {
				cx.state_mut::<Interact>().drag = None;
				cx.request_repaint();
				if drag.moved {
					let result = drag.drag.commit(layout.content_at(pos), mods, &self.rules);
					if drag.kind == Kind::Create {
						if let Some((_, rect)) = result.into_iter().next() {
							self.emit_marquee(cx, MarqueeEvent::Create(rect));
						}
					} else {
						self.emit_marquee(cx, MarqueeEvent::Changed(result));
					}
				} else if drag.kind == Kind::Create {
					if self.active.is_some() {
						self.emit_marquee(cx, MarqueeEvent::Activate(None));
					}
				} else if let Some(id) = drag.collapse {
					self.emit_marquee(cx, MarqueeEvent::Activate(Some(id)));
				}
			}
			_ => {}
		}
	}

	fn wheel(&self, cx: &mut EventCx<'_, Msg>, delta: Vec2) {
		let layout = self.layout_in(cx.rect());
		let geometry = self.geometry(layout.rect.size());
		let mods = cx.modifiers();
		let view = if mods.ctrl {
			let anchor = cx
				.pointer()
				.map(|at| layout.content_at(at))
				.filter(|at| layout.content_window().contains(layout.to_window(*at)));
			self.view.step_by(-delta.y / NOTCH, anchor, &geometry)
		} else {
			let (dx, dy) = if mods.shift {
				(delta.y + delta.x, 0.0)
			} else {
				(delta.x, delta.y)
			};
			let scale = layout.transform.scale();
			self.view
				.panned(Vec2::new(dx / scale, dy / scale), &geometry)
		};
		if view.resolve(&geometry) != layout.transform {
			self.emit_view(cx, view);
			cx.consume();
		}
	}

	/// The cursor for a pointer at `pos` (window coordinates).
	pub(super) fn cursor_at(&self, cx: &CursorCx<'_>, pos: Point) -> Option<CursorShape> {
		let state = cx.state::<Interact>();
		if let Some(active) = state.and_then(|state| state.drag.as_ref()) {
			return Some(match active {
				Active::Marquee(drag) => match drag.kind {
					Kind::Body => CursorShape::Move,
					Kind::Create => CursorShape::Crosshair,
					Kind::Handle(Handle::Rotate, _) => CursorShape::Grabbing,
					Kind::Handle(handle, angle) => {
						resize_cursor(marquee::handle_direction(handle, angle))
					}
				},
				Active::Pan(_) => CursorShape::Grabbing,
				Active::Thumb(_) => CursorShape::Default,
			});
		}
		if state.is_some_and(|state| state.space) {
			return Some(CursorShape::Grab);
		}
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		let layout = self.layout_in(cx.rect());
		for axis in [Axis::Horizontal, Axis::Vertical] {
			if thumb(&layout, axis, rtl).is_some()
				&& gutter(&layout, axis, rtl).is_some_and(|strip| strip.contains(pos))
			{
				return Some(CursorShape::Default);
			}
		}
		match self.hit_at(&layout, pos, rtl) {
			Hit::Tick(_) => Some(CursorShape::Pointer),
			Hit::Handle(_, Handle::Rotate) => Some(CursorShape::Grab),
			Hit::Handle(id, handle) => {
				let angle = self
					.marquees
					.iter()
					.find(|marquee| marquee.id == id)
					.map_or(0.0, |marquee| marquee.rect.angle);
				Some(resize_cursor(marquee::handle_direction(handle, angle)))
			}
			Hit::Body(id) => {
				let locked = self
					.marquees
					.iter()
					.find(|marquee| marquee.id == id)
					.is_some_and(|marquee| marquee.locked);
				Some(if locked {
					CursorShape::Default
				} else {
					CursorShape::Move
				})
			}
			Hit::Nothing => match self.effective_empty_drag() {
				EmptyDrag::Draw => Some(CursorShape::Crosshair),
				EmptyDrag::Pan => Some(CursorShape::Grab),
				EmptyDrag::Nothing => None,
			},
		}
	}
}
