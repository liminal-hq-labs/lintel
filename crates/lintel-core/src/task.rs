// Tasks an update returns.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tasks an update returns.
//!
//! `update` changes the model and hands back a [`Task`]: more messages to run, window commands for
//! the shell, or background work that reports back through a [`Proxy`]. Core does not choose a
//! thread pool or an async runtime; background work is a closure the runtime runs on its own
//! thread.

use lintel_i18n::UiText;
use lintel_tokens::{ThemeId, ThemeOverride};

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

	/// Runs `work` on a background thread. It reports back by sending messages through the proxy
	/// it is given, which is how the remix builder streams the lines `rl` prints.
	pub fn spawn(work: impl FnOnce(Proxy<Msg>) + Send + 'static) -> Task<Msg> {
		Task {
			actions: vec![Action::Spawn(Box::new(work))],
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
