// Idle accounting: what the runtime counts as work, and how a waiter learns it changed.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Idle accounting.
//!
//! A [`Tracker`] belongs to one runtime. Work the runtime cannot see (a thread of the app's own, a
//! blocking job) is counted through [`Busy`] guards and through *sources* (a channel that knows how
//! many guards and queued items it holds). Waiting is not work: a future parked on a waker, a pool
//! job blocked in `recv_blocking` and a producer that holds no guard all count as nothing.
//!
//! The tracker also keeps an epoch that every change bumps, so a test can wait on a condition
//! variable for "something happened" and never sleep.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use super::lock;

/// Something that counts work up and down.
pub(crate) trait Count: Send + Sync {
	fn add(&self);
	fn sub(&self);
}

/// Something that knows how much work it holds, read when the runtime asks whether it is settled.
pub(crate) trait Source: Send + Sync {
	fn busy_count(&self) -> usize;
}

/// The counters and the signal of one runtime.
pub(crate) struct Tracker {
	busy: AtomicUsize,
	/// Moves of a count between the guards and a source that are under way.
	moving: AtomicUsize,
	/// Moves that have finished, so a reader can tell that one happened while it was counting.
	moved: AtomicU64,
	sources: Mutex<Vec<Weak<dyn Source>>>,
	epoch: Mutex<u64>,
	changed: Condvar,
}

impl Tracker {
	pub(crate) fn new() -> Arc<Tracker> {
		Arc::new(Tracker {
			busy: AtomicUsize::new(0),
			moving: AtomicUsize::new(0),
			moved: AtomicU64::new(0),
			sources: Mutex::new(Vec::new()),
			epoch: Mutex::new(0),
			changed: Condvar::new(),
		})
	}

	/// Tells every waiter that something changed.
	pub(crate) fn notify(&self) {
		*lock(&self.epoch) += 1;
		self.changed.notify_all();
	}

	pub(crate) fn epoch(&self) -> u64 {
		*lock(&self.epoch)
	}

	/// Waits until the epoch moves past `seen` or `timeout` passes; whether it moved.
	pub(crate) fn wait_after(&self, seen: u64, timeout: Duration) -> bool {
		let deadline = Instant::now() + timeout;
		let mut epoch = lock(&self.epoch);
		while *epoch == seen {
			let now = Instant::now();
			if now >= deadline {
				return false;
			}
			epoch = self
				.changed
				.wait_timeout(epoch, deadline - now)
				.unwrap_or_else(std::sync::PoisonError::into_inner)
				.0;
		}
		true
	}

	/// Registers a source once; sources that are gone are forgotten.
	pub(crate) fn link(&self, source: Weak<dyn Source>) {
		let mut sources = lock(&self.sources);
		sources.retain(|known| known.strong_count() > 0);
		if !sources.iter().any(|known| known.ptr_eq(&source)) {
			sources.push(source);
		}
	}

	/// Runs `change`, which moves a count between the guards and a source (a job that parks in
	/// `recv_blocking` lowers the guards and raises the channel's parked count; waking does the
	/// reverse). A reader of [`busy_total`](Tracker::busy_total) never counts across a move.
	pub(crate) fn moving<R>(&self, change: impl FnOnce() -> R) -> R {
		self.moving.fetch_add(1, Ordering::SeqCst);
		let result = change();
		self.moved.fetch_add(1, Ordering::SeqCst);
		self.moving.fetch_sub(1, Ordering::SeqCst);
		result
	}

	/// The work counted through guards and sources. The guards and the sources are two reads, so a
	/// count that moves from one to the other between them could be seen in neither; the total is
	/// read again until no move overlapped it.
	pub(crate) fn busy_total(&self) -> usize {
		loop {
			let before = self.moved.load(Ordering::SeqCst);
			if self.moving.load(Ordering::SeqCst) != 0 {
				std::thread::yield_now();
				continue;
			}
			let total = self.busy_once();
			if self.moving.load(Ordering::SeqCst) == 0
				&& self.moved.load(Ordering::SeqCst) == before
			{
				return total;
			}
		}
	}

	fn busy_once(&self) -> usize {
		let guards = self.busy.load(Ordering::SeqCst);
		let sources: Vec<Arc<dyn Source>> = lock(&self.sources)
			.iter()
			.filter_map(Weak::upgrade)
			.collect();
		guards
			+ sources
				.iter()
				.map(|source| source.busy_count())
				.sum::<usize>()
	}
}

impl Count for Tracker {
	fn add(&self) {
		self.busy.fetch_add(1, Ordering::SeqCst);
	}

	fn sub(&self) {
		self.busy.fetch_sub(1, Ordering::SeqCst);
		self.notify();
	}
}

/// Held by a producer Lintel cannot see (a thread of the app's own) while it is working: the
/// runtime is not settled until the guard is dropped.
#[must_use = "the runtime counts the work only while the guard is held"]
pub struct Busy {
	counter: Arc<dyn Count>,
}

impl Busy {
	pub(crate) fn new(counter: Arc<dyn Count>) -> Busy {
		counter.add();
		Busy { counter }
	}
}

impl Drop for Busy {
	fn drop(&mut self) {
		self.counter.sub();
	}
}

impl std::fmt::Debug for Busy {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str("Busy")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A source holding the one job's count (a job parked in `recv_blocking` with an item waiting
	/// for it). The first time it is read, the job wakes first: its count moves to the guards
	/// after the tracker has read them and before the source reports. That is the moment between
	/// the tracker's two reads, made to happen on every run.
	struct Waking {
		tracker: Arc<Tracker>,
		held: AtomicUsize,
		woken: AtomicUsize,
	}

	impl Source for Waking {
		fn busy_count(&self) -> usize {
			if self.woken.fetch_add(1, Ordering::SeqCst) == 0 {
				self.tracker.moving(|| {
					self.tracker.add();
					self.held.fetch_sub(1, Ordering::SeqCst);
				});
			}
			self.held.load(Ordering::SeqCst)
		}
	}

	#[test]
	fn a_count_that_moves_from_a_source_to_the_guards_between_the_reads_is_not_lost() {
		let tracker = Tracker::new();
		let source = Arc::new(Waking {
			tracker: Arc::clone(&tracker),
			held: AtomicUsize::new(1),
			woken: AtomicUsize::new(0),
		});
		tracker.link(Arc::downgrade(&source) as Weak<dyn Source>);
		// The guards read 0, the job moves its count to them, and the source then reports 0. Read
		// once, that is 0 (settled while a job works); the retry sees the job on the guards.
		assert_eq!(tracker.busy_total(), 1);
	}
}
