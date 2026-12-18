// Channels between any threads: the receiver is a stream and also blocks on a pool thread.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Channels between any threads.
//!
//! [`channel`] and [`bounded`] make a [`Sender`] and a [`Receiver`]. The receiver is a
//! [`Stream`](futures_core::Stream), polled by a runtime, and it blocks a pool thread with
//! [`recv_blocking`](Receiver::recv_blocking). A producer thread of the app's own that the runtime
//! cannot see holds a [`Busy`] guard from [`Sender::busy`] while it works, so the runtime is not
//! settled meanwhile.

use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use futures_core::Stream;

use super::tracker::{Busy, Count, Source, Tracker};
use super::{job_tracker, lock};

/// How often a sender waiting for room looks at its cancel flag.
const CANCEL_POLL: Duration = Duration::from_millis(20);

struct State<T> {
	items: VecDeque<T>,
	waker: Option<Waker>,
	senders: usize,
	receiver_alive: bool,
	/// Pool jobs parked in `recv_blocking`, which count as idle while they wait.
	parked: usize,
}

struct Chan<T> {
	state: Mutex<State<T>>,
	changed: Condvar,
	capacity: Option<usize>,
	busy: AtomicUsize,
	tracker: Mutex<Option<Arc<Tracker>>>,
}

impl<T: Send + 'static> Source for Chan<T> {
	/// Guards held by producers, and an item waiting for a consumer that is parked (the consumer
	/// has not yet counted itself as working again).
	fn busy_count(&self) -> usize {
		let waiting = {
			let state = lock(&self.state);
			usize::from(state.parked > 0 && !state.items.is_empty())
		};
		self.busy.load(Ordering::SeqCst) + waiting
	}
}

impl<T: Send + 'static> Count for Chan<T> {
	fn add(&self) {
		self.busy.fetch_add(1, Ordering::SeqCst);
	}

	fn sub(&self) {
		self.busy.fetch_sub(1, Ordering::SeqCst);
		self.notify_tracker();
	}
}

impl<T> Chan<T> {
	fn notify_tracker(&self) {
		if let Some(tracker) = lock(&self.tracker).as_ref() {
			tracker.notify();
		}
	}
}

/// A channel with no limit: `send` never waits.
pub fn channel<T: Send + 'static>() -> (Sender<T>, Receiver<T>) {
	make(None)
}

/// A channel that holds at most `capacity` items (at least one): a producer waits for room.
pub fn bounded<T: Send + 'static>(capacity: usize) -> (Sender<T>, Receiver<T>) {
	make(Some(capacity.max(1)))
}

fn make<T: Send + 'static>(capacity: Option<usize>) -> (Sender<T>, Receiver<T>) {
	let chan = Arc::new(Chan {
		state: Mutex::new(State {
			items: VecDeque::new(),
			waker: None,
			senders: 1,
			receiver_alive: true,
			parked: 0,
		}),
		changed: Condvar::new(),
		capacity,
		busy: AtomicUsize::new(0),
		tracker: Mutex::new(None),
	});
	(
		Sender {
			chan: Arc::clone(&chan),
		},
		Receiver {
			chan,
			linked: false,
		},
	)
}

/// What a send gives back when nobody will read it: the value.
#[derive(Debug, PartialEq, Eq)]
pub struct Closed<T>(pub T);

/// The sending end of a channel. Clone it to send from more than one thread.
pub struct Sender<T> {
	chan: Arc<Chan<T>>,
}

impl<T: Send + 'static> Sender<T> {
	/// Sends `value`. Never blocks on an unbounded channel; on a bounded one it waits for room.
	/// Fails when the receiver is gone.
	///
	/// # Errors
	///
	/// [`Closed`] with the value, when the receiver was dropped.
	pub fn send(&self, value: T) -> Result<(), Closed<T>> {
		self.send_blocking(value, &AtomicBool::new(false))
	}

	/// As [`send`](Sender::send), but a bounded channel's wait for room ends when `cancel` is set.
	///
	/// # Errors
	///
	/// [`Closed`] with the value, when the receiver was dropped or `cancel` was set while waiting.
	pub fn send_blocking(&self, value: T, cancel: &AtomicBool) -> Result<(), Closed<T>> {
		let mut state = lock(&self.chan.state);
		loop {
			if !state.receiver_alive {
				return Err(Closed(value));
			}
			if self
				.chan
				.capacity
				.is_none_or(|capacity| state.items.len() < capacity)
			{
				break;
			}
			if cancel.load(Ordering::SeqCst) {
				return Err(Closed(value));
			}
			state = self
				.chan
				.changed
				.wait_timeout(state, CANCEL_POLL)
				.unwrap_or_else(std::sync::PoisonError::into_inner)
				.0;
		}
		state.items.push_back(value);
		let waker = state.waker.take();
		drop(state);
		self.chan.changed.notify_all();
		if let Some(waker) = waker {
			waker.wake();
		}
		Ok(())
	}

	/// A guard to hold while a producer Lintel cannot see is working: the runtime that reads the
	/// receiver is not settled until it is dropped.
	pub fn busy(&self) -> Busy {
		Busy::new(Arc::clone(&self.chan) as Arc<dyn Count>)
	}
}

impl<T> Clone for Sender<T> {
	fn clone(&self) -> Self {
		lock(&self.chan.state).senders += 1;
		Sender {
			chan: Arc::clone(&self.chan),
		}
	}
}

impl<T> Drop for Sender<T> {
	fn drop(&mut self) {
		let waker = {
			let mut state = lock(&self.chan.state);
			state.senders -= 1;
			if state.senders == 0 {
				state.waker.take()
			} else {
				None
			}
		};
		self.chan.changed.notify_all();
		if let Some(waker) = waker {
			waker.wake();
		}
	}
}

impl<T> std::fmt::Debug for Sender<T> {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str("Sender")
	}
}

/// The receiving end of a channel: a [`Stream`] for a task, and [`recv_blocking`](Receiver::recv_blocking)
/// for a pool job.
pub struct Receiver<T> {
	chan: Arc<Chan<T>>,
	linked: bool,
}

impl<T: Send + 'static> Receiver<T> {
	/// The next value, waiting for one; `None` once every sender is gone and the channel is empty.
	/// For a pool job. While it waits the job counts as idle, and an item sent to it counts as work
	/// until it wakes.
	pub fn recv_blocking(&self) -> Option<T> {
		let mut state = lock(&self.chan.state);
		if let Some(value) = state.items.pop_front() {
			drop(state);
			self.chan.changed.notify_all();
			return Some(value);
		}
		if state.senders == 0 {
			return None;
		}
		let tracker = job_tracker();
		if let Some(tracker) = &tracker {
			*lock(&self.chan.tracker) = Some(Arc::clone(tracker));
			tracker.link(Arc::downgrade(&self.chan) as Weak<dyn Source>);
			tracker.moving(|| {
				state.parked += 1;
				tracker.sub();
			});
		}
		let value = loop {
			state = self
				.chan
				.changed
				.wait(state)
				.unwrap_or_else(std::sync::PoisonError::into_inner);
			if let Some(value) = state.items.pop_front() {
				break Some(value);
			}
			if state.senders == 0 {
				break None;
			}
		};
		if let Some(tracker) = &tracker {
			// Count the job as working again before the item stops counting as waiting.
			tracker.moving(|| {
				tracker.add();
				state.parked -= 1;
			});
		}
		drop(state);
		self.chan.changed.notify_all();
		value
	}
}

impl<T: Send + 'static> Stream for Receiver<T> {
	type Item = T;

	fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<T>> {
		let this = self.get_mut();
		if !this.linked
			&& let Some(tracker) = super::context_tracker()
		{
			tracker.link(Arc::downgrade(&this.chan) as Weak<dyn Source>);
			*lock(&this.chan.tracker) = Some(tracker);
			this.linked = true;
		}
		let mut state = lock(&this.chan.state);
		if let Some(value) = state.items.pop_front() {
			drop(state);
			this.chan.changed.notify_all();
			return Poll::Ready(Some(value));
		}
		if state.senders == 0 {
			return Poll::Ready(None);
		}
		state.waker = Some(cx.waker().clone());
		Poll::Pending
	}
}

impl<T> Drop for Receiver<T> {
	fn drop(&mut self) {
		let items = {
			let mut state = lock(&self.chan.state);
			state.receiver_alive = false;
			state.waker = None;
			std::mem::take(&mut state.items)
		};
		self.chan.changed.notify_all();
		drop(items);
	}
}

impl<T> std::fmt::Debug for Receiver<T> {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str("Receiver")
	}
}
