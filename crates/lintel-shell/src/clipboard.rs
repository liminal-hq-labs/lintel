// The clipboard.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The clipboard.
//!
//! The decision (UIK-79): `arboard` for the X11 clipboard, which also reaches a Wayland desktop
//! through Xwayland, and `smithay-clipboard` on a Wayland connection with no X display. winit has
//! no clipboard of its own, and arboard's Wayland path needs the data-control protocol, which GNOME
//! does not offer. The Wayland half is in `linux::clipboard`; this module holds the trait the app
//! runner uses, the arboard half and a memory clipboard for tests.

/// Reads and writes the system clipboard's text.
pub trait Clipboard {
	/// The text on the clipboard, if it holds any.
	fn get_text(&mut self) -> Option<String>;

	/// Replaces the clipboard's text.
	fn set_text(&mut self, text: &str);
}

/// A clipboard that lives in memory: for tests, and for a headless run with no display.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryClipboard {
	text: Option<String>,
}

impl Clipboard for MemoryClipboard {
	fn get_text(&mut self) -> Option<String> {
		self.text.clone()
	}

	fn set_text(&mut self, text: &str) {
		self.text = Some(text.to_string());
	}
}

/// The system clipboard through arboard (X11, Xwayland, Windows).
pub struct ArboardClipboard {
	inner: Option<arboard::Clipboard>,
}

impl ArboardClipboard {
	/// Connects to the system clipboard; without one every read is `None` and every write is lost.
	pub fn new() -> ArboardClipboard {
		ArboardClipboard {
			inner: arboard::Clipboard::new().ok(),
		}
	}

	/// Whether there is a clipboard to talk to.
	pub fn is_connected(&self) -> bool {
		self.inner.is_some()
	}
}

impl Default for ArboardClipboard {
	fn default() -> Self {
		ArboardClipboard::new()
	}
}

impl Clipboard for ArboardClipboard {
	fn get_text(&mut self) -> Option<String> {
		self.inner.as_mut()?.get_text().ok()
	}

	fn set_text(&mut self, text: &str) {
		if let Some(clipboard) = self.inner.as_mut() {
			let _ = clipboard.set_text(text.to_string());
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_memory_clipboard_round_trips() {
		let mut clipboard = MemoryClipboard::default();
		assert_eq!(clipboard.get_text(), None);
		clipboard.set_text("héllo");
		assert_eq!(clipboard.get_text().as_deref(), Some("héllo"));
		clipboard.set_text("");
		assert_eq!(clipboard.get_text().as_deref(), Some(""));
	}
}
