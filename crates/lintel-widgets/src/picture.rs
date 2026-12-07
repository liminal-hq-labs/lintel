// The picture: a bitmap drawn into a box.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The picture: a bitmap drawn into a box.
//!
//! A picture is drawn as it is, with no tint and the same in every theme. It is read as an image
//! when it has a label and left out of the accessibility tree when it does not (a decoration).
//! It takes no pointer events. Its natural size is its pixel size in logical pixels; give the
//! element a width, a height or both to size it, and the picture keeps its proportions unless it
//! is told to [`Fit::Stretch`].

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::geometry::{Rect, Size};
use lintel_core::widget::{Access, AccessCx, Bounds, MeasureCx, PaintCx, Widget};
use lintel_i18n::UiText;
use lintel_scene::image::{Image, ImageFilter};

/// How a picture sits in a box whose shape is not its own.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Fit {
	/// As large as fits with its proportions kept, centred. The default.
	#[default]
	Contain,
	/// Stretched to fill the box.
	Stretch,
}

/// A bitmap in a box.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
	image: Image,
	label: Option<UiText>,
	filter: ImageFilter,
	fit: Fit,
}

impl Picture {
	/// A decorative picture: smooth, contained and not in the accessibility tree.
	pub fn new(image: Image) -> Picture {
		Picture {
			image,
			label: None,
			filter: ImageFilter::Smooth,
			fit: Fit::Contain,
		}
	}

	/// What the picture shows, for a screen reader. A picture with a label is an image in the
	/// accessibility tree.
	pub fn label(mut self, label: UiText) -> Picture {
		self.label = Some(label);
		self
	}

	/// How the picture is resampled (smooth unless asked otherwise).
	pub fn filter(mut self, filter: ImageFilter) -> Picture {
		self.filter = filter;
		self
	}

	/// How the picture sits in its box (contained unless asked otherwise).
	pub fn fit(mut self, fit: Fit) -> Picture {
		self.fit = fit;
		self
	}

	/// Where the picture is drawn inside `area`.
	fn placed(&self, area: Rect) -> Rect {
		let (width, height) = (f64::from(self.image.width), f64::from(self.image.height));
		if self.fit == Fit::Stretch || width == 0.0 || height == 0.0 {
			return area;
		}
		let scale = (area.width() / width).min(area.height() / height);
		let (drawn_width, drawn_height) = (width * scale, height * scale);
		let x = area.x0 + (area.width() - drawn_width) / 2.0;
		let y = area.y0 + (area.height() - drawn_height) / 2.0;
		Rect::new(x, y, x + drawn_width, y + drawn_height)
	}
}

impl<Msg: 'static> From<Picture> for Element<Msg> {
	fn from(picture: Picture) -> Self {
		Element::new(picture)
	}
}

impl<Msg: 'static> Widget<Msg> for Picture {
	fn measure(&self, _cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let (width, height) = (f64::from(self.image.width), f64::from(self.image.height));
		if width == 0.0 || height == 0.0 {
			return Size::new(0.0, 0.0);
		}
		// One known side gives the other by the picture's proportions.
		match (bounds.known_width, bounds.known_height) {
			(Some(known), None) => Size::new(f64::from(known), f64::from(known) * height / width),
			(None, Some(known)) => Size::new(f64::from(known) * width / height, f64::from(known)),
			(Some(known_width), Some(known_height)) => {
				Size::new(f64::from(known_width), f64::from(known_height))
			}
			(None, None) => match bounds.max_width {
				Some(max) if f64::from(max) < width => {
					Size::new(f64::from(max), f64::from(max) * height / width)
				}
				_ => Size::new(width, height),
			},
		}
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let area = self.placed(cx.rect());
		if area.is_zero_area() {
			return;
		}
		cx.image_with(&self.image, area, self.filter);
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let label = self.label.as_ref()?;
		let mut node = Node::new(Role::Image);
		node.set_label(label.resolve());
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}
