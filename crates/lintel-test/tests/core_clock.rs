// Widgets on core's frame clock: the clocked progress bar moves with time and holds still under reduced motion.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Widgets on core's frame clock: the clocked progress bar moves with the time the shell passes
//! in, needs no ticker from the app, stops asking for frames under reduced motion, and a bar with
//! no clock still takes its phase from the app.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::column;
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_widgets::progress::ProgressBar;

struct Bar {
	clocked: bool,
}

impl App for Bar {
	type Msg = ();

	fn update(&mut self, _: ()) -> Task<()> {
		Task::none()
	}

	fn view(&self) -> Element<()> {
		let bar = ProgressBar::indeterminate(t(msg::PROGRESS_SAMPLE_BUILD));
		column([if self.clocked { bar.clocked() } else { bar }.into()])
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

fn ui(clocked: bool) -> Harness<Bar> {
	Harness::builder().size(360.0, 76.0).build(Bar { clocked })
}

#[test]
fn a_clocked_bar_moves_with_the_time_and_keeps_asking_for_frames() {
	let mut ui = ui(true);
	let first = ui.frame(1.0);
	assert!(ui.runtime().wants_frame());
	ui.advance(500);
	let second = ui.frame(1.0);
	ui.advance(500);
	let third = ui.frame(1.0);
	assert!(first != second && second != third, "it moves");
	assert!(ui.runtime().wants_frame());
}

#[test]
fn an_unclocked_bar_stays_put_and_asks_for_nothing() {
	let mut ui = ui(false);
	let first = ui.frame(1.0);
	assert!(!ui.runtime().wants_frame());
	ui.advance(500);
	assert!(first == ui.frame(1.0));
}

#[test]
fn reduced_motion_holds_a_clocked_bar_still_and_stops_the_frames() {
	let mut ui = ui(true);
	ui.runtime().set_reduced_motion(true);
	let first = ui.frame(1.0);
	ui.advance(500);
	assert!(first == ui.frame(1.0));
	assert!(!ui.runtime().wants_frame());
}
