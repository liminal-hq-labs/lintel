// The Linux clipboard: X11 through arboard, Wayland through smithay-clipboard.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Linux clipboard (UIK-79).
//!
//! The spike found that arboard's Wayland path needs the data-control protocol, which GNOME does
//! not offer, and that the X11 path round-trips on a Wayland desktop through Xwayland. So the rule
//! is: when the process has an X display (`DISPLAY` set, which Xwayland provides on every desktop
//! that runs X11 apps), use arboard; only with no X display, use `smithay-clipboard` on the
//! window's own Wayland connection. `LINTEL_CLIPBOARD=x11` or `wayland` forces one.
//!
//! The pure Wayland path is the one the spike could not make round-trip in a headless compositor
//! (it needs a real keyboard focus serial), so it is on the owner's check list.

use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use winit::window::Window;

use crate::clipboard::{ArboardClipboard, Clipboard};

/// Which path the clipboard takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
	/// arboard, on the X display.
	X11,
	/// smithay-clipboard, on the Wayland connection.
	Wayland,
}

/// Picks the path from the environment: the override first, then whether there is an X display.
pub fn choose_path(override_value: Option<&str>, has_x_display: bool, on_wayland: bool) -> Path {
	match override_value {
		Some("x11") => Path::X11,
		Some("wayland") if on_wayland => Path::Wayland,
		_ if has_x_display || !on_wayland => Path::X11,
		_ => Path::Wayland,
	}
}

/// The Linux system clipboard.
pub struct LinuxClipboard {
	path: Path,
	arboard: ArboardClipboard,
	wayland: Option<smithay_clipboard::Clipboard>,
}

impl LinuxClipboard {
	/// The clipboard for `window`'s display connection.
	pub fn new(window: &Window) -> LinuxClipboard {
		let wayland_display = match window.display_handle().map(|handle| handle.as_raw()) {
			Ok(RawDisplayHandle::Wayland(display)) => Some(display.display),
			_ => None,
		};
		let path = choose_path(
			std::env::var("LINTEL_CLIPBOARD").ok().as_deref(),
			std::env::var_os("DISPLAY").is_some_and(|value| !value.is_empty()),
			wayland_display.is_some(),
		);
		let wayland = match (path, wayland_display) {
			(Path::Wayland, Some(display)) => Some(wayland_clipboard(display.as_ptr())),
			_ => None,
		};
		if std::env::var_os("LINTEL_SHELL_LOG").is_some() {
			eprintln!("shell: clipboard path: {path:?}");
		}
		LinuxClipboard {
			path,
			arboard: ArboardClipboard::new(),
			wayland,
		}
	}

	/// Which path this clipboard uses, for the log.
	pub fn path(&self) -> Path {
		self.path
	}
}

#[allow(unsafe_code)]
fn wayland_clipboard(display: *mut std::ffi::c_void) -> smithay_clipboard::Clipboard {
	// SAFETY: `display` is the window's own `wl_display`. The clipboard is owned by the same
	// surface as the window and is dropped with it, before the event loop's connection closes.
	unsafe { smithay_clipboard::Clipboard::new(display) }
}

fn log_wayland(what: &str, detail: &str) {
	if std::env::var_os("LINTEL_SHELL_LOG").is_some() {
		eprintln!("shell: wayland clipboard {what}: {detail}");
	}
}

impl Clipboard for LinuxClipboard {
	fn get_text(&mut self) -> Option<String> {
		match &self.wayland {
			Some(wayland) => {
				let loaded = wayland.load();
				log_wayland("load", &format!("{loaded:?}"));
				loaded.ok()
			}
			None => self.arboard.get_text(),
		}
	}

	fn set_text(&mut self, text: &str) {
		match &self.wayland {
			Some(wayland) => {
				log_wayland("store", &format!("{text:?}"));
				wayland.store(text.to_string());
			}
			None => self.arboard.set_text(text),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_x_display_wins_on_wayland_because_it_is_the_path_that_round_trips() {
		assert_eq!(choose_path(None, true, true), Path::X11);
	}

	#[test]
	fn with_no_x_display_wayland_uses_smithay() {
		assert_eq!(choose_path(None, false, true), Path::Wayland);
	}

	#[test]
	fn on_x11_it_is_always_arboard() {
		assert_eq!(choose_path(None, true, false), Path::X11);
		assert_eq!(choose_path(Some("wayland"), true, false), Path::X11);
	}

	#[test]
	fn the_override_picks_a_path_when_it_can() {
		assert_eq!(choose_path(Some("wayland"), true, true), Path::Wayland);
		assert_eq!(choose_path(Some("x11"), false, true), Path::X11);
		assert_eq!(choose_path(Some("nonsense"), true, true), Path::X11);
	}
}
