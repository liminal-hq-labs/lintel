// Makes a dialog window transient for its parent: Wayland `xdg_toplevel.set_parent`, X11 `WM_TRANSIENT_FOR`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Keeps a dialog above its parent.
//!
//! winit cannot parent a top-level window on Wayland, and on X11 its "parent" embeds the child. A
//! dialog is a top-level window of the dialog type, so what is left is to tell the window system
//! which window it belongs to, which is what makes the compositor or window manager keep it
//! stacked above the parent, hide and raise it with the parent, and give the parent the focus when
//! it closes:
//!
//! - **Wayland.** `xdg_toplevel.set_parent` on the dialog's toplevel, naming the parent's, on a
//!   proxy made for the window's own connection (the way the popups are).
//! - **X11.** The `WM_TRANSIENT_FOR` property on the dialog's window, set before it is mapped. A
//!   window id is global to the server, so a connection of this module's own sets it.

#![allow(unsafe_code)]

use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::{Connection, Proxy};
use wayland_protocols::xdg::shell::client::xdg_toplevel::XdgToplevel;
use winit::platform::wayland::WindowExtWayland;
use winit::window::Window;
use x11rb::protocol::xproto::{AtomEnum, PropMode};
use x11rb::wrapper::ConnectionExt as _;

/// Declares `parent` the window `window` is a dialog of. Does nothing, quietly, when either is
/// not a window of a kind this knows or the window system refuses.
pub fn make_transient(window: &Window, parent: &Window) {
	let Ok(display) = window.display_handle().map(|handle| handle.as_raw()) else {
		return;
	};
	match display {
		RawDisplayHandle::Wayland(display) => {
			let (Some(child), Some(parent)) = (window.xdg_toplevel(), parent.xdg_toplevel()) else {
				return;
			};
			// SAFETY: the display pointer is the window's own, valid while `window` lives, which
			// the caller holds for this call.
			let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
			let connection = Connection::from_backend(backend);
			let toplevel = |pointer: std::ptr::NonNull<std::ffi::c_void>| {
				// SAFETY: the window's live `xdg_toplevel`.
				let id = unsafe {
					ObjectId::from_ptr(XdgToplevel::interface(), pointer.as_ptr().cast())
				}
				.ok()?;
				XdgToplevel::from_id(&connection, id).ok()
			};
			if let (Some(child), Some(parent)) = (toplevel(child), toplevel(parent)) {
				child.set_parent(Some(&parent));
				let _ = connection.flush();
			}
		}
		RawDisplayHandle::Xlib(_) | RawDisplayHandle::Xcb(_) => {
			let (Some(child), Some(parent)) = (x11_id(window), x11_id(parent)) else {
				return;
			};
			set_transient_for(child, parent);
		}
		_ => {}
	}
}

fn x11_id(window: &Window) -> Option<u32> {
	match window.window_handle().ok()?.as_raw() {
		RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok(),
		RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
		_ => None,
	}
}

fn set_transient_for(child: u32, parent: u32) {
	let Ok((connection, _)) = x11rb::connect(None) else {
		return;
	};
	let sent = connection.change_property32(
		PropMode::REPLACE,
		child,
		AtomEnum::WM_TRANSIENT_FOR,
		AtomEnum::WINDOW,
		&[parent],
	);
	if sent.is_ok() {
		// Waiting for the server's answer makes the property exist before the window is mapped.
		let _ = connection.sync();
	}
}
