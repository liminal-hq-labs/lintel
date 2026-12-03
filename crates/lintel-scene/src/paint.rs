// Colours, gradients and brushes, on Linebender's peniko types.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Colours, gradients and brushes, on Linebender's peniko types.
//!
//! The display list takes [`Brush`] wherever it paints, so a gradient is as easy to ask for as a
//! solid colour. Most of Lintel paints solid colours, and [`solid`] and [`rgba8`] build them.

pub use peniko::color::{AlphaColor, Srgb};
pub use peniko::{Brush, Gradient};

/// A colour as the display list stores it: sRGB with straight alpha.
pub type Colour = peniko::Color;

/// A solid brush of 8-bit sRGB channels.
pub fn rgba8(r: u8, g: u8, b: u8, a: u8) -> Brush {
	Brush::Solid(Colour::from_rgba8(r, g, b, a))
}

/// A solid brush of `colour`.
pub fn solid(colour: Colour) -> Brush {
	Brush::Solid(colour)
}

/// The `#rrggbbaa` form of a solid brush, or `gradient` for a gradient and `image` for an image.
/// The display list's text dump uses it so a golden reads the same everywhere.
pub fn describe(brush: &Brush) -> String {
	match brush {
		Brush::Solid(colour) => {
			let rgba = colour.to_rgba8();
			format!("#{:02x}{:02x}{:02x}{:02x}", rgba.r, rgba.g, rgba.b, rgba.a)
		}
		Brush::Gradient(_) => "gradient".to_string(),
		Brush::Image(_) => "image".to_string(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_solid_brush_reads_back_as_hex() {
		assert_eq!(describe(&rgba8(255, 170, 64, 255)), "#ffaa40ff");
		assert_eq!(describe(&rgba8(0, 0, 0, 0)), "#00000000");
	}
}
