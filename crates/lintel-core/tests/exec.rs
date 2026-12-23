// Tests of async tasks: the executor, cancellation, ordering, panics, start-up and idle accounting.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Async tasks on a bare [`Runtime`]: futures, streams and blocking jobs, keyed and unique
//! replacement, handles, guards and groups, delivery order, panics, a future woken from a foreign
//! thread, idle accounting and `App::started`. No test sleeps: threads are held with channels and
//! the runtime is waited on with its own activity signal.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use futures_core::Stream;
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::exec::{
	CancelToken, Pool, TaskFailure, TaskGroup, blocking, blocking_on, bounded, channel,
};
use lintel_core::geometry::Size;
use lintel_core::layout::column;
use lintel_core::runtime::Runtime;
use lintel_core::task::Task;
use lintel_core::testing::FakeMeasure;
use lintel_i18n::{UiText, msg, t};
use lintel_tokens::{Theme, ThemeId};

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
	failures: Vec<TaskFailure>,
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

	fn task_failed(&mut self, failure: &TaskFailure) -> Task<Msg> {
		self.failures.push(failure.clone());
		Task::none()
	}
}

fn theme() -> Theme {
	Theme::load(ThemeId::Afterglow).expect("the default theme loads")
}

fn start(model: Model) -> Runtime<Model> {
	let mut runtime = Runtime::new(model, theme(), FakeMeasure);
	runtime.set_viewport(Size::new(400.0, 300.0), 1.0);
	runtime
}

/// A runtime whose app runs `plans[n]` when sent `Msg::Run(n)`.
fn with_plans(plans: Vec<Plan>) -> Runtime<Model> {
	start(Model {
		plans: plans.into_iter().map(Some).collect(),
		..Model::default()
	})
}

/// What `Harness::run_until_idle` does, on a bare runtime.
fn settle(runtime: &mut Runtime<Model>) {
	let deadline = Instant::now() + Duration::from_secs(10);
	loop {
		let seen = runtime.activity();
		runtime.pump();
		if !runtime.has_work() {
			return;
		}
		let now = Instant::now();
		assert!(
			now < deadline,
			"not idle; running: {:?}",
			runtime.running_tasks()
		);
		runtime.wait_for_activity(seen, deadline - now);
	}
}

fn seen(runtime: &Runtime<Model>) -> Vec<u32> {
	runtime.app().seen.clone()
}

/// A stream of fixed items.
struct Items(VecDeque<u32>);

impl Stream for Items {
	type Item = Msg;

	fn poll_next(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Msg>> {
		Poll::Ready(self.0.pop_front().map(Msg::Got))
	}
}

/// A job that holds a pool thread until it is released.
fn gated(
	value: u32,
	gate: mpsc::Receiver<()>,
	saw_cancel: Arc<AtomicBool>,
) -> impl FnOnce(&CancelToken) -> Msg + Send + 'static {
	move |token| {
		let _ = gate.recv();
		saw_cancel.store(token.is_cancelled(), Ordering::SeqCst);
		Msg::Got(value)
	}
}

// --- The four kinds ----------------------------------------------------------------------------

#[test]
fn a_future_delivers_its_output_through_update() {
	let mut app = with_plans(vec![Box::new(|| Task::future(async { Msg::Got(7) }))]);
	app.dispatch(Msg::Run(0));
	assert!(!app.is_settled(), "the first poll is still to come");
	settle(&mut app);
	assert_eq!(seen(&app), vec![7]);
	assert!(app.is_settled());
}

#[test]
fn a_future_is_first_polled_after_the_update_that_returned_it() {
	let polled = Arc::new(AtomicBool::new(false));
	let flag = Arc::clone(&polled);
	let mut app = with_plans(vec![Box::new(move || {
		Task::future(async move {
			flag.store(true, Ordering::SeqCst);
			Msg::Got(1)
		})
	})]);
	app.dispatch(Msg::Run(0));
	assert!(
		!polled.load(Ordering::SeqCst),
		"not polled inside update or the flush that ran it"
	);
	app.pump();
	assert!(polled.load(Ordering::SeqCst));
}

#[test]
fn a_stream_delivers_every_item_in_order() {
	let mut app = with_plans(vec![Box::new(|| Task::stream(Items((1..=200).collect())))]);
	app.dispatch(Msg::Run(0));
	settle(&mut app);
	assert_eq!(seen(&app), (1..=200).collect::<Vec<_>>());
}

#[test]
fn a_stream_fed_by_a_channel_from_a_thread_arrives_in_order() {
	let (tx, rx) = channel::<Msg>();
	let mut app = with_plans(vec![Box::new(move || Task::stream(rx).untracked())]);
	app.dispatch(Msg::Run(0));
	app.pump();
	let busy = tx.busy();
	let producer = std::thread::spawn(move || {
		let _busy = busy;
		for n in 0..50 {
			assert!(tx.send(Msg::Got(n)).is_ok());
		}
	});
	producer.join().expect("the producer finishes");
	settle(&mut app);
	assert_eq!(seen(&app), (0..50).collect::<Vec<_>>());
}

#[test]
fn a_blocking_task_runs_off_the_ui_thread_and_delivers_its_result() {
	let ui = std::thread::current().id();
	let mut app = with_plans(vec![Box::new(move || {
		Task::blocking(move |_| {
			assert_ne!(std::thread::current().id(), ui, "a pool thread runs it");
			Msg::Got(5)
		})
	})]);
	app.dispatch(Msg::Run(0));
	settle(&mut app);
	assert_eq!(seen(&app), vec![5]);
}

#[test]
fn a_blocking_stream_delivers_what_it_emits_in_order() {
	let mut app = with_plans(vec![Box::new(|| {
		Task::blocking_stream(|emitter, _| {
			for n in 0..100 {
				assert!(emitter.send(Msg::Got(n)));
			}
		})
	})]);
	app.dispatch(Msg::Run(0));
	settle(&mut app);
	assert_eq!(seen(&app), (0..100).collect::<Vec<_>>());
}

#[test]
fn the_free_blocking_function_awaits_a_pool_job_inside_a_future() {
	let pool = Pool::new("test-lane", 1);
	let mut app = with_plans(vec![Box::new(move || {
		Task::future(async move {
			let a = blocking(|_| 20_u32).await;
			let b = blocking_on(&pool, |_| 22_u32).await;
			Msg::Got(a + b)
		})
	})]);
	app.dispatch(Msg::Run(0));
	settle(&mut app);
	assert_eq!(seen(&app), vec![42]);
}

#[test]
fn messages_from_tasks_and_proxies_share_one_queue_in_arrival_order() {
	let mut app = with_plans(vec![Box::new(|| Task::done(Msg::Got(1)).and(Task::none()))]);
	let proxy = app.proxy();
	assert!(proxy.send(Msg::Got(0)));
	app.dispatch(Msg::Run(0));
	assert!(proxy.send(Msg::Got(2)));
	app.pump();
	assert_eq!(
		seen(&app),
		vec![1, 0, 2],
		"done runs in its own flush, then the inbox in order"
	);
}

// --- Replacement -------------------------------------------------------------------------------

#[test]
fn keyed_latest_wins_and_the_replaced_task_never_delivers() {
	let (open_a, gate_a) = mpsc::channel();
	let (open_b, gate_b) = mpsc::channel();
	let cancelled = Arc::new(AtomicBool::new(false));
	let (c1, c2) = (Arc::clone(&cancelled), Arc::new(AtomicBool::new(false)));
	let pool = Pool::new("keyed", 2);
	let (p1, p2) = (pool.clone(), pool);
	let (started_tx, started_rx) = mpsc::channel();
	let mut app = with_plans(vec![
		Box::new(move || {
			let job = gated(1, gate_a, c1);
			Task::blocking(move |token| {
				started_tx.send(()).expect("the test listens");
				job(token)
			})
			.on(&p1)
			.keyed("slot")
		}),
		Box::new(move || Task::blocking(gated(2, gate_b, c2)).on(&p2).keyed("slot")),
	]);
	app.dispatch(Msg::Run(0));
	started_rx.recv().expect("the first job is running");
	app.dispatch(Msg::Run(1));
	open_a.send(()).expect("the first job waits");
	open_b.send(()).expect("the second job waits");
	settle(&mut app);
	assert_eq!(seen(&app), vec![2], "only the latest is delivered");
	assert!(
		cancelled.load(Ordering::SeqCst),
		"the running job saw its token set"
	);
}

#[test]
fn a_message_in_the_inbox_from_a_replaced_task_is_dropped() {
	let (sent_tx, sent_rx) = mpsc::channel();
	let (hold_tx, hold_rx) = mpsc::channel::<()>();
	let mut app = with_plans(vec![
		Box::new(move || {
			Task::blocking_stream(move |emitter, _| {
				emitter.send(Msg::Got(1));
				sent_tx.send(()).expect("the test is listening");
				let _ = hold_rx.recv();
				emitter.send(Msg::Got(10));
			})
			.keyed("slot")
		}),
		Box::new(|| Task::blocking(|_| Msg::Got(2)).keyed("slot")),
	]);
	app.dispatch(Msg::Run(0));
	sent_rx.recv().expect("the first message was sent");
	// The first message is in the inbox, undelivered; the replacement comes before it is read.
	app.dispatch(Msg::Run(1));
	hold_tx.send(()).expect("the first job waits");
	settle(&mut app);
	assert_eq!(seen(&app), vec![2]);
}

#[test]
fn a_message_already_in_the_queue_behind_the_replacement_is_dropped_at_delivery() {
	let (done_tx, done_rx) = mpsc::channel();
	let (hold_tx, hold_rx) = mpsc::channel::<()>();
	let mut app = with_plans(vec![
		Box::new(move || {
			Task::blocking_stream(move |emitter, _| {
				let _ = hold_rx.recv();
				emitter.send(Msg::Got(10));
				done_tx.send(()).expect("the test is listening");
			})
			.keyed("slot")
		}),
		Box::new(|| Task::blocking(|_| Msg::Got(2)).keyed("slot")),
	]);
	app.dispatch(Msg::Run(0));
	// The replacement is posted first, so one pump queues [Run(1), Got(10)] and Run(1) aborts the
	// old task while its message is already waiting behind it.
	assert!(app.proxy().send(Msg::Run(1)));
	hold_tx.send(()).expect("the first job waits");
	done_rx.recv().expect("the first job sent its message");
	app.pump();
	settle(&mut app);
	assert_eq!(seen(&app), vec![2]);
}

#[test]
fn unique_first_wins_and_the_second_never_starts() {
	let ran = Arc::new(AtomicUsize::new(0));
	let (open, gate) = mpsc::channel();
	let (r1, r2) = (Arc::clone(&ran), Arc::clone(&ran));
	let mut app = with_plans(vec![
		Box::new(move || {
			Task::blocking(move |_| {
				r1.fetch_add(1, Ordering::SeqCst);
				let _ = gate.recv();
				Msg::Got(1)
			})
			.unique("refresh")
		}),
		Box::new(move || {
			Task::blocking(move |_| {
				r2.fetch_add(1, Ordering::SeqCst);
				Msg::Got(2)
			})
			.unique("refresh")
		}),
	]);
	app.dispatch(Msg::Run(0));
	app.dispatch(Msg::Run(1));
	open.send(()).expect("the first job waits");
	settle(&mut app);
	assert_eq!(seen(&app), vec![1]);
	assert_eq!(ran.load(Ordering::SeqCst), 1, "the second never ran");
}

#[test]
fn a_unique_key_is_free_again_once_its_task_has_finished() {
	let mut app = with_plans(vec![
		Box::new(|| Task::blocking(|_| Msg::Got(1)).unique("refresh")),
		Box::new(|| Task::blocking(|_| Msg::Got(2)).unique("refresh")),
	]);
	app.dispatch(Msg::Run(0));
	settle(&mut app);
	app.dispatch(Msg::Run(1));
	settle(&mut app);
	assert_eq!(seen(&app), vec![1, 2]);
}

#[test]
fn keys_with_different_ids_do_not_replace_each_other() {
	let mut app = with_plans(vec![
		Box::new(|| Task::blocking(|_| Msg::Got(1)).keyed(("render", 1))),
		Box::new(|| Task::blocking(|_| Msg::Got(2)).keyed(("render", 2))),
	]);
	app.dispatch(Msg::Run(0));
	app.dispatch(Msg::Run(1));
	settle(&mut app);
	let mut got = seen(&app);
	got.sort_unstable();
	assert_eq!(got, vec![1, 2]);
}

#[test]
fn a_keyed_future_replaces_a_keyed_future() {
	let (_never, pending) = mpsc::channel::<()>();
	let mut app = with_plans(vec![
		Box::new(move || {
			Task::future(async move {
				let _keep = pending;
				std::future::pending::<()>().await;
				Msg::Got(1)
			})
			.keyed("preview")
			.untracked()
		}),
		Box::new(|| Task::future(async { Msg::Got(2) }).keyed("preview")),
	]);
	app.dispatch(Msg::Run(0));
	app.pump();
	app.dispatch(Msg::Run(1));
	settle(&mut app);
	assert_eq!(seen(&app), vec![2]);
}

// --- Cancelling --------------------------------------------------------------------------------

#[test]
fn a_handle_aborts_a_running_job_and_nothing_is_delivered() {
	let (open, gate) = mpsc::channel();
	let cancelled = Arc::new(AtomicBool::new(false));
	let seen_by_job = Arc::clone(&cancelled);
	let handle = Arc::new(Mutex::new(None));
	let slot = Arc::clone(&handle);
	let (started_tx, started_rx) = mpsc::channel();
	let mut app = with_plans(vec![Box::new(move || {
		let job = gated(1, gate, seen_by_job);
		let (task, handle) = Task::blocking(move |token| {
			started_tx.send(()).expect("the test listens");
			job(token)
		})
		.with_handle();
		*slot.lock().expect("lock") = Some(handle);
		task
	})]);
	app.dispatch(Msg::Run(0));
	started_rx.recv().expect("the job is running");
	let handle = handle.lock().expect("lock").take().expect("a handle");
	assert!(!handle.is_finished());
	handle.abort();
	assert!(handle.is_finished());
	open.send(()).expect("the job waits");
	settle(&mut app);
	assert!(seen(&app).is_empty());
	assert!(cancelled.load(Ordering::SeqCst));
}

#[test]
fn an_aborted_job_that_is_still_queued_never_runs_and_does_not_hold_the_runtime() {
	let pool = Pool::new("lane", 1);
	let (open, gate) = mpsc::channel();
	let ran = Arc::new(AtomicBool::new(false));
	let flag = Arc::clone(&ran);
	let handle = Arc::new(Mutex::new(None));
	let slot = Arc::clone(&handle);
	let (p1, p2) = (pool.clone(), pool);
	let (started_tx, started_rx) = mpsc::channel();
	let mut app = with_plans(vec![
		Box::new(move || {
			Task::blocking(move |_| {
				started_tx.send(()).expect("the test is listening");
				let _ = gate.recv();
				Msg::Got(1)
			})
			.on(&p1)
		}),
		Box::new(move || {
			let (task, handle) = Task::blocking(move |_| {
				flag.store(true, Ordering::SeqCst);
				Msg::Got(2)
			})
			.on(&p2)
			.with_handle();
			*slot.lock().expect("lock") = Some(handle);
			task
		}),
	]);
	app.dispatch(Msg::Run(0));
	started_rx.recv().expect("the first job holds the thread");
	app.dispatch(Msg::Run(1));
	handle
		.lock()
		.expect("lock")
		.take()
		.expect("a handle")
		.abort();
	open.send(()).expect("the job waits");
	settle(&mut app);
	assert_eq!(seen(&app), vec![1]);
	assert!(
		!ran.load(Ordering::SeqCst),
		"removed from the queue, never run"
	);
}

#[test]
fn abort_on_drop_aborts_when_the_guard_goes() {
	let (open, gate) = mpsc::channel();
	let guard = Arc::new(Mutex::new(None));
	let slot = Arc::clone(&guard);
	let mut app = with_plans(vec![Box::new(move || {
		let (task, handle) =
			Task::blocking(gated(1, gate, Arc::new(AtomicBool::new(false)))).with_handle();
		*slot.lock().expect("lock") = Some(handle.abort_on_drop());
		task
	})]);
	app.dispatch(Msg::Run(0));
	drop(guard.lock().expect("lock").take());
	// The job may have been taken off the queue before it ran; either way it delivers nothing.
	let _ = open.send(());
	settle(&mut app);
	assert!(seen(&app).is_empty());
}

#[test]
fn dropping_a_handle_does_nothing() {
	let mut app = with_plans(vec![Box::new(|| {
		let (task, handle) = Task::blocking(|_| Msg::Got(3)).with_handle();
		drop(handle);
		task
	})]);
	app.dispatch(Msg::Run(0));
	settle(&mut app);
	assert_eq!(seen(&app), vec![3]);
}

#[test]
fn dropping_a_group_aborts_its_tasks_and_abort_all_leaves_it_usable() {
	let group = Arc::new(Mutex::new(Some(TaskGroup::new())));
	let (open, gate) = mpsc::channel::<()>();
	let (g1, g2, g3) = (Arc::clone(&group), Arc::clone(&group), Arc::clone(&group));
	let gate = Arc::new(Mutex::new(Some(gate)));
	let mut app = with_plans(vec![
		Box::new(move || {
			let gate = gate.lock().expect("lock").take().expect("one gate");
			let group = g1.lock().expect("lock");
			Task::blocking(move |_| {
				let _ = gate.recv();
				Msg::Got(1)
			})
			.in_group(group.as_ref().expect("a group"))
		}),
		Box::new(move || {
			let group = g2.lock().expect("lock");
			Task::future(async { Msg::Got(2) }).in_group(group.as_ref().expect("a group"))
		}),
		Box::new(move || {
			let group = g3.lock().expect("lock");
			Task::future(async { Msg::Got(3) }).in_group(group.as_ref().expect("a group"))
		}),
	]);
	app.dispatch(Msg::Run(0));
	app.dispatch(Msg::Run(1));
	group
		.lock()
		.expect("lock")
		.as_ref()
		.expect("a group")
		.abort_all();
	app.dispatch(Msg::Run(2));
	drop(group.lock().expect("lock").take());
	let _ = open.send(());
	settle(&mut app);
	assert!(
		seen(&app).is_empty(),
		"abort_all then the drop took all three"
	);
}

#[test]
fn closing_the_window_cancels_every_task() {
	let (open, gate) = mpsc::channel();
	let (done_tx, done_rx) = mpsc::channel();
	let (started_tx, started_rx) = mpsc::channel();
	let mut app = with_plans(vec![Box::new(move || {
		Task::blocking(move |token| {
			started_tx.send(()).expect("the test listens");
			let _ = gate.recv();
			done_tx
				.send(token.is_cancelled())
				.expect("the test listens");
			Msg::Got(1)
		})
	})]);
	app.dispatch(Msg::Run(0));
	started_rx.recv().expect("the job is running");
	drop(app);
	open.send(()).expect("the job waits");
	assert!(
		done_rx.recv().expect("the job finished"),
		"its token was set"
	);
}

// --- Panics ------------------------------------------------------------------------------------

#[test]
fn a_panic_in_a_poll_is_reported_and_the_rest_carry_on() {
	let mut app = with_plans(vec![
		Box::new(|| {
			Task::future(async {
				if true {
					panic!("the future broke");
				}
				Msg::Got(0)
			})
			.label("breaker")
		}),
		Box::new(|| Task::future(async { Msg::Got(2) })),
	]);
	app.dispatch(Msg::Run(0));
	app.dispatch(Msg::Run(1));
	settle(&mut app);
	assert_eq!(seen(&app), vec![2]);
	let failures = &app.app().failures;
	assert_eq!(failures.len(), 1);
	assert_eq!(failures[0].label, "breaker");
	assert!(failures[0].message.contains("the future broke"));
}

#[test]
fn a_panic_in_a_blocking_job_is_reported_and_its_thread_carries_on() {
	let pool = Pool::new("lane", 1);
	let (p1, p2) = (pool.clone(), pool);
	let mut app = with_plans(vec![
		Box::new(move || {
			Task::blocking(|_| -> Msg { panic!("the job broke") })
				.on(&p1)
				.label("job")
		}),
		Box::new(move || Task::blocking(|_| Msg::Got(9)).on(&p2)),
	]);
	app.dispatch(Msg::Run(0));
	settle(&mut app);
	app.dispatch(Msg::Run(1));
	settle(&mut app);
	assert_eq!(
		seen(&app),
		vec![9],
		"the same single thread ran the second job"
	);
	let failures = &app.app().failures;
	assert_eq!((failures.len(), failures[0].label), (1, "job"));
	assert!(failures[0].message.contains("the job broke"));
}

#[test]
fn a_panic_inside_an_awaited_job_fails_the_awaiting_task() {
	let mut app = with_plans(vec![Box::new(|| {
		Task::future(async {
			let value: u32 = blocking(|_| panic!("deep")).await;
			Msg::Got(value)
		})
		.label("outer")
	})]);
	app.dispatch(Msg::Run(0));
	settle(&mut app);
	assert!(seen(&app).is_empty());
	assert_eq!(app.app().failures[0].label, "outer");
	assert!(app.app().failures[0].message.contains("deep"));
}

// --- Foreign threads and idle accounting -------------------------------------------------------

/// A future another thread completes, as a tokio handle or an `async-channel` receiver would be.
struct Foreign {
	shared: Arc<Mutex<(Option<u32>, Option<Waker>)>>,
}

impl Future for Foreign {
	type Output = u32;

	fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<u32> {
		let mut shared = self.shared.lock().expect("lock");
		match shared.0 {
			Some(value) => Poll::Ready(value),
			None => {
				shared.1 = Some(cx.waker().clone());
				Poll::Pending
			}
		}
	}
}

#[test]
fn a_future_woken_from_a_foreign_thread_is_polled_and_delivered() {
	let shared = Arc::new(Mutex::new((None, None)));
	let future = Foreign {
		shared: Arc::clone(&shared),
	};
	let mut app = with_plans(vec![Box::new(move || {
		Task::future(async move { Msg::Got(future.await) })
	})]);
	app.dispatch(Msg::Run(0));
	app.pump();
	assert!(
		app.is_settled(),
		"a future parked on a waker is waiting, not working"
	);
	let busy = app.proxy().busy();
	let finisher = std::thread::spawn(move || {
		let _busy = busy;
		let waker = {
			let mut shared = shared.lock().expect("lock");
			shared.0 = Some(11);
			shared.1.take()
		};
		waker.expect("the future parked a waker").wake();
	});
	settle(&mut app);
	finisher.join().expect("the thread finishes");
	assert_eq!(seen(&app), vec![11]);
}

#[test]
fn a_busy_guard_holds_the_runtime_unsettled_until_it_is_dropped() {
	let mut app = with_plans(vec![]);
	assert!(app.is_settled());
	let busy = app.proxy().busy();
	assert!(!app.is_settled());
	drop(busy);
	assert!(app.is_settled());
}

#[test]
fn a_job_blocked_in_recv_blocking_is_idle_and_an_item_for_it_is_work() {
	let (tx, rx) = channel::<u32>();
	let (started_tx, started_rx) = mpsc::channel();
	let mut app = with_plans(vec![Box::new(move || {
		Task::blocking(move |_| {
			started_tx.send(()).expect("the test listens");
			Msg::Got(rx.recv_blocking().unwrap_or(0))
		})
	})]);
	app.dispatch(Msg::Run(0));
	started_rx.recv().expect("the job started");
	// The job parks itself: the runtime reads as settled while it waits.
	let deadline = Instant::now() + Duration::from_secs(10);
	while !app.is_settled() {
		let seen = app.activity();
		if app.is_settled() {
			break;
		}
		assert!(
			Instant::now() < deadline,
			"the parked job never counted as idle"
		);
		app.wait_for_activity(seen, Duration::from_secs(1));
	}
	assert!(tx.send(8).is_ok());
	assert!(!app.is_settled(), "the item waiting for the job is work");
	settle(&mut app);
	assert_eq!(seen(&app), vec![8]);
}

#[test]
fn a_bounded_channel_slows_the_producer_and_loses_nothing() {
	let (tx, rx) = bounded::<u32>(2);
	let mut app = with_plans(vec![Box::new(move || {
		Task::blocking_stream(move |emitter, _| {
			while let Some(n) = rx.recv_blocking() {
				emitter.send(Msg::Got(n));
			}
		})
	})]);
	app.dispatch(Msg::Run(0));
	let cancel = AtomicBool::new(false);
	for n in 0..20 {
		assert!(tx.send_blocking(n, &cancel).is_ok());
	}
	drop(tx);
	settle(&mut app);
	assert_eq!(seen(&app), (0..20).collect::<Vec<_>>());
}

#[test]
fn a_send_waiting_for_room_gives_up_when_cancelled_and_after_the_receiver_goes() {
	let (tx, rx) = bounded::<u32>(1);
	assert!(tx.send(1).is_ok());
	let cancel = AtomicBool::new(true);
	assert_eq!(
		tx.send_blocking(2, &cancel),
		Err(lintel_core::exec::Closed(2))
	);
	drop(rx);
	assert!(tx.send(3).is_err());
}

#[test]
fn an_untracked_task_does_not_hold_the_runtime_unsettled() {
	let (tx, rx) = channel::<Msg>();
	let mut app = with_plans(vec![Box::new(move || Task::stream(rx).untracked())]);
	app.dispatch(Msg::Run(0));
	app.pump();
	assert!(app.is_settled());
	assert!(tx.send(Msg::Got(4)).is_ok());
	settle(&mut app);
	assert_eq!(seen(&app), vec![4]);
}

// --- The time slice ----------------------------------------------------------------------------

/// Spins for a millisecond per poll and asks to be polled again, `left` times.
struct Churn {
	left: Arc<AtomicUsize>,
}

impl Future for Churn {
	type Output = Msg;

	fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Msg> {
		let until = Instant::now() + Duration::from_millis(1);
		while Instant::now() < until {
			std::hint::spin_loop();
		}
		if self.left.fetch_sub(1, Ordering::SeqCst) == 1 {
			return Poll::Ready(Msg::Got(1));
		}
		cx.waker().wake_by_ref();
		Poll::Pending
	}
}

#[test]
fn a_pump_gives_the_thread_back_after_its_time_slice_and_wakes_the_loop() {
	let wakes = Arc::new(AtomicUsize::new(0));
	let counter = Arc::clone(&wakes);
	let left = Arc::new(AtomicUsize::new(200));
	let churn = Churn {
		left: Arc::clone(&left),
	};
	let mut app = Runtime::with_waker(
		Model {
			plans: vec![Some(Box::new(move || Task::future(churn)))],
			..Model::default()
		},
		theme(),
		FakeMeasure,
		move || {
			counter.fetch_add(1, Ordering::SeqCst);
		},
	);
	app.set_viewport(Size::new(400.0, 300.0), 1.0);
	app.dispatch(Msg::Run(0));
	let before = wakes.load(Ordering::SeqCst);
	app.pump();
	let polls = 200 - left.load(Ordering::SeqCst);
	assert!(
		polls < 100,
		"one pump polled {polls} times, so the slice cut it short"
	);
	assert!(app.has_work(), "work is left");
	assert!(
		wakes.load(Ordering::SeqCst) > before,
		"and the loop was woken for it"
	);
	settle(&mut app);
	assert_eq!(seen(&app), vec![1]);
}

// --- Start-up ----------------------------------------------------------------------------------

#[test]
fn started_runs_once_after_the_first_appearance_and_width_before_the_first_frame() {
	let mut app = start(Model::default());
	assert_eq!(app.app().calls, vec!["appearance", "width", "started"]);
	app.set_viewport(Size::new(500.0, 300.0), 1.0);
	app.set_viewport(Size::new(500.0, 400.0), 2.0);
	app.frame();
	assert_eq!(
		app.app()
			.calls
			.iter()
			.filter(|call| **call == "started")
			.count(),
		1
	);
}

#[test]
fn started_runs_before_the_first_frame_even_without_a_viewport() {
	let mut app = Runtime::new(Model::default(), theme(), FakeMeasure);
	assert!(app.app().calls.is_empty());
	app.frame();
	assert_eq!(app.app().calls.first(), Some(&"appearance"));
	assert_eq!(app.app().calls.last(), Some(&"started"));
	app.frame();
	assert_eq!(
		app.app()
			.calls
			.iter()
			.filter(|call| **call == "started")
			.count(),
		1
	);
}

#[test]
fn the_width_is_told_even_when_the_window_opens_at_the_default_size() {
	let mut app = Runtime::new(Model::default(), theme(), FakeMeasure);
	app.set_viewport(Size::new(800.0, 600.0), 1.0);
	assert_eq!(app.app().calls, vec!["appearance", "width", "started"]);
}

#[test]
fn a_task_returned_by_started_is_running_when_the_first_frame_is_drawn() {
	let mut app = Runtime::new(
		Model {
			start: Some(Box::new(|| Task::future(async { Msg::Got(6) }))),
			..Model::default()
		},
		theme(),
		FakeMeasure,
	);
	app.set_viewport(Size::new(400.0, 300.0), 1.0);
	assert!(!app.is_settled(), "queued for its first poll");
	app.frame();
	settle(&mut app);
	assert_eq!(seen(&app), vec![6]);
}

// --- What stays -------------------------------------------------------------------------------

#[test]
fn task_spawn_and_the_proxy_keep_their_meaning() {
	let mut app = with_plans(vec![Box::new(|| {
		Task::spawn(|proxy| {
			assert!(proxy.send(Msg::Got(1)));
			assert!(proxy.send(Msg::Got(2)));
		})
	})]);
	app.dispatch(Msg::Run(0));
	let deadline = Instant::now() + Duration::from_secs(10);
	while seen(&app).len() < 2 {
		let activity = app.activity();
		app.pump();
		assert!(Instant::now() < deadline, "the thread never reported");
		if seen(&app).len() < 2 {
			app.wait_for_activity(activity, Duration::from_secs(1));
		}
	}
	assert_eq!(seen(&app), vec![1, 2]);
}

#[test]
fn with_proxy_hands_over_a_proxy_on_the_ui_thread_and_runs_the_message_it_returns() {
	let ui = std::thread::current().id();
	let kept = Arc::new(Mutex::new(None));
	let slot = Arc::clone(&kept);
	let mut app = with_plans(vec![Box::new(move || {
		Task::with_proxy(move |proxy| {
			assert_eq!(std::thread::current().id(), ui, "no thread starts");
			*slot.lock().expect("lock") = Some(proxy);
			Msg::Got(1)
		})
	})]);
	app.dispatch(Msg::Run(0));
	assert_eq!(seen(&app), vec![1], "run in the same flush");
	let proxy = kept.lock().expect("lock").take().expect("a proxy");
	let sender = std::thread::spawn(move || proxy.send(Msg::Got(2)));
	assert!(sender.join().expect("the thread finishes"));
	app.pump();
	assert_eq!(seen(&app), vec![1, 2]);
}

#[test]
fn the_shared_pool_is_between_one_and_four_threads() {
	let threads = Pool::shared().threads();
	assert!((1..=4).contains(&threads), "{threads}");
}

#[test]
fn a_pool_runs_lower_priorities_first_and_equal_ones_in_order() {
	let pool = Pool::new("ordered", 1);
	let (open, gate) = mpsc::channel();
	let (started_tx, started_rx) = mpsc::channel();
	let mut plans: Vec<Plan> = Vec::new();
	let p = pool.clone();
	plans.push(Box::new(move || {
		Task::blocking(move |_| {
			started_tx.send(()).expect("the test listens");
			let _ = gate.recv();
			Msg::Got(0)
		})
		.on(&p)
	}));
	for (value, priority) in [(1_u32, 200_u8), (2, 100), (3, 100), (4, 50)] {
		let p = pool.clone();
		plans.push(Box::new(move || {
			Task::blocking(move |_| Msg::Got(value))
				.on(&p)
				.priority(priority)
		}));
	}
	let mut app = with_plans(plans);
	app.dispatch(Msg::Run(0));
	started_rx.recv().expect("the first job holds the thread");
	for n in 1..=4 {
		app.dispatch(Msg::Run(n));
	}
	open.send(()).expect("the job waits");
	settle(&mut app);
	assert_eq!(seen(&app), vec![0, 4, 2, 3, 1]);
}

#[test]
fn a_message_returned_from_started_is_handled_without_waiting_for_an_event() {
	let runtime = start(Model {
		start: Some(Box::new(|| Task::done(Msg::Got(7)))),
		..Model::default()
	});
	assert_eq!(seen(&runtime), vec![7]);
	assert_eq!(runtime.app().calls, ["appearance", "width", "started"]);
}
