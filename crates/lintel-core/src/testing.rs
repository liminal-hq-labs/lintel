// A deterministic text measurer for tests of anything built on core.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A deterministic text measurer for tests of anything built on core.
//!
//! [`FakeMeasure`] gives every character the same advance (half the font size) and wraps at the
//! character, so sizes, wrapping and glyph positions are exact numbers that do not depend on a
//! font file or a machine.

use std::sync::Arc;

use lintel_scene::paint::rgba8;
use lintel_scene::{Glyph, GlyphRun, Point};

use crate::text_measure::{TextMeasure, TextStyle};

/// The base UI style's size, which `measure` (the style-less method) assumes.
const BASE_SIZE: f32 = 13.0;
const BASE_LINE_HEIGHT: f32 = 13.0 * 1.45;

/// Half an em per character, one line high per `line_height`, wrapped at the character.
#[derive(Copy, Clone, Debug, Default)]
pub struct FakeMeasure;

impl FakeMeasure {
	fn layout(
		text: &str,
		size: f32,
		line_height: f32,
		max_width: Option<f32>,
	) -> (f32, f32, usize) {
		let advance = size / 2.0;
		let count = text.chars().count();
		if count == 0 {
			return (0.0, line_height, 1);
		}
		let per_line = match max_width {
			Some(width) => ((width / advance).floor() as usize).max(1),
			None => count,
		};
		let lines = count.div_ceil(per_line);
		let widest = count.min(per_line);
		(
			widest as f32 * advance,
			lines as f32 * line_height,
			per_line,
		)
	}
}

impl TextMeasure for FakeMeasure {
	fn measure(&self, text: &str, max_width: Option<f32>) -> (f32, f32) {
		let (width, height, _) = FakeMeasure::layout(text, BASE_SIZE, BASE_LINE_HEIGHT, max_width);
		(width, height)
	}

	fn measure_styled(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> (f32, f32) {
		let (width, height, _) =
			FakeMeasure::layout(text, style.size, style.line_height, max_width);
		(width, height)
	}

	fn glyph_runs(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> Vec<GlyphRun> {
		let (_, _, per_line) = FakeMeasure::layout(text, style.size, style.line_height, max_width);
		let advance = style.size / 2.0;
		let chars: Vec<char> = text.chars().collect();
		let mut offset = 0;
		let mut runs = Vec::new();
		for (line, chunk) in chars.chunks(per_line.max(1)).enumerate() {
			let glyphs: Arc<[Glyph]> = chunk
				.iter()
				.enumerate()
				.map(|(at, ch)| Glyph {
					id: *ch as u32,
					x: at as f32 * advance,
					y: 0.0,
				})
				.collect();
			let bytes: usize = chunk.iter().map(|ch| ch.len_utf8()).sum();
			runs.push(GlyphRun {
				font: lintel_scene::text_run::empty_font(),
				size: style.size,
				origin: Point::new(0.0, f64::from(line as f32 * style.line_height + style.size)),
				glyphs,
				brush: rgba8(0, 0, 0, 0),
				is_rtl: style.rtl,
				text_range: offset..offset + bytes,
			});
			offset += bytes;
		}
		runs
	}
}
