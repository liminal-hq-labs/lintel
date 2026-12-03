// Speed budget: appending to and scrolling a 100,000-line log, and a log streamed at 1,000 lines a second.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The log view's speed budget. Run it in release: `make log-budget`. A debug build only checks
//! that the numbers are what the budget names, because debug code is not what it is about.
//!
//! Three things are held to it:
//!
//! - appending 100,000 lines to the buffer takes 250 ms or less;
//! - scrolling a 100,000-line log (an event, then the frame it causes, built through the real
//!   runtime) takes 8 ms or less at the 95th percentile, which is also the list budget;
//! - a log fed 1,000 lines a second in frames of 33 ms (33 lines a frame) holds 30 frames a
//!   second: each frame, which appends and then paints following the tail, takes 33 ms or less at
//!   the 95th percentile. Painting is the display list; rasterising it is the render crate's.

use std::time::Instant;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Padding, Space, column};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_widgets::log_view::{LogBuffer, LogView, Severity};

const LINES: usize = 100_000;

#[derive(Clone, Debug)]
enum Msg {
	Lines(usize),
}

struct Viewer {
	buffer: LogBuffer,
	next: usize,
}

fn line(index: usize) -> (Severity, String) {
	let text = match index % 23 {
		5 => format!(
			"warning: unused variable `v{index}` in src/module_{}.rs",
			index % 97
		),
		13 => format!(
			"error[E0308]: mismatched types at src/module_{}.rs:{index}",
			index % 97
		),
		_ => format!(
			"   Compiling dependency-{} v0.{}.{index} (/work/vendor/dependency-{})",
			index % 211,
			index % 17,
			index % 211
		),
	};
	(Severity::classify(&text), text)
}

impl App for Viewer {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		let Msg::Lines(count) = message;
		let from = self.next;
		self.buffer.extend((from..from + count).map(line));
		self.next += count;
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([Element::from(LogView::new(t(msg::LOG_SAMPLE_NAME), &self.buffer)).grow(1.0)])
			.padding(Padding::all(Space::S4))
	}

	fn title(&self) -> UiText {
		t(msg::LOG_SAMPLE_NAME)
	}
}

fn p95(mut times: Vec<f64>) -> f64 {
	times.sort_by(f64::total_cmp);
	times[times.len() * 95 / 100]
}

fn viewer(lines: usize) -> Harness<Viewer> {
	let app = Viewer {
		buffer: LogBuffer::new(),
		next: 0,
	};
	let mut ui = Harness::builder().size(1280.0, 800.0).build(app);
	if lines > 0 {
		ui.dispatch(Msg::Lines(lines));
	}
	ui
}

#[test]
fn appending_100_000_lines_takes_250_ms_or_less() {
	let buffer = LogBuffer::new();
	let start = Instant::now();
	buffer.extend((0..LINES).map(line));
	let took = start.elapsed().as_secs_f64() * 1000.0;
	assert_eq!(buffer.len(), LINES);
	eprintln!("append {LINES} lines: {took:.1} ms");
	if !cfg!(debug_assertions) {
		assert!(took <= 250.0, "{took:.1} ms is over the 250 ms budget");
	}
}

#[test]
fn scrolling_100_000_lines_takes_8_ms_or_less_a_frame() {
	let mut ui = viewer(LINES);
	ui.frame(1.0);
	let steps = if cfg!(debug_assertions) { 3 } else { 300 };
	// Up from the tail through the log, three lines a step, then back down.
	let mut times = Vec::new();
	for step in 0..steps {
		let delta = if step < steps / 2 { -57.0 } else { 57.0 };
		let start = Instant::now();
		ui.wheel(400.0, 400.0, 0.0, delta);
		ui.frame(1.0);
		times.push(start.elapsed().as_secs_f64() * 1000.0);
	}
	let worst = p95(times.clone());
	let median = {
		let mut sorted = times;
		sorted.sort_by(f64::total_cmp);
		sorted[sorted.len() / 2]
	};
	eprintln!("scroll in {LINES} lines: median {median:.3} ms, p95 {worst:.3} ms");
	if !cfg!(debug_assertions) {
		assert!(worst <= 8.0, "p95 {worst:.3} ms is over the 8 ms budget");
	}
}

#[test]
fn a_log_streamed_at_1000_lines_a_second_holds_30_frames_a_second() {
	// Start with a long log, so a frame is not cheap because the log is short.
	let mut ui = viewer(LINES);
	ui.frame(1.0);
	let frames = if cfg!(debug_assertions) { 3 } else { 300 };
	let mut times = Vec::new();
	for _ in 0..frames {
		let start = Instant::now();
		ui.dispatch(Msg::Lines(33));
		ui.frame(1.0);
		times.push(start.elapsed().as_secs_f64() * 1000.0);
	}
	let worst = p95(times.clone());
	eprintln!("stream 33 lines a frame onto {LINES}: p95 {worst:.3} ms");
	assert_eq!(ui.app().buffer.len(), LINES + 33 * frames);
	if !cfg!(debug_assertions) {
		assert!(
			worst <= 1000.0 / 30.0,
			"p95 {worst:.3} ms drops below 30 fps"
		);
	}
}
