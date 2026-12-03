// `cargo xtask size`: the binary size budget.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `cargo xtask size`: the gallery's release binary against the size budget (UIK-17).
//!
//! A stub until the gallery has a renderer in it: the budget is the spike's measurement plus 25%
//! (ceiling 24 MB for the combined build, 12 MB for CPU-only), and it is set from a real
//! measurement by the gallery package. Until then the gate runs, reports that there is nothing to
//! measure and passes.

use std::process::ExitCode;

/// Runs the check and reports to the terminal.
pub fn run(_args: &[String]) -> ExitCode {
	println!("size: stub, no budget is enforced until the gallery draws with a renderer");
	ExitCode::SUCCESS
}
