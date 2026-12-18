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
use crate::task::Task;

/// An application.
pub trait App: 'static {
	/// What happens in the app: a button pressed, a line streamed from a background task.
	type Msg: Send + 'static;

	/// Changes the model for `message`, and says what else to do.
	fn update(&mut self, message: Self::Msg) -> Task<Self::Msg>;

	/// The tree for the current model. Rebuilt after every message, so it must be cheap.
	fn view(&self) -> Element<Self::Msg>;

	/// The window's title, as assistive technology announces the window. Always from the
	/// catalogue, except for a document name, which is data.
	fn title(&self) -> UiText;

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
