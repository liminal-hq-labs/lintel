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

/// Runs `script` against the probe with the environment `renderer` and returns what it printed.
fn run_script(script: &str, renderer: Option<&str>) -> String {
	let probe = probe_path();
	assert!(probe.exists(), "build the probe first: {}", probe.display());
	let run_folder = std::env::temp_dir().join(format!(
		"lintel-shell-x11-{}-{}",
		std::process::id(),
		renderer.unwrap_or("none")
	));
	let mut command = Command::new("bash");
	command
		.arg(workspace_root().join("scripts/shell-linux").join(script))
		.arg(&probe)
		.env("LINTEL_SHELL_RUN", &run_folder);
	if let Some(renderer) = renderer {
		command.env("LINTEL_TEST_RENDERER", renderer);
	}
	let output = command.output().expect("bash runs the script");
	let _ = std::fs::remove_dir_all(&run_folder);
	let text = String::from_utf8_lossy(&output.stdout).into_owned();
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
	text
}

fn skip_unless_asked() -> bool {
	if std::env::var_os("LINTEL_X11_TEST").is_none() {
		eprintln!("skipped: set LINTEL_X11_TEST=1 to run the window test");
		return true;
	}
	false
}

#[test]
fn the_shell_drags_maximises_resizes_and_hosts_a_modal_dialog_on_x11_with_the_cpu_renderer() {
	if skip_unless_asked() {
		return;
	}
	let text = run_script("x11.sh", Some("cpu"));
	assert!(
		text.matches("PASS").count() >= 15,
		"too few checks ran:\n{text}"
	);
}

/// The same run on the GPU renderer: with a hardware adapter or lavapipe it draws and presents
/// through wgpu; with no adapter at all the script prints SKIP.
#[test]
fn the_shell_drags_maximises_resizes_and_hosts_a_modal_dialog_on_x11_with_the_gpu_renderer() {
	if skip_unless_asked() {
		return;
	}
	let text = run_script("x11.sh", Some("gpu"));
	assert!(
		text.contains("SKIP") || text.matches("PASS").count() >= 15,
		"too few checks ran:\n{text}"
	);
}

#[test]
fn a_lost_gpu_device_switches_the_window_to_the_cpu_and_keeps_drawing() {
	if skip_unless_asked() {
		return;
	}
	let text = run_script("gpu-fallback.sh", None);
	assert!(
		text.contains("SKIP") || text.matches("PASS").count() >= 6,
		"too few checks ran:\n{text}"
	);
}

/// A stand-in portal changes the desktop's settings while the window is open; the shell reads them
/// at start, tells the app of each change once, and the window follows (theme, button layout, text).
#[test]
fn a_change_of_the_desktop_appearance_reaches_the_window_while_it_is_open() {
	if skip_unless_asked() {
		return;
	}
	let text = run_script("appearance.sh", None);
	assert!(
		text.matches("PASS").count() >= 15,
		"too few checks ran:\n{text}"
	);
}
