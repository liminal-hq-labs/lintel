// Real text for tests: `lintel-text` behind core's `TextMeasure`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Real text for tests: `lintel-text` behind core's `TextMeasure`.
//!
//! `lintel-text`'s own `Measurer` implements only `measure` and binds one style, and draws no
//! glyphs. This adapter implements `measure_styled` and `glyph_runs` as well, so a golden shows
//! real shaped text from the bundled fonts. It copies each shaped run field for field into a
//! `lintel-scene` glyph run, as UIK-70 says the hand-off is.

use std::sync::Arc;

use lintel_core::text_measure::{TextFamily, TextMeasure, TextStyle};
use lintel_scene::paint::rgba8;
use lintel_scene::{Glyph, GlyphRun, Point};
use lintel_text::{Direction, Face, FontOptions, TextSystem};

/// A shaping system shared by the harness and the runtime it drives. Cloning shares the cache.
#[derive(Clone)]
pub struct SharedText {
	system: Arc<TextSystem>,
}

impl SharedText {
	/// A shaping system with the bundled fonts only, so output never depends on the host's fonts.
	pub fn new() -> SharedText {
		SharedText {
			system: Arc::new(TextSystem::new(FontOptions::bundled_only())),
		}
	}

	fn style(style: &TextStyle) -> lintel_text::TextStyle {
		let face = match style.family {
			TextFamily::Body => Face::Body,
			TextFamily::Heading => Face::Heading,
			TextFamily::Mono => Face::Mono,
		};
		let mut out = lintel_text::TextStyle::new(face, style.size);
		out.line_height = (style.size > 0.0).then(|| style.line_height / style.size);
		out.direction = if style.rtl {
			Direction::Rtl
		} else {
			Direction::Ltr
		};
		out
	}
}

impl Default for SharedText {
	fn default() -> Self {
		SharedText::new()
	}
}

impl TextMeasure for SharedText {
	fn measure(&self, text: &str, max_width: Option<f32>) -> (f32, f32) {
		self.system
			.measure(text, &lintel_text::TextStyle::body(), max_width)
	}

	fn measure_styled(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> (f32, f32) {
		self.system
			.measure(text, &SharedText::style(style), max_width)
	}

	fn glyph_runs(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> Vec<GlyphRun> {
		let lintel_style = SharedText::style(style);
		let shaped = self.system.shape(text, &lintel_style, max_width);
		// A right-to-left paragraph with a wrap width is shaped flush right inside that width.
		// Core places the block itself, by its measured width, so move the glyphs from the right
		// edge of the wrap width to the right edge of the block.
		let shift = match max_width {
			Some(max) if style.rtl => self.system.measure(text, &lintel_style, Some(max)).0 - max,
			_ => 0.0,
		};
		shaped
			.glyph_runs()
			.into_iter()
			.filter(|run| !run.glyphs.is_empty())
			.map(|run| {
				// The shaper positions glyphs from the block's top left; core wants each run's
				// origin on its baseline, with glyphs relative to it.
				let baseline = run.glyphs[0].y;
				GlyphRun {
					font: run.font,
					size: run.size,
					origin: Point::new(0.0, f64::from(baseline)),
					glyphs: run
						.glyphs
						.iter()
						.map(|glyph| Glyph {
							id: glyph.id,
							x: glyph.x + shift,
							y: glyph.y - baseline,
						})
						.collect(),
					brush: rgba8(0, 0, 0, 0),
					is_rtl: run.is_rtl,
					text_range: run.text_range,
				}
			})
			.collect()
	}
}
