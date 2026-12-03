// The Windows half of the shell: the window procedure, snap layouts and appearance.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Windows half of the shell: the window subclass, snap layouts, UI Automation and system
//! appearance. Owned by the Windows shell package; the Linux half does not touch it.

pub mod appearance;

use crate::platform::{Appearance, Platform, PlatformKind};

/// The Windows platform.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindowsPlatform;

impl Platform for WindowsPlatform {
	fn kind(&self) -> PlatformKind {
		PlatformKind::Windows
	}

	fn appearance(&self) -> Appearance {
		appearance::read()
	}
}
