// Glyph runs positioned by `lintel-text`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Glyph runs positioned by `lintel-text`.
//!
//! A [`GlyphRun`] is what shaping hands the display list: a font, a size and positioned glyph
//! ids. Both renderers draw it from the same font bytes, so glyph outlines agree. Its fields are
//! those of `lintel-text`'s `GlyphRun` (font, size, glyphs, direction, text range) plus an origin
//! and a brush, so the hand-off is a field-for-field copy.

use std::ops::Range;
use std::sync::Arc;

use peniko::FontData;

use crate::paint::Brush;
use crate::shape::{Point, number};

/// One glyph: its id in the font and its position relative to the run's origin.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Glyph {
	/// The glyph id in the font.
	pub id: u32,
	/// Distance along the baseline from the run's origin.
	pub x: f32,
	/// Distance from the baseline, positive downward.
	pub y: f32,
}

/// A font with no data, for tests and for placeholders that draw nothing.
pub fn empty_font() -> FontData {
	FontData::new(peniko::Blob::new(Arc::new([])), 0)
}

/// A run of glyphs in one font at one size and one brush.
#[derive(Clone, Debug)]
pub struct GlyphRun {
	/// The font file's bytes and the face index inside it.
	pub font: FontData,
	/// The font size in logical pixels.
	pub size: f32,
	/// Where the run's baseline starts.
	pub origin: Point,
	/// The glyphs, left to right on screen (visual order, so a right-to-left run is already
	/// reversed).
	pub glyphs: Arc<[Glyph]>,
	/// The paint.
	pub brush: Brush,
	/// Whether the run is right to left.
	pub is_rtl: bool,
	/// The bytes of the source text the run covers, so selection and accessibility can map a glyph
	/// back to its characters.
	pub text_range: Range<usize>,
}

impl PartialEq for GlyphRun {
	fn eq(&self, other: &Self) -> bool {
		self.font.data.id() == other.font.data.id()
			&& self.font.index == other.font.index
			&& self.size == other.size
			&& self.origin == other.origin
			&& self.glyphs == other.glyphs
			&& self.brush == other.brush
			&& self.is_rtl == other.is_rtl
			&& self.text_range == other.text_range
	}
}

impl GlyphRun {
	/// The run moved by `dx` and `dy`.
	pub fn translated(&self, dx: f64, dy: f64) -> GlyphRun {
		GlyphRun {
			origin: Point::new(self.origin.x + dx, self.origin.y + dy),
			..self.clone()
		}
	}

	pub(crate) fn describe(&self) -> String {
		format!(
			"glyphs {} size={} at ({},{}) brush={}",
			self.glyphs.len(),
			number(f64::from(self.size)),
			number(self.origin.x),
			number(self.origin.y),
			crate::paint::describe(&self.brush)
		)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::paint::rgba8;
	use peniko::Blob;

	fn run() -> GlyphRun {
		GlyphRun {
			font: FontData::new(Blob::new(Arc::new([1_u8, 2, 3])), 0),
			size: 13.0,
			origin: Point::new(4.0, 10.0),
			glyphs: Arc::from([Glyph {
				id: 7,
				x: 0.0,
				y: 0.0,
			}]),
			brush: rgba8(255, 255, 255, 255),
			is_rtl: false,
			text_range: 0..1,
		}
	}

	#[test]
	fn translating_moves_only_the_origin() {
		let moved = run().translated(10.0, 5.0);
		assert_eq!(moved.origin, Point::new(14.0, 15.0));
		assert_eq!(moved.glyphs, run().glyphs);
	}

	#[test]
	fn a_run_describes_itself_the_same_way_every_time() {
		assert_eq!(
			run().describe(),
			"glyphs 1 size=13 at (4,10) brush=#ffffffff"
		);
	}
}
