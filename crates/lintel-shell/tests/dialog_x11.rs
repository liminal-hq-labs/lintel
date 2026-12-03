// Modal dialogs on X11, with real input.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Runs `scripts/shell-linux/dialog.sh` against the `dialogs` example and fails on any `FAIL` line:
//! a confirmation, a destructive confirmation and an About dialog open centred over their parent,
//! the parent ignores the pointer while one is open, Escape, Enter, Tab and the title bar's Close
//! answer as they should, and the parent takes input again afterwards.
//!
//! It needs what `x11.rs` needs (a private headless mutter and Xwayland, `xdotool`, `xprop`,
//! `import`, `python3` with `dbus` and `gi`, `pipewire`), so it runs only when `LINTEL_X11_TEST=1`.

#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::process::Command;

fn workspace_root() -> PathBuf {
	PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn example_path() -> PathBuf {
	// target/<profile>/deps/dialog_x11-HASH -> target/<profile>/examples/dialogs
	let exe = std::env::current_exe().expect("the test's own path");
	exe.parent()
		.and_then(std::path::Path::parent)
		.expect("the target profile folder")
		.join("examples")
		.join("dialogs")
}

#[test]
fn modal_dialogs_open_centred_block_their_parent_and_answer_keys_on_x11() {
	if std::env::var_os("LINTEL_X11_TEST").is_none() {
		eprintln!("skipped: set LINTEL_X11_TEST=1 to run the window test");
		return;
	}
	let example = example_path();
	assert!(
		example.exists(),
		"build the example first: {}",
		example.display()
	);
	let run_folder = std::env::temp_dir().join(format!("lintel-dialog-x11-{}", std::process::id()));
	let mut command = Command::new("bash");
	command
		.arg(workspace_root().join("scripts/shell-linux/dialog.sh"))
		.arg(&example)
		.env("LINTEL_SHELL_RUN", &run_folder);
	if let Some(shots) = std::env::var_os("LINTEL_DIALOG_SHOTS") {
		command.arg(shots);
	}
	let output = command.output().expect("bash runs the script");
	let _ = std::fs::remove_dir_all(&run_folder);
	let text = String::from_utf8_lossy(&output.stdout);
	println!("{text}");
	eprintln!("{}", String::from_utf8_lossy(&output.stderr));
	let failures: Vec<&str> = text
		.lines()
		.filter(|line| line.starts_with("FAIL"))
		.collect();
	assert!(failures.is_empty(), "failed checks: {failures:#?}");
	assert!(
		output.status.success(),
		"the script exited with {}",
		output.status
	);
	assert!(
		text.matches("PASS").count() >= 15,
		"too few checks ran:\n{text}"
	);
}
