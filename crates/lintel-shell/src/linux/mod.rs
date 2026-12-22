// The Linux half of the shell: Wayland and X11.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Linux half of the shell: Wayland and X11. Owned by the Linux shell package; the Windows half
//! does not touch it.
//!
//! [`LinuxPlatform`] implements [`Platform`] and the shared loop's [`WindowHooks`]. [`run`] starts an
//! app on it.

pub mod appearance;
pub mod clipboard;
pub mod dialog;
pub mod transient;
pub mod wayland_popup;
pub mod wayland_surface;

use std::sync::Arc;

use lintel_core::app::App;
use lintel_core::text_measure::TextMeasure;
use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use winit::platform::wayland::WindowAttributesExtWayland;
use winit::platform::x11::{WindowAttributesExtX11, WindowType};
use winit::window::{Window, WindowAttributes};

use crate::app::{ScreenArea, ShellError, ShellOptions, WindowHooks};
use crate::child::ChildSpec;
use crate::clipboard::Clipboard;
use crate::platform::{Appearance, Platform, PlatformKind};
use crate::render::BackendPresenter;
use crate::window::{Presenter, Session, WindowConfig};

/// The Linux platform.
#[derive(Clone, Copy, Debug, Default)]
pub struct LinuxPlatform;

impl Platform for LinuxPlatform {
	fn kind(&self) -> PlatformKind {
		PlatformKind::Linux
	}

	fn appearance(&self) -> Appearance {
		appearance::read()
	}
}

/// The windowing system a display connection belongs to.
pub fn session_of(display: &dyn HasDisplayHandle) -> Session {
	match display.display_handle().map(|handle| handle.as_raw()) {
		Ok(RawDisplayHandle::Wayland(_)) => Session::Wayland,
		Ok(RawDisplayHandle::Xlib(_) | RawDisplayHandle::Xcb(_)) => Session::X11,
		_ => Session::Other,
	}
}

impl WindowHooks for LinuxPlatform {
	fn session(&self, display: &dyn HasDisplayHandle) -> Session {
		session_of(display)
	}

	/// The monitor under the pointer, on X11. A Wayland client can neither ask where the pointer is
	/// nor place its window.
	fn pointer_area(&self, monitors: &[ScreenArea]) -> Option<ScreenArea> {
		use x11rb::connection::Connection as _;
		use x11rb::protocol::xproto::ConnectionExt as _;

		if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|display| !display.is_empty()) {
			return None;
		}
		let (connection, screen) = x11rb::connect(None).ok()?;
		let root = connection.setup().roots.get(screen)?.root;
		let pointer = connection.query_pointer(root).ok()?.reply().ok()?;
		let (x, y) = (i32::from(pointer.root_x), i32::from(pointer.root_y));
		monitors
			.iter()
			.find(|area| area.contains(x, y))
			.or_else(|| monitors.first())
			.copied()
	}

	fn configure(
		&self,
		attributes: WindowAttributes,
		config: &WindowConfig,
		child: Option<&ChildSpec>,
	) -> WindowAttributes {
		// The application id is the Wayland `app_id` and the X11 class, which desktops use to match
		// the window to its launcher; the X11 name is the same.
		let attributes = WindowAttributesExtWayland::with_name(attributes, &config.app_id, "");
		let attributes =
			WindowAttributesExtX11::with_name(attributes, &config.app_id, &config.app_id);
		match child {
			Some(_) => attributes.with_x11_window_type(vec![WindowType::Dialog]),
			None => attributes.with_x11_window_type(vec![WindowType::Normal]),
		}
	}

	fn transient(&self, window: &Window, parent: &Window) {
		transient::make_transient(window, parent);
	}

	fn presenter(
		&self,
		window: Arc<Window>,
		ground: [u8; 3],
		child: bool,
	) -> Result<Box<dyn Presenter>, String> {
		Ok(Box::new(BackendPresenter::new(window, ground, child)?))
	}

	fn clipboard(&self, window: &Window) -> Box<dyn Clipboard> {
		Box::new(clipboard::LinuxClipboard::new(window))
	}

	fn popup_host(&self, window: &Arc<Window>) -> Option<Box<dyn crate::popup::PopupHost>> {
		match session_of(window.as_ref()) {
			Session::Wayland => wayland_popup::WaylandPopups::new(window)
				.map(|host| Box::new(host) as Box<dyn crate::popup::PopupHost>),
			Session::X11 => Some(Box::new(crate::winit_popup::WinitPopups::new(window))),
			Session::Other => None,
		}
	}

	fn appearance(&self) -> lintel_core::appearance::Appearance {
		appearance::read_full()
	}

	fn watch_appearance(
		&self,
		initial: &lintel_core::appearance::Appearance,
		notify: crate::app::AppearanceNotify,
	) -> Option<Box<dyn Send>> {
		Some(Box::new(appearance::watch(
			appearance::SystemEnv::default(),
			initial.clone(),
			notify,
		)))
	}
}

/// Runs `app` on Linux until its window closes.
pub fn run<A: App>(
	app: A,
	text: impl TextMeasure + 'static,
	options: ShellOptions,
) -> Result<(), ShellError> {
	crate::app::run(app, text, options, LinuxPlatform)
}
