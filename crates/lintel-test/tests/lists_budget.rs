// Speed budget: scrolling a list of 10,000 rows takes 8 ms or less per frame at 1x.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The list's speed budget. Run it in release: `make lists-budget`. A debug build only checks that
//! the list is the size the budget names, because debug code is not what the budget is about.
//!
//! One frame is the whole of what a wheel step costs: the event, the placement, painting the
//! display list, and the accessibility tree the step makes stale. The second measurement is the
//! worst case, a message that makes the app rebuild its view, lay it out and paint it again, which
//! is what a click or a key press that changes the selection costs.

use std::time::Instant;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::Key;
use lintel_core::layout::{Space, column};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_widgets::list::{ItemId, List, ListItem, SelectMode, Selection};

const ROWS: usize = 10_000;

#[derive(Clone, Debug)]
enum Msg {
	Select(Selection),
}

struct Big {
	selection: Selection,
}

impl App for Big {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		let Msg::Select(selection) = message;
		self.selection = selection;
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([Element::from(
			List::virtual_rows(
				t(msg::LISTS_DEMO_LICENCES),
				SelectMode::Multi,
				ROWS,
				|index| {
					ListItem::new(
						index as ItemId,
						t(msg::LISTS_DEMO_PACKAGE).arg("number", index),
					)
					.detail(t(msg::LISTS_DEMO_VERSION).arg("number", index % 9))
				},
			)
			.selection(&self.selection)
			.on_change(Msg::Select),
		)
		.grow(1.0)])
		.gap(Space::S2)
	}

	fn title(&self) -> UiText {
		t(msg::LISTS_DEMO_LICENCES)
	}
}

fn percentile(times: &mut [f64], share: usize) -> f64 {
	times.sort_by(f64::total_cmp);
	times[times.len() * share / 100]
}

#[test]
fn scrolling_ten_thousand_rows_takes_8_ms_or_less_per_frame() {
	let mut ui = Harness::builder().size(1280.0, 800.0).build(Big {
		selection: Selection::new(),
	});
	ui.runtime().frame();
	let steps = if cfg!(debug_assertions) { 4 } else { 600 };

	// Scrolling: wheel down the whole list a few rows at a time, and back.
	let mut scroll: Vec<f64> = (0..steps)
		.map(|step| {
			let direction = if (step / 300) % 2 == 0 { 1.0 } else { -1.0 };
			let start = Instant::now();
			ui.wheel(400.0, 400.0, 0.0, 120.0 * direction);
			ui.runtime().frame();
			ui.runtime().accessibility();
			start.elapsed().as_secs_f64() * 1000.0
		})
		.collect();

	// Selecting: each key press moves the active row and sends a new selection, so the view is
	// rebuilt, laid out and painted.
	ui.tab();
	let mut select: Vec<f64> = (0..steps)
		.map(|_| {
			let start = Instant::now();
			ui.press(Key::ArrowDown);
			ui.runtime().frame();
			ui.runtime().accessibility();
			start.elapsed().as_secs_f64() * 1000.0
		})
		.collect();
	assert_eq!(ui.app().selection.len(), 1);

	// Painting the pixels: the golden CPU backend (f32, one thread) draws the same frame. This is
	// reported, not gated: the shell's backend and the renderer budget (UIK-17) are the renderer's.
	let raster_runs = if cfg!(debug_assertions) { 1 } else { 50 };
	let mut raster: Vec<f64> = (0..raster_runs)
		.map(|_| {
			ui.press(Key::ArrowDown);
			let start = Instant::now();
			ui.frame(1.0);
			start.elapsed().as_secs_f64() * 1000.0
		})
		.collect();
	eprintln!(
		"{ROWS} rows at 1x: rasterising the frame on the golden CPU backend median {:.3} ms",
		percentile(&mut raster, 50)
	);

	let (scroll_median, scroll_p95) = (percentile(&mut scroll, 50), percentile(&mut scroll, 95));
	let (select_median, select_p95) = (percentile(&mut select, 50), percentile(&mut select, 95));
	eprintln!(
		"{ROWS} rows at 1x: wheel step median {scroll_median:.3} ms, p95 {scroll_p95:.3} ms; \
		 key press that selects median {select_median:.3} ms, p95 {select_p95:.3} ms"
	);
	if !cfg!(debug_assertions) {
		assert!(
			scroll_p95 <= 8.0,
			"scrolling p95 {scroll_p95:.3} ms is over the 8 ms budget"
		);
		assert!(
			select_p95 <= 8.0,
			"selecting p95 {select_p95:.3} ms is over the 8 ms budget"
		);
	}
}
