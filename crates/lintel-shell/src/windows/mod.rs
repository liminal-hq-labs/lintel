// The Windows half of the shell: the window subclass, snap layouts and appearance.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Windows half of the shell: the window subclass, snap layouts, window controls, per-monitor
//! DPI and system appearance. Owned by the Windows shell package; the Linux half does not touch it.
//!
//! How the cross-platform shell uses it, in order:
//!
//! The shared loop does all of this through [`WindowsPlatform`]'s `WindowHooks` (see [`hooks`]);
//! the steps are what it does, for a reader who builds a window by hand.
//!
//! 1. Create the winit window with `with_decorations(false)` and nothing more. winit then keeps
//!    `WS_CAPTION` and `WS_SIZEBOX` in the style and answers `WM_NCCALCSIZE` so the client area
//!    is the whole window, which is what keeps the system's shadow, rounded corners and snap.
//!    Do not add `with_undecorated_shadow(true)`: it moves the client area down by a pixel.
//! 2. [`Chrome::attach`] it with the window's `HWND` and a [`ChromeLayout`] (the title bar's height
//!    and button width), then [`Chrome::controls`] for the title bar's `WindowControls`.
//! 3. UI Automation is accesskit_winit's `Adapter`, created beside the window; this half only
//!    keeps out of its way (the subclass forwards every message it does not own).
//! 4. [`Chrome::on_appearance_change`] to learn of a light or dark, accent, motion or text size
//!    change while the app runs.
//!
//! The raw Win32 here is the only `unsafe` in the shell, each call small and commented.

#![allow(unsafe_code)]

pub mod appearance;
pub mod chrome;
pub mod console;
pub mod controls;
pub mod dpi;
mod ffi;
pub mod geometry;
pub mod hooks;

pub use appearance::{Accent, WindowsAppearance};
pub use chrome::{AttachError, Chrome, FrameReport};
pub use controls::WindowsControls;
pub use geometry::{Area, ChromeLayout, Edge, Hit};
pub use hooks::run;

use crate::platform::{Appearance, Platform, PlatformKind};

/// The Windows platform.
#[derive(Clone, Debug, Default)]
pub struct WindowsPlatform {
	/// The title bar's shape for the main window: its height, button width and the parts that take
	/// the pointer. The default is the Windows 11 title bar.
	pub layout: ChromeLayout,
}

impl WindowsPlatform {
	/// A platform whose main window uses `layout`.
	pub fn with_layout(layout: ChromeLayout) -> Self {
		Self { layout }
	}
}

impl Platform for WindowsPlatform {
	fn kind(&self) -> PlatformKind {
		PlatformKind::Windows
	}

	fn appearance(&self) -> Appearance {
		appearance::read()
	}
}
