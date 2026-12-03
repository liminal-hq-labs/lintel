// The `TextMeasure` trait `lintel-text` implements.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The `TextMeasure` trait `lintel-text` implements, so core measures and paints text without
//! depending on the text crate.
//!
//! The first method, [`measure`](TextMeasure::measure), is the scaffold's original. The two with
//! default bodies were added so widgets can ask for a style and for glyphs; an implementation that
//! only has `measure` still compiles and draws no text until it overrides them.

use lintel_scene::GlyphRun;
use lintel_tokens::TypeStyle;

/// Which bundled family a text style uses.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextFamily {
	/// Inter: body and UI text.
	#[default]
	Body,
	/// Space Grotesk: headings.
	Heading,
	/// JetBrains Mono: code and logs.
	Mono,
}

/// What a run of text looks like, apart from its colour.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct TextStyle {
	/// The family.
	pub family: TextFamily,
	/// Size in logical pixels.
	pub size: f32,
	/// Weight, 100 to 900.
	pub weight: u16,
	/// Line height in logical pixels.
	pub line_height: f32,
	/// The paragraph's base direction is right to left, so text aligned to the start sits at the
	/// right and neutral characters resolve the right way.
	pub rtl: bool,
}

impl TextStyle {
	/// A style from a design token (`ui-base`, `app-heading`, ...).
	pub fn from_token(token: &TypeStyle, rtl: bool) -> TextStyle {
		TextStyle {
			family: match token.family.as_str() {
				"heading" => TextFamily::Heading,
				"mono" => TextFamily::Mono,
				_ => TextFamily::Body,
			},
			size: token.size,
			weight: token.weight,
			line_height: token.size * token.line_height,
			rtl,
		}
	}
}

/// Measures and shapes runs of text. Widgets and layout call it; `lintel-text` implements it.
pub trait TextMeasure {
	/// The width and height, in logical pixels, of `text` laid out within `max_width`, in the
	/// default body style.
	fn measure(&self, text: &str, max_width: Option<f32>) -> (f32, f32);

	/// As [`measure`](TextMeasure::measure), in `style`. The default ignores the style.
	fn measure_styled(&self, text: &str, _style: &TextStyle, max_width: Option<f32>) -> (f32, f32) {
		self.measure(text, max_width)
	}

	/// The glyph runs of `text` in `style`, laid out within `max_width`. Positions are relative
	/// to the top left corner of the text block, with each run's origin on its baseline, and in
	/// visual order. The brush is left for the caller to set. The default draws nothing.
	fn glyph_runs(
		&self,
		_text: &str,
		_style: &TextStyle,
		_max_width: Option<f32>,
	) -> Vec<GlyphRun> {
		Vec::new()
	}
}
