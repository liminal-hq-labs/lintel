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
	} else {
		PlatformKind::Linux
	};
	assert_eq!(Native::default().kind(), expected);
}

// A Windows desktop has a theme, so this holds on Linux and under Wine only.
#[cfg(not(windows))]
#[test]
fn appearance_defaults_to_no_preference() {
	let appearance = Native::default().appearance();
	assert_eq!(appearance.scheme, None);
	assert!(!appearance.reduced_motion);
}
