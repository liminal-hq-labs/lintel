// `Proxy<Msg>`, a cloneable sender any thread can post messages through.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `Proxy<Msg>`, a cloneable sender any thread can post messages through.
//!
//! The shell hands the runtime a wake function (winit's `EventLoopProxy::send_event` in the real
//! shell, a counter in the tests). A proxy sends the message down a channel and calls it, so the
//! event loop wakes only when there is something to do.

use std::fmt;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

/// Posts messages to the app from any thread.
pub struct Proxy<Msg> {
	sender: Sender<Msg>,
	wake: Arc<dyn Fn() + Send + Sync>,
}

impl<Msg> Clone for Proxy<Msg> {
	fn clone(&self) -> Self {
		Proxy {
			sender: self.sender.clone(),
			wake: Arc::clone(&self.wake),
		}
	}
}

impl<Msg> fmt::Debug for Proxy<Msg> {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("Proxy")
	}
}

/// The receiving end the runtime drains.
pub struct Inbox<Msg>(Receiver<Msg>);

impl<Msg> Inbox<Msg> {
	/// The messages posted since the last call, oldest first.
	pub fn drain(&self) -> Vec<Msg> {
		self.0.try_iter().collect()
	}
}

impl<Msg> Proxy<Msg> {
	/// A proxy and its inbox. `wake` is called after every send.
	pub fn channel(wake: impl Fn() + Send + Sync + 'static) -> (Proxy<Msg>, Inbox<Msg>) {
		let (sender, receiver) = mpsc::channel();
		(
			Proxy {
				sender,
				wake: Arc::new(wake),
			},
			Inbox(receiver),
		)
	}

	/// Posts a message. Returns `false` when the app has gone and nobody will read it.
	pub fn send(&self, message: Msg) -> bool {
		if self.sender.send(message).is_err() {
			return false;
		}
		(self.wake)();
		true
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
