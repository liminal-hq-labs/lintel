// Speed budget: rebuilding and laying out 500 widgets takes 2 ms or less.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The speed budget. Run it in release: `cargo test --release -p lintel-core --test budget`. A
//! debug build only checks that the tree is the size the budget names, because debug code is not
//! what the budget is about.

mod common;

use std::time::Instant;

use common::{Msg, runtime};
use lintel_core::element::Element;
use lintel_core::geometry::Size;
use lintel_core::layout::{Space, column, row};
use lintel_core::reference::{Button, Label};
use lintel_i18n::{UiText, msg, t};

/// 50 rows of 9 widgets and a row, plus the root: 501 elements.
fn page(_: &[Msg]) -> Element<Msg> {
	column((0..50).map(|line| {
		let text = format!("Line {line}");
		row((0..9).map(|cell| {
			if cell % 2 == 0 {
				Label::new(UiText::data(text.clone())).into()
			} else {
				Button::new(t(msg::COMMON_OK))
					.on_press(Msg::Pressed("ok"))
					.into()
			}
		}))
		.gap(Space::S2)
		.key(line)
	}))
	.gap(Space::S1)
}

#[test]
fn rebuilding_and_laying_out_500_widgets_takes_2_ms_or_less() {
	let mut app = runtime(page);
	app.set_viewport(Size::new(1280.0, 800.0), 1.0);
	app.rebuild();
	assert_eq!(app.ids().len(), 501);

	let runs = if cfg!(debug_assertions) { 1 } else { 300 };
	let mut times: Vec<f64> = (0..runs)
		.map(|_| {
			let start = Instant::now();
			app.rebuild();
			start.elapsed().as_secs_f64() * 1000.0
		})
		.collect();
	times.sort_by(f64::total_cmp);
	let median = times[times.len() / 2];
	let p95 = times[times.len() * 95 / 100];

	// Every widget on screen, so painting is not saved by clipping.
	app.set_viewport(Size::new(1280.0, 2400.0), 1.0);
	let start = Instant::now();
	app.frame();
	let paint = start.elapsed().as_secs_f64() * 1000.0;
	eprintln!(
		"501 elements: rebuild and layout median {median:.3} ms, p95 {p95:.3} ms; first paint {paint:.3} ms"
	);
	if !cfg!(debug_assertions) {
		assert!(p95 <= 2.0, "p95 {p95:.3} ms is over the 2 ms budget");
	}
}

/// Moving the pointer across 500 widgets: the hit test, the hover change and the cursor chain.
/// The cursor chain adds under 20 µs to an event, so the whole event, cursor included, is held to
/// that.
#[test]
fn a_pointer_move_over_500_widgets_takes_under_20_us() {
	let mut app = runtime(page);
	app.set_viewport(Size::new(1280.0, 2400.0), 1.0);
	app.rebuild();
	let ids = app.ids();
	let spots: Vec<lintel_core::geometry::Point> = ids
		.iter()
		.filter_map(|id| app.rect_of(*id))
		.map(|rect| {
			lintel_core::geometry::Point::new((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0)
		})
		.collect();
	let rounds = if cfg!(debug_assertions) { 1 } else { 200 };
	let mut times = Vec::with_capacity(rounds * spots.len());
	for _ in 0..rounds {
		for pos in &spots {
			let start = Instant::now();
			app.handle_event(lintel_core::event::Event::PointerMoved { pos: *pos });
			times.push(start.elapsed().as_secs_f64() * 1_000_000.0);
		}
	}
	times.sort_by(f64::total_cmp);
	let median = times[times.len() / 2];
	let p95 = times[times.len() * 95 / 100];
	eprintln!("pointer move over 501 elements: median {median:.1} us, p95 {p95:.1} us");
	if !cfg!(debug_assertions) {
		assert!(p95 <= 20.0, "p95 {p95:.1} us is over the 20 us budget");
	}
}
