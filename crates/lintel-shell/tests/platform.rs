// The native platform matches the operating system the tests run on.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The native platform matches the operating system the tests run on.

use lintel_shell::{Native, Platform, PlatformKind};

#[test]
fn native_platform_is_this_operating_system() {
	let expected = if cfg!(windows) {
		PlatformKind::Windows
	} else if cfg!(target_os = "macos") {
		PlatformKind::MacOs
	} else {
		PlatformKind::Linux
	};
	assert_eq!(Native::default().kind(), expected);
}

// Linux reads the desktop it runs on, so the values depend on the machine; what holds anywhere is
// that the read answers and the text scale is one the shell would believe. The readers' rules are
// tested from fixtures in `linux::appearance`.
#[cfg(not(windows))]
#[test]
fn the_desktop_appearance_is_read_without_failing() {
	let appearance = Native::default().appearance();
	assert!((0.25..=8.0).contains(&appearance.text_scale));
}
