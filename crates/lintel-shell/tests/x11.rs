// Drag, maximise, resize, typing, the clipboard and a modal dialog, on X11, with real input.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Runs `scripts/shell-linux/x11.sh` against the probe example and fails on any `FAIL` line.
//!
//! The window needs a window manager to drag, maximise and resize, and a bare Xvfb has none (mutter
//! 51 cannot manage an X display), so the script runs a private headless mutter with its own
//! Xwayland and sends pointer and key input through mutter's RemoteDesktop interface; `xdotool` and
//! `xprop` read the window's geometry and type. It needs `mutter`, `xdotool`, `xprop`, `import`,
//! `python3` with `dbus` and `gi`, and `pipewire`. Because that is a lot to ask of every machine,
//! the test runs only when `LINTEL_X11_TEST=1`; `make shell-linux` and the evidence run set it.
//!
//! Wayland has the same script style (`wayland.sh`), which the owner's check list backs up on a real
//! GNOME and KDE.

#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::process::Command;

fn workspace_root() -> PathBuf {
	PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn probe_path() -> PathBuf {
	// target/<profile>/deps/x11-HASH -> target/<profile>/examples/probe
	let exe = std::env::current_exe().expect("the test's own path");
	exe.parent()
		.and_then(std::path::Path::parent)
		.expect("the target profile folder")
		.join("examples")
		.join("probe")
}

#[test]
fn the_shell_drags_maximises_resizes_and_hosts_a_modal_dialog_on_x11() {
	if std::env::var_os("LINTEL_X11_TEST").is_none() {
		eprintln!("skipped: set LINTEL_X11_TEST=1 to run the window test");
		return;
	}
	let probe = probe_path();
	assert!(probe.exists(), "build the probe first: {}", probe.display());
	let run_folder = std::env::temp_dir().join(format!("lintel-shell-x11-{}", std::process::id()));
	let output = Command::new("bash")
		.arg(workspace_root().join("scripts/shell-linux/x11.sh"))
		.arg(&probe)
		.env("LINTEL_SHELL_RUN", &run_folder)
		.output()
		.expect("bash runs the script");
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
		text.matches("PASS").count() >= 14,
		"too few checks ran:\n{text}"
	);
}
