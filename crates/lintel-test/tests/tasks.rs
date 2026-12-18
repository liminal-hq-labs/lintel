// Tests of async tasks through the harness and the drive interface.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `Harness::run_until_idle`, `step` and `inline_blocking`, `App::started` in the harness, and the
//! drive interface's `settled` read from the runtime's exact idle accounting. No test sleeps.

use std::sync::mpsc;
use std::time::Duration;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::exec::Pool;
use lintel_core::layout::column;
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use serde_json::json;

#[derive(Debug)]
enum Msg {
	Run(usize),
	Got(u32),
}

type Plan = Box<dyn FnOnce() -> Task<Msg>>;

#[derive(Default)]
struct Model {
	seen: Vec<u32>,
	plans: Vec<Option<Plan>>,
	calls: Vec<&'static str>,
	start: Option<Plan>,
}

impl App for Model {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::Run(n) => (self.plans[n].take().expect("a plan runs once"))(),
			Msg::Got(n) => {
				self.seen.push(n);
				Task::none()
			}
		}
	}

	fn view(&self) -> Element<Msg> {
		column([])
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}

	fn appearance_changed(&mut self, _: &lintel_core::appearance::Appearance) -> Task<Msg> {
		self.calls.push("appearance");
		Task::none()
	}

	fn width_changed(&mut self, _: f32) -> bool {
		self.calls.push("width");
		false
	}

	fn started(&mut self) -> Task<Msg> {
		self.calls.push("started");
		self.start.take().map_or_else(Task::none, |plan| plan())
	}
}

fn plans(plans: Vec<Plan>) -> Model {
	Model {
		plans: plans.into_iter().map(Some).collect(),
		..Model::default()
	}
}

#[test]
fn the_harness_starts_the_app_once_before_its_first_frame() {
	let mut ui = Harness::new(Model::default());
	assert_eq!(ui.app().calls, vec!["appearance", "width", "started"]);
	ui.frame(1.0);
	ui.resize(500.0, 400.0);
	ui.frame(1.0);
	assert_eq!(
		ui.app().calls.iter().filter(|c| **c == "started").count(),
		1
	);
}

#[test]
fn a_task_returned_by_started_runs_on_the_first_run_until_idle() {
	let mut ui = Harness::new(Model {
		start: Some(Box::new(|| Task::blocking(|_| Msg::Got(1)))),
		..Model::default()
	});
	assert!(ui.app().seen.is_empty());
	ui.run_until_idle();
	assert_eq!(ui.app().seen, vec![1]);
}

#[test]
fn run_until_idle_waits_for_work_on_other_threads() {
	let (open, gate) = mpsc::channel::<()>();
	let (started_tx, started_rx) = mpsc::channel();
	let mut ui = Harness::new(plans(vec![Box::new(move || {
		Task::blocking(move |_| {
			started_tx.send(()).expect("the test listens");
			let _ = gate.recv();
			Msg::Got(1)
		})
	})]));
	ui.dispatch(Msg::Run(0));
	started_rx.recv().expect("the job is running");
	// Another thread lets the job go while this one waits in `run_until_idle`.
	let releaser = std::thread::spawn(move || open.send(()).expect("the job waits"));
	ui.run_until_idle();
	releaser.join().expect("the releaser finishes");
	assert_eq!(ui.app().seen, vec![1]);
	assert!(ui.runtime().is_settled());
}

#[test]
#[should_panic(expected = "still running")]
fn run_until_idle_gives_up_and_names_what_is_still_running() {
	let (_keep, gate) = mpsc::channel::<()>();
	let mut ui = Harness::new(plans(vec![Box::new(move || {
		Task::blocking(move |_| {
			let _ = gate.recv();
			Msg::Got(1)
		})
		.label("stuck")
	})]))
	.idle_timeout(Duration::from_millis(100));
	ui.dispatch(Msg::Run(0));
	ui.run_until_idle();
}

#[test]
fn inline_blocking_runs_jobs_on_the_test_thread_in_queue_order() {
	let test_thread = std::thread::current().id();
	let pool = Pool::new("never-started", 4);
	let mut list: Vec<Plan> = Vec::new();
	for (value, priority) in [(1_u32, 200_u8), (2, 100), (3, 100), (4, 10)] {
		let pool = pool.clone();
		list.push(Box::new(move || {
			Task::blocking(move |_| {
				assert_eq!(std::thread::current().id(), test_thread);
				Msg::Got(value)
			})
			.on(&pool)
			.priority(priority)
		}));
	}
	let mut ui = Harness::builder().inline_blocking().build(plans(list));
	for n in 0..4 {
		ui.dispatch(Msg::Run(n));
	}
	ui.run_until_idle();
	assert_eq!(ui.app().seen, vec![4, 2, 3, 1]);
}

#[test]
fn inline_blocking_can_be_chosen_after_the_build_too() {
	let test_thread = std::thread::current().id();
	let mut ui = Harness::new(plans(vec![Box::new(move || {
		Task::blocking(move |_| {
			assert_eq!(std::thread::current().id(), test_thread);
			Msg::Got(1)
		})
	})]))
	.inline_blocking();
	ui.dispatch(Msg::Run(0));
	ui.run_until_idle();
	assert_eq!(ui.app().seen, vec![1]);
}

#[test]
fn step_is_one_pump() {
	let mut ui = Harness::new(plans(vec![Box::new(|| {
		Task::future(async { Msg::Got(1) })
	})]));
	ui.dispatch(Msg::Run(0));
	assert!(ui.app().seen.is_empty());
	ui.step();
	assert_eq!(ui.app().seen, vec![1]);
}

#[test]
fn the_drive_interface_is_settled_exactly_when_the_work_is_done() {
	let (open, gate) = mpsc::channel::<()>();
	let (started_tx, started_rx) = mpsc::channel();
	let mut ui = Harness::new(plans(vec![Box::new(move || {
		Task::blocking(move |_| {
			started_tx.send(()).expect("the test listens");
			let _ = gate.recv();
			Msg::Got(1)
		})
	})]));
	ui.dispatch(Msg::Run(0));
	started_rx.recv().expect("the job is running");
	let waiting = ui
		.drive(json!({"method": "wait_for", "params": {
			"condition": {"settled": true}, "timeout_ms": 60}}))
		.expect("the wait answers");
	assert_eq!(
		waiting["met"], false,
		"a job is running, so the app is not settled, however quiet it is: {waiting}"
	);
	open.send(()).expect("the job waits");
	let done = ui
		.drive(json!({"method": "wait_for", "params": {
			"condition": {"settled": true}, "timeout_ms": 5000}}))
		.expect("the wait answers");
	assert_eq!(done["met"], true, "{done}");
	assert_eq!(ui.app().seen, vec![1]);
}

#[test]
fn task_spawn_and_the_proxy_still_work_in_the_harness() {
	let mut ui = Harness::new(plans(vec![Box::new(|| {
		Task::spawn(|proxy| {
			assert!(proxy.send(Msg::Got(1)));
		})
	})]));
	ui.dispatch(Msg::Run(0));
	let runtime = ui.runtime();
	while runtime.app().seen.is_empty() {
		let seen = runtime.activity();
		runtime.pump();
		if runtime.app().seen.is_empty() {
			runtime.wait_for_activity(seen, Duration::from_secs(5));
		}
	}
	assert_eq!(ui.app().seen, vec![1]);
}
