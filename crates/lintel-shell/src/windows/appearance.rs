// Windows system appearance: app theme, accent, reduced motion and text scale.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Windows system appearance: light or dark from the app-theme setting, the accent colour,
//! reduced motion and text scale.

use crate::platform::Appearance;

/// Reads the system's appearance. Until the settings are read it reports no preference.
pub fn read() -> Appearance {
	Appearance::default()
}
