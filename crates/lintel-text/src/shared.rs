// Core's text measurement and glyph runs over a shaping system: what a window or a headless
// render draws text with.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! [`SharedText`]: the text system behind core's `TextMeasure`, with glyphs.
//!
//! [`Measurer`](crate::Measurer) only measures, with one style. A runtime that draws needs the
//! styles widgets ask for and the shaped runs, which this gives, so a program hands it to
//! `lintel_shell::run` or to a `Runtime` it renders to a picture. Each shaped run is copied field
//! for field into a `lintel-scene` glyph run.

use std::sync::Arc;

use crate::{Direction, Face, FontOptions, TextStyle as ShapedStyle, TextSystem};
use lintel_core::text_measure::{TextFamily, TextMeasure, TextStyle};
use lintel_scene::paint::rgba8;
use lintel_scene::{Glyph, GlyphRun, Point};

/// A shaping system with the bundled fonts, shared by whoever holds a clone. Cloning shares the cache.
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

	fn style(style: &TextStyle) -> ShapedStyle {
		let face = match style.family {
			TextFamily::Body => Face::Body,
			TextFamily::Heading => Face::Heading,
			TextFamily::Mono => Face::Mono,
		};
		let mut out = ShapedStyle::new(face, style.size);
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
		self.system.measure(text, &ShapedStyle::body(), max_width)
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
