// `Proxy<Msg>` over the event loop proxy.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `Proxy<Msg>` over winit's `EventLoopProxy`.
//!
//! Core's [`Proxy`](lintel_core::proxy::Proxy) is a channel and a wake function. The wake function
//! the shell gives it posts [`ShellEvent::Wake`] through the event loop's own proxy, so a
//! background thread's message wakes a sleeping loop and nothing else does. [`ShellProxy`] is the
//! same handle for the shell's own requests (open or close a child window, quit), which any thread
//! may send.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use winit::event_loop::EventLoopProxy;

use crate::child::{ChildId, ChildRequest};

/// What wakes the event loop.
pub enum ShellEvent {
	/// A [`Proxy`](lintel_core::proxy::Proxy) posted a message: drain the inboxes.
	Wake,
	/// The accessibility bridge has something for the app.
	Access(accesskit_winit::Event),
	/// The system's appearance changed.
	Appearance(Box<lintel_core::appearance::Appearance>),
	/// Open a child window.
	OpenChild(Box<ChildRequest>),
	/// Close a child window.
	CloseChild(ChildId),
	/// End the app.
	Quit,
	/// A request from the drive interface, for the UI thread to run between frames.
	#[cfg(feature = "drive")]
	Drive(Box<lintel_drive::server::Job>),
}

impl std::fmt::Debug for ShellEvent {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str(match self {
			ShellEvent::Wake => "Wake",
			ShellEvent::Access(_) => "Access",
			ShellEvent::Appearance(_) => "Appearance",
			ShellEvent::OpenChild(_) => "OpenChild",
			ShellEvent::CloseChild(_) => "CloseChild",
			ShellEvent::Quit => "Quit",
			#[cfg(feature = "drive")]
			ShellEvent::Drive(_) => "Drive",
		})
	}
}

impl From<accesskit_winit::Event> for ShellEvent {
	fn from(event: accesskit_winit::Event) -> Self {
		ShellEvent::Access(event)
	}
}

/// A cloneable handle for sending [`ShellEvent`]s from any thread.
pub struct ShellProxy {
	inner: Inner,
}

/// Where the events go: winit's loop, or the headless runner's channel.
enum Inner {
	Winit(Mutex<EventLoopProxy<ShellEvent>>),
	Channel(Mutex<Sender<ShellEvent>>),
}

impl ShellProxy {
	pub(crate) fn new(inner: EventLoopProxy<ShellEvent>) -> Arc<ShellProxy> {
		Arc::new(ShellProxy {
			inner: Inner::Winit(Mutex::new(inner)),
		})
	}

	/// A proxy that sends to the headless runner's channel.
	pub(crate) fn channel(sender: Sender<ShellEvent>) -> Arc<ShellProxy> {
		Arc::new(ShellProxy {
			inner: Inner::Channel(Mutex::new(sender)),
		})
	}

	/// Sends `event`. Returns `false` when the loop has ended.
	pub fn send(&self, event: ShellEvent) -> bool {
		match &self.inner {
			Inner::Winit(proxy) => proxy
				.lock()
				.is_ok_and(|proxy| proxy.send_event(event).is_ok()),
			Inner::Channel(sender) => sender.lock().is_ok_and(|sender| sender.send(event).is_ok()),
		}
	}

	/// Wakes the loop so it drains the app's inbox.
	pub fn wake(&self) -> bool {
		self.send(ShellEvent::Wake)
	}

	/// Asks the loop to open a child window.
	pub fn open_child(&self, request: ChildRequest) -> bool {
		self.send(ShellEvent::OpenChild(Box::new(request)))
	}

	/// Asks the loop to close a child window.
	pub fn close_child(&self, id: ChildId) -> bool {
		self.send(ShellEvent::CloseChild(id))
	}

	/// Asks the loop to end the app.
	pub fn quit(&self) -> bool {
		self.send(ShellEvent::Quit)
	}
}
