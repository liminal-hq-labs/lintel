// Tests of timers on the runtime's clock: sleep, interval, Task::after and the progress ticker.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Virtual time in the harness. The clock moves only through `Harness::advance`, so every test
//! here is exact and none sleeps.

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::exec::{Interval, Stream, interval, sleep};
use lintel_core::layout::column;
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_widgets::progress::ticker;

#[derive(Debug)]
enum Msg {
	/// Runs plan `n`.
	Run(usize),
	Got(u32),
}

type Plan = Box<dyn FnOnce() -> Task<Msg>>;

#[derive(Default)]
struct Model {
	seen: Vec<u32>,
	plans: Vec<Option<Plan>>,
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
}

fn ms(n: u64) -> Duration {
	Duration::from_millis(n)
}

fn with(plans: Vec<Plan>) -> Harness<Model> {
	Harness::new(Model {
		plans: plans.into_iter().map(Some).collect(),
		..Model::default()
	})
}

/// One message per tick of an interval.
struct Ticks {
	interval: Interval,
	value: u32,
}

impl Stream for Ticks {
	type Item = Msg;

	fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Msg>> {
		let value = self.value;
		self.interval.poll_tick(cx).map(|()| Some(Msg::Got(value)))
	}
}

// --- sleep and Task::after ---------------------------------------------------------------------

#[test]
fn a_sleep_in_a_future_resolves_when_the_clock_reaches_its_deadline() {
	let mut ui = with(vec![Box::new(|| {
		Task::future(async {
			sleep(ms(100)).await;
			Msg::Got(1)
		})
	})]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	assert!(ui.app().seen.is_empty());
	ui.advance(99);
	assert!(ui.app().seen.is_empty(), "1 ms short of the deadline");
	ui.advance(1);
	assert_eq!(ui.app().seen, vec![1]);
}

#[test]
fn a_timer_counts_from_when_it_was_asked_for_even_if_time_moves_before_the_next_pump() {
	let mut ui = with(vec![Box::new(|| Task::after(ms(150), Msg::Got(1)))]);
	// No pump between the dispatch and the first advance: the timer is still registered at the
	// time it was asked for.
	ui.dispatch(Msg::Run(0));
	ui.advance(149);
	assert!(ui.app().seen.is_empty());
	ui.advance(1);
	assert_eq!(ui.app().seen, vec![1]);
}

#[test]
fn after_sends_its_message_once() {
	let mut ui = with(vec![Box::new(|| Task::after(ms(30), Msg::Got(7)))]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	ui.advance(30);
	ui.advance(1000);
	assert_eq!(ui.app().seen, vec![7]);
	assert_eq!(ui.next_deadline(), None);
}

#[test]
fn a_zero_delay_is_ready_at_the_next_pump() {
	let mut ui = with(vec![Box::new(|| Task::after(Duration::ZERO, Msg::Got(1)))]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	assert_eq!(ui.app().seen, vec![1]);
}

#[test]
fn a_keyed_after_is_a_debounce() {
	let mut ui = with(vec![
		Box::new(|| Task::after(ms(150), Msg::Got(1)).keyed("settle")),
		Box::new(|| Task::after(ms(150), Msg::Got(2)).keyed("settle")),
	]);
	ui.dispatch(Msg::Run(0));
	ui.advance(100);
	// Re-armed at 100 ms: the first timer is replaced and its message never comes.
	ui.dispatch(Msg::Run(1));
	ui.advance(100);
	assert!(
		ui.app().seen.is_empty(),
		"the first deadline passed unheard"
	);
	ui.advance(49);
	assert!(ui.app().seen.is_empty());
	ui.advance(1);
	assert_eq!(ui.app().seen, vec![2]);
}

#[test]
fn a_unique_after_keeps_the_first_timer() {
	let mut ui = with(vec![
		Box::new(|| Task::after(ms(100), Msg::Got(1)).unique("once")),
		Box::new(|| Task::after(ms(100), Msg::Got(2)).unique("once")),
	]);
	ui.dispatch(Msg::Run(0));
	ui.advance(50);
	ui.dispatch(Msg::Run(1));
	ui.advance(50);
	assert_eq!(ui.app().seen, vec![1]);
	ui.advance(100);
	assert_eq!(ui.app().seen, vec![1]);
}

#[test]
fn aborting_a_timer_removes_its_deadline() {
	let handle = Arc::new(std::sync::Mutex::new(None));
	let slot = Arc::clone(&handle);
	let mut ui = with(vec![Box::new(move || {
		let (task, handle) = Task::after(ms(100), Msg::Got(1)).with_handle();
		*slot.lock().expect("lock") = Some(handle);
		task
	})]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	assert!(ui.next_deadline().is_some());
	handle.lock().expect("lock").as_ref().expect("made").abort();
	ui.run_until_idle();
	assert_eq!(
		ui.next_deadline(),
		None,
		"a cancelled timer must not wake the loop"
	);
	ui.advance(500);
	assert!(ui.app().seen.is_empty());
}

#[test]
fn a_timer_that_is_not_due_is_waiting_not_work() {
	let mut ui = with(vec![Box::new(|| Task::after(ms(100), Msg::Got(1)))]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	assert!(ui.runtime().is_settled(), "settled while the timer waits");
	let due = ui.next_deadline().expect("a timer waits");
	assert_eq!(due - ui.runtime().frame_time(), ms(100));
	ui.advance(100);
	assert!(ui.runtime().is_settled());
	assert_eq!(ui.next_deadline(), None);
}

#[test]
fn with_no_timer_there_is_no_deadline() {
	let mut ui = with(vec![Box::new(|| Task::done(Msg::Got(1)))]);
	assert_eq!(ui.next_deadline(), None);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	assert_eq!(ui.next_deadline(), None);
}

#[test]
fn sleeps_in_a_row_each_wait_their_own_delay() {
	let mut ui = with(vec![Box::new(|| {
		Task::future(async {
			sleep(ms(40)).await;
			sleep(ms(60)).await;
			Msg::Got(1)
		})
	})]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	ui.advance(40);
	assert!(ui.app().seen.is_empty());
	ui.advance(59);
	assert!(ui.app().seen.is_empty());
	ui.advance(1);
	assert_eq!(ui.app().seen, vec![1]);
}

// --- interval ----------------------------------------------------------------------------------

#[test]
fn an_interval_ticks_every_period() {
	let mut ui = with(vec![Box::new(|| {
		Task::stream(Ticks {
			interval: interval(ms(100)),
			value: 5,
		})
	})]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	ui.advance(99);
	assert!(ui.app().seen.is_empty());
	ui.advance(1);
	assert_eq!(ui.app().seen, vec![5]);
	ui.advance(100);
	ui.advance(100);
	assert_eq!(ui.app().seen, vec![5, 5, 5]);
}

#[test]
fn missed_ticks_are_skipped_not_bunched() {
	let mut ui = with(vec![Box::new(|| {
		Task::stream(Ticks {
			interval: interval(ms(100)),
			value: 1,
		})
	})]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	// Three periods pass at once: one tick, not three.
	ui.advance(350);
	assert_eq!(ui.app().seen.len(), 1);
	// The next tick is the first multiple of the period still ahead: 400 ms.
	ui.advance(49);
	assert_eq!(ui.app().seen.len(), 1);
	ui.advance(1);
	assert_eq!(ui.app().seen.len(), 2);
}

#[test]
fn an_interval_waits_in_a_future_with_tick() {
	let mut ui = with(vec![Box::new(|| {
		Task::future(async {
			let mut every = interval(ms(25));
			every.tick().await;
			every.tick().await;
			Msg::Got(2)
		})
	})]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	ui.advance(25);
	assert!(ui.app().seen.is_empty());
	ui.advance(25);
	assert_eq!(ui.app().seen, vec![2]);
}

#[test]
#[should_panic(expected = "must not be zero")]
fn an_interval_of_no_time_is_refused() {
	let _ = interval(Duration::ZERO);
}

// --- the progress ticker -----------------------------------------------------------------------

#[test]
fn the_ticker_sends_each_period_until_it_is_stopped() {
	let stop = Arc::new(AtomicBool::new(false));
	let flag = Arc::clone(&stop);
	let mut ui = with(vec![Box::new(move || ticker(ms(33), flag, || Msg::Got(9)))]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	ui.advance(32);
	assert!(ui.app().seen.is_empty());
	ui.advance(1);
	ui.advance(33);
	assert_eq!(ui.app().seen, vec![9, 9]);
	stop.store(true, Ordering::Relaxed);
	ui.advance(33);
	ui.advance(330);
	assert_eq!(ui.app().seen, vec![9, 9], "stopped: no tick after the flag");
	assert_eq!(
		ui.next_deadline(),
		None,
		"and no timer left to wake the loop"
	);
}

#[test]
fn the_ticker_runs_no_thread_and_leaves_the_runtime_settled() {
	let stop = Arc::new(AtomicBool::new(false));
	let flag = Arc::clone(&stop);
	let mut ui = with(vec![Box::new(move || {
		ticker(ms(250), flag, || Msg::Got(1))
	})]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	assert!(ui.runtime().is_settled());
	assert_eq!(
		ui.next_deadline()
			.map(|due| due - ui.runtime().frame_time()),
		Some(ms(250))
	);
}
