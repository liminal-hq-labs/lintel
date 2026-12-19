// Async tasks: the local executor, blocking pools, cancellation, channels and idle accounting.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Async tasks.
//!
//! A task is transport, not a controller: it produces messages and `update` holds every state
//! machine. Futures and streams are polled on the UI thread by the runtime that owns the window;
//! blocking and CPU work runs on a [`Pool`]. The executor is private to this module; apps see
//! [`Task`](crate::task::Task) and the types here: [`TaskHandle`], [`AbortOnDrop`], [`TaskGroup`],
//! [`CancelToken`], [`Pool`], [`Emitter`], [`channel`], [`bounded`] and [`Busy`].
//!
//! Never block inside a future: a poll that holds the UI thread misses frames, and in a debug build
//! a poll over 2 ms is written to standard error with the task's label.

mod blocking;
mod channel;
mod local;
mod pool;
mod shared;
mod timer;
mod tracker;

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub use futures_core::Stream;

pub use blocking::{Blocking, blocking, blocking_on};
pub use channel::{Closed, Receiver, Sender, bounded, channel};
pub use pool::Pool;
pub use shared::{AbortOnDrop, CancelToken, TaskFailure, TaskGroup, TaskHandle, TaskKey};
pub use timer::{Interval, Sleep, interval, sleep};
pub use tracker::Busy;

pub(crate) use local::Exec;
pub(crate) use shared::TaskShared;
pub(crate) use timer::{Every, Timers};
pub(crate) use tracker::{Count, Tracker};

use crate::proxy::Proxy;
use pool::{Job, JobQueue, Removal};

/// Where a blocking job waits in a pool's queue unless the task says otherwise.
pub(crate) const DEFAULT_PRIORITY: u8 = 128;

/// Wakes the event loop; the runtime's own.
pub(crate) type WakeFn = Arc<dyn Fn() + Send + Sync>;

/// Locks a mutex whose holder panicked: the data is still what it was.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
	mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How a task's replacement by key goes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Replace {
	/// Abort the live task with the key; the new one runs.
	Latest,
	/// Drop the new task if one with the key is live.
	First,
}

/// The work of a blocking stream.
pub(crate) type StreamWork<Msg> = Box<dyn FnOnce(&Emitter<Msg>, &CancelToken) + Send>;

/// The work of a blocking job: `None` delivers nothing.
pub(crate) type BlockingWork<Msg> = Box<dyn FnOnce(&CancelToken) -> Option<Msg> + Send>;

/// What a task does.
pub(crate) enum Kind<Msg> {
	Future(Pin<Box<dyn Future<Output = Msg> + Send>>),
	Stream(Pin<Box<dyn Stream<Item = Msg> + Send>>),
	/// A job that may deliver nothing (`None`): `Task::blocking` always delivers.
	Blocking(BlockingWork<Msg>),
	BlockingStream(StreamWork<Msg>),
	/// Sends the message once the delay has passed on the runtime's clock, counted from the start.
	After(Duration, Box<dyn FnOnce() -> Msg + Send>),
}

/// One async action of a [`Task`](crate::task::Task) and how it is shaped.
pub(crate) struct AsyncAction<Msg> {
	pub(crate) kind: Kind<Msg>,
	pub(crate) shared: Arc<TaskShared>,
	pub(crate) key: Option<(TaskKey, Replace)>,
	pub(crate) priority: u8,
	pub(crate) pool: Option<Pool>,
	pub(crate) tracked: bool,
	pub(crate) label: &'static str,
}

impl<Msg> AsyncAction<Msg> {
	pub(crate) fn new(kind: Kind<Msg>) -> AsyncAction<Msg> {
		AsyncAction {
			kind,
			shared: TaskShared::new(),
			key: None,
			priority: DEFAULT_PRIORITY,
			pool: None,
			tracked: true,
			label: "task",
		}
	}
}

/// What a blocking job sends messages through. Clone it; `send` returns `false` once the task is
/// aborted or the window is gone, so a producer can stop.
pub struct Emitter<Msg> {
	proxy: Proxy<Msg>,
	shared: Arc<TaskShared>,
}

impl<Msg> Emitter<Msg> {
	pub(crate) fn new(proxy: Proxy<Msg>, shared: Arc<TaskShared>) -> Emitter<Msg> {
		Emitter { proxy, shared }
	}
}

impl<Msg: Send> Emitter<Msg> {
	/// Sends a message to `update`, after the ones this task sent before it. Nothing is delivered
	/// once the task is aborted or replaced.
	pub fn send(&self, message: Msg) -> bool {
		self.proxy.send_from(&self.shared, message)
	}
}

impl<Msg> Clone for Emitter<Msg> {
	fn clone(&self) -> Self {
		Emitter {
			proxy: self.proxy.clone(),
			shared: Arc::clone(&self.shared),
		}
	}
}

impl<Msg> std::fmt::Debug for Emitter<Msg> {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str("Emitter")
	}
}

// --- What a poll or a job can see of the runtime around it ---------------------------------------

/// The runtime a future is being polled by.
#[derive(Clone)]
pub(crate) struct Ambient {
	pub(crate) tracker: Arc<Tracker>,
	/// The clock and the timers of the runtime.
	pub(crate) timers: Arc<Timers>,
	/// Set in the harness's inline mode: pool jobs queue here and run on the test thread.
	pub(crate) inline: Option<Arc<JobQueue>>,
}

thread_local! {
	static AMBIENT: RefCell<Option<Ambient>> = const { RefCell::new(None) };
	static JOB: RefCell<Option<Arc<Tracker>>> = const { RefCell::new(None) };
}

/// Restores what a thread saw before.
pub(crate) struct AmbientGuard(Option<Ambient>);

impl Drop for AmbientGuard {
	fn drop(&mut self) {
		let previous = self.0.take();
		AMBIENT.with(|slot| *slot.borrow_mut() = previous);
	}
}

pub(crate) fn enter_ambient(ambient: Ambient) -> AmbientGuard {
	AmbientGuard(AMBIENT.with(|slot| slot.borrow_mut().replace(ambient)))
}

/// The runtime polling the current task, if any.
pub(crate) fn ambient() -> Option<Ambient> {
	AMBIENT.with(|slot| slot.borrow().clone())
}

pub(crate) fn context_tracker() -> Option<Arc<Tracker>> {
	AMBIENT.with(|slot| {
		slot.borrow()
			.as_ref()
			.map(|ambient| Arc::clone(&ambient.tracker))
	})
}

/// Restores what a thread saw before.
pub(crate) struct JobGuard(Option<Arc<Tracker>>);

impl Drop for JobGuard {
	fn drop(&mut self) {
		let previous = self.0.take();
		JOB.with(|slot| *slot.borrow_mut() = previous);
	}
}

/// Marks the thread as running a job counted by `tracker` (none for an untracked job), so
/// `recv_blocking` knows whose count to lower while it waits.
pub(crate) fn enter_job(tracker: Option<Arc<Tracker>>) -> JobGuard {
	JobGuard(JOB.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), tracker)))
}

/// The tracker of the job running on this thread, if it is counted.
pub(crate) fn job_tracker() -> Option<Arc<Tracker>> {
	JOB.with(|slot| slot.borrow().clone())
}

/// Queues `job` where it will run: the inline queue, or `pool`, or the shared pool.
pub(crate) fn submit_to(
	inline: Option<&Arc<JobQueue>>,
	pool: Option<&Pool>,
	priority: u8,
	job: Job,
) -> Removal {
	match inline {
		Some(queue) => queue.push_inline(priority, job),
		None => match pool {
			Some(pool) => pool.submit(priority, job),
			None => Pool::shared().submit(priority, job),
		},
	}
}
