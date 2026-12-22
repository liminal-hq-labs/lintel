// Child windows: parented, centred and modal by disabling the parent.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Child windows: parented, centred and modal by disabling the parent.
//!
//! A dialog is a window of its own with its own [`Runtime`](lintel_core::runtime::Runtime), because
//! winit has no popups on Wayland (UIK-10). What winit 0.30 can and cannot do shapes this module
//! (UIK-77):
//!
//! - It cannot parent a top-level window on Wayland, and on X11 a "parent" embeds the child inside
//!   the parent's client area, which is not a dialog. So a child is a top-level window of the
//!   dialog type, and the compositor places it near its parent where it can.
//! - It can set an X11 window's position, so on X11 the shell centres the child over its parent.
//!   On Wayland a client cannot position a window; it is left to the compositor.
//! - `Window::set_enabled` is a Windows-only call, so the shell makes a parent modal by itself: while
//!   a modal child is open it drops the parent's pointer, key and input method events, and moves
//!   the focus back to the child when the parent is clicked.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::window::WindowIcon;
use accesskit::TreeUpdate;
use lintel_core::app::App;
use lintel_core::event::Event;
use lintel_core::geometry::{Rect, Size};
use lintel_core::runtime::{Outcome, Runtime};
use lintel_core::task::Command;
use lintel_scene::DisplayList;

/// Wakes the event loop; given to a child's runtime so its proxies work.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// The identity of a child window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChildId(u64);

impl ChildId {
	/// A new id, never used before in this process.
	pub fn next() -> ChildId {
		static NEXT: AtomicU64 = AtomicU64::new(1);
		ChildId(NEXT.fetch_add(1, Ordering::Relaxed))
	}

	/// The id's number, for logs.
	pub fn get(self) -> u64 {
		self.0
	}
}

/// A window the shell manages: the app's main window or one of its children.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WindowKey {
	/// The main window.
	Main,
	/// A child window.
	Child(ChildId),
}

/// What the shell needs from whatever a window shows. Implemented for core's
/// [`Runtime`], so the main window and every dialog go through one path.
pub trait Host {
	/// Says whether the window can be resized and maximised. A host with no widgets ignores it.
	fn set_resizable(&mut self, _resizable: bool) -> Outcome {
		self.outcome()
	}
	/// Sets the logical size and the scale factor.
	fn set_viewport(&mut self, size: Size, scale: f64) -> Outcome;
	/// Routes an event.
	fn handle_event(&mut self, event: Event) -> Outcome;
	/// Runs the messages posted through proxies.
	fn pump(&mut self) -> Outcome;
	/// What changed, without changing anything.
	fn outcome(&self) -> Outcome;
	/// The display list for the current state.
	fn frame(&mut self) -> &DisplayList;
	/// The accessibility tree for the current state.
	fn accessibility(&mut self) -> TreeUpdate;
	/// Makes the next [`accessibility`](Host::accessibility) call describe the whole tree again, for
	/// a screen reader that connects after another one left.
	fn reset_accessibility(&mut self);
	/// Drops the pending tree change because no screen reader is connected.
	fn discard_accessibility(&mut self);
	/// What an assistive technology asked for.
	fn access_action(
		&mut self,
		node: accesskit::NodeId,
		action: accesskit::Action,
		value: Option<String>,
	) -> Outcome;
	/// The commands the app has asked the shell for.
	fn take_commands(&mut self) -> Vec<Command>;
	/// Where the input method's candidate window goes.
	fn ime_area(&mut self) -> Option<Rect>;
	/// The window's title.
	fn title(&self) -> String;
	/// The stamp of the model the last [`frame`](Host::frame) was built from (see
	/// [`App::frame_stamp`](lintel_core::app::App::frame_stamp)). Read right after the frame, so it
	/// belongs to that frame. 0 by default.
	fn frame_stamp(&self) -> u64 {
		0
	}
	/// The cursor the window shows over its content now. A host with no widgets keeps the arrow.
	fn cursor(&self) -> lintel_core::cursor::CursorShape {
		lintel_core::cursor::CursorShape::Default
	}
	/// The ground colour of the host's theme now, which can change when the theme follows the
	/// system. A host with no theme gives `None`.
	fn ground(&self) -> Option<[u8; 3]> {
		None
	}
	/// Tells the host the time of the frame about to be drawn, on the shell's monotonic clock,
	/// so animations move. A host with none ignores it.
	fn advance(&mut self, _now: std::time::Duration) -> Outcome {
		self.outcome()
	}
	/// Moves the host's clock to `now` on the shell's monotonic clock and fires the timers that are
	/// due, without drawing. A host with no timers ignores it.
	fn set_clock(&mut self, _now: std::time::Duration) {}
	/// When the earliest timer is due, on the shell's monotonic clock. A host with none gives `None`.
	fn next_deadline(&self) -> Option<std::time::Duration> {
		None
	}
	/// Says whether the shell shows popup surfaces. A host with none ignores it.
	fn set_popups(&mut self, _supported: bool) -> Outcome {
		self.outcome()
	}
	/// How much work the host has done, for the frame statistics. A host that does not count says
	/// nothing.
	fn stats(&self) -> Option<lintel_core::runtime::Stats> {
		None
	}

	/// The popups the current frame asks for. A host with none gives none.
	fn popup_frames(&mut self) -> Vec<lintel_core::popup::PopupFrame> {
		Vec::new()
	}

	/// Nothing is queued and no animation wants a frame. A host that cannot say reports settled.
	fn is_settled(&mut self) -> bool {
		true
	}

	/// How many messages are queued and not yet run.
	fn pending_len(&mut self) -> usize {
		0
	}

	/// An animation asked for another frame.
	fn wants_frame(&self) -> bool {
		false
	}

	/// The person asked to close this window. `true` lets it close; `false` keeps it open because
	/// the app answered with a message of its own (see `App::close_requested`), which has been run.
	fn close_allowed(&mut self) -> bool {
		true
	}

	/// The widget ids Tab visits, in order.
	fn focus_order(&mut self) -> Vec<u64> {
		Vec::new()
	}

	/// The widget that has the keyboard focus.
	fn focused_node(&mut self) -> Option<accesskit::NodeId> {
		None
	}

	/// The content reads right to left.
	fn rtl(&self) -> bool {
		false
	}

	/// Switches the theme by its id (`afterglow`, `afterglow-dark`, …). `None` when the id is
	/// not a shipped theme or the host has no theme.
	fn set_theme(&mut self, _id: &str) -> Option<Outcome> {
		None
	}

	/// Sets whether animations collapse to their end state.
	fn set_reduced_motion(&mut self, _reduced: bool) -> Outcome {
		self.outcome()
	}

	/// This host as `Any`, so an app's registered drive actions can reach its runtime. `None`
	/// for a host that is not a plain [`Runtime`].
	#[cfg(feature = "drive")]
	fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
		None
	}
}

impl<A: App> Host for Runtime<A> {
	#[cfg(feature = "drive")]
	fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
		Some(self)
	}

	fn set_resizable(&mut self, resizable: bool) -> Outcome {
		Runtime::set_resizable(self, resizable)
	}

	fn set_viewport(&mut self, size: Size, scale: f64) -> Outcome {
		Runtime::set_viewport(self, size, scale)
	}

	fn handle_event(&mut self, event: Event) -> Outcome {
		Runtime::handle_event(self, event)
	}

	fn pump(&mut self) -> Outcome {
		Runtime::pump(self)
	}

	fn outcome(&self) -> Outcome {
		Runtime::outcome(self)
	}

	fn frame(&mut self) -> &DisplayList {
		Runtime::frame(self)
	}

	fn stats(&self) -> Option<lintel_core::runtime::Stats> {
		Some(Runtime::stats(self))
	}

	fn frame_stamp(&self) -> u64 {
		self.app().frame_stamp()
	}

	fn cursor(&self) -> lintel_core::cursor::CursorShape {
		Runtime::cursor(self)
	}

	fn accessibility(&mut self) -> TreeUpdate {
		Runtime::accessibility(self)
	}

	fn reset_accessibility(&mut self) {
		Runtime::reset_accessibility(self);
	}

	fn discard_accessibility(&mut self) {
		Runtime::discard_accessibility(self);
	}

	fn access_action(
		&mut self,
		node: accesskit::NodeId,
		action: accesskit::Action,
		value: Option<String>,
	) -> Outcome {
		Runtime::access_action(self, node, action, value)
	}

	fn take_commands(&mut self) -> Vec<Command> {
		Runtime::take_commands(self)
	}

	fn ime_area(&mut self) -> Option<Rect> {
		Runtime::ime_area(self)
	}

	fn title(&self) -> String {
		self.app().window_title().resolve().to_string()
	}

	fn ground(&self) -> Option<[u8; 3]> {
		let ground = self.theme().ground();
		Some([ground.r, ground.g, ground.b])
	}

	fn set_popups(&mut self, supported: bool) -> Outcome {
		Runtime::set_popups(self, supported)
	}

	fn popup_frames(&mut self) -> Vec<lintel_core::popup::PopupFrame> {
		Runtime::popup_frames(self)
	}

	fn advance(&mut self, now: std::time::Duration) -> Outcome {
		Runtime::advance(self, now)
	}

	fn set_clock(&mut self, now: std::time::Duration) {
		Runtime::advance_clock(self, now);
	}

	fn next_deadline(&self) -> Option<std::time::Duration> {
		Runtime::next_deadline(self)
	}

	fn is_settled(&mut self) -> bool {
		Runtime::is_settled(self)
	}

	fn pending_len(&mut self) -> usize {
		Runtime::pending_len(self)
	}

	fn wants_frame(&self) -> bool {
		Runtime::wants_frame(self)
	}

	fn close_allowed(&mut self) -> bool {
		Runtime::close_allowed(self)
	}

	fn focus_order(&mut self) -> Vec<u64> {
		Runtime::focus_order(self)
			.into_iter()
			.map(|id| id.get())
			.collect()
	}

	fn focused_node(&mut self) -> Option<accesskit::NodeId> {
		self.focused().map(lintel_core::a11y::node_id)
	}

	fn rtl(&self) -> bool {
		self.is_rtl()
	}

	fn set_theme(&mut self, id: &str) -> Option<Outcome> {
		let id = lintel_tokens::ThemeId::parse(id).ok()?;
		let theme = lintel_tokens::Theme::load(id).ok()?;
		Some(Runtime::set_theme(self, theme))
	}

	fn set_reduced_motion(&mut self, reduced: bool) -> Outcome {
		Runtime::set_reduced_motion(self, reduced)
	}
}

/// How a child window is made.
#[derive(Clone, Debug, PartialEq)]
pub struct ChildSpec {
	/// The child's identity; make one with [`ChildId::next`] to refer to it later.
	pub id: ChildId,
	/// The window it belongs to.
	pub parent: WindowKey,
	/// The frame's logical size.
	pub size: (f64, f64),
	/// Whether to centre it over its parent (where the window system lets a client place a window).
	pub centre: bool,
	/// Whether the parent stops taking input while the child is open.
	pub modal: bool,
	/// Whether the child may be resized.
	pub resizable: bool,
	/// The child's own icon (see [`WindowIcon`]); `None` shares the main window's.
	pub icon: Option<WindowIcon>,
}

impl ChildSpec {
	/// A modal, centred, fixed-size child of the main window, such as a dialog.
	pub fn dialog(size: (f64, f64)) -> ChildSpec {
		ChildSpec {
			id: ChildId::next(),
			parent: WindowKey::Main,
			size,
			centre: true,
			modal: true,
			resizable: false,
			icon: None,
		}
	}
}

/// A request to open a child window: what it is, and how to build what it shows.
pub struct ChildRequest {
	/// How the window is made.
	pub spec: ChildSpec,
	/// Builds the content on the event loop's thread, given a wake function for its proxies.
	pub build: Box<dyn FnOnce(Wake) -> Box<dyn Host> + Send>,
	/// Called on the event loop's thread when the window closes, by the user or by the shell.
	pub on_close: Option<Box<dyn FnOnce() + Send>>,
}

/// Where a child's top left corner goes to centre it over its parent, in physical pixels. Inputs
/// are the parent's outer position and size and the child's outer size. May be negative.
pub fn centre_on(
	parent_position: (i32, i32),
	parent_size: (u32, u32),
	child_size: (u32, u32),
) -> (i32, i32) {
	let x = i64::from(parent_position.0) + (i64::from(parent_size.0) - i64::from(child_size.0)) / 2;
	let y = i64::from(parent_position.1) + (i64::from(parent_size.1) - i64::from(child_size.1)) / 2;
	(
		x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
		y.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
	)
}

/// The open modal children, so the shell knows which windows take no input.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModalStack {
	open: Vec<(ChildId, WindowKey)>,
	parents: Vec<(ChildId, WindowKey)>,
}

impl ModalStack {
	/// Records that `child`, whose parent is `parent`, opened. `modal` says whether it blocks.
	pub fn opened(&mut self, child: ChildId, parent: WindowKey, modal: bool) {
		self.parents.push((child, parent));
		if modal {
			self.open.push((child, parent));
		}
	}

	/// Records that `child` closed.
	pub fn closed(&mut self, child: ChildId) {
		self.open.retain(|(id, _)| *id != child);
		self.parents.retain(|(id, _)| *id != child);
	}

	fn parent_of(&self, child: ChildId) -> Option<WindowKey> {
		self.parents
			.iter()
			.find(|(id, _)| *id == child)
			.map(|(_, parent)| *parent)
	}

	/// Whether `window` is blocked: a modal child is open somewhere below it.
	pub fn blocks(&self, window: WindowKey) -> bool {
		self.open.iter().any(|(_, parent)| {
			let mut at = *parent;
			// Walk up from the modal child's parent: a window the walk meets is blocked. The chain is
			// short and acyclic, because a child's parent opened first.
			for _ in 0..=self.parents.len() {
				if at == window {
					return true;
				}
				match at {
					WindowKey::Main => break,
					WindowKey::Child(id) => match self.parent_of(id) {
						Some(next) => at = next,
						None => break,
					},
				}
			}
			false
		})
	}

	/// The most recently opened modal child: where the focus belongs while one is open.
	pub fn top(&self) -> Option<ChildId> {
		self.open.last().map(|(id, _)| *id)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_child_centres_over_its_parent() {
		assert_eq!(centre_on((100, 100), (800, 600), (400, 200)), (300, 300));
		// A child bigger than its parent starts left of and above it.
		assert_eq!(centre_on((100, 100), (200, 200), (400, 300)), (0, 50));
		// Off the left of the screen stays negative rather than wrapping.
		assert_eq!(centre_on((-500, 0), (100, 100), (300, 100)), (-600, 0));
	}

	#[test]
	fn ids_are_never_reused() {
		let first = ChildId::next();
		let second = ChildId::next();
		assert_ne!(first, second);
		assert!(second > first);
	}

	#[test]
	fn a_modal_child_blocks_its_parent_and_not_itself() {
		let mut stack = ModalStack::default();
		let dialog = ChildId::next();
		assert!(!stack.blocks(WindowKey::Main));
		stack.opened(dialog, WindowKey::Main, true);
		assert!(stack.blocks(WindowKey::Main));
		assert!(!stack.blocks(WindowKey::Child(dialog)));
		assert_eq!(stack.top(), Some(dialog));
		stack.closed(dialog);
		assert!(!stack.blocks(WindowKey::Main));
		assert_eq!(stack.top(), None);
	}

	#[test]
	fn a_modeless_child_blocks_nothing() {
		let mut stack = ModalStack::default();
		let palette = ChildId::next();
		stack.opened(palette, WindowKey::Main, false);
		assert!(!stack.blocks(WindowKey::Main));
		assert_eq!(stack.top(), None);
	}

	#[test]
	fn a_dialog_over_a_dialog_blocks_both_below_it() {
		let mut stack = ModalStack::default();
		let first = ChildId::next();
		let second = ChildId::next();
		stack.opened(first, WindowKey::Main, true);
		stack.opened(second, WindowKey::Child(first), true);
		assert!(stack.blocks(WindowKey::Main));
		assert!(stack.blocks(WindowKey::Child(first)));
		assert!(!stack.blocks(WindowKey::Child(second)));
		assert_eq!(stack.top(), Some(second));
		stack.closed(second);
		assert!(stack.blocks(WindowKey::Main));
		assert!(!stack.blocks(WindowKey::Child(first)));
	}
}
