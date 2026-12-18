// Frame stamps: the app's stamp recorded with each frame, and `wait_for` `stamp_at_least`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! An app whose `frame_stamp` follows a counter, driven through the harness's drive interface:
//! `wait_for` `stamp_at_least` returns the first frame that carries the stamp (alone and in a
//! batch), `t_us` never goes backwards, `render_frames(true)` makes each idle paint cost a render,
//! and recording a frame costs under 5 microseconds. The headless runner's half of this lives with
//! the shell's drive code (`crates/lintel-shell/src/drive.rs`, run with `--features drive`).
//!
//! The frame log is process-wide, so each test takes a lock and empties it first.
//!
//! `cargo test -p lintel-test --test frame_stamps -- --nocapture` prints the latency table.

use std::sync::{Mutex, MutexGuard, PoisonError};

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Padding, Space, column};
use lintel_core::task::Task;
use lintel_drive::log::{self, FrameRecord};
use lintel_i18n::UiText;
use lintel_test::Harness;
use lintel_widgets::button::Button;
use lintel_widgets::label::Label;
use serde_json::{Value, json};

/// The frame log is shared by the whole process, so one test at a time uses it.
static LOG: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
	LOG.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The stamp the model has reached.
struct Counter {
	stamp: u64,
}

impl App for Counter {
	type Msg = u64;

	fn update(&mut self, message: u64) -> Task<u64> {
		self.stamp = message;
		Task::none()
	}

	fn view(&self) -> Element<u64> {
		column([
			Label::new(UiText::data(format!("Applied {}", self.stamp))).into(), // check-i18n: allow
			Button::new(UiText::data("Apply".to_string())) // check-i18n: allow
				.on_press(self.stamp + 1)
				.into(),
		])
		.gap(Space::S2)
		.padding(Padding::all(Space::S4))
	}

	fn title(&self) -> UiText {
		UiText::data("Stamps".to_string()) // check-i18n: allow
	}

	fn frame_stamp(&self) -> u64 {
		self.stamp
	}
}

fn lab(render: bool) -> Harness<Counter> {
	let ui = Harness::builder()
		.size(240.0, 120.0)
		.render_frames(render)
		.build(Counter { stamp: 0 });
	log::frame_summary(true);
	ui
}

fn call(ui: &mut Harness<Counter>, method: &str, params: Value) -> Value {
	ui.drive(json!({"method": method, "params": params}))
		.unwrap_or_else(|error| panic!("{method} failed: {error}"))
}

fn wait_for_stamp(ui: &mut Harness<Counter>, stamp: u64) -> Value {
	call(
		ui,
		"wait_for",
		json!({"condition": {"stamp_at_least": stamp}, "timeout_ms": 1000}),
	)
}

#[test]
fn wait_for_returns_the_first_frame_that_carries_the_stamp() {
	let _serial = serial();
	let mut ui = lab(false);
	let before = log::frame_count();
	ui.dispatch(3);
	let reply = wait_for_stamp(&mut ui, 3);
	assert_eq!(reply["met"], true);
	let record: FrameRecord =
		serde_json::from_value(reply["frame_record"].clone()).expect("a frame record");
	assert_eq!(record.stamp, 3);
	assert!(record.frame > before);
	assert!(record.t_us > 0);
	// Every frame before it carries a lower stamp.
	let kept = log::frames_since(0);
	let first = kept
		.iter()
		.position(|kept| kept.frame == record.frame)
		.expect("the record is kept");
	assert!(kept[..first].iter().all(|earlier| earlier.stamp < 3));
	// A later stamp returns a later frame, and an earlier one the same first frame.
	ui.dispatch(7);
	let later = wait_for_stamp(&mut ui, 7);
	assert_eq!(later["frame_record"]["stamp"], 7);
	assert!(later["frame_record"]["frame"].as_u64() > Some(record.frame));
	assert_eq!(
		wait_for_stamp(&mut ui, 3)["frame_record"]["frame"],
		json!(record.frame)
	);
}

#[test]
fn a_stamp_the_app_has_not_reached_is_a_miss_that_names_the_time_it_waited() {
	let _serial = serial();
	let mut ui = lab(false);
	ui.dispatch(2);
	let reply = call(
		&mut ui,
		"wait_for",
		json!({"condition": {"stamp_at_least": 99}, "timeout_ms": 32}),
	);
	assert_eq!(reply["met"], false);
	assert!(reply["elapsed_ms"].as_u64().expect("elapsed") >= 32);
	assert!(reply.get("frame_record").is_none());
}

#[test]
fn a_batch_can_wait_for_a_stamp() {
	let _serial = serial();
	let mut ui = lab(false);
	ui.dispatch(5);
	let result = call(
		&mut ui,
		"batch",
		json!({"steps": [
			{"wait_for": {"condition": {"stamp_at_least": 5}, "timeout_ms": 1000}},
			{"assert": {"query": {"select": {"role": "Button", "name": "Apply"}, "expect": [{"exists": true}]}}}
		]}),
	);
	assert_eq!(result["ok"], true, "{result}");
	assert_eq!(result["results"][0]["result"]["met"], true);
	assert_eq!(result["results"][0]["result"]["frame_record"]["stamp"], 5);
}

#[test]
fn frames_keep_the_stamp_each_idle_paint_saw_and_their_times_never_go_back() {
	let _serial = serial();
	let mut ui = lab(false);
	let start = log::frame_count();
	for stamp in 1..=5 {
		ui.dispatch(stamp);
		wait_for_stamp(&mut ui, stamp);
	}
	let records = log::frames_since(start);
	assert!(records.len() >= 5);
	assert!(records.windows(2).all(|pair| pair[0].t_us <= pair[1].t_us));
	assert!(
		records
			.windows(2)
			.all(|pair| pair[0].stamp <= pair[1].stamp)
	);
	assert!(records.iter().all(|record| record.t_us > 0));
	assert_eq!(records.last().expect("a frame").stamp, 5);
}

#[test]
fn render_frames_makes_each_idle_paint_cost_a_render() {
	let _serial = serial();
	let mut plain = lab(false);
	plain.dispatch(1);
	wait_for_stamp(&mut plain, 1);
	let plain_cost = frame_cost(1);
	drop(plain);
	let mut drawn = lab(true);
	drawn.dispatch(1);
	wait_for_stamp(&mut drawn, 1);
	let drawn_cost = frame_cost(1);
	assert_eq!(plain_cost, 0, "an idle paint renders nothing by default");
	assert!(drawn_cost > 0, "a render takes time: {drawn_cost}");
}

/// The render time recorded with the first frame that carries `stamp`.
fn frame_cost(stamp: u64) -> u64 {
	log::first_stamped(stamp).expect("a frame").present_us
}

#[test]
fn recording_a_frame_costs_under_five_microseconds() {
	let _serial = serial();
	log::frame_summary(true);
	let runs = 20_000u32;
	let started = std::time::Instant::now();
	for n in 0..runs {
		log::record_frame(
			1,
			FrameRecord {
				stamp: u64::from(n),
				total_us: 1,
				..FrameRecord::default()
			},
		);
	}
	let each = started.elapsed().as_secs_f64() * 1e6 / f64::from(runs);
	println!("record_frame: {each:.3} us each over {runs} calls");
	assert!(each < 5.0, "{each} us");
	log::frame_summary(true);
}

/// Stamp to frame: how long from the moment a test sends a value to the recorded frame that shows
/// it, in microseconds.
fn latencies(render: bool, runs: u64) -> Vec<u64> {
	let mut ui = lab(render);
	let mut out = Vec::new();
	for stamp in 1..=runs {
		let sent = log::now_us();
		ui.dispatch(stamp);
		let reply = wait_for_stamp(&mut ui, stamp);
		let at = reply["frame_record"]["t_us"].as_u64().expect("a time");
		out.push(at.saturating_sub(sent));
	}
	out
}

fn percentile(sorted: &[u64], share: f64) -> u64 {
	sorted[((sorted.len() - 1) as f64 * share).round() as usize]
}

#[test]
fn stamp_to_frame_latency_with_and_without_rendering() {
	let _serial = serial();
	println!("| render_frames | runs | median us | p95 us | max us |");
	println!("| --- | --- | --- | --- | --- |");
	let mut medians = Vec::new();
	for render in [false, true] {
		let mut seen = latencies(render, 100);
		seen.sort_unstable();
		let median = percentile(&seen, 0.5);
		medians.push(median);
		println!(
			"| {render} | {} | {median} | {} | {} |",
			seen.len(),
			percentile(&seen, 0.95),
			seen[seen.len() - 1]
		);
	}
	assert!(
		medians[1] >= medians[0],
		"rendering each frame adds to the latency: {medians:?}"
	);
}
