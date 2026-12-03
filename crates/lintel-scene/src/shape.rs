// Fills, strokes, rounded rectangles and paths.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Fills, strokes, rounded rectangles and paths: the geometry the display list paints.
//!
//! Geometry is kurbo's, in logical pixels. A [`Shape`] is a rectangle, a rounded rectangle or a
//! path, so the common cases never allocate.

pub use peniko::kurbo::{BezPath, Insets, Point, Rect, RoundedRect, Size, Vec2};

/// What a fill, stroke or clip covers.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
	/// A rectangle.
	Rect(Rect),
	/// A rectangle with rounded corners.
	RoundedRect(RoundedRect),
	/// Any path.
	Path(BezPath),
}

impl Shape {
	/// The smallest rectangle that holds the shape.
	pub fn bounding_box(&self) -> Rect {
		use peniko::kurbo::Shape as _;
		match self {
			Shape::Rect(rect) => *rect,
			Shape::RoundedRect(rect) => rect.bounding_box(),
			Shape::Path(path) => path.bounding_box(),
		}
	}
}

impl From<Rect> for Shape {
	fn from(rect: Rect) -> Self {
		Shape::Rect(rect)
	}
}

impl From<RoundedRect> for Shape {
	fn from(rect: RoundedRect) -> Self {
		Shape::RoundedRect(rect)
	}
}

impl From<BezPath> for Shape {
	fn from(path: BezPath) -> Self {
		Shape::Path(path)
	}
}

impl Shape {
	/// A rectangle with one radius on every corner. A radius of zero or less is a plain rectangle.
	pub fn rounded(rect: Rect, radius: f64) -> Shape {
		if radius > 0.0 {
			Shape::RoundedRect(RoundedRect::from_rect(rect, radius))
		} else {
			Shape::Rect(rect)
		}
	}

	/// A line from the shape's description: `rect`, `rrect` or `path`, with its numbers rounded to
	/// two places, for the text dump.
	pub(crate) fn describe(&self) -> String {
		match self {
			Shape::Rect(rect) => format!("rect {}", rect_text(*rect)),
			Shape::RoundedRect(rect) => {
				let radii = rect.radii();
				format!(
					"rrect {} r={}",
					rect_text(rect.rect()),
					number(radii.top_left)
				)
			}
			Shape::Path(path) => format!("path {} elements", path.elements().len()),
		}
	}
}

/// A number with at most two decimal places and no trailing zeros.
pub(crate) fn number(value: f64) -> String {
	let text = format!("{value:.2}");
	let text = text.trim_end_matches('0').trim_end_matches('.');
	if text == "-0" || text.is_empty() {
		"0".to_string()
	} else {
		text.to_string()
	}
}

pub(crate) fn rect_text(rect: Rect) -> String {
	format!(
		"({},{} {}x{})",
		number(rect.x0),
		number(rect.y0),
		number(rect.width()),
		number(rect.height())
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn numbers_drop_trailing_zeros() {
		assert_eq!(number(12.0), "12");
		assert_eq!(number(12.5), "12.5");
		assert_eq!(number(0.126), "0.13");
		assert_eq!(number(-0.001), "0");
	}

	#[test]
	fn a_zero_radius_is_a_plain_rectangle() {
		let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
		assert_eq!(Shape::rounded(rect, 0.0), Shape::Rect(rect));
		assert!(matches!(Shape::rounded(rect, 4.0), Shape::RoundedRect(_)));
	}

	#[test]
	fn the_bounding_box_of_each_shape() {
		let rect = Rect::new(1.0, 2.0, 11.0, 22.0);
		assert_eq!(Shape::from(rect).bounding_box(), rect);
		assert_eq!(Shape::rounded(rect, 3.0).bounding_box(), rect);
		let mut path = BezPath::new();
		path.move_to((0.0, 0.0));
		path.line_to((4.0, 0.0));
		path.line_to((4.0, 6.0));
		path.close_path();
		assert_eq!(
			Shape::from(path).bounding_box(),
			Rect::new(0.0, 0.0, 4.0, 6.0)
		);
	}
}
