// `Proxy<Msg>`, a cloneable sender any thread can post messages through.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `Proxy<Msg>`, a cloneable sender any thread can post messages through.
//!
//! The shell hands the runtime a wake function (winit's `EventLoopProxy::send_event` in the real
//! shell, a counter in the tests). A proxy sends the message down a channel and calls it, so the
//! event loop wakes only when there is something to do.

use std::collections::VecDeque;
use std::fmt;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::exec::{Busy, TaskFailure, TaskShared, Tracker, WakeFn, lock};

/// What travels from a thread to the runtime.
pub(crate) enum Delivery<Msg> {
	/// A message; `origin` is the task that produced it, if one did. It is dropped at delivery when
	/// that task was aborted or replaced.
	Message {
		origin: Option<Arc<TaskShared>>,
		message: Msg,
	},
	/// A task panicked on a thread.
	Failed {
		origin: Arc<TaskShared>,
		failure: TaskFailure,
	},
}

/// What the proxies fill and the inbox empties.
struct Queue<Msg> {
	items: Mutex<VecDeque<Delivery<Msg>>>,
	/// False once the inbox is gone and nobody will read what is posted.
	open: AtomicBool,
}

/// Posts messages to the app from any thread.
pub struct Proxy<Msg> {
	queue: Arc<Queue<Msg>>,
	wake: WakeFn,
	tracker: Arc<Tracker>,
}

impl<Msg> Clone for Proxy<Msg> {
	fn clone(&self) -> Self {
		Proxy {
			queue: Arc::clone(&self.queue),
			wake: Arc::clone(&self.wake),
			tracker: Arc::clone(&self.tracker),
		}
	}
}

impl<Msg> fmt::Debug for Proxy<Msg> {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("Proxy")
	}
}

/// The receiving end the runtime drains.
pub struct Inbox<Msg> {
	queue: Arc<Queue<Msg>>,
}

impl<Msg> Drop for Inbox<Msg> {
	fn drop(&mut self) {
		self.queue.open.store(false, Ordering::SeqCst);
	}
}

impl<Msg> Inbox<Msg> {
	/// The messages posted since the last call, oldest first. A message from a task that was
	/// aborted is not among them.
	pub fn drain(&self) -> Vec<Msg> {
		self.deliveries()
			.into_iter()
			.filter_map(|delivery| match delivery {
				Delivery::Message { origin, message }
					if !origin.as_ref().is_some_and(|origin| origin.is_cancelled()) =>
				{
					Some(message)
				}
				_ => None,
			})
			.collect()
	}

	/// Everything posted since the last call, oldest first.
	pub(crate) fn deliveries(&self) -> VecDeque<Delivery<Msg>> {
		std::mem::take(&mut *lock(&self.queue.items))
	}
}

impl<Msg> Proxy<Msg> {
	/// A proxy and its inbox. `wake` is called after every send.
	pub fn channel(wake: impl Fn() + Send + Sync + 'static) -> (Proxy<Msg>, Inbox<Msg>) {
		let queue = Arc::new(Queue {
			items: Mutex::new(VecDeque::new()),
			open: AtomicBool::new(true),
		});
		let tracker = Tracker::new();
		let signal = Arc::clone(&tracker);
		let wake: WakeFn = Arc::new(move || {
			signal.notify();
			wake();
		});
		(
			Proxy {
				queue: Arc::clone(&queue),
				wake,
				tracker,
			},
			Inbox { queue },
		)
	}

	/// Posts a message. Returns `false` when the app has gone and nobody will read it.
	pub fn send(&self, message: Msg) -> bool {
		self.post(Delivery::Message {
			origin: None,
			message,
		})
	}

	/// A guard to hold while a thread of the app's own that Lintel cannot see is working on
	/// something that will end in a message: the runtime is not settled until it is dropped.
	pub fn busy(&self) -> Busy {
		Busy::new(Arc::clone(&self.tracker) as Arc<dyn crate::exec::Count>)
	}

	/// Posts a message from a task; nothing is sent if the task was aborted.
	pub(crate) fn send_from(&self, origin: &Arc<TaskShared>, message: Msg) -> bool {
		if origin.is_cancelled() {
			return false;
		}
		self.post(Delivery::Message {
			origin: Some(Arc::clone(origin)),
			message,
		})
	}

	/// Tells the runtime a task panicked on a thread.
	pub(crate) fn fail(&self, origin: &Arc<TaskShared>, label: &'static str, message: String) {
		self.post(Delivery::Failed {
			origin: Arc::clone(origin),
			failure: TaskFailure { label, message },
		});
	}

	fn post(&self, delivery: Delivery<Msg>) -> bool {
		if !self.queue.open.load(Ordering::SeqCst) {
			return false;
		}
		lock(&self.queue.items).push_back(delivery);
		(self.wake)();
		true
	}

	pub(crate) fn tracker(&self) -> &Arc<Tracker> {
		&self.tracker
	}

	pub(crate) fn wake_fn(&self) -> WakeFn {
		Arc::clone(&self.wake)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::sync::atomic::{AtomicUsize, Ordering};

	#[test]
	fn messages_arrive_in_order_and_wake_the_loop() {
		let wakes = Arc::new(AtomicUsize::new(0));
		let counter = Arc::clone(&wakes);
		let (proxy, inbox) = Proxy::channel(move || {
			counter.fetch_add(1, Ordering::SeqCst);
		});
		let other = proxy.clone();
		let thread = std::thread::spawn(move || {
			assert!(other.send(1));
			assert!(other.send(2));
		});
		thread.join().expect("the sender thread finishes");
		assert!(proxy.send(3));
		assert_eq!(inbox.drain(), vec![1, 2, 3]);
		assert_eq!(wakes.load(Ordering::SeqCst), 3);
		assert!(inbox.drain().is_empty());
	}

	#[test]
	fn sending_after_the_app_has_gone_says_so() {
		let (proxy, inbox) = Proxy::channel(|| {});
		drop(inbox);
		assert!(!proxy.send(1_u8));
	}
}
