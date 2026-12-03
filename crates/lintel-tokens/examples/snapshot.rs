//! Prints a theme's snapshot: `cargo run -p lintel-tokens --example snapshot -- afterglow-classic`.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use lintel_tokens::{Theme, ThemeId};

fn main() {
	let id = std::env::args()
		.nth(1)
		.unwrap_or_else(|| "afterglow".to_string());
	let theme = Theme::load(ThemeId::parse(&id).expect("a theme id")).expect("theme loads");
	print!("{}", theme.snapshot());
}
