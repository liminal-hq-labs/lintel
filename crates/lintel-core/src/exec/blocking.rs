// `blocking`: awaits a job on a pool from inside a future.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! [`blocking`] and [`blocking_on`]: a future that runs a job on a pool and resolves to its result.

use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use super::pool::{Pool, Removal};
use super::tracker::{Busy, Count};
use super::{CancelToken, DEFAULT_PRIORITY, ambient, enter_job, lock, submit_to};

type Work<T> = Box<dyn FnOnce(&CancelToken) -> T + Send>;

/// What the job leaves for the future: its result, or the payload of its panic.
struct Slot<T> {
	result: Option<std::thread::Result<T>>,
	waker: Option<Waker>,
}

enum State<T> {
	/// Not polled yet: the job is queued on the first poll, when the runtime that polls it is known.
	Idle {
		pool: Option<Pool>,
		work: Work<T>,
	},
	Running {
		slot: Arc<Mutex<Slot<T>>>,
		token: CancelToken,
		removal: Removal,
	},
	Done,
}

/// A job on a blocking pool, awaited. Dropping the future before it resolves cancels the job's
/// token and takes the job off the queue if it has not started.
#[must_use = "a future does nothing until it is polled"]
pub struct Blocking<T> {
	state: State<T>,
}

/// Runs `work` on the shared pool and resolves to its result. Dropping the future cancels the token.
/// A panic in `work` is raised again in the awaiting task, which reports it as a task failure.
pub fn blocking<T: Send + 'static>(
	work: impl FnOnce(&CancelToken) -> T + Send + 'static,
) -> Blocking<T> {
	Blocking {
		state: State::Idle {
			pool: None,
			work: Box::new(work),
		},
	}
}

/// As [`blocking`], on a given pool.
pub fn blocking_on<T: Send + 'static>(
	pool: &Pool,
	work: impl FnOnce(&CancelToken) -> T + Send + 'static,
) -> Blocking<T> {
	Blocking {
		state: State::Idle {
			pool: Some(pool.clone()),
			work: Box::new(work),
		},
	}
}

impl<T: Send + 'static> Future for Blocking<T> {
	type Output = T;

	fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
		let this = &mut *self;
		if let State::Idle { .. } = this.state {
			let State::Idle { pool, work } = std::mem::replace(&mut this.state, State::Done) else {
				return Poll::Pending;
			};
			let ambient = ambient();
			let tracker = ambient.as_ref().map(|ambient| ambient.tracker.clone());
			let busy = tracker
				.as_ref()
				.map(|tracker| Busy::new(Arc::clone(tracker) as Arc<dyn Count>));
			let slot = Arc::new(Mutex::new(Slot {
				result: None,
				waker: None,
			}));
			let token = CancelToken::new();
			let job = {
				let slot = Arc::clone(&slot);
				let token = token.clone();
				let tracker = tracker.clone();
				Box::new(move || {
					let _busy = busy;
					if token.is_cancelled() {
						return;
					}
					let result = {
						let _job = enter_job(tracker);
						catch_unwind(AssertUnwindSafe(|| work(&token)))
					};
					let waker = {
						let mut slot = lock(&slot);
						slot.result = Some(result);
						slot.waker.take()
					};
					// Wake the task before the guard drops, so there is no moment with neither
					// the job nor the woken task counted.
					if let Some(waker) = waker {
						waker.wake();
					}
				})
			};
			let removal = submit_to(
				ambient.as_ref().and_then(|ambient| ambient.inline.as_ref()),
				pool.as_ref(),
				DEFAULT_PRIORITY,
				job,
			);
			this.state = State::Running {
				slot,
				token,
				removal,
			};
		}
		match &this.state {
			State::Running { slot, .. } => {
				let mut slot = lock(slot);
				match slot.result.take() {
					Some(result) => {
						drop(slot);
						this.state = State::Done;
						match result {
							Ok(value) => Poll::Ready(value),
							Err(payload) => resume_unwind(payload),
						}
					}
					None => {
						slot.waker = Some(cx.waker().clone());
						Poll::Pending
					}
				}
			}
			_ => Poll::Pending,
		}
	}
}

impl<T> Drop for Blocking<T> {
	fn drop(&mut self) {
		if let State::Running { token, removal, .. } = &self.state {
			token.cancel();
			removal.remove();
		}
	}
}
