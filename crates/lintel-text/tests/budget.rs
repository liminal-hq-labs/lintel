// The shaping budget: 1,000 short labels in 5 ms or less when cached.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The shaping budget: 1,000 short labels in 5 ms or less when cached.

use std::time::{Duration, Instant};

use lintel_text::{Face, TextStyle, TextSystem};

const LABELS: usize = 1000;

fn labels() -> Vec<String> {
	// Short, varied, and with Arabic in the mix, as a real UI's labels are.
	(0..LABELS)
		.map(|index| match index % 5 {
			0 => format!("Save {index}"),
			1 => format!("Open recent file {index}"),
			2 => format!("\u{62D}\u{641}\u{638} {index}"),
			3 => format!("Settings {index}"),
			_ => format!("Cancel {index}"),
		})
		.collect()
}

fn time_pass(system: &TextSystem, labels: &[String], style: &TextStyle) -> Duration {
	let start = Instant::now();
	for label in labels {
		std::hint::black_box(system.shape(label, style, None));
	}
	start.elapsed()
}

/// Run in release: `cargo nextest run --release -p lintel-text --test budget`. In a debug build the
/// numbers are printed and only a very loose bound is held, since unoptimised code is 10 to 50
/// times slower and says nothing about the budget.
#[test]
fn a_thousand_cached_short_labels_shape_in_five_milliseconds() {
	let system = TextSystem::default();
	let style = TextStyle::new(Face::Body, 13.0);
	let labels = labels();

	let cold = time_pass(&system, &labels, &style);
	let before = system.cache_stats();
	assert_eq!(before.misses as usize, LABELS, "every label shaped once");

	// The best of several passes, so a scheduler hiccup on a busy machine does not fail the gate.
	let warm = (0..5)
		.map(|_| time_pass(&system, &labels, &style))
		.min()
		.expect("passes");
	let after = system.cache_stats();
	assert_eq!(
		after.misses, before.misses,
		"the warm passes shaped nothing"
	);
	assert_eq!(after.hits - before.hits, 5 * LABELS as u64);

	let measure_start = Instant::now();
	for label in &labels {
		std::hint::black_box(system.measure(label, &style, Some(200.0)));
	}
	let measure_wide = measure_start.elapsed();

	println!(
		"shaping {LABELS} short labels: cold {cold:?}, cached {warm:?} (best of 5); \
		 measure at a wrap width, cached {measure_wide:?}"
	);
	if cfg!(debug_assertions) {
		assert!(
			warm < Duration::from_millis(100),
			"cached shaping took {warm:?}"
		);
	} else {
		assert!(
			warm <= Duration::from_millis(5),
			"cached shaping of {LABELS} labels took {warm:?}, over the 5 ms budget"
		);
	}
}
