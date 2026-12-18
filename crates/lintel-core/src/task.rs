// Tasks an update returns.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tasks an update returns.
//!
//! `update` changes the model and hands back a [`Task`]: more messages to run, window commands for
//! the shell, or work that reports back through messages: a future or a stream polled on the UI
//! thread, a blocking job on a pool, or a thread of its own that holds a [`Proxy`]. The executor is
//! Lintel's own (see [`exec`](crate::exec)); apps are not tied to it, and a future that another
//! runtime wakes from its own threads can be awaited inside [`Task::future`].
//!
//! A task is transport, not a controller: it produces messages and `update` holds every state
//! machine. The shaping methods ([`keyed`](Task::keyed), [`unique`](Task::unique),
//! [`in_group`](Task::in_group), [`priority`](Task::priority), [`on`](Task::on),
//! [`untracked`](Task::untracked), [`label`](Task::label) and [`with_handle`](Task::with_handle))
//! apply to the one async action a task holds.

use std::future::Future;
use std::sync::Arc;

use futures_core::Stream;
use lintel_i18n::UiText;
use lintel_tokens::{ThemeId, ThemeOverride};

use crate::exec::{
	AsyncAction, CancelToken, Emitter, Every, Kind, Pool, Replace, TaskGroup, TaskHandle, TaskKey,
};
use crate::proxy::Proxy;
use crate::window_controls::WindowAction;

/// How urgently a screen reader should speak an announcement.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Politeness {
	/// Spoken when the reader is idle: the live region's `polite` setting. The default.
	#[default]
	Polite,
	/// Spoken at once, interrupting what is being read: the `assertive` setting, for an error the
	/// user must not miss.
	Assertive,
}

/// Which theme [`Command::SetTheme`] asks for.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ThemeRequest {
	/// Follow the desktop's light or dark setting from now on: Afterglow dark while it is dark or
	/// unknown, Afterglow light while it is light, switching as the desktop does (see
	/// [`ThemeId::for_system`]).
	System,
	/// Draw with this theme and stop following the desktop.
	Fixed(ThemeId),
}

/// Something an update asks the shell to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
	/// Drives the host window.
	Window(WindowAction),
	/// Puts text on the clipboard.
	SetClipboard(String),
	/// Asks the clipboard for its text; the shell answers with
	/// [`Event::Paste`](crate::event::Event::Paste).
	RequestClipboard,
	/// Announces text to the screen reader without moving focus (a polite live region).
	Announce(UiText),
	/// Announces text at the given [`Politeness`]: `Announce(text)` is `AnnounceWith(text,
	/// Politeness::Polite)`, and an assertive one is an alert region a reader speaks at once.
	AnnounceWith(UiText, Politeness),
	/// Moves the keyboard focus to the focus region the app named with
	/// [`Element::region`](crate::element::Element::region): the widget that had the focus there
	/// last, else the region's first focusable one. Core takes it itself; nothing happens when no
	/// such region is on screen or it holds nothing focusable.
	FocusRegion(String),
	/// Changes the theme the window draws with, now. Core takes it itself: the shell never sees it.
	SetTheme(ThemeRequest),
	/// Lays an app-level colour override over whatever theme the window draws with, now, and again
	/// after every theme change; `None` takes it away. Core takes it itself. An override whose
	/// resolved theme has text or a focus ring below its minimum is not applied: the previous
	/// override stays, the problem is written to standard error, and the app is told through
	/// [`App::theme_override_rejected`](crate::app::App::theme_override_rejected).
	SetThemeOverride(Option<ThemeOverride>),
	/// Keeps frames coming until the next one is drawn: for an animation the app's model drives.
	/// Core takes it itself (see [`AnimCx`](crate::anim::AnimCx)); the shell never sees it.
	RequestFrame,
	/// Ends the app.
	Quit,
}

pub(crate) enum Action<Msg> {
	Message(Msg),
	Command(Command),
	Spawn(Box<dyn FnOnce(Proxy<Msg>) + Send>),
	/// Runs on the UI thread at once and gives the message to run next.
	WithProxy(Box<dyn FnOnce(Proxy<Msg>) -> Msg>),
	Async(Box<AsyncAction<Msg>>),
	/// Aborts the live task with the key.
	Cancel(TaskKey),
	/// Moves the queued blocking job with the key to another priority.
	Reprioritise(TaskKey, u8),
}

/// What an update returns.
pub struct Task<Msg> {
	pub(crate) actions: Vec<Action<Msg>>,
}

impl Command {
	/// A change of theme, taking effect at once.
	pub fn set_theme(request: ThemeRequest) -> Command {
		Command::SetTheme(request)
	}

	/// An app-level colour override, taking effect at once (see [`Command::SetThemeOverride`]).
	pub fn set_theme_override(theme_override: ThemeOverride) -> Command {
		Command::SetThemeOverride(Some(theme_override))
	}

	/// Takes the app-level colour override away.
	pub fn clear_theme_override() -> Command {
		Command::SetThemeOverride(None)
	}

	/// A move of the focus to the region called `name`.
	pub fn focus_region(name: impl Into<String>) -> Command {
		Command::FocusRegion(name.into())
	}

	/// A polite announcement.
	pub fn announce(text: UiText) -> Command {
		Command::Announce(text)
	}

	/// An assertive announcement, for an error.
	pub fn alert(text: UiText) -> Command {
		Command::AnnounceWith(text, Politeness::Assertive)
	}
}

impl<Msg> Task<Msg> {
	/// Nothing to do.
	pub fn none() -> Task<Msg> {
		Task {
			actions: Vec::new(),
		}
	}

	/// Runs `message` through `update` next.
	pub fn done(message: Msg) -> Task<Msg> {
		Task {
			actions: vec![Action::Message(message)],
		}
	}

	/// Asks the shell to do something.
	pub fn command(command: Command) -> Task<Msg> {
		Task {
			actions: vec![Action::Command(command)],
		}
	}

	/// Runs `work` on a thread of its own. It reports back by sending messages through the proxy
	/// it is given, which is how the remix builder streams the lines `rl` prints. For work that
	/// waits on a person (a file dialog) or never ends; the runtime does not track it, cancel it or
	/// wait for it. Not deprecated: [`blocking`](Task::blocking) is the tool for work that ends.
	pub fn spawn(work: impl FnOnce(Proxy<Msg>) + Send + 'static) -> Task<Msg> {
		Task {
			actions: vec![Action::Spawn(Box::new(work))],
		}
	}

	/// Aborts the live task that was started `.keyed(key)` or `.unique(key)`, as its handle's
	/// [`abort`](crate::exec::TaskHandle::abort) would: nothing it produced and has not been
	/// delivered is delivered. Nothing happens when no task holds the key. For a repeating
	/// [`every`](Task::every) timer, or a job to be dropped, when the app holds no handle.
	pub fn cancel(key: impl Into<TaskKey>) -> Task<Msg> {
		Task {
			actions: vec![Action::Cancel(key.into())],
		}
	}

	/// Moves the blocking job started `.keyed(key)` or `.unique(key)` to `priority` (lower runs
	/// first, as with [`priority`](Task::priority)) while it still waits in its pool's queue. A job
	/// that has started, a task that is not a blocking job and an unknown key are left alone. The
	/// job keeps its place in line among those of the new priority by when it was first queued, so
	/// a job moved up goes before newer jobs of that priority and after older ones.
	pub fn reprioritise(key: impl Into<TaskKey>, priority: u8) -> Task<Msg> {
		Task {
			actions: vec![Action::Reprioritise(key.into(), priority)],
		}
	}

	/// Hands a proxy to `f` on the UI thread, at once, and runs the message it returns. No thread
	/// starts: this is for an app that already has a thread of its own and needs a [`Proxy`] to
	/// give it, which a proxy exists for only inside a task.
	pub fn with_proxy(f: impl FnOnce(Proxy<Msg>) -> Msg + 'static) -> Task<Msg> {
		Task {
			actions: vec![Action::WithProxy(Box::new(f))],
		}
	}

	/// All of `tasks`, in order.
	pub fn batch(tasks: impl IntoIterator<Item = Task<Msg>>) -> Task<Msg> {
		Task {
			actions: tasks.into_iter().flat_map(|task| task.actions).collect(),
		}
	}

	/// This task, then `next`.
	pub fn and(mut self, next: Task<Msg>) -> Task<Msg> {
		self.actions.extend(next.actions);
		self
	}

	/// Whether the task does nothing.
	pub fn is_none(&self) -> bool {
		self.actions.is_empty()
	}
}

/// Starting work. The futures and streams are polled on the UI thread, one poll at a time and
/// never inside `update`; a task's first poll comes after the `update` that returned it.
impl<Msg: Send + 'static> Task<Msg> {
	fn from_kind(kind: Kind<Msg>) -> Task<Msg> {
		Task {
			actions: vec![Action::Async(Box::new(AsyncAction::new(kind)))],
		}
	}

	/// Polls `future` on the UI thread; its output goes through `update`. The future is `Send`
	/// although one thread polls it, so a threaded executor can replace the local one without
	/// breaking an app. Never block inside it: use [`blocking`](crate::exec::blocking).
	pub fn future(future: impl Future<Output = Msg> + Send + 'static) -> Task<Msg> {
		Task::from_kind(Kind::Future(Box::pin(future)))
	}

	/// Polls `stream` on the UI thread; each item goes through `update`, in order. The task ends
	/// with the stream.
	pub fn stream(stream: impl Stream<Item = Msg> + Send + 'static) -> Task<Msg> {
		Task::from_kind(Kind::Stream(Box::pin(stream)))
	}

	/// Runs `work` on a blocking pool (the shared one unless [`on`](Task::on) says otherwise); its
	/// result goes through `update`. `work` checks its [`CancelToken`] to stop early.
	pub fn blocking(work: impl FnOnce(&CancelToken) -> Msg + Send + 'static) -> Task<Msg> {
		Task::from_kind(Kind::Blocking(Box::new(move |token| Some(work(token)))))
	}

	/// As [`blocking`](Task::blocking), for a job that may have nothing to say: `None` delivers no
	/// message. A job that saw its [`CancelToken`] set returns `None` instead of inventing a
	/// "cancelled" message for `update` to ignore. (A cancelled task's message is dropped anyway;
	/// this removes the need to build one.) The task still counts as work until the job returns.
	pub fn blocking_maybe(
		work: impl FnOnce(&CancelToken) -> Option<Msg> + Send + 'static,
	) -> Task<Msg> {
		Task::from_kind(Kind::Blocking(Box::new(work)))
	}

	/// Runs `work` on a blocking pool; it sends any number of messages through its [`Emitter`] as
	/// it goes, in order.
	pub fn blocking_stream(
		work: impl FnOnce(&Emitter<Msg>, &CancelToken) + Send + 'static,
	) -> Task<Msg> {
		Task::from_kind(Kind::BlockingStream(Box::new(work)))
	}

	/// Sends `message` through `update` once `delay` has passed on the runtime's clock, counted
	/// from the moment the runtime starts the task. No thread runs: the shell wakes at the
	/// deadline, and the test harness moves the clock by hand (`Harness::advance`). With
	/// [`keyed`](Task::keyed) it is a debounce: re-arming replaces the timer, and a replaced timer's
	/// message is never delivered.
	pub fn after(delay: std::time::Duration, message: Msg) -> Task<Msg> {
		Task::from_kind(Kind::After(delay, Box::new(move || message)))
	}

	/// Sends `make()` through `update` every `period` on the runtime's clock, the first one a
	/// period after the runtime starts the task. One task for the whole run: `update` does not
	/// re-arm it per tick. It never ends by itself. Give it a [`keyed`](Task::keyed) name and
	/// [`Task::cancel`] stops it by that name (a later task with the key replaces it); a
	/// [`TaskHandle`](crate::exec::TaskHandle), a [`TaskGroup`] or closing the window stop it too. A
	/// tick that was missed (the clock jumped, or the app was busy) is skipped, not bunched, as with
	/// [`exec::interval`](crate::exec::interval). Between ticks it is waiting, not work: it does not
	/// hold the runtime unsettled, and a woken tick counts as ready work until it has been
	/// polled. No thread runs.
	///
	/// # Panics
	///
	/// When `period` is zero.
	pub fn every(
		period: std::time::Duration,
		make: impl FnMut() -> Msg + Send + 'static,
	) -> Task<Msg> {
		Task::from_kind(Kind::Stream(Box::pin(Every::new(period, Box::new(make)))))
	}
}

/// Shaping a task. Each applies to the one async action in the task; a debug assertion checks that
/// there is exactly one.
impl<Msg> Task<Msg> {
	fn shape(mut self, change: impl Fn(&mut AsyncAction<Msg>)) -> Task<Msg> {
		let mut count = 0;
		for action in &mut self.actions {
			if let Action::Async(action) = action {
				change(action);
				count += 1;
			}
		}
		debug_assert_eq!(
			count, 1,
			"this applies to a task with exactly one async action"
		);
		self
	}

	/// Aborts the live task with this key first: the latest wins. Nothing from the replaced task
	/// is delivered afterwards, not even a message that was already queued.
	pub fn keyed(self, key: impl Into<TaskKey>) -> Task<Msg> {
		let key = key.into();
		self.shape(|action| action.key = Some((key, Replace::Latest)))
	}

	/// Drops this task if one with the key is live: the first wins (a second Refresh does nothing).
	pub fn unique(self, key: impl Into<TaskKey>) -> Task<Msg> {
		let key = key.into();
		self.shape(|action| action.key = Some((key, Replace::First)))
	}

	/// Aborted with the group: when [`TaskGroup::abort_all`] runs or the group is dropped.
	pub fn in_group(self, group: &TaskGroup) -> Task<Msg> {
		self.shape(|action| group.inner().add(&action.shared))
	}

	/// Blocking jobs: the pool's queue order, lower first. 128 unless set. A job that still waits can
	/// be moved later with [`Task::reprioritise`] (by key) or
	/// [`TaskHandle::set_priority`](crate::exec::TaskHandle::set_priority).
	pub fn priority(self, priority: u8) -> Task<Msg> {
		self.shape(|action| action.priority = priority)
	}

	/// Blocking jobs: run on `pool` instead of the shared one.
	pub fn on(self, pool: &Pool) -> Task<Msg> {
		self.shape(|action| action.pool = Some(pool.clone()))
	}

	/// Does not hold the runtime unsettled: for a watcher that never ends.
	///
	/// What is and is not counted. The task counts as work until its first poll. After that a
	/// future or stream woken but **not yet polled is not counted**, so the runtime can report
	/// settled (`is_settled`, `run_until_idle`, the drive interface's `settled`) while an item the
	/// stream has already been woken for is still unpolled. A blocking job is not counted while it
	/// runs. A [`Busy`](crate::exec::Busy) guard is counted whatever the task's tracking, so a
	/// producer that holds one is counted until it drops it. That is the point for a watcher that
	/// never ends, and a trap for a stream whose producer sends an item and then drops its guard:
	/// the item can reach the stream after the app was reported settled. Use `untracked` only for
	/// a stream that stays idle between items by nature, or whose producer keeps its guard until
	/// the item is certain to be seen; leave tracked a stream whose results a test or a golden
	/// must wait for. A timer ([`every`](Task::every), [`after`](Task::after)) is already not
	/// counted while it waits for its deadline, so it needs no `untracked`.
	pub fn untracked(self) -> Task<Msg> {
		self.shape(|action| action.tracked = false)
	}

	/// A name for panics, slow-poll warnings and the harness's list of what is still running.
	pub fn label(self, label: &'static str) -> Task<Msg> {
		self.shape(|action| action.label = label)
	}

	/// The task and a handle to it.
	pub fn with_handle(self) -> (Task<Msg>, TaskHandle) {
		let mut shared = None;
		for action in &self.actions {
			if let Action::Async(action) = action {
				debug_assert!(
					shared.is_none(),
					"with_handle needs exactly one async action"
				);
				shared = Some(Arc::clone(&action.shared));
			}
		}
		let shared = shared.expect("with_handle needs a task with an async action");
		(self, TaskHandle::new(shared))
	}
}

impl<Msg> Default for Task<Msg> {
	fn default() -> Self {
		Task::none()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn batching_keeps_order() {
		let task = Task::batch([Task::done(1), Task::none(), Task::done(2)]).and(Task::done(3));
		let messages: Vec<i32> = task
			.actions
			.into_iter()
			.filter_map(|action| match action {
				Action::Message(message) => Some(message),
				_ => None,
			})
			.collect();
		assert_eq!(messages, vec![1, 2, 3]);
	}

	#[test]
	fn none_is_none() {
		assert!(Task::<u8>::none().is_none());
		assert!(!Task::done(1_u8).is_none());
	}
}
