// Linux system appearance: portal, gsettings, kwinrc and xfconf.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Linux system appearance: colour scheme, accent, reduced motion, text scale and the desktop's
//! button layout, from the XDG portal, gsettings, kwinrc and xfconf.

use crate::platform::Appearance;

/// Reads the desktop's appearance. Until the sources are ported it reports no preference and no accent.
pub fn read() -> Appearance {
	Appearance::default()
}
