// Timers on the runtime's clock: sleep, interval and the deadline heap behind them.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Timers.
//!
//! A runtime keeps one clock, the one its animations read ([`Runtime::advance`]). In a window the
//! shell sets it from its monotonic clock before every pump; in the test harness it moves only when
//! the test says so, which is what makes a 150 ms settle timer testable without a sleep. [`sleep`],
//! [`interval`] and [`Task::after`](crate::task::Task::after) read that clock, so none of them
//! start a thread.
//!
//! Timers wait in a map ordered by deadline. [`Runtime::next_deadline`] tells the shell when to
//! wake; with no timer the loop waits as it always did. A timer that is not due is waiting, not
//! work, so it does not hold the runtime unsettled; a timer that is due wakes its task, which then
//! counts as ready work until it has been polled.
//!
//! [`Runtime::advance`]: crate::runtime::Runtime::advance
//! [`Runtime::next_deadline`]: crate::runtime::Runtime::next_deadline

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use futures_core::Stream;

use super::{ambient, lock};

/// The clock of one runtime and the timers waiting on it.
pub(crate) struct Timers {
	state: Mutex<State>,
}

struct State {
	now: Duration,
	next_id: u64,
	waiting: BTreeMap<(Duration, u64), Waker>,
}

impl Timers {
	pub(crate) fn new() -> Arc<Timers> {
		Arc::new(Timers {
			state: Mutex::new(State {
				now: Duration::ZERO,
				next_id: 0,
				waiting: BTreeMap::new(),
			}),
		})
	}

	/// The time on the runtime's clock.
	pub(crate) fn now(&self) -> Duration {
		lock(&self.state).now
	}

	/// Moves the clock on (an earlier time is ignored) and wakes every timer that is due.
	pub(crate) fn set_now(&self, now: Duration) {
		let due = {
			let mut state = lock(&self.state);
			if now <= state.now {
				return;
			}
			state.now = now;
			let later = state
				.waiting
				.split_off(&(now.saturating_add(Duration::from_nanos(1)), 0));
			std::mem::replace(&mut state.waiting, later)
		};
		// Woken outside the lock: a waker calls back into the runtime.
		for waker in due.into_values() {
			waker.wake();
		}
	}

	/// The earliest deadline still waiting, on the runtime's clock.
	pub(crate) fn next_deadline(&self) -> Option<Duration> {
		lock(&self.state)
			.waiting
			.keys()
			.next()
			.map(|(deadline, _)| *deadline)
	}

	fn insert(&self, deadline: Duration, waker: &Waker) -> u64 {
		let mut state = lock(&self.state);
		let id = state.next_id;
		state.next_id += 1;
		state.waiting.insert((deadline, id), waker.clone());
		id
	}

	fn refresh(&self, key: (Duration, u64), waker: &Waker) {
		if let Some(held) = lock(&self.state).waiting.get_mut(&key)
			&& !held.will_wake(waker)
		{
			*held = waker.clone();
		}
	}

	fn cancel(&self, key: (Duration, u64)) {
		lock(&self.state).waiting.remove(&key);
	}
}

/// A timer's place in the map, taken out again when the timer is dropped or moved.
#[derive(Default)]
struct Entry {
	held: Option<(Arc<Timers>, (Duration, u64))>,
}

impl Entry {
	/// Waits for `deadline`, telling `waker` when it comes.
	fn arm(&mut self, timers: &Arc<Timers>, deadline: Duration, waker: &Waker) {
		if let Some((held, key)) = &self.held
			&& Arc::ptr_eq(held, timers)
			&& key.0 == deadline
		{
			timers.refresh(*key, waker);
			return;
		}
		self.disarm();
		let id = timers.insert(deadline, waker);
		self.held = Some((Arc::clone(timers), (deadline, id)));
	}

	fn disarm(&mut self) {
		if let Some((timers, key)) = self.held.take() {
			timers.cancel(key);
		}
	}
}

impl Drop for Entry {
	fn drop(&mut self) {
		self.disarm();
	}
}

/// The timers of the runtime polling the current task. Polled anywhere else it panics in a debug
/// build; in a release build the timer is treated as already due, so nothing hangs.
fn clock() -> Option<Arc<Timers>> {
	let timers = ambient().map(|ambient| ambient.timers);
	debug_assert!(
		timers.is_some(),
		"sleep and interval read the clock of the runtime that polls them; poll them in a task"
	);
	timers
}

// --- Sleep -----------------------------------------------------------------------------------

/// Resolves after a delay on the runtime's clock. See [`sleep`].
#[must_use = "a sleep does nothing unless it is awaited"]
pub struct Sleep {
	/// The delay until the first poll, then the deadline it fixed.
	wait: Wait,
	entry: Entry,
}

#[derive(Clone, Copy)]
enum Wait {
	After(Duration),
	Until(Duration),
}

impl Sleep {
	/// A sleep to a deadline already known on the runtime's clock.
	pub(crate) fn until(deadline: Duration) -> Sleep {
		Sleep {
			wait: Wait::Until(deadline),
			entry: Entry::default(),
		}
	}
}

/// Resolves after `delay` on the clock of the runtime polling it, counted from the first poll.
/// A zero delay is ready at once. Dropping the sleep cancels it.
///
/// # Panics
///
/// In a debug build, when polled outside a task of a runtime.
pub fn sleep(delay: Duration) -> Sleep {
	Sleep {
		wait: Wait::After(delay),
		entry: Entry::default(),
	}
}

impl Future for Sleep {
	type Output = ();

	fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
		let this = &mut *self;
		let Some(timers) = clock() else {
			return Poll::Ready(());
		};
		let now = timers.now();
		let deadline = match this.wait {
			Wait::After(delay) => {
				let deadline = now.saturating_add(delay);
				this.wait = Wait::Until(deadline);
				deadline
			}
			Wait::Until(deadline) => deadline,
		};
		if now >= deadline {
			this.entry.disarm();
			return Poll::Ready(());
		}
		this.entry.arm(&timers, deadline, cx.waker());
		Poll::Pending
	}
}

impl std::fmt::Debug for Sleep {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str("Sleep")
	}
}

// --- Interval --------------------------------------------------------------------------------

/// Yields every period on the runtime's clock. See [`interval`].
#[must_use = "an interval does nothing unless it is polled"]
pub struct Interval {
	period: Duration,
	/// The next tick; fixed by the first poll.
	next: Option<Duration>,
	entry: Entry,
}

/// Yields every `period` on the clock of the runtime polling it, the first tick one period after
/// the first poll. A tick that was missed (the clock jumped, or the app was busy) is skipped, not
/// bunched: the next one is the first multiple of the period still ahead. As a
/// [`Stream`](futures_core::Stream) it never ends.
///
/// # Panics
///
/// When `period` is zero, and in a debug build when polled outside a task of a runtime.
pub fn interval(period: Duration) -> Interval {
	assert!(!period.is_zero(), "an interval's period must not be zero");
	Interval {
		period,
		next: None,
		entry: Entry::default(),
	}
}

impl Interval {
	/// The period between ticks.
	pub fn period(&self) -> Duration {
		self.period
	}

	/// Resolves at the next tick.
	pub fn tick(&mut self) -> impl Future<Output = ()> + '_ {
		std::future::poll_fn(|cx| self.poll_tick(cx))
	}

	/// Polls for the next tick.
	pub fn poll_tick(&mut self, cx: &mut Context<'_>) -> Poll<()> {
		let Some(timers) = clock() else {
			return Poll::Ready(());
		};
		let now = timers.now();
		let next = *self
			.next
			.get_or_insert_with(|| now.saturating_add(self.period));
		if now < next {
			self.entry.arm(&timers, next, cx.waker());
			return Poll::Pending;
		}
		// Due: the next tick is the first one ahead of now.
		let behind = (now - next).as_nanos() / self.period.as_nanos() + 1;
		let skip = u32::try_from(behind).unwrap_or(u32::MAX);
		self.next = Some(next.saturating_add(self.period.saturating_mul(skip)));
		self.entry.disarm();
		Poll::Ready(())
	}
}

impl Stream for Interval {
	type Item = ();

	fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<()>> {
		self.poll_tick(cx).map(Some)
	}
}

/// An [`Interval`] that makes a message each tick: what [`Task::every`](crate::task::Task::every)
/// polls.
pub(crate) struct Every<Msg> {
	interval: Interval,
	make: Box<dyn FnMut() -> Msg + Send>,
}

impl<Msg> Every<Msg> {
	pub(crate) fn new(period: Duration, make: Box<dyn FnMut() -> Msg + Send>) -> Every<Msg> {
		Every {
			interval: interval(period),
			make,
		}
	}
}

impl<Msg> Stream for Every<Msg> {
	type Item = Msg;

	fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Msg>> {
		let this = self.get_mut();
		this.interval.poll_tick(cx).map(|()| Some((this.make)()))
	}
}

impl std::fmt::Debug for Interval {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Interval")
			.field("period", &self.period)
			.finish()
	}
}
