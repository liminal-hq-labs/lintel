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

use std::sync::atomic::{AtomicUsize, Ordering};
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
	sources: Mutex<Vec<Weak<dyn Source>>>,
	epoch: Mutex<u64>,
	changed: Condvar,
}

impl Tracker {
	pub(crate) fn new() -> Arc<Tracker> {
		Arc::new(Tracker {
			busy: AtomicUsize::new(0),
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

	/// The work counted through guards and sources.
	pub(crate) fn busy_total(&self) -> usize {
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
