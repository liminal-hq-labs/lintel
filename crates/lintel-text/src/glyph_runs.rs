// Glyph runs handed to `lintel-scene`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Glyph runs: the hand-off from shaped text to the display list.
//!
//! `lintel-scene`'s text run type was still a stub when this was written, so the hand-off is a
//! small struct defined here. It carries what both renderers' glyph APIs take (a font, a size and
//! positioned glyph ids), so the scene's `TextRun` is a field-for-field copy plus a colour and an
//! origin. The glyph positions are relative to the layout's top-left corner.

use std::ops::Range;
use std::sync::Arc;

use parley::{FontData, PositionedLayoutItem};

use crate::shaping::ShapedText;

/// A glyph placed by the shaper. `(x, y)` is the glyph's origin on the baseline, in logical
/// pixels from the layout's top-left corner. Identical to `vello_cpu::Glyph` and `vello::Glyph`.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Glyph {
	/// The glyph index in the font. 0 is the font's "missing glyph" box.
	pub id: u32,
	/// Horizontal position.
	pub x: f32,
	/// Baseline position.
	pub y: f32,
}

/// Glyphs of one font at one size, in one direction.
#[derive(Clone, Debug)]
pub struct GlyphRun {
	/// The font file the glyphs index into. Cheap to clone: it shares the bundled bytes.
	pub font: FontData,
	/// The size in logical pixels.
	pub size: f32,
	/// The glyphs, in the order the shaper emitted them (visual order).
	pub glyphs: Arc<[Glyph]>,
	/// Whether the run is right to left.
	pub is_rtl: bool,
	/// The bytes of the text the run covers.
	pub text_range: Range<usize>,
}

impl GlyphRun {
	/// How many glyphs are the font's "missing glyph" box.
	pub fn missing_glyphs(&self) -> usize {
		self.glyphs.iter().filter(|glyph| glyph.id == 0).count()
	}
}

impl ShapedText {
	/// The glyph runs of every line, ready to draw at the layout's origin.
	pub fn glyph_runs(&self) -> Vec<GlyphRun> {
		let mut out = Vec::new();
		for line in self.layout.lines() {
			for item in line.items() {
				let PositionedLayoutItem::GlyphRun(run) = item else {
					continue;
				};
				let glyphs: Arc<[Glyph]> = run
					.positioned_glyphs()
					.map(|glyph| Glyph {
						id: glyph.id,
						x: glyph.x,
						y: glyph.y,
					})
					.collect();
				out.push(GlyphRun {
					font: run.run().font().clone(),
					size: run.run().font_size(),
					glyphs,
					is_rtl: run.run().is_rtl(),
					text_range: run.run().text_range(),
				});
			}
		}
		out
	}

	/// How many glyphs, over the whole text, fell back to a font's "missing glyph" box.
	pub fn missing_glyphs(&self) -> usize {
		self.glyph_runs().iter().map(GlyphRun::missing_glyphs).sum()
	}
}
