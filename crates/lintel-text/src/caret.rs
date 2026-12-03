// Caret and selection geometry.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Caret and selection geometry on [`ShapedText`].
//!
//! Positions are byte indices into the shaped text, always on a grapheme boundary. Inside a
//! ligature (Arabic lam-alef, a programming ligature in JetBrains Mono) each character still gets
//! its own caret stop: the ligature's advance is divided evenly between the characters it covers.
//! At a change of direction one index has two places on screen; the [`Affinity`] picks the side.

use std::ops::Range;

pub use parley::Affinity;
use parley::{Cluster, Cursor, Selection};

use crate::shaping::ShapedText;

/// A rectangle in logical pixels from the layout's top-left corner.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Rect {
	/// Left edge.
	pub x0: f32,
	/// Top edge.
	pub y0: f32,
	/// Right edge.
	pub x1: f32,
	/// Bottom edge.
	pub y1: f32,
}

impl Rect {
	/// The width.
	pub fn width(&self) -> f32 {
		self.x1 - self.x0
	}

	/// The height.
	pub fn height(&self) -> f32 {
		self.y1 - self.y0
	}
}

impl From<parley::BoundingBox> for Rect {
	fn from(value: parley::BoundingBox) -> Rect {
		Rect {
			x0: value.x0 as f32,
			y0: value.y0 as f32,
			x1: value.x1 as f32,
			y1: value.y1 as f32,
		}
	}
}

/// A place between two characters: a byte index and the side it attaches to.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Caret {
	cursor: Cursor,
}

impl Caret {
	/// The byte index into the text.
	pub fn index(&self) -> usize {
		self.cursor.index()
	}

	/// Which side of a change of direction the caret is drawn on.
	pub fn affinity(&self) -> Affinity {
		self.cursor.affinity()
	}
}

/// One place the caret can stop, in logical order.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CaretStop {
	/// The byte index.
	pub index: usize,
	/// The caret's x position, in logical pixels.
	pub x: f32,
	/// The line it sits on.
	pub line: usize,
}

impl ShapedText {
	/// The caret at byte `index`, moved back to the start of the grapheme it falls in. An index
	/// past the end is the end of the text.
	pub fn caret_at(&self, index: usize, affinity: Affinity) -> Caret {
		Caret {
			cursor: Cursor::from_byte_index(&self.layout, index, affinity),
		}
	}

	/// The caret nearest the point `(x, y)`: where a click lands.
	pub fn caret_at_point(&self, x: f32, y: f32) -> Caret {
		Caret {
			cursor: Cursor::from_point(&self.layout, x, y),
		}
	}

	/// The rectangle to draw for `caret`, `width` logical pixels wide.
	pub fn caret_rect(&self, caret: Caret, width: f32) -> Rect {
		caret.cursor.geometry(&self.layout, width).into()
	}

	/// The caret one grapheme to the right on screen (the Right arrow key), whatever the direction
	/// of the text it crosses.
	pub fn caret_right(&self, caret: Caret) -> Caret {
		Caret {
			cursor: caret.cursor.next_visual(&self.layout),
		}
	}

	/// The caret one grapheme to the left on screen (the Left arrow key).
	pub fn caret_left(&self, caret: Caret) -> Caret {
		Caret {
			cursor: caret.cursor.previous_visual(&self.layout),
		}
	}

	/// The caret one word to the right on screen.
	pub fn caret_word_right(&self, caret: Caret) -> Caret {
		Caret {
			cursor: caret.cursor.next_visual_word(&self.layout),
		}
	}

	/// The caret one word to the left on screen.
	pub fn caret_word_left(&self, caret: Caret) -> Caret {
		Caret {
			cursor: caret.cursor.previous_visual_word(&self.layout),
		}
	}

	/// Every place the caret can stop, in logical order, ending with the end of the text. A
	/// ligature contributes one stop per character it covers.
	pub fn caret_stops(&self) -> Vec<CaretStop> {
		let mut stops = Vec::new();
		let mut index = 0;
		while index < self.text().len() {
			let Some(cluster) = Cluster::from_byte_index(&self.layout, index) else {
				break;
			};
			let range = cluster.text_range();
			if range.start == index {
				let caret = self.caret_at(index, Affinity::Downstream);
				stops.push(CaretStop {
					index,
					x: self.caret_rect(caret, 1.0).x0,
					line: cluster.path().line_index(),
				});
			}
			index = range.end.max(index + 1);
		}
		let end = self.caret_at(self.text().len(), Affinity::Upstream);
		stops.push(CaretStop {
			index: self.text().len(),
			x: self.caret_rect(end, 1.0).x0,
			line: self.line_count().saturating_sub(1),
		});
		stops
	}

	/// The rectangles to fill for the selection of `range` (byte indices), one or more per line.
	pub fn selection_rects(&self, range: Range<usize>) -> Vec<Rect> {
		let anchor = Cursor::from_byte_index(&self.layout, range.start, Affinity::Downstream);
		let focus = Cursor::from_byte_index(&self.layout, range.end, Affinity::Upstream);
		Selection::new(anchor, focus)
			.geometry(&self.layout)
			.into_iter()
			.map(|(rect, _line)| rect.into())
			.collect()
	}
}
