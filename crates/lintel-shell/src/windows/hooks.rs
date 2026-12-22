// The Windows half of the shared loop's hooks: session, presenter, clipboard and the caption.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! [`WindowHooks`] for Windows, so the shared loop in [`app`](crate::app) runs a Windows app.
//!
//! The window itself is the shared loop's: `with_decorations(false)` and nothing else (UIK-81).
//! What this half adds is [`Chrome::attach`] on each window just after it is made, and
//! [`WindowsControls`](super::WindowsControls) as the controls that act on the window, so the title
//! bar's buttons, drag and window menu are the system's own.

use std::sync::Arc;

use lintel_core::app::App;
use lintel_core::text_measure::TextMeasure;
use lintel_core::window_controls::WindowControls;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawWindowHandle};
use winit::window::{Window, WindowAttributes};

use super::{Chrome, ChromeLayout, WindowsPlatform, ffi};
use crate::app::{NativeWindow, ScreenArea, ShellError, ShellOptions, WindowHooks};
use crate::child::ChildSpec;
use crate::clipboard::{ArboardClipboard, Clipboard};
use crate::render::BackendPresenter;
use crate::window::{Presenter, Session, WindowConfig};

/// The window's `HWND` from its raw handle, or `None` for any other kind of window.
pub fn hwnd_of(window: &Window) -> Option<isize> {
	match window.window_handle().ok()?.as_raw() {
		RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
		_ => None,
	}
}

fn work_area_at_pointer() -> Option<ScreenArea> {
	let mut cursor = ffi::Point::default();
	let mut info = ffi::MonitorInfo {
		size: size_of::<ffi::MonitorInfo>() as u32,
		monitor: ffi::Rect::default(),
		work: ffi::Rect::default(),
		flags: 0,
	};
	// SAFETY: writes one `POINT` and one `MONITORINFO` we own, the latter with its size set.
	let ok = unsafe {
		ffi::GetCursorPos(&mut cursor) != 0
			&& ffi::GetMonitorInfoW(
				ffi::MonitorFromPoint(cursor, ffi::MONITOR_DEFAULTTONEAREST),
				&mut info,
			) != 0
	};
	ok.then(|| ScreenArea {
		x: info.work.left,
		y: info.work.top,
		width: (info.work.right - info.work.left).max(0) as u32,
		height: (info.work.bottom - info.work.top).max(0) as u32,
	})
}

/// The layout a window's caption uses: `base` for the main window, and for a child no caption and
/// no maximise button, since a dialog's title bar is the app's own and starts its own drag.
///
/// Either way the window is resizable only when its config says so.
pub fn layout_for(base: &ChromeLayout, config: &WindowConfig, child: bool) -> ChromeLayout {
	let layout = ChromeLayout {
		resizable: config.resizable,
		..base.clone()
	};
	if child {
		// A zero-height bar has no maximise button and no caption to hit.
		ChromeLayout {
			title_bar_height: 0.0,
			native_caption: false,
			..layout
		}
	} else {
		layout
	}
}

/// The caption subclass of one window, kept for as long as the window lives.
struct AttachedChrome(Chrome);

impl NativeWindow for AttachedChrome {
	fn controls(&self) -> Option<Box<dyn WindowControls>> {
		Some(Box::new(self.0.controls()))
	}
}

impl WindowHooks for WindowsPlatform {
	fn session(&self, _display: &dyn HasDisplayHandle) -> Session {
		Session::Other
	}

	/// The work area (the monitor less the task bar) of the monitor under the pointer.
	fn pointer_area(&self, _monitors: &[ScreenArea]) -> Option<ScreenArea> {
		work_area_at_pointer()
	}

	fn configure(
		&self,
		attributes: WindowAttributes,
		_config: &WindowConfig,
		_child: Option<&ChildSpec>,
	) -> WindowAttributes {
		// Nothing: the shared loop already asked for `with_decorations(false)`, and
		// `with_undecorated_shadow` must stay off (UIK-81).
		attributes
	}

	fn presenter(
		&self,
		window: Arc<Window>,
		ground: [u8; 3],
		child: bool,
	) -> Result<Box<dyn Presenter>, String> {
		Ok(Box::new(BackendPresenter::new(window, ground, child)?))
	}

	fn clipboard(&self, _window: &Window) -> Box<dyn Clipboard> {
		Box::new(ArboardClipboard::new())
	}

	/// Popups as tool windows that do not take the activation (UIK-213). Written and
	/// compile-checked, never run on Windows.
	fn popup_host(&self, window: &Arc<Window>) -> Option<Box<dyn crate::popup::PopupHost>> {
		Some(Box::new(crate::winit_popup::WinitPopups::new(window)))
	}

	fn appearance(&self) -> lintel_core::appearance::Appearance {
		super::appearance::read_core()
	}

	fn watch_appearance(
		&self,
		initial: &lintel_core::appearance::Appearance,
		notify: crate::app::AppearanceNotify,
	) -> Option<Box<dyn Send>> {
		Some(Box::new(super::appearance::watch(initial.clone(), notify)))
	}

	fn attach(
		&self,
		window: &Window,
		config: &WindowConfig,
		child: Option<&ChildSpec>,
	) -> Option<Box<dyn NativeWindow>> {
		let hwnd = hwnd_of(window)?;
		let layout = layout_for(&self.layout, config, child.is_some());
		match Chrome::attach(hwnd, layout) {
			Ok(chrome) => Some(Box::new(AttachedChrome(chrome))),
			Err(error) => {
				// The window still works with winit's own controls; only the snap flyout and the
				// system's caption behaviour are lost.
				eprintln!("shell: the caption subclass was not attached: {error}");
				None
			}
		}
	}
}

/// Runs `app` on Windows until its window closes.
pub fn run<A: App>(
	app: A,
	text: impl TextMeasure + 'static,
	options: ShellOptions,
) -> Result<(), ShellError> {
	crate::app::run(app, text, options, WindowsPlatform::default())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_main_window_keeps_the_apps_layout() {
		let base = ChromeLayout::default();
		let layout = layout_for(&base, &WindowConfig::default(), false);
		assert_eq!(layout, base);
	}

	#[test]
	fn a_fixed_size_window_cannot_resize() {
		let config = WindowConfig {
			resizable: false,
			..WindowConfig::default()
		};
		assert!(!layout_for(&ChromeLayout::default(), &config, false).resizable);
	}

	#[test]
	fn a_child_has_no_caption_and_no_maximise_button() {
		let layout = layout_for(&ChromeLayout::default(), &WindowConfig::default(), true);
		assert!(!layout.native_caption);
		assert_eq!(layout.maximise_area(400.0).y1, 0.0);
		assert_eq!(
			layout.hit_test(400.0, 300.0, 354.0, 10.0, false),
			super::super::Hit::Client
		);
	}
}
