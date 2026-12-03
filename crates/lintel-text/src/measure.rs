// The implementation of core's `TextMeasure` trait.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The implementation of core's `TextMeasure` trait.

use lintel_core::text_measure::TextMeasure;

use crate::shaping::{TextStyle, TextSystem};

/// A [`TextSystem`] bound to one [`TextStyle`], so it can stand where core wants a `TextMeasure`.
///
/// The trait carries no style, so core asks for a measurer per style (`system.measurer(style)`).
/// Measuring through it fills the same cache that painting reads, so a label is shaped once for
/// layout and again for nothing.
#[derive(Copy, Clone, Debug)]
pub struct Measurer<'a> {
	system: &'a TextSystem,
	style: TextStyle,
}

impl<'a> Measurer<'a> {
	/// Binds `system` to `style`.
	pub fn new(system: &'a TextSystem, style: TextStyle) -> Measurer<'a> {
		Measurer { system, style }
	}

	/// The style this measurer measures in.
	pub fn style(&self) -> TextStyle {
		self.style
	}
}

impl TextMeasure for Measurer<'_> {
	fn measure(&self, text: &str, max_width: Option<f32>) -> (f32, f32) {
		self.system.measure(text, &self.style, max_width)
	}
}
