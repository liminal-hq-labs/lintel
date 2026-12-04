// `WindowControls` over Win32, for the title bar's buttons.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `WindowControls` over Win32: what the title bar asks of its window, done with system commands
//! so the window behaves as a native one (minimise and restore animations, the window menu, snap).

use std::sync::Arc;

use lintel_core::geometry::Point;
use lintel_core::window_controls::WindowControls;

use super::chrome::State;
use super::dpi;
use super::ffi;

/// The title bar's window, as Win32 sees it.
pub struct WindowsControls {
	hwnd: isize,
	state: Option<Arc<State>>,
}

impl WindowsControls {
	/// Controls for a window with no caption subclass: a double click is the title bar's own job.
	pub fn new(hwnd: isize) -> Self {
		Self { hwnd, state: None }
	}

	pub(super) fn with_state(hwnd: isize, state: Arc<State>) -> Self {
		Self {
			hwnd,
			state: Some(state),
		}
	}

	fn system_command(&self, command: usize) {
		// SAFETY: posting a plain message to a window handle; a stale handle fails harmlessly.
		unsafe { ffi::PostMessageW(self.hwnd, ffi::WM_SYSCOMMAND, command, 0) };
	}
}

impl WindowControls for WindowsControls {
	fn minimise(&mut self) {
		self.system_command(ffi::SC_MINIMIZE);
	}

	fn toggle_maximise(&mut self) {
		let command = if self.is_maximised() {
			ffi::SC_RESTORE
		} else {
			ffi::SC_MAXIMIZE
		};
		self.system_command(command);
	}

	fn close(&mut self) {
		// SAFETY: as `system_command`.
		unsafe { ffi::PostMessageW(self.hwnd, ffi::WM_CLOSE, 0, 0) };
	}

	fn start_dragging(&mut self) {
		let mut cursor = ffi::Point::default();
		// SAFETY: writes one `POINT` we own, releases our own capture and posts the message the
		// system's own caption drag starts with.
		unsafe {
			ffi::GetCursorPos(&mut cursor);
			ffi::ReleaseCapture();
			let lparam = (((cursor.y as u16 as u32) << 16) | cursor.x as u16 as u32) as isize;
			ffi::PostMessageW(
				self.hwnd,
				ffi::WM_NCLBUTTONDOWN,
				ffi::HTCAPTION as usize,
				lparam,
			);
		}
	}

	fn is_maximised(&self) -> bool {
		// SAFETY: a plain query.
		unsafe { ffi::IsZoomed(self.hwnd) != 0 }
	}

	fn set_always_on_top(&mut self, on_top: bool) {
		let after = if on_top {
			ffi::HWND_TOPMOST
		} else {
			ffi::HWND_NOTOPMOST
		};
		// SAFETY: moves our own window in the z-order only.
		unsafe {
			ffi::SetWindowPos(
				self.hwnd,
				after,
				0,
				0,
				0,
				0,
				ffi::SWP_NOMOVE | ffi::SWP_NOSIZE | ffi::SWP_NOACTIVATE,
			);
		}
	}

	fn is_focused(&self) -> bool {
		// SAFETY: a plain query.
		unsafe { ffi::GetForegroundWindow() == self.hwnd }
	}

	fn show_system_menu(&mut self, at: Point) {
		let scale = dpi::scale(self.hwnd);
		let mut screen = ffi::Point {
			x: (at.x * scale).round() as i32,
			y: (at.y * scale).round() as i32,
		};
		// SAFETY: converts one `POINT` we own, then shows the window's own system menu and posts the
		// command it returned back to the window, as the system does for a click on the icon.
		unsafe {
			ffi::ClientToScreen(self.hwnd, &mut screen);
			let menu = ffi::GetSystemMenu(self.hwnd, 0);
			if menu == 0 {
				return;
			}
			let command = ffi::TrackPopupMenu(
				menu,
				ffi::TPM_RETURNCMD | ffi::TPM_RIGHTBUTTON,
				screen.x,
				screen.y,
				0,
				self.hwnd,
				core::ptr::null(),
			);
			if command != 0 {
				ffi::PostMessageW(self.hwnd, ffi::WM_SYSCOMMAND, command as usize, 0);
			}
		}
	}

	/// The system menu's Size: `SC_SIZE` through `WM_SYSCOMMAND`, which starts the keyboard sizing
	/// mode. Written, never run on Windows.
	fn start_resizing(&mut self) {
		const SC_SIZE: usize = 0xF000;
		// SAFETY: posts one message to our own window.
		unsafe {
			ffi::PostMessageW(self.hwnd, ffi::WM_SYSCOMMAND, SC_SIZE, 0);
		}
	}

	fn supports_system_menu(&self) -> bool {
		true
	}

	fn supports_resizing(&self) -> bool {
		true
	}

	fn handles_double_click_natively(&self) -> bool {
		self.state
			.as_ref()
			.is_some_and(|state| state.native_caption())
	}
}
