// The display list that both backends draw.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The display list that both backends draw.
//!
//! Core paints into a [`DisplayList`]; the CPU and GPU backends draw it. There is one paint path
//! in the widgets. The list is plain data: it can be cloned, compared and dumped as text, which is
//! how the tests read what a widget painted.

use std::fmt::Write as _;

use crate::image::{Image, ImageFilter, NineSlice};
use crate::layer::Layer;
use crate::paint::{self, Brush};
use crate::shape::{Rect, Shape, number, rect_text};
use crate::text_run::GlyphRun;

/// One paint operation, in logical pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
	/// Fills a shape.
	Fill {
		/// What to cover.
		shape: Shape,
		/// The paint.
		brush: Brush,
	},
	/// Strokes the outline of a shape, centred on the edge.
	Stroke {
		/// The outline.
		shape: Shape,
		/// Line width in logical pixels.
		width: f64,
		/// The paint.
		brush: Brush,
	},
	/// Draws a glyph run.
	Glyphs(GlyphRun),
	/// Draws an image stretched to a rectangle.
	Image {
		/// The pixels.
		image: Image,
		/// Where to draw them.
		dest: Rect,
		/// How they are resampled.
		filter: ImageFilter,
	},
	/// Draws a nine-slice image stretched to a rectangle.
	NineSlice {
		/// The image and its fixed edges.
		slice: NineSlice,
		/// Where to draw it.
		dest: Rect,
	},
	/// Starts clipping to a shape, until the matching [`Item::PopClip`].
	PushClip(Shape),
	/// Ends the last clip.
	PopClip,
	/// Starts a group composited at one opacity, until the matching [`Item::PopLayer`].
	PushLayer(Layer),
	/// Ends the last layer.
	PopLayer,
}

/// A list of paint operations, in drawing order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayList {
	items: Vec<Item>,
}

impl DisplayList {
	/// An empty list.
	pub fn new() -> DisplayList {
		DisplayList::default()
	}

	/// An empty list with room for `capacity` items, so a frame does not reallocate.
	pub fn with_capacity(capacity: usize) -> DisplayList {
		DisplayList {
			items: Vec::with_capacity(capacity),
		}
	}

	/// The items, in drawing order.
	pub fn items(&self) -> &[Item] {
		&self.items
	}

	/// How many items the list holds.
	pub fn len(&self) -> usize {
		self.items.len()
	}

	/// Whether the list holds nothing.
	pub fn is_empty(&self) -> bool {
		self.items.is_empty()
	}

	/// Empties the list and keeps its allocation.
	pub fn clear(&mut self) {
		self.items.clear();
	}

	/// Appends any item.
	pub fn push(&mut self, item: Item) {
		self.items.push(item);
	}

	/// Fills a shape.
	pub fn fill(&mut self, shape: impl Into<Shape>, brush: impl Into<Brush>) {
		self.items.push(Item::Fill {
			shape: shape.into(),
			brush: brush.into(),
		});
	}

	/// Strokes the outline of a shape.
	pub fn stroke(&mut self, shape: impl Into<Shape>, width: f64, brush: impl Into<Brush>) {
		self.items.push(Item::Stroke {
			shape: shape.into(),
			width,
			brush: brush.into(),
		});
	}

	/// Draws a glyph run.
	pub fn glyphs(&mut self, run: GlyphRun) {
		self.items.push(Item::Glyphs(run));
	}

	/// Draws an image stretched to `dest`.
	pub fn image(&mut self, image: Image, dest: Rect) {
		self.image_with(image, dest, ImageFilter::default());
	}

	/// Draws an image stretched to `dest`, resampled with `filter`.
	pub fn image_with(&mut self, image: Image, dest: Rect, filter: ImageFilter) {
		self.items.push(Item::Image {
			image,
			dest,
			filter,
		});
	}

	/// Draws a nine-slice image stretched to `dest`.
	pub fn nine_slice(&mut self, slice: NineSlice, dest: Rect) {
		self.items.push(Item::NineSlice { slice, dest });
	}

	/// Starts clipping to a shape.
	pub fn push_clip(&mut self, shape: impl Into<Shape>) {
		self.items.push(Item::PushClip(shape.into()));
	}

	/// Ends the last clip.
	pub fn pop_clip(&mut self) {
		self.items.push(Item::PopClip);
	}

	/// Starts an opacity layer.
	pub fn push_layer(&mut self, opacity: f32) {
		self.items.push(Item::PushLayer(Layer::new(opacity)));
	}

	/// Ends the last opacity layer.
	pub fn pop_layer(&mut self) {
		self.items.push(Item::PopLayer);
	}

	/// Whether every clip and layer that was pushed has been popped, and none is popped twice.
	pub fn is_balanced(&self) -> bool {
		let (mut clips, mut layers) = (0_usize, 0_usize);
		for item in &self.items {
			match item {
				Item::PushClip(_) => clips += 1,
				Item::PushLayer(_) => layers += 1,
				Item::PopClip => match clips.checked_sub(1) {
					Some(left) => clips = left,
					None => return false,
				},
				Item::PopLayer => match layers.checked_sub(1) {
					Some(left) => layers = left,
					None => return false,
				},
				_ => {}
			}
		}
		clips == 0 && layers == 0
	}

	/// The list as text, one line per item with clips and layers indented. Numbers are rounded to
	/// two places, so a golden reads the same on every machine.
	pub fn describe(&self) -> String {
		let mut out = String::new();
		let mut depth = 0_usize;
		for item in &self.items {
			if matches!(item, Item::PopClip | Item::PopLayer) {
				depth = depth.saturating_sub(1);
			}
			for _ in 0..depth {
				out.push_str("  ");
			}
			match item {
				Item::Fill { shape, brush } => {
					let _ = write!(out, "fill {} {}", shape.describe(), paint::describe(brush));
				}
				Item::Stroke {
					shape,
					width,
					brush,
				} => {
					let _ = write!(
						out,
						"stroke {} w={} {}",
						shape.describe(),
						number(*width),
						paint::describe(brush)
					);
				}
				Item::Glyphs(run) => out.push_str(&run.describe()),
				Item::Image {
					image,
					dest,
					filter,
				} => {
					let _ = write!(
						out,
						"image {}x{} at {}",
						image.width,
						image.height,
						rect_text(*dest)
					);
					if *filter == ImageFilter::Nearest {
						out.push_str(" nearest");
					}
				}
				Item::NineSlice { slice, dest } => {
					let _ = write!(
						out,
						"nine-slice {}x{} at {}",
						slice.image.width,
						slice.image.height,
						rect_text(*dest)
					);
				}
				Item::PushClip(shape) => {
					let _ = write!(out, "clip {}", shape.describe());
					depth += 1;
				}
				Item::PopClip => out.push_str("end clip"),
				Item::PushLayer(layer) => {
					let _ = write!(out, "layer opacity={}", number(f64::from(layer.opacity)));
					depth += 1;
				}
				Item::PopLayer => out.push_str("end layer"),
			}
			out.push('\n');
		}
		out
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::paint::rgba8;
	use crate::shape::Rect;

	#[test]
	fn a_list_describes_what_was_painted() {
		let mut list = DisplayList::new();
		list.push_layer(0.55);
		list.push_clip(Shape::rounded(Rect::new(0.0, 0.0, 40.0, 20.0), 4.0));
		list.fill(Rect::new(0.0, 0.0, 40.0, 20.0), rgba8(10, 20, 30, 255));
		list.stroke(
			Shape::rounded(Rect::new(1.0, 1.0, 39.0, 19.0), 3.0),
			2.0,
			rgba8(255, 170, 64, 255),
		);
		list.pop_clip();
		list.pop_layer();
		assert_eq!(
			list.describe(),
			"layer opacity=0.55\n  clip rrect (0,0 40x20) r=4\n    fill rect (0,0 40x20) #0a141eff\n    stroke rrect (1,1 38x18) r=3 w=2 #ffaa40ff\n  end clip\nend layer\n"
		);
		assert!(list.is_balanced());
	}

	#[test]
	fn an_unmatched_pop_or_push_is_unbalanced() {
		let mut list = DisplayList::new();
		list.pop_clip();
		assert!(!list.is_balanced());
		let mut list = DisplayList::new();
		list.push_layer(1.0);
		assert!(!list.is_balanced());
		list.pop_layer();
		assert!(list.is_balanced());
	}

	#[test]
	fn clearing_keeps_the_allocation() {
		let mut list = DisplayList::with_capacity(8);
		list.fill(Rect::new(0.0, 0.0, 1.0, 1.0), rgba8(0, 0, 0, 255));
		list.clear();
		assert!(list.is_empty());
		assert!(list.items.capacity() >= 8);
	}
}
