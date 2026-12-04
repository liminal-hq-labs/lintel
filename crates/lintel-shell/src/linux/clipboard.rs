// The Linux clipboard: Wayland through smithay-clipboard on a Wayland window, X11 through arboard otherwise.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Linux clipboard (UIK-79, UIK-195).
//!
//! On a Wayland window the clipboard is the window's own `wl_data_device`, through
//! `smithay-clipboard` on the window's connection; on an X11 window it is arboard. The Wayland
//! path was once avoided because a headless test saw "selection is empty". Measured again, with a
//! second client (`wl-copy` and `wl-paste`) in the private mutter, the cause was not GNOME and not
//! smithay-clipboard:
//!
//! - **The test's input device went away.** `drive.py` ended its RemoteDesktop session at the end
//!   of each run, which removed the seat's keyboard. A clipboard needs a keyboard with focus (the
//!   serial of its last key or press), and a second client needs one too (`wl-paste` says "This seat
//!   has no keyboard"). When the keyboard capability goes and comes back, smithay-clipboard makes a
//!   new data device, which has no selection offer until the selection next changes, so a load
//!   answers "selection is empty" even for text this window stored. With one input session kept
//!   open, copy and paste round-trip with `wl-copy` and `wl-paste` in both directions.
//! - **So the clipboard remembers what it stored** and answers a load with it when, and only when,
//!   the data device reports no offer. Any other client taking the selection sends an offer, which
//!   wins and makes it forget the stored text.
//!
//! A Wayland window falls back to arboard through Xwayland (when `DISPLAY` is set) for a read the
//! Wayland path cannot answer: no input yet, or no keyboard focus. `LINTEL_CLIPBOARD=x11` or
//! `wayland` forces one path.

use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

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

/// Picks the path: a Wayland window uses the Wayland clipboard and any other window uses
/// arboard, unless `LINTEL_CLIPBOARD` says `x11` (which any window can take).
pub fn choose_path(override_value: Option<&str>, on_wayland: bool) -> Path {
	match override_value {
		Some("x11") => Path::X11,
		_ if on_wayland => Path::Wayland,
		_ => Path::X11,
	}
}

/// How long a paste waits for the source to write its bytes. smithay-clipboard's `load` blocks until
/// the pipe closes, and a source that never writes would otherwise freeze the window, so the read
/// runs on its own thread and the event loop gives up after this long.
const LOAD_TIMEOUT: Duration = Duration::from_secs(2);

/// What smithay-clipboard says when the data device has no offer (see the module notes).
const EMPTY: &str = "selection is empty";

/// Whether a failed Wayland read is the "no offer" answer, as opposed to a refusal (no input yet,
/// no keyboard focus) that the X path may answer.
fn is_no_offer(error: &io::Error) -> bool {
	error.to_string() == EMPTY
}

/// The Linux system clipboard.
pub struct LinuxClipboard {
	path: Path,
	/// Made when first needed, so a Wayland window that never falls back never connects to X.
	arboard: Option<ArboardClipboard>,
	has_x_display: bool,
	wayland: Option<Arc<Mutex<smithay_clipboard::Clipboard>>>,
	/// A read that outlived [`LOAD_TIMEOUT`] and is still blocked in its thread: the Wayland path is
	/// stuck (a source that never writes), so the shell goes to the X path until the read ends.
	pending: Option<Receiver<io::Result<String>>>,
	/// What this window last stored, for the read a compositor never answers (its own selection).
	stored: Option<String>,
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
			wayland_display.is_some(),
		);
		let wayland = match (path, wayland_display) {
			(Path::Wayland, Some(display)) => {
				Some(Arc::new(Mutex::new(wayland_clipboard(display.as_ptr()))))
			}
			_ => None,
		};
		if std::env::var_os("LINTEL_SHELL_LOG").is_some() {
			eprintln!("shell: clipboard path: {path:?}");
		}
		LinuxClipboard {
			path,
			arboard: None,
			has_x_display: std::env::var_os("DISPLAY").is_some_and(|value| !value.is_empty()),
			wayland,
			pending: None,
			stored: None,
		}
	}

	/// Which path this clipboard uses, for the log.
	pub fn path(&self) -> Path {
		self.path
	}

	fn x11(&mut self) -> &mut ArboardClipboard {
		self.arboard.get_or_insert_with(ArboardClipboard::new)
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

impl LinuxClipboard {
	/// Whether a timed-out read is still holding the Wayland clipboard; clears it once it ends.
	fn stuck(&mut self) -> bool {
		let Some(pending) = &self.pending else {
			return false;
		};
		match pending.try_recv() {
			Err(mpsc::TryRecvError::Empty) => true,
			_ => {
				self.pending = None;
				false
			}
		}
	}

	/// Reads the Wayland clipboard on a thread, waiting at most [`LOAD_TIMEOUT`].
	fn load_wayland(&mut self) -> Option<io::Result<String>> {
		let wayland = Arc::clone(self.wayland.as_ref()?);
		let (sender, receiver) = mpsc::channel();
		std::thread::spawn(move || {
			let loaded = match wayland.lock() {
				Ok(clipboard) => clipboard.load(),
				Err(_) => Err(io::Error::other("the clipboard lock is poisoned")),
			};
			let _ = sender.send(loaded);
		});
		match receiver.recv_timeout(LOAD_TIMEOUT) {
			Ok(loaded) => Some(loaded),
			Err(RecvTimeoutError::Timeout) => {
				log_wayland("load", "timed out, the source did not write");
				self.pending = Some(receiver);
				None
			}
			Err(RecvTimeoutError::Disconnected) => None,
		}
	}
}

impl Clipboard for LinuxClipboard {
	fn get_text(&mut self) -> Option<String> {
		if self.wayland.is_none() {
			return self.x11().get_text();
		}
		if self.stuck() {
			return self.has_x_display.then(|| self.x11().get_text()).flatten();
		}
		let loaded = self.load_wayland();
		log_wayland("load", &format!("{loaded:?}"));
		match loaded {
			Some(Ok(text)) => {
				// Another client owns the selection now, so what this window stored is gone.
				self.stored = None;
				Some(text)
			}
			Some(Err(error)) if is_no_offer(&error) => self.stored.clone(),
			Some(Err(_)) if self.has_x_display => {
				log_wayland("load", "falling back to X11");
				self.x11().get_text()
			}
			_ => None,
		}
	}

	fn set_text(&mut self, text: &str) {
		if self.wayland.is_none() || self.stuck() {
			if self.wayland.is_none() || self.has_x_display {
				self.x11().set_text(text);
			}
			return;
		}
		log_wayland("store", &format!("{text:?}"));
		if let Some(Ok(clipboard)) = self.wayland.as_ref().map(|wayland| wayland.lock()) {
			clipboard.store(text.to_string());
		}
		self.stored = Some(text.to_string());
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_wayland_window_uses_the_wayland_clipboard_even_with_an_x_display() {
		assert_eq!(choose_path(None, true), Path::Wayland);
	}

	#[test]
	fn an_x11_window_is_always_arboard() {
		assert_eq!(choose_path(None, false), Path::X11);
		assert_eq!(choose_path(Some("wayland"), false), Path::X11);
	}

	#[test]
	fn the_override_picks_a_path_when_it_can() {
		assert_eq!(choose_path(Some("wayland"), true), Path::Wayland);
		assert_eq!(choose_path(Some("x11"), true), Path::X11);
		assert_eq!(choose_path(Some("nonsense"), true), Path::Wayland);
	}

	#[test]
	fn only_the_empty_selection_answer_is_the_no_offer_case() {
		assert!(is_no_offer(&std::io::Error::other(EMPTY)));
		assert!(!is_no_offer(&std::io::Error::other(
			"client doesn't have focus"
		)));
	}
}
