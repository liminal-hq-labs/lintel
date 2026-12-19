// Blocking pools: threads that run jobs in priority order.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Blocking pools.
//!
//! A [`Pool`] runs blocking and CPU work off the UI thread, lowest priority number first and first
//! in first out within a priority. A pool of one thread is a serial lane, which is all a library
//! that is not thread-safe needs. The shared pool is made on first use with
//! [`DEFAULT_THREADS`](Pool::shared) threads: the cores minus one, between one and four.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};

use super::lock;

/// A unit of work for a pool thread.
pub(crate) type Job = Box<dyn FnOnce() + Send>;

/// The fewest threads the shared pool has.
const FEWEST_THREADS: usize = 1;
/// The most threads the shared pool has.
const MOST_THREADS: usize = 4;

/// The size of the shared pool: `available_parallelism` minus one, clamped to one through four.
/// Change `FEWEST_THREADS` and `MOST_THREADS` to resize it.
pub(crate) fn default_threads() -> usize {
	std::thread::available_parallelism()
		.map_or(FEWEST_THREADS, |cores| cores.get())
		.saturating_sub(1)
		.clamp(FEWEST_THREADS, MOST_THREADS)
}

struct QueueState {
	/// Sorted by (priority, arrival number): the next job is the first.
	jobs: Vec<((u8, u64), Job)>,
	next: u64,
	closed: bool,
	/// Threads waiting for a job.
	idle: usize,
	/// Threads started.
	threads: usize,
}

/// A priority queue of jobs; a pool's threads (or a harness, in inline mode) take from it.
pub(crate) struct JobQueue {
	state: Mutex<QueueState>,
	ready: Condvar,
}

/// Takes a queued job back out.
pub(crate) struct Removal {
	queue: Weak<JobQueue>,
	/// The job's place in the queue: its priority, then its arrival number. It changes when the
	/// job is moved, and is read and written under the queue's lock.
	key: Mutex<(u8, u64)>,
}

impl Removal {
	/// Removes the job if it has not started; whether it was still queued.
	pub(crate) fn remove(&self) -> bool {
		let Some(queue) = self.queue.upgrade() else {
			return false;
		};
		let job = {
			let mut state = lock(&queue.state);
			let key = *lock(&self.key);
			state
				.jobs
				.binary_search_by_key(&key, |(key, _)| *key)
				.ok()
				.map(|at| state.jobs.remove(at))
		};
		job.is_some()
	}

	/// Moves the job to `priority` if it has not started, keeping its arrival number; whether it
	/// was still queued.
	pub(crate) fn reprioritise(&self, priority: u8) -> bool {
		let Some(queue) = self.queue.upgrade() else {
			return false;
		};
		let mut state = lock(&queue.state);
		let mut held = lock(&self.key);
		let Ok(at) = state.jobs.binary_search_by_key(&*held, |(key, _)| *key) else {
			return false;
		};
		let (_, job) = state.jobs.remove(at);
		let key = (priority, held.1);
		let to = state.jobs.partition_point(|(queued, _)| *queued < key);
		state.jobs.insert(to, (key, job));
		*held = key;
		true
	}
}

impl JobQueue {
	pub(crate) fn new() -> Arc<JobQueue> {
		Arc::new(JobQueue {
			state: Mutex::new(QueueState {
				jobs: Vec::new(),
				next: 0,
				closed: false,
				idle: 0,
				threads: 0,
			}),
			ready: Condvar::new(),
		})
	}

	/// Queues a job; `spawn` is told (under the lock) whether a new thread is wanted.
	fn push(self: &Arc<Self>, priority: u8, job: Job, most_threads: usize) -> (Removal, bool) {
		let mut state = lock(&self.state);
		let key = (priority, state.next);
		state.next += 1;
		let at = state.jobs.partition_point(|(queued, _)| *queued < key);
		state.jobs.insert(at, (key, job));
		let spawn = state.idle == 0 && state.threads < most_threads;
		if spawn {
			state.threads += 1;
		} else {
			self.ready.notify_one();
		}
		let removal = Removal {
			queue: Arc::downgrade(self),
			key: Mutex::new(key),
		};
		(removal, spawn)
	}

	/// Queues a job for whoever takes from the queue by hand.
	pub(crate) fn push_inline(self: &Arc<Self>, priority: u8, job: Job) -> Removal {
		self.push(priority, job, 0).0
	}

	/// The next job, if any, without waiting.
	pub(crate) fn pop(&self) -> Option<Job> {
		let mut state = lock(&self.state);
		(!state.jobs.is_empty()).then(|| state.jobs.remove(0).1)
	}

	/// No more jobs are wanted from outside: the threads finish what is queued, then stop.
	fn close(&self) {
		lock(&self.state).closed = true;
		self.ready.notify_all();
	}

	/// The thread loop: the next job, waiting for one; `None` once the pool is gone.
	fn next_job(&self) -> Option<Job> {
		let mut state = lock(&self.state);
		loop {
			if !state.jobs.is_empty() {
				return Some(state.jobs.remove(0).1);
			}
			if state.closed {
				state.threads -= 1;
				return None;
			}
			state.idle += 1;
			state = self
				.ready
				.wait(state)
				.unwrap_or_else(std::sync::PoisonError::into_inner);
			state.idle -= 1;
		}
	}
}

/// Closes the queue when the last [`Pool`] handle goes: queued jobs still run.
struct PoolOwner {
	name: String,
	queue: Arc<JobQueue>,
	most_threads: usize,
}

impl Drop for PoolOwner {
	fn drop(&mut self) {
		self.queue.close();
	}
}

/// A blocking pool: threads that run jobs for [`Task::blocking`](crate::task::Task::blocking) and
/// [`blocking_on`](super::blocking_on), lowest priority number first. Clone it to share it; the
/// threads stop when the last clone is dropped (a job that is running finishes first).
#[derive(Clone)]
pub struct Pool {
	owner: Arc<PoolOwner>,
}

impl Pool {
	/// A pool of up to `threads` threads (at least one), started as jobs need them, named `name`.
	pub fn new(name: &str, threads: usize) -> Pool {
		Pool {
			owner: Arc::new(PoolOwner {
				name: name.to_string(),
				queue: JobQueue::new(),
				most_threads: threads.max(1),
			}),
		}
	}

	/// The process-wide pool, made on first use.
	pub fn shared() -> &'static Pool {
		static SHARED: OnceLock<Pool> = OnceLock::new();
		SHARED.get_or_init(|| Pool::new("lintel-blocking", default_threads()))
	}

	/// How many threads the pool may use.
	pub fn threads(&self) -> usize {
		self.owner.most_threads
	}

	/// Queues `job`; it runs on a pool thread, started now if every thread is busy and there is room.
	pub(crate) fn submit(&self, priority: u8, job: Job) -> Removal {
		let (removal, spawn) = self
			.owner
			.queue
			.push(priority, job, self.owner.most_threads);
		if spawn {
			let queue = Arc::clone(&self.owner.queue);
			let started = std::thread::Builder::new()
				.name(self.owner.name.clone())
				.spawn(move || {
					while let Some(job) = queue.next_job() {
						// A job catches its own panics; this keeps the thread if one slips through.
						let _ = catch_unwind(AssertUnwindSafe(job));
					}
				});
			if started.is_err() {
				lock(&self.owner.queue.state).threads -= 1;
			}
		}
		removal
	}
}

impl std::fmt::Debug for Pool {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "Pool({:?}, {} threads)", self.owner.name, self.threads())
	}
}
