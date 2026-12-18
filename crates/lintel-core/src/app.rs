// The Elm-style app loop: `update` and `view`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Elm-style app loop: `update` and `view`.
//!
//! An app is a model, a message type, an `update` that changes the model and may return a
//! [`Task`], and a `view` that builds the element tree for the current model. The
//! [`Runtime`](crate::runtime::Runtime) rebuilds the view after each message.

use lintel_i18n::UiText;

use lintel_tokens::OverrideError;

use crate::appearance::Appearance;
use crate::element::Element;
use crate::exec::TaskFailure;
use crate::task::Task;

/// An application.
pub trait App: 'static {
	/// What happens in the app: a button pressed, a line streamed from a background task.
	type Msg: Send + 'static;

	/// Changes the model for `message`, and says what else to do.
	fn update(&mut self, message: Self::Msg) -> Task<Self::Msg>;

	/// The tree for the current model. Rebuilt after every message, so it must be cheap.
	fn view(&self) -> Element<Self::Msg>;

	/// The app's name, from the catalogue. It is the window's title (the task bar, Alt+Tab, what
	/// assistive technology announces) when the app has no [`instance_title`](App::instance_title).
	/// An app written before the split may still return its document's name here; the window title
	/// is then that name, and the title bar's centre stays whatever the app built.
	fn title(&self) -> UiText;

	/// The name of what the window holds: the open document, scanner or project, data and not a
	/// catalogue string. `None` (the default) when there is none. It is the window's title in place
	/// of [`title`](App::title), and the text the app puts in the title bar's centre with
	/// `TitleBar::instance_title`; the app's own name belongs on the app menu button.
	fn instance_title(&self) -> Option<UiText> {
		None
	}

	/// The title the operating system shows for the window and assistive technology announces:
	/// the instance's name, or the app's name when there is no instance. Not for the app to
	/// override; override [`title`](App::title) and [`instance_title`](App::instance_title).
	fn window_title(&self) -> UiText {
		self.instance_title().unwrap_or_else(|| self.title())
	}

	/// The system's appearance changed (the first time is when the window opens): light or dark,
	/// accent, reduced motion, text scale, the window button layout. Core has already acted on
	/// what it can; keep what the view needs (the button layout, the accent) in the model. Does
	/// nothing by default.
	fn appearance_changed(&mut self, _appearance: &Appearance) -> Task<Self::Msg> {
		Task::none()
	}

	/// An app-level colour override was not applied: a name that is no role cannot get this far,
	/// so it is text or a focus ring that the override would have taken below its minimum contrast
	/// on the theme being drawn. When it comes from [`Command::SetThemeOverride`](
	/// crate::task::Command::SetThemeOverride) the previous override stays; when a theme change
	/// finds the override breaks the new theme, that theme is drawn without it and the override is
	/// kept for the next change. Core has already written the report to standard error. Does
	/// nothing by default.
	fn theme_override_rejected(&mut self, _error: &OverrideError) -> Task<Self::Msg> {
		Task::none()
	}

	/// The window's logical width changed (the first time is when the window opens). Keep it in
	/// the model and return true when the view fits itself to the width, as a ribbon does, so
	/// the view is rebuilt. Does nothing by default, so a window that is only resized is laid out
	/// again and not rebuilt.
	fn width_changed(&mut self, _width: f32) -> bool {
		false
	}

	/// Called once for each window, before its first frame is painted, after the first
	/// [`appearance_changed`](App::appearance_changed) and [`width_changed`](App::width_changed)
	/// and before any message from a task is handled. Start long-lived work here. A task it returns
	/// is running when the first frame is on screen. The same in every runner: the window, the
	/// headless runner, the test harness and the drive interface. Does nothing by default.
	fn started(&mut self) -> Task<Self::Msg> {
		Task::none()
	}

	/// A task panicked: a poll of a future or stream, or a blocking job. Nothing more comes from
	/// it, and nothing is delivered for it. Does nothing but report by default: the label and the
	/// panic's text go to standard error.
	fn task_failed(&mut self, failure: &TaskFailure) -> Task<Self::Msg> {
		eprintln!(
			"lintel: the task {:?} panicked: {}",
			failure.label, failure.message
		);
		Task::none()
	}

	/// A number the app chooses for the state its next view shows (Platen: a counter it bumps when
	/// an adjusted tile lands). The shell records it with each painted frame in the drive
	/// interface's frame log, so a test can wait for the first frame that shows a given state and
	/// read when it reached the screen. Nothing calls it without the drive feature. 0 by default.
	fn frame_stamp(&self) -> u64 {
		0
	}

	/// The person asked to close the main window (its close button, or the platform's own way).
	/// Return `None` to let it close. Return a message to keep the window open and run that
	/// message instead, as an app does to ask "Save changes?" first; the app quits itself with
	/// [`Command::Quit`](crate::task::Command::Quit) when it is ready. Does nothing by default.
	fn close_requested(&mut self) -> Option<Self::Msg> {
		None
	}
}
