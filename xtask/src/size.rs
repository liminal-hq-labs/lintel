// `cargo xtask size`: the binary size budget.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `cargo xtask size`: the gallery's release binaries against the size budget (UIK-17, UIK-187).
//!
//! Two builds, as in the plan: the default one (the GPU and CPU backends) and the CPU-only one
//! (`--no-default-features`). Each is built in release mode (stripped, thin LTO, fonts embedded,
//! from the workspace's profile) and its size is held to a budget: the measurement the budget was
//! set from, plus 25%, never above the plan's ceiling. The measurements and the platform they were
//! taken on are in [`BUDGETS`]; raising a budget is a recorded decision with the measured cost.
//!
//! `--report` prints the sizes and passes whatever they are, which is how a new measurement is
//! taken.

use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};

/// One mebibyte.
const MIB: u64 = 1024 * 1024;

/// A budget is rounded up to a multiple of this, 100 KiB, so it reads as a round number.
const STEP: u64 = 100 * 1024;

/// How much room a budget leaves over the measurement it was set from: 25%.
const HEADROOM_PERCENT: u64 = 25;

/// A build and what it may weigh.
struct Budget {
	/// What the build is.
	name: &'static str,
	/// The extra arguments to `cargo build`.
	features: &'static [&'static str],
	/// What the plan says it may never exceed, in bytes.
	ceiling: u64,
	/// The measured size, in bytes, the budget is set from, on Linux x86_64.
	linux: u64,
	/// The measured size, in bytes, the budget is set from, on Windows x86_64.
	windows: u64,
}

/// The builds, their ceilings and their measurements.
const BUDGETS: [Budget; 2] = [
	Budget {
		name: "gallery, GPU and CPU (default features)",
		features: &[],
		ceiling: 24 * MIB,
		linux: MEASURED_DEFAULT_LINUX,
		windows: MEASURED_DEFAULT_WINDOWS,
	},
	Budget {
		name: "gallery, CPU only (--no-default-features)",
		features: &["--no-default-features"],
		ceiling: 13 * MIB,
		linux: MEASURED_CPU_LINUX,
		windows: MEASURED_CPU_WINDOWS,
	},
];

/// The measurements, in bytes, of the stripped release binaries (2026-12-03, rustc 1.98.0, thin LTO,
/// the bundled fonts embedded). Zero means not measured on that platform yet, and the budget is the
/// ceiling until it is. With the 25% the default build may weigh 20.5 MiB; the CPU-only build's 25%
/// would be 13.5 MiB, so its ceiling governs: 12 MiB until UIK-230 raised it to 13 MiB (12.09 MiB measured, 0.9 MiB or 7% of room). The Windows figures
/// (16,450,560 and 9,157,632 bytes) are from a `cargo xwin` cross-build for `x86_64-pc-windows-msvc`;
/// the Windows size job in CI is their first check on a Windows runner.
const MEASURED_DEFAULT_LINUX: u64 = 17_152_344;
const MEASURED_DEFAULT_WINDOWS: u64 = 16_450_560;
const MEASURED_CPU_LINUX: u64 = 11_318_032;
const MEASURED_CPU_WINDOWS: u64 = 9_157_632;

impl Budget {
	/// The most the build may weigh on this platform, in bytes.
	fn limit(&self) -> u64 {
		let measured = if cfg!(windows) {
			self.windows
		} else {
			self.linux
		};
		limit_from(measured, self.ceiling)
	}
}

/// The budget for a measurement: it plus 25%, rounded up to 100 KiB, never more
/// than `ceiling`; the ceiling itself when nothing was measured.
fn limit_from(measured: u64, ceiling: u64) -> u64 {
	if measured == 0 {
		return ceiling;
	}
	let with_room = measured + measured * HEADROOM_PERCENT / 100;
	with_room.div_ceil(STEP).saturating_mul(STEP).min(ceiling)
}

/// The path `cargo build --message-format=json` reports for the built binary, if the line is the
/// message for an executable.
fn executable_in(line: &str) -> Option<&str> {
	const KEY: &str = "\"executable\":\"";
	let start = line.find(KEY)? + KEY.len();
	let end = line[start..].find('"')? + start;
	Some(&line[start..end])
}

/// Builds the gallery in release mode with `features` and returns where the binary is.
fn build(features: &[&str]) -> Result<PathBuf, String> {
	let mut command = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string()));
	command
		.args([
			"build",
			"--release",
			"--locked",
			"-p",
			"lintel-gallery",
			"--message-format=json-render-diagnostics",
		])
		.args(features)
		.stdout(Stdio::piped())
		.stderr(Stdio::inherit());
	let output = command
		.output()
		.map_err(|error| format!("cannot run cargo: {error}"))?;
	if !output.status.success() {
		return Err(format!("cargo build failed ({})", output.status));
	}
	let text = String::from_utf8_lossy(&output.stdout);
	text.lines()
		.filter(|line| line.contains("\"reason\":\"compiler-artifact\""))
		.filter(|line| line.contains("\"name\":\"lintel-gallery\""))
		.filter_map(executable_in)
		.map(|path| PathBuf::from(path.replace("\\\\", "\\")))
		.next_back()
		.ok_or_else(|| "cargo built no executable".to_string())
}

/// Megabytes (mebibytes) with two decimals, for the table.
fn mib(bytes: u64) -> String {
	format!("{:.2} MiB", bytes as f64 / MIB as f64)
}

/// Runs the check and reports to the terminal.
pub fn run(args: &[String]) -> ExitCode {
	let mut report_only = false;
	for arg in args {
		match arg.as_str() {
			"--report" => report_only = true,
			_ => {
				eprintln!("usage: cargo xtask size [--report]");
				return ExitCode::from(2);
			}
		}
	}
	let mut failures = 0;
	println!("size: release builds of the gallery against the budget");
	for budget in &BUDGETS {
		let path = match build(budget.features) {
			Ok(path) => path,
			Err(error) => {
				eprintln!("size: {}: {error}", budget.name);
				failures += 1;
				continue;
			}
		};
		let size = match std::fs::metadata(&path) {
			Ok(meta) => meta.len(),
			Err(error) => {
				eprintln!("size: cannot read {}: {error}", path.display());
				failures += 1;
				continue;
			}
		};
		let limit = budget.limit();
		let verdict = if size <= limit {
			"ok"
		} else {
			failures += 1;
			"OVER"
		};
		println!(
			"  {verdict:>4}  {}: {} ({size} bytes), budget {} (ceiling {})",
			budget.name,
			mib(size),
			mib(limit),
			mib(budget.ceiling),
		);
	}
	if failures > 0 && !report_only {
		eprintln!("size: {failures} build(s) over budget or not built");
		ExitCode::FAILURE
	} else {
		ExitCode::SUCCESS
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_budget_is_the_measurement_plus_a_quarter_rounded_up() {
		for measured in [8 * MIB, 8 * MIB + MIB / 10, 17_152_344] {
			let limit = limit_from(measured, 24 * MIB);
			assert!(limit >= measured + measured / 4, "{measured}: {limit}");
			assert!(
				limit < measured + measured / 4 + STEP,
				"{measured}: {limit}"
			);
			assert_eq!(limit % STEP, 0);
		}
		// The default build's budget as set: 17,152,344 bytes and a quarter, to 100 KiB.
		assert_eq!(limit_from(17_152_344, 24 * MIB), 21_504_000);
	}

	#[test]
	fn the_ceiling_caps_the_budget_and_stands_in_for_a_missing_measurement() {
		assert_eq!(limit_from(30 * MIB, 24 * MIB), 24 * MIB);
		assert_eq!(limit_from(0, 12 * MIB), 12 * MIB);
	}

	#[test]
	fn the_executable_is_found_in_cargos_json() {
		let line = r#"{"reason":"compiler-artifact","package_id":"x","target":{"name":"lintel-gallery"},"executable":"/t/release/lintel-gallery","fresh":false}"#;
		assert_eq!(executable_in(line), Some("/t/release/lintel-gallery"));
		assert_eq!(executable_in(r#"{"reason":"build-finished"}"#), None);
	}

	#[test]
	fn the_plans_ceilings_are_what_is_written() {
		assert_eq!(BUDGETS[0].ceiling, 24 * MIB);
		assert_eq!(BUDGETS[1].ceiling, 13 * MIB);
	}
}
