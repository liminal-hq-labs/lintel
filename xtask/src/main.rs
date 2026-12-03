// The repository's own tooling: `cargo xtask <command>`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

mod i18n;
mod size;
mod tokens;

use std::process::ExitCode;

fn main() -> ExitCode {
	let args: Vec<String> = std::env::args().skip(1).collect();
	match args.first().map(String::as_str) {
		Some("check-i18n") => i18n::run(&args[1..]),
		Some("check-tokens") => tokens::run(&args[1..]),
		Some("size") => size::run(&args[1..]),
		other => {
			eprintln!("unknown command {other:?}; commands: check-i18n, check-tokens, size");
			ExitCode::from(2)
		}
	}
}
