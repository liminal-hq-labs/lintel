// The tasks page: a keyed blocking job with a Cancel button, driven through the harness.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The tasks page. The job's pace is held by channel permits, so a test decides exactly how far the
//! job has got, with no sleeps. Goldens are in `tests/golden/gallery/`.

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lintel_gallery::jobs::{Phase, STEPS};
use lintel_gallery::{Gallery, Msg, Page, Settings};
use lintel_test::Harness;
use lintel_widgets::window_buttons::ControlsStyle;

/// A page that lets the job take a step for each permit sent, and every step at once when the sender
/// is dropped.
fn held() -> (Harness<Gallery>, Sender<()>) {
	let (permits, receiver) = mpsc::channel::<()>();
	let receiver = Arc::new(Mutex::new(receiver));
	let app = Gallery::new(Settings::default(), Page::Tasks, Box::new(|_, _| {}))
		.on_platform(ControlsStyle::Gnome, true)
		.with_job_pace(move |_| {
			let _ = receiver.lock().expect("lock").recv();
		});
	let mut ui = Harness::builder().size(880.0, 660.0).build(app);
	ui.describe();
	(ui, permits)
}

/// Pumps until the job has reached `fraction` (or finished), waiting on the runtime's activity.
fn until_step(ui: &mut Harness<Gallery>, step: usize) {
	let want = step as f32 / STEPS as f32;
	loop {
		let seen = ui.runtime().activity();
		ui.step();
		if ui.app().job().fraction >= want - f32::EPSILON {
			return;
		}
		assert!(
			ui.runtime()
				.wait_for_activity(seen, Duration::from_secs(10)),
			"the job never reached step {step}"
		);
	}
}

#[test]
fn the_page_draws_idle() {
	let (mut ui, _permits) = held();
	assert_eq!(ui.app().job().phase, Phase::Idle);
	ui.assert_png("gallery/tasks", 1.0)
		.assert_a11y("gallery/tasks");
}

#[test]
fn start_runs_the_job_and_shows_its_progress() {
	let (mut ui, permits) = held();
	ui.dispatch(Msg::StartJob);
	for _ in 0..5 {
		permits.send(()).expect("the job waits for a permit");
	}
	until_step(&mut ui, 5);
	assert_eq!(ui.app().job().phase, Phase::Running);
	ui.assert_png("gallery/tasks-running", 1.0);
	drop(permits);
	ui.run_until_idle();
	assert_eq!(ui.app().job().phase, Phase::Done);
	assert_eq!(ui.app().job().runs, 1);
}

#[test]
fn cancel_stops_the_job_and_nothing_it_does_afterwards_shows() {
	let (mut ui, permits) = held();
	ui.dispatch(Msg::StartJob);
	for _ in 0..5 {
		permits.send(()).expect("the job waits for a permit");
	}
	until_step(&mut ui, 5);
	ui.dispatch(Msg::CancelJob);
	assert_eq!(ui.app().job().phase, Phase::Cancelled);
	// Let the stopped job run to its end: it sees its token and sends nothing more.
	drop(permits);
	ui.run_until_idle();
	assert_eq!(ui.app().job().phase, Phase::Cancelled);
	assert!(
		(ui.app().job().fraction - 0.25).abs() < 1e-6,
		"no later step was shown"
	);
	ui.assert_png("gallery/tasks-cancelled", 1.0);
}

#[test]
fn starting_again_replaces_the_job_and_the_old_one_is_never_heard() {
	let (mut ui, permits) = held();
	ui.dispatch(Msg::StartJob);
	for _ in 0..3 {
		permits.send(()).expect("the job waits for a permit");
	}
	until_step(&mut ui, 3);
	ui.dispatch(Msg::StartJob);
	assert_eq!(ui.app().job().runs, 2);
	assert_eq!(
		ui.app().job().fraction,
		0.0,
		"the new run starts from nothing"
	);
	drop(permits);
	ui.run_until_idle();
	assert_eq!(ui.app().job().phase, Phase::Done);
	assert_eq!(ui.app().job().fraction, 1.0);
}

#[test]
fn the_page_is_reached_by_name_and_is_not_in_the_sidebar() {
	assert_eq!(Page::from_name("tasks"), Some(Page::Tasks));
	assert!(!Page::ALL.contains(&Page::Tasks));
}
