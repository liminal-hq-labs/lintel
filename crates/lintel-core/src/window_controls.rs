// The `WindowControls` trait the title bar uses to drive its host window.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The `WindowControls` trait: the contract between the title bar and its host window. Its
//! methods mirror the shared chrome's TypeScript adapter (`TitleBar/windowControls.ts`).
//!
//! The adapter's `onMaximizedChange` and `onFocusChange` subscriptions are events here:
//! the shell sends [`Event::WindowMaximised`](crate::event::Event::WindowMaximised) and
//! [`Event::WindowFocused`](crate::event::Event::WindowFocused), and widgets read the result from
//! their paint context. A widget asks for something by returning a [`WindowAction`] in a
//! [`Command`](crate::task::Command), and the shell applies it with [`WindowAction::apply`].

use crate::geometry::Point;

/// What the title bar asks of its host window.
pub trait WindowControls {
	/// Minimises the window.
	fn minimise(&mut self);
	/// Maximises the window, or restores it when it is already maximised.
	fn toggle_maximise(&mut self);
	/// Closes the window.
	fn close(&mut self);
	/// Starts dragging the window with the pointer.
	fn start_dragging(&mut self);
	/// Whether the window is maximised.
	fn is_maximised(&self) -> bool;

	/// Keeps the window above the others, or stops doing so. Does nothing where the platform
	/// cannot.
	fn set_always_on_top(&mut self, _on_top: bool) {}

	/// Whether the window has the keyboard focus.
	fn is_focused(&self) -> bool {
		true
	}

	/// Shows the compositor's own window menu at `at`, in window coordinates. Works only where
	/// winit can ask for it (Windows); elsewhere it does nothing.
	fn show_system_menu(&mut self, _at: Point) {}

	/// Whether the platform already maximises on a double click of the title bar, so the title bar
	/// must not do it a second time.
	fn handles_double_click_natively(&self) -> bool {
		false
	}

	/// Starts resizing with the keyboard, as the system menu's Size does: the pointer moves to an
	/// edge and the arrow keys size the window. Does nothing where the system has no such mode.
	fn start_resizing(&mut self) {}

	/// Whether [`show_system_menu`](WindowControls::show_system_menu) shows the system's own window
	/// menu here (Windows; GNOME and KDE on Wayland and X11 through the compositor). Lets an app
	/// dim or hide its "More options" entry where it would do nothing.
	fn supports_system_menu(&self) -> bool {
		false
	}

	/// Whether [`start_resizing`](WindowControls::start_resizing) does anything here.
	fn supports_resizing(&self) -> bool {
		false
	}
}

/// One request to the host window, as data, so a widget can ask without owning the window.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum WindowAction {
	/// [`WindowControls::minimise`].
	Minimise,
	/// [`WindowControls::toggle_maximise`].
	ToggleMaximise,
	/// [`WindowControls::close`].
	Close,
	/// [`WindowControls::start_dragging`].
	StartDragging,
	/// [`WindowControls::set_always_on_top`].
	SetAlwaysOnTop(bool),
	/// [`WindowControls::show_system_menu`].
	ShowSystemMenu(Point),
	/// Size with the keyboard.
	StartResizing,
}

impl WindowAction {
	/// Does what the action asks of `window`.
	pub fn apply(self, window: &mut dyn WindowControls) {
		match self {
			WindowAction::Minimise => window.minimise(),
			WindowAction::ToggleMaximise => window.toggle_maximise(),
			WindowAction::Close => window.close(),
			WindowAction::StartDragging => window.start_dragging(),
			WindowAction::SetAlwaysOnTop(on_top) => window.set_always_on_top(on_top),
			WindowAction::ShowSystemMenu(at) => window.show_system_menu(at),
			WindowAction::StartResizing => window.start_resizing(),
		}
	}
}

/// A window that records what it was asked, for tests of anything that drives a window.
#[derive(Debug, Default)]
pub struct RecordingWindow {
	/// Every action applied, in order.
	pub actions: Vec<WindowAction>,
	/// What [`WindowControls::is_maximised`] answers; toggling flips it.
	pub maximised: bool,
	/// What [`WindowControls::is_focused`] answers.
	pub focused: bool,
}

impl WindowControls for RecordingWindow {
	fn minimise(&mut self) {
		self.actions.push(WindowAction::Minimise);
	}

	fn toggle_maximise(&mut self) {
		self.maximised = !self.maximised;
		self.actions.push(WindowAction::ToggleMaximise);
	}

	fn close(&mut self) {
		self.actions.push(WindowAction::Close);
	}

	fn start_dragging(&mut self) {
		self.actions.push(WindowAction::StartDragging);
	}

	fn is_maximised(&self) -> bool {
		self.maximised
	}

	fn set_always_on_top(&mut self, on_top: bool) {
		self.actions.push(WindowAction::SetAlwaysOnTop(on_top));
	}

	fn is_focused(&self) -> bool {
		self.focused
	}

	fn show_system_menu(&mut self, at: Point) {
		self.actions.push(WindowAction::ShowSystemMenu(at));
	}

	fn start_resizing(&mut self) {
		self.actions.push(WindowAction::StartResizing);
	}

	fn supports_system_menu(&self) -> bool {
		true
	}

	fn supports_resizing(&self) -> bool {
		true
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_action_drives_the_window_it_is_applied_to() {
		let mut window = RecordingWindow::default();
		WindowAction::ToggleMaximise.apply(&mut window);
		assert!(window.is_maximised());
		WindowAction::SetAlwaysOnTop(true).apply(&mut window);
		WindowAction::Close.apply(&mut window);
		assert_eq!(
			window.actions,
			vec![
				WindowAction::ToggleMaximise,
				WindowAction::SetAlwaysOnTop(true),
				WindowAction::Close
			]
		);
	}

	#[test]
	fn the_optional_methods_default_to_doing_nothing() {
		struct Minimal;
		impl WindowControls for Minimal {
			fn minimise(&mut self) {}
			fn toggle_maximise(&mut self) {}
			fn close(&mut self) {}
			fn start_dragging(&mut self) {}
			fn is_maximised(&self) -> bool {
				false
			}
		}
		let mut window = Minimal;
		window.set_always_on_top(true);
		window.show_system_menu(Point::new(1.0, 2.0));
		assert!(window.is_focused());
		assert!(!window.handles_double_click_natively());
	}
}
