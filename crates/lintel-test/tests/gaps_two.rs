// Tests of the second round of gaps found while building Platen: tasks, harness and menus.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `Task::blocking_maybe`, `Task::every`, `Task::cancel`, `Task::reprioritise` and
//! `TaskHandle::set_priority` (UIK-436 to UIK-439), and the harness's `queue`, `dispatch_burst`,
//! `with_app` and announcement reads (UIK-440 to UIK-442). No test sleeps: time is virtual, and
//! the pool jobs that must be ordered run inline.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::exec::{Pool, TaskHandle};
use lintel_core::layout::column;
use lintel_core::task::{Command, Politeness, Task};
use lintel_i18n::{UiText, msg, t};
use lintel_test::{Announced, Harness};

#[derive(Debug)]
enum Msg {
	Run(usize),
	Got(u32),
	Say(u32),
}

type Plan = Box<dyn FnOnce() -> Task<Msg>>;

#[derive(Default)]
struct Model {
	seen: Vec<u32>,
	plans: Vec<Option<Plan>>,
	/// What `with_app` can set and the view shows.
	note: String,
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
			Msg::Say(n) => Task::command(Command::announce(say(n))),
		}
	}

	fn view(&self) -> Element<Msg> {
		column([lintel_core::reference::Label::new(data(self.note.clone())).into()])
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

fn data(text: String) -> UiText {
	UiText::data(text) // check-i18n: allow
}

fn say(n: u32) -> UiText {
	data(format!("Editing Item {n}"))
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

fn inline(plans: Vec<Plan>) -> Harness<Model> {
	Harness::builder().inline_blocking().build(Model {
		plans: plans.into_iter().map(Some).collect(),
		..Model::default()
	})
}

// --- G-PLT-35a: a blocking job that delivers nothing ---------------------------------------------

#[test]
fn a_blocking_maybe_job_delivers_its_message_or_nothing() {
	let mut ui = with(vec![
		Box::new(|| Task::blocking_maybe(|_| Some(Msg::Got(1)))),
		Box::new(|| Task::blocking_maybe(|_| None)),
	]);
	ui.dispatch(Msg::Run(0))
		.dispatch(Msg::Run(1))
		.run_until_idle();
	assert_eq!(ui.app().seen, vec![1]);
	assert!(ui.runtime().is_settled());
}

#[test]
fn a_cancelled_blocking_maybe_job_returns_nothing_without_inventing_a_message() {
	let (started_tx, started_rx) = mpsc::channel();
	let (open, gate) = mpsc::channel::<()>();
	let handle = Arc::new(Mutex::new(None::<TaskHandle>));
	let keep = Arc::clone(&handle);
	let mut ui = with(vec![Box::new(move || {
		let (task, handle) = Task::blocking_maybe(move |token| {
			started_tx.send(()).expect("the test listens");
			let _ = gate.recv();
			(!token.is_cancelled()).then_some(Msg::Got(9))
		})
		.with_handle();
		*keep.lock().expect("lock") = Some(handle);
		task
	})]);
	ui.dispatch(Msg::Run(0));
	started_rx.recv().expect("the job is running");
	handle
		.lock()
		.expect("lock")
		.as_ref()
		.expect("handle")
		.abort();
	open.send(()).expect("the job waits");
	ui.run_until_idle();
	assert!(ui.app().seen.is_empty());
	assert!(ui.runtime().is_settled());
}

#[test]
fn blocking_still_always_delivers() {
	let mut ui = with(vec![Box::new(|| Task::blocking(|_| Msg::Got(5)))]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	assert_eq!(ui.app().seen, vec![5]);
}

// --- G-PLT-35c: a repeating timer ----------------------------------------------------------------

fn counter() -> impl FnMut() -> Msg + Send + 'static {
	let mut n = 0;
	move || {
		n += 1;
		Msg::Got(n)
	}
}

#[test]
fn every_ticks_each_period_and_skips_missed_ticks() {
	let mut ui = with(vec![Box::new(|| Task::every(ms(100), counter()))]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	assert!(ui.app().seen.is_empty());
	ui.advance(99);
	assert!(ui.app().seen.is_empty(), "1 ms short of the first tick");
	ui.advance(1);
	assert_eq!(ui.app().seen, vec![1]);
	ui.advance(100);
	assert_eq!(ui.app().seen, vec![1, 2]);
	// A jump over two ticks delivers one: missed ticks are skipped, not bunched.
	ui.advance(250);
	assert_eq!(ui.app().seen, vec![1, 2, 3]);
	assert_eq!(ui.next_deadline(), Some(ms(500)));
}

#[test]
fn a_repeating_timer_waiting_for_its_tick_is_not_work() {
	let mut ui = with(vec![Box::new(|| Task::every(ms(100), counter()))]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	assert!(ui.runtime().is_settled(), "settled between ticks");
	ui.advance(100);
	assert!(ui.runtime().is_settled(), "and again after one");
}

#[test]
fn a_keyed_repeating_timer_is_replaced_by_a_later_one_and_cancelled_by_key() {
	let mut ui = with(vec![
		Box::new(|| Task::every(ms(100), || Msg::Got(1)).keyed("tick")),
		Box::new(|| Task::every(ms(50), || Msg::Got(2)).keyed("tick")),
		Box::new(|| Task::cancel("tick")),
	]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	ui.advance(100);
	assert_eq!(ui.app().seen, vec![1]);
	ui.dispatch(Msg::Run(1)).run_until_idle();
	ui.advance(50);
	assert_eq!(ui.app().seen, vec![1, 2], "the first timer is gone");
	ui.dispatch(Msg::Run(2)).run_until_idle();
	ui.advance(1000);
	assert_eq!(ui.app().seen, vec![1, 2], "cancelled by its key");
	assert_eq!(ui.next_deadline(), None);
}

#[test]
fn a_repeating_timer_stops_with_its_handle() {
	let handle = Arc::new(Mutex::new(None::<TaskHandle>));
	let keep = Arc::clone(&handle);
	let mut ui = with(vec![Box::new(move || {
		let (task, handle) = Task::every(ms(10), || Msg::Got(1)).with_handle();
		*keep.lock().expect("lock") = Some(handle);
		task
	})]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	ui.advance(10);
	assert_eq!(ui.app().seen, vec![1]);
	handle
		.lock()
		.expect("lock")
		.as_ref()
		.expect("handle")
		.abort();
	ui.advance(100);
	assert_eq!(ui.app().seen, vec![1]);
}

#[test]
#[should_panic(expected = "period must not be zero")]
fn a_repeating_timer_needs_a_period() {
	let _ = Task::every(Duration::ZERO, || Msg::Got(1));
}

#[test]
fn cancelling_an_unknown_key_does_nothing() {
	let mut ui = with(vec![Box::new(|| Task::cancel("nothing"))]);
	ui.dispatch(Msg::Run(0)).run_until_idle();
	assert!(ui.runtime().is_settled());
}

// --- G-PLT-35d: re-ranking a queued job ----------------------------------------------------------

/// A blocking job on a pool that never starts a thread, so the harness runs it inline in queue
/// order.
fn queued(pool: &Pool, value: u32, key: &'static str, priority: u8) -> Plan {
	let pool = pool.clone();
	Box::new(move || {
		Task::blocking(move |_| Msg::Got(value))
			.on(&pool)
			.priority(priority)
			.keyed(key)
	})
}

#[test]
fn a_queued_keyed_job_can_be_moved_up_and_down() {
	let pool = Pool::new("never-started", 4);
	let mut ui = inline(vec![
		queued(&pool, 1, "a", 200),
		queued(&pool, 2, "b", 100),
		queued(&pool, 3, "c", 150),
		Box::new(|| Task::reprioritise("a", 10)),
		Box::new(|| Task::reprioritise("b", 250)),
	]);
	for n in 0..5 {
		ui.dispatch(Msg::Run(n));
	}
	ui.run_until_idle();
	// a (10), c (150), b (250).
	assert_eq!(ui.app().seen, vec![1, 3, 2]);
}

#[test]
fn a_moved_job_keeps_its_place_by_arrival_among_equals() {
	let pool = Pool::new("never-started", 4);
	let mut ui = inline(vec![
		queued(&pool, 1, "a", 100),
		queued(&pool, 2, "b", 100),
		queued(&pool, 3, "c", 200),
		Box::new(|| Task::reprioritise("c", 100)),
	]);
	for n in 0..4 {
		ui.dispatch(Msg::Run(n));
	}
	ui.run_until_idle();
	assert_eq!(ui.app().seen, vec![1, 2, 3]);
}

#[test]
fn a_started_job_a_finished_one_and_an_unknown_key_are_left_alone() {
	let pool = Pool::new("never-started", 4);
	let handle = Arc::new(Mutex::new(None::<TaskHandle>));
	let keep = Arc::clone(&handle);
	let mut ui = inline(vec![
		Box::new({
			let pool = pool.clone();
			move || {
				let (task, handle) = Task::blocking(|_| Msg::Got(1)).on(&pool).with_handle();
				*keep.lock().expect("lock") = Some(handle);
				task
			}
		}),
		Box::new(|| Task::reprioritise("nobody", 1)),
	]);
	ui.dispatch(Msg::Run(0));
	let handle = handle.lock().expect("lock").clone().expect("handle");
	assert!(handle.set_priority(5), "queued: it moves");
	ui.run_until_idle();
	assert_eq!(ui.app().seen, vec![1]);
	assert!(!handle.set_priority(1), "finished: nothing to move");
	ui.dispatch(Msg::Run(1)).run_until_idle();
	assert!(ui.runtime().is_settled());
}

// --- G-PLT-35b: a queued burst -------------------------------------------------------------------

#[test]
fn a_queued_burst_runs_as_one_batch_and_one_rebuild() {
	let mut ui = with(vec![]);
	let before = ui.runtime().stats();
	ui.queue(Msg::Got(1)).queue(Msg::Got(2)).queue(Msg::Got(3));
	assert!(ui.app().seen.is_empty(), "queued, not run");
	ui.deliver_queued();
	assert_eq!(ui.app().seen, vec![1, 2, 3]);
	let batch = ui.runtime().stats();
	assert_eq!(batch.updates - before.updates, 3);

	// The same three through `dispatch` rebuild the view after each.
	ui.dispatch(Msg::Got(4))
		.dispatch(Msg::Got(5))
		.dispatch(Msg::Got(6));
	let each = ui.runtime().stats();
	assert_eq!(each.rebuilds - batch.rebuilds, 3);
	assert!(
		batch.rebuilds - before.rebuilds < 3,
		"the burst did not rebuild per message"
	);
}

#[test]
fn a_queued_burst_is_ahead_of_what_the_same_pump_polls() {
	let mut ui = with(vec![Box::new(|| Task::future(async { Msg::Got(1) }))]);
	ui.dispatch(Msg::Run(0));
	// The future has not been polled. One pump polls it and then runs everything pending, and the
	// queued messages were pending first, so they run ahead of its result, as a message already
	// waiting does in a window.
	ui.queue(Msg::Got(2)).queue(Msg::Got(3)).deliver_queued();
	assert_eq!(ui.app().seen, vec![2, 3, 1]);
}

#[test]
fn dispatch_burst_queues_and_delivers() {
	let mut ui = with(vec![]);
	ui.dispatch_burst([Msg::Got(1), Msg::Got(2)]);
	assert_eq!(ui.app().seen, vec![1, 2]);
}

#[test]
fn a_burst_of_keyed_jobs_starts_only_the_last_one() {
	let pool = Pool::new("never-started", 4);
	let ran = Arc::new(Mutex::new(Vec::new()));
	let mut list: Vec<Plan> = Vec::new();
	for value in 1..=5_u32 {
		let pool = pool.clone();
		let ran = Arc::clone(&ran);
		list.push(Box::new(move || {
			Task::blocking(move |_| {
				ran.lock().expect("lock").push(value);
				Msg::Got(value)
			})
			.on(&pool)
			.keyed("render")
		}));
	}
	let mut ui = inline(list);
	ui.dispatch_burst((0..5).map(Msg::Run));
	ui.run_until_idle();
	assert_eq!(ui.app().seen, vec![5]);
	assert_eq!(*ran.lock().expect("lock"), vec![5], "four never ran");
}

// --- G-PLT-34a: state no message reaches ----------------------------------------------------------

#[test]
fn with_app_changes_the_model_and_the_view_follows() {
	let mut ui = with(vec![]);
	let before = ui.runtime().stats().rebuilds;
	let out = ui.with_app(|app| {
		app.note = "Set by the test".to_string();
		app.seen.push(7);
		app.seen.len()
	});
	assert_eq!(out, 1);
	assert_eq!(ui.app().seen, vec![7]);
	assert!(ui.a11y_text().contains("Set by the test"));
	assert!(ui.runtime().stats().rebuilds > before);
}

// --- Announcements --------------------------------------------------------------------------------

#[test]
fn a_tree_read_shows_the_newest_announcement_and_the_whole_list_can_be_read() {
	let mut ui = with(vec![]);
	ui.dispatch(Msg::Say(1)).dispatch(Msg::Say(2));
	let all = ui.drain_announcements();
	assert_eq!(
		all,
		vec![
			Announced {
				text: "Editing Item 1".to_string(),
				politeness: Politeness::Polite
			},
			Announced {
				text: "Editing Item 2".to_string(),
				politeness: Politeness::Polite
			},
		]
	);
	let tree = ui.a11y_text();
	assert!(tree.contains("Editing Item 2"), "{tree}");
	assert!(!tree.contains("Editing Item 1"), "{tree}");
	assert!(ui.drain_announcements().is_empty(), "taken once");
}

#[test]
fn the_newest_announcement_is_per_politeness() {
	let mut ui = with(vec![]);
	ui.dispatch(Msg::Say(1)).dispatch(Msg::Say(2));
	ui.runtime().announce_with("Broken", Politeness::Assertive);
	ui.dispatch(Msg::Say(3));
	assert_eq!(
		ui.newest_announcement(Politeness::Polite).as_deref(),
		Some("Editing Item 3")
	);
	assert_eq!(ui.newest_announcement(Politeness::Assertive), None, "taken");
	ui.runtime().announce_with("Broken", Politeness::Assertive);
	ui.runtime().announce_with("Worse", Politeness::Assertive);
	assert_eq!(
		ui.newest_announcement(Politeness::Assertive).as_deref(),
		Some("Worse")
	);
}

#[test]
fn the_runtime_still_gives_a_reader_one_announcement_per_update() {
	let mut ui = with(vec![]);
	ui.dispatch(Msg::Say(1)).dispatch(Msg::Say(2));
	let first = lintel_core::a11y::dump(&ui.runtime().accessibility());
	assert!(first.contains("Editing Item 1"), "{first}");
	let second = lintel_core::a11y::dump(&ui.runtime().accessibility());
	assert!(second.contains("Editing Item 2"), "{second}");
}

// --- G-PLT-37b: toasts above a laid-out element --------------------------------------------------

mod above {
	use lintel_core::app::App;
	use lintel_core::element::Element;
	use lintel_core::layout::{Dim, column};
	use lintel_core::task::Task;
	use lintel_i18n::{UiText, msg, t};
	use lintel_test::Harness;
	use lintel_widgets::button::Button;
	use lintel_widgets::toast::{Toast, ToastId, ToastQueue, ToastTone, toast_above};

	#[derive(Clone, Debug)]
	pub enum Msg {
		Dismiss(ToastId),
		Taller,
	}

	pub struct Page {
		pub queue: ToastQueue<Msg>,
		pub footer: f32,
	}

	impl App for Page {
		type Msg = Msg;

		fn update(&mut self, message: Msg) -> Task<Msg> {
			match message {
				Msg::Dismiss(id) => {
					self.queue.dismiss(id);
				}
				Msg::Taller => self.footer += 36.0,
			}
			Task::none()
		}

		fn view(&self) -> Element<Msg> {
			let footer = column([Button::new(UiText::data("Footer row")).into()]) // check-i18n: allow
				.height(Dim::Px(self.footer));
			column([
				column([]).grow(1.0),
				toast_above(footer, &self.queue, Msg::Dismiss),
			])
		}

		fn title(&self) -> UiText {
			t(msg::FORMS_TITLE)
		}
	}

	pub fn page(footer: f32, toast: bool) -> Harness<Page> {
		page_in(footer, toast, "en-CA")
	}

	pub fn page_in(footer: f32, toast: bool, locale: &str) -> Harness<Page> {
		let mut queue = ToastQueue::new();
		if toast {
			queue.push(Toast::new(
				ToastTone::Info,
				UiText::data("Saved"), // check-i18n: allow
			));
		}
		let mut ui = Harness::builder()
			.size(360.0, 220.0)
			.locale(locale)
			.build(Page { queue, footer });
		ui.describe();
		ui
	}
}

#[test]
fn toasts_float_above_the_element_they_are_given_and_follow_its_height() {
	let mut ui = above::page(44.0, true);
	let footer = ui.rect_named("Footer row");
	let toast = ui.rect_named("Dismiss");
	assert!(
		// The button is inside the card's 8 px padding, and the card is 8 px above the footer.
		(footer.y0 - toast.y1 - 16.0).abs() < 0.5,
		"toast {toast:?} should sit just above the footer {footer:?}"
	);
	ui.assert_png("widgets/toast-above", 1.0);

	// A taller footer lifts the toast with it; the app guessed nothing.
	ui.dispatch(above::Msg::Taller);
	ui.describe();
	let taller = ui.rect_named("Footer row");
	let lifted = ui.rect_named("Dismiss");
	assert!(
		(footer.y0 - taller.y0 - 36.0).abs() < 0.5,
		"{footer:?} {taller:?}"
	);
	assert!(
		(toast.y0 - lifted.y0 - 36.0).abs() < 0.5,
		"{toast:?} {lifted:?}"
	);

	// With the toast gone the footer is as it was.
	ui.click_named("Dismiss");
	assert!(!ui.names().iter().any(|name| name == "Dismiss"));
}

#[test]
fn toasts_above_an_element_sit_at_its_end_edge_in_both_directions() {
	let mut ltr = above::page(44.0, true);
	let right = ltr.rect_named("Dismiss");
	let mut rtl = above::page_in(44.0, true, "ar-XB");
	let left = rtl.rect_named("\u{202b}Dismiss\u{202c}");
	assert!(
		right.x0 > 180.0,
		"left to right: at the right edge, {right:?}"
	);
	assert!(left.x1 < 180.0, "right to left: at the left edge, {left:?}");
}

#[test]
fn no_toast_leaves_the_target_as_it_was() {
	let mut plain = above::page(44.0, false);
	let names = plain.names();
	assert!(!names.iter().any(|name| name == "Dismiss"), "{names:?}");
}
