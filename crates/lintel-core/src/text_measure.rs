// The `TextMeasure` trait `lintel-text` implements.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The `TextMeasure` trait `lintel-text` implements, so core measures text without depending on
//! the text crate.

/// Measures a run of text. Widgets and layout call it; `lintel-text` implements it.
pub trait TextMeasure {
	/// The width and height, in logical pixels, of `text` laid out within `max_width`.
	fn measure(&self, text: &str, max_width: Option<f32>) -> (f32, f32);
}
