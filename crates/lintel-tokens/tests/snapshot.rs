//! A text snapshot of each resolved theme. `LINTEL_UPDATE_GOLDEN=1` rewrites them.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use std::path::Path;

use lintel_tokens::{Theme, ThemeId};

fn check(id: ThemeId) {
	let actual = Theme::load(id).expect("theme loads").snapshot();
	let path = Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("tests/snapshots")
		.join(format!("{}.txt", id.as_str()));
	if std::env::var_os("LINTEL_UPDATE_GOLDEN").is_some() {
		std::fs::write(&path, &actual).expect("writes the snapshot");
		return;
	}
	let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| {
		panic!(
			"{} is missing; run with LINTEL_UPDATE_GOLDEN=1",
			path.display()
		)
	});
	assert!(
		expected == actual,
		"{} changed; if that is intended, run with LINTEL_UPDATE_GOLDEN=1\n--- expected\n{expected}\n--- actual\n{actual}",
		id.as_str()
	);
}

#[test]
fn afterglow_snapshot() {
	check(ThemeId::Afterglow);
}

#[test]
fn afterglow_dark_snapshot() {
	check(ThemeId::AfterglowDark);
}

#[test]
fn afterglow_charcoal_snapshot() {
	check(ThemeId::AfterglowCharcoal);
}

#[test]
fn afterglow_light_snapshot() {
	check(ThemeId::AfterglowLight);
}

#[test]
fn afterglow_classic_snapshot() {
	check(ThemeId::AfterglowClassic);
}
