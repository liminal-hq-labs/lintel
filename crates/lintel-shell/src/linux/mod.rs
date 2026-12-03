// The Linux half of the shell: Wayland and X11.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Linux half of the shell: Wayland and X11. Owned by the Linux shell package; the Windows half
//! does not touch it.

pub mod appearance;

use crate::platform::{Appearance, Platform, PlatformKind};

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
