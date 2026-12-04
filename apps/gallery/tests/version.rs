// The gallery binary prints its version.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The gallery binary prints its version.

use std::process::Command;

#[test]
fn prints_its_version() {
	let output = Command::new(env!("CARGO_BIN_EXE_lintel-gallery"))
		.arg("--version")
		.output()
		.expect("runs");
	assert!(output.status.success());
	let stdout = String::from_utf8(output.stdout).expect("utf-8");
	assert_eq!(
		stdout.trim(),
		format!("lintel-gallery {}", env!("CARGO_PKG_VERSION"))
	);
}
