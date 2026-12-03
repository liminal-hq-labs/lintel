// Raster images, including the nine-slice shadow images.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Raster images, including the nine-slice shadow images.
//!
//! Shadows are blurred once per theme load on the CPU and drawn as nine-slice images by both
//! backends, so they are deterministic and cheap. The display list only carries them.

use std::sync::Arc;

use crate::shape::Insets;

/// A premultiplied RGBA8 image, shared so cloning a display list does not copy pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
	/// Width in pixels.
	pub width: u32,
	/// Height in pixels.
	pub height: u32,
	/// `width * height * 4` bytes, row by row, premultiplied.
	pub pixels: Arc<[u8]>,
}

impl Image {
	/// An image from its pixels, or `None` when the byte count does not match the size.
	pub fn new(width: u32, height: u32, pixels: impl Into<Arc<[u8]>>) -> Option<Image> {
		let pixels = pixels.into();
		let expected = (width as usize)
			.checked_mul(height as usize)?
			.checked_mul(4)?;
		(pixels.len() == expected).then_some(Image {
			width,
			height,
			pixels,
		})
	}
}

/// An image whose corners keep their size and whose edges and middle stretch, so one small image
/// draws a shadow or a border at any size.
#[derive(Clone, Debug, PartialEq)]
pub struct NineSlice {
	/// The source image.
	pub image: Image,
	/// How much of each edge of the image is fixed, in the image's own pixels.
	pub insets: Insets,
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_image_needs_exactly_four_bytes_a_pixel() {
		assert!(Image::new(2, 2, vec![0_u8; 16]).is_some());
		assert!(Image::new(2, 2, vec![0_u8; 15]).is_none());
		assert!(Image::new(u32::MAX, u32::MAX, vec![0_u8; 4]).is_none());
	}
}
