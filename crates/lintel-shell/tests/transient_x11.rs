// A dialog is transient for its parent on X11, under Xvfb.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Runs `scripts/shell-linux/transient.sh` against the `dialogs` example: the dialog's
//! `WM_TRANSIENT_FOR` names the parent, so a window manager keeps it above it. Xvfb is a private
//! display, never the desktop. It needs `xvfb-run`, `xdotool` and `xprop`, and is skipped without
//! them. Build the example first (`cargo build -p lintel-shell --example dialogs`).

#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::process::Command;

fn on_path(program: &str) -> bool {
	std::env::var_os("PATH")
		.is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

#[test]
fn a_dialog_is_transient_for_its_parent_on_x11() {
	if !["xvfb-run", "xdotool", "xprop"]
		.iter()
		.all(|tool| on_path(tool))
	{
		eprintln!("skipped: needs xvfb-run, xdotool and xprop");
		return;
	}
	// target/<profile>/deps/transient_x11-HASH -> target/<profile>/examples/dialogs
	let exe = std::env::current_exe().expect("the test's own path");
	let example = exe
		.parent()
		.and_then(std::path::Path::parent)
		.expect("the target profile folder")
		.join("examples")
		.join("dialogs");
	if !example.exists() {
		eprintln!("skipped: build the dialogs example first");
		return;
	}
	let script =
		PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/shell-linux/transient.sh");
	let output = Command::new("bash")
		.arg(script)
		.arg(&example)
		.env_remove("WAYLAND_DISPLAY")
		.env("XDG_SESSION_TYPE", "x11")
		.output()
		.expect("bash runs the script");
	let text = String::from_utf8_lossy(&output.stdout);
	println!("{text}");
	assert!(output.status.success(), "failed:\n{text}");
	assert!(
		text.matches("PASS").count() >= 3,
		"too few checks ran:\n{text}"
	);
}
