// Speed budget for async tasks: a job's result and a woken future reach `update` within 1 ms (p95).
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The task latency budget. Run it in release: `cargo test --release -p lintel-core --test
//! exec_budget`. A debug build runs the same loops and checks nothing is lost, but holds no time to
//! account, because debug code is not what the budget is about.
//!
//! Two paths, each timed from the moment the other thread acts to the moment `update` runs, on a
//! runtime waited on with its own activity signal (what the shell's loop does with a wake):
//!
//! - a blocking job returns its message: 1 ms at the 95th percentile of its return;
//! - another thread wakes a parked future: polled and delivered within 1 ms at the 95th percentile.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::geometry::Size;
use lintel_core::layout::column;
use lintel_core::runtime::Runtime;
use lintel_core::task::Task;
use lintel_core::testing::FakeMeasure;
use lintel_i18n::{UiText, msg, t};
use lintel_tokens::{Theme, ThemeId};

/// How many round trips each path is timed over.
const SAMPLES: usize = 300;
/// The budget at the 95th percentile.
const BUDGET: Duration = Duration::from_millis(1);

enum Msg {
	Run(Box<dyn FnOnce() -> Task<Msg> + Send>),
	/// Something happened at this instant.
	At(Instant),
}

#[derive(Default)]
struct Timer {
	latencies: Vec<Duration>,
}

impl App for Timer {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::Run(start) => start(),
			Msg::At(at) => {
				self.latencies.push(at.elapsed());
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
}

fn runtime() -> Runtime<Timer> {
	let theme = Theme::load(ThemeId::Afterglow).expect("the default theme loads");
	let mut runtime = Runtime::new(Timer::default(), theme, FakeMeasure);
	runtime.set_viewport(Size::new(400.0, 300.0), 1.0);
	runtime
}

/// Pumps until one more latency has been recorded.
fn wait_for_one(app: &mut Runtime<Timer>, expected: usize) {
	let deadline = Instant::now() + Duration::from_secs(10);
	while app.app().latencies.len() < expected {
		let seen = app.activity();
		app.pump();
		if app.app().latencies.len() >= expected {
			break;
		}
		assert!(Instant::now() < deadline, "the answer never came");
		app.wait_for_activity(seen, Duration::from_secs(1));
	}
}

fn percentile_95(mut latencies: Vec<Duration>) -> Duration {
	latencies.sort_unstable();
	latencies[(latencies.len() * 95 / 100).min(latencies.len() - 1)]
}

fn check(name: &str, latencies: Vec<Duration>) {
	assert_eq!(latencies.len(), SAMPLES, "{name}: every round trip arrived");
	let p95 = percentile_95(latencies);
	println!("{name}: p95 {p95:?} against {BUDGET:?}");
	if !cfg!(debug_assertions) {
		assert!(
			p95 <= BUDGET,
			"{name}: p95 {p95:?} is over the {BUDGET:?} budget"
		);
	}
}

#[test]
fn a_blocking_jobs_result_reaches_update_within_1_ms_at_the_95th_percentile() {
	let mut app = runtime();
	// Warm the pool thread up so the first job does not pay for starting it.
	app.dispatch(Msg::Run(Box::new(|| {
		Task::blocking(|_| Msg::At(Instant::now()))
	})));
	wait_for_one(&mut app, 1);
	for n in 0..SAMPLES {
		app.dispatch(Msg::Run(Box::new(|| {
			Task::blocking(|_| Msg::At(Instant::now()))
		})));
		wait_for_one(&mut app, n + 2);
	}
	let latencies = app.app().latencies[1..].to_vec();
	check("blocking job", latencies);
}

/// A future another thread completes and wakes.
struct Parked {
	shared: Arc<Mutex<(Option<Instant>, Option<Waker>)>>,
}

impl Future for Parked {
	type Output = Msg;

	fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Msg> {
		let mut shared = self.shared.lock().expect("lock");
		match shared.0 {
			Some(at) => Poll::Ready(Msg::At(at)),
			None => {
				shared.1 = Some(cx.waker().clone());
				Poll::Pending
			}
		}
	}
}

#[test]
fn a_future_woken_from_another_thread_is_polled_within_1_ms_at_the_95th_percentile() {
	let mut app = runtime();
	for n in 0..SAMPLES + 1 {
		let shared = Arc::new(Mutex::new((None, None)));
		let future = Parked {
			shared: Arc::clone(&shared),
		};
		app.dispatch(Msg::Run(Box::new(move || Task::future(future))));
		app.pump();
		// The future is parked on its waker; this thread plays the foreign one.
		let waker = {
			let mut shared = shared.lock().expect("lock");
			shared.0 = Some(Instant::now());
			shared.1.take()
		};
		waker.expect("the future parked a waker").wake();
		wait_for_one(&mut app, n + 1);
	}
	let latencies = app.app().latencies[1..].to_vec();
	check("woken future", latencies);
}
