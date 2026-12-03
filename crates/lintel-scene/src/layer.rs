// Opacity layers and blend groups.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Opacity layers.
//!
//! A layer groups the items between a push and a pop and composites them together at one
//! opacity, so a faded button fades as one piece rather than showing its overlaps. Unfocused
//! window controls (0.55) and disabled widgets use it.

/// How a pushed layer composites onto what is beneath.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Layer {
	/// 0.0 is invisible and 1.0 is opaque.
	pub opacity: f32,
}

impl Layer {
	/// A layer at `opacity`, kept within 0.0 to 1.0.
	pub fn new(opacity: f32) -> Layer {
		Layer {
			opacity: if opacity.is_nan() {
				1.0
			} else {
				opacity.clamp(0.0, 1.0)
			},
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn opacity_stays_within_bounds() {
		assert_eq!(Layer::new(1.5).opacity, 1.0);
		assert_eq!(Layer::new(-1.0).opacity, 0.0);
		assert_eq!(Layer::new(f32::NAN).opacity, 1.0);
		assert_eq!(Layer::new(0.55).opacity, 0.55);
	}
}
