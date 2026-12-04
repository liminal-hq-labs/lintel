// The `Platform` trait the Linux and Windows halves implement.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The `Platform` trait: the seam between the cross-platform shell and its two halves.
//!
//! A change to this trait is agreed through the orchestrator, because both halves build against it.

use lintel_tokens::Scheme;

/// The operating system a shell runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformKind {
	/// Linux, Wayland or X11.
	Linux,
	/// Windows 10 1809 and later.
	Windows,
	/// macOS (a placeholder, unverified).
	MacOs,
}

/// What the system says about how the app should look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Appearance {
	/// The system's light or dark setting, if it has one.
	pub scheme: Option<Scheme>,
	/// Whether the system asks for reduced motion.
	pub reduced_motion: bool,
	/// The system's text scale factor, 1.0 for no scaling.
	pub text_scale: f32,
	/// The user's accent colour as red, green and blue, if the system has one.
	pub accent: Option<[u8; 3]>,
}

impl Default for Appearance {
	fn default() -> Self {
		Self {
			scheme: None,
			reduced_motion: false,
			text_scale: 1.0,
			accent: None,
		}
	}
}

/// What each platform half provides.
pub trait Platform {
	/// Which operating system this is.
	fn kind(&self) -> PlatformKind;

	/// Reads the system appearance.
	fn appearance(&self) -> Appearance;
}
