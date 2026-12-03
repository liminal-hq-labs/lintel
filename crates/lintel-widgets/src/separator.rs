// The separator: a hairline between groups.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The separator: a hairline between groups.
//!
//! It is decoration. It takes no pointer events and leaves no node in the accessibility tree.

use lintel_core::element::Element;
use lintel_core::geometry::{Rect, Size};
use lintel_core::widget::{Bounds, MeasureCx, PaintCx, Widget};

use crate::control::HAIRLINE;

/// Which way a separator runs.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
	/// A horizontal line that fills the width.
	#[default]
	Horizontal,
	/// A vertical line that fills the height.
	Vertical,
}

/// A hairline in the subtle border colour.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Separator {
	orientation: Orientation,
}

impl Separator {
	/// A horizontal separator.
	pub fn horizontal() -> Separator {
		Separator {
			orientation: Orientation::Horizontal,
		}
	}

	/// A vertical separator.
	pub fn vertical() -> Separator {
		Separator {
			orientation: Orientation::Vertical,
		}
	}

	/// Which way it runs.
	pub fn orientation(&self) -> Orientation {
		self.orientation
	}
}

impl<Msg: 'static> From<Separator> for Element<Msg> {
	fn from(separator: Separator) -> Self {
		Element::new(separator)
	}
}

impl<Msg: 'static> Widget<Msg> for Separator {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		match self.orientation {
			Orientation::Horizontal => Size::new(0.0, HAIRLINE),
			Orientation::Vertical => Size::new(HAIRLINE, 0.0),
		}
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let line = match self.orientation {
			Orientation::Horizontal => Rect::new(rect.x0, rect.y0, rect.x1, rect.y0 + HAIRLINE),
			Orientation::Vertical => Rect::new(rect.x0, rect.y0, rect.x0 + HAIRLINE, rect.y1),
		};
		let colour = cx.theme().border.subtle;
		cx.fill(line, colour);
	}

	fn hit_testable(&self) -> bool {
		false
	}
}
