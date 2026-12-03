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
}
