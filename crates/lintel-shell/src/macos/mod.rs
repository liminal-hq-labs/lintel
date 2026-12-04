// The macOS half of the shell: a placeholder over winit's defaults.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The macOS half of the shell. **Placeholder, unverified**: it compiles, and it has never run on a
//! Mac. The owner's call is that the macOS seams exist in the code as the Linux and Windows halves
//! grow, and that macOS CI and verification come later. `docs/macos.md` lists what a real macOS
//! shell needs.
//!
//! What this half does today is the minimal thing: winit's own window, the shared
//! [`BackendPresenter`] (softbuffer for the CPU backend, wgpu on Metal for the GPU backend) and
//! `arboard`, which reads and writes the general `NSPasteboard`. The appearance is the default
//! (no scheme, no accent) until the system settings are read.
//!
//! Two seams are deliberately left to the system:
//!
//! - **Window shadow.** macOS draws its own shadow and rounded corners around a window, so the
//!   shell reports [`Session::Other`], which never has a shadow margin (UIK-93) and never asks the
//!   compositor for a window geometry. The Wayland shadow work does not apply.
//! - **Clipboard.** `NSPasteboard` is global and needs no input serial, so there is no counterpart
//!   to the Wayland data-device path; the plain arboard clipboard is the whole story.

use std::sync::Arc;

use lintel_core::app::App;
use lintel_core::text_measure::TextMeasure;
use raw_window_handle::HasDisplayHandle;
use winit::window::Window;

use crate::app::{ShellError, ShellOptions, WindowHooks};
use crate::clipboard::{ArboardClipboard, Clipboard};
use crate::platform::{Appearance, Platform, PlatformKind};
use crate::render::BackendPresenter;
use crate::window::{Presenter, Session};

/// The macOS platform (a placeholder).
#[derive(Clone, Copy, Debug, Default)]
pub struct MacOsPlatform;

impl Platform for MacOsPlatform {
	fn kind(&self) -> PlatformKind {
		PlatformKind::MacOs
	}

	/// The default: macOS appearance is not read yet.
	fn appearance(&self) -> Appearance {
		Appearance::default()
	}
}

impl WindowHooks for MacOsPlatform {
	fn session(&self, _display: &dyn HasDisplayHandle) -> Session {
		Session::Other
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

	/// Popups are not supported on macOS yet (UIK-214): `None`, so menus are drawn inside the
	/// window. A real half would make a borderless `NSPanel` (non-activating, at the pop-up menu
	/// level) for each popup; see `docs/macos.md`. Placeholder, unverified.
	fn popup_host(&self, _window: &Arc<Window>) -> Option<Box<dyn crate::popup::PopupHost>> {
		None
	}
}

/// Runs `app` on macOS until its window closes. Placeholder: unverified.
pub fn run<A: App>(
	app: A,
	text: impl TextMeasure + 'static,
	options: ShellOptions,
) -> Result<(), ShellError> {
	crate::app::run(app, text, options, MacOsPlatform)
}
