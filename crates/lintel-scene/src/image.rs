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

/// How an image is resampled when it is drawn at a size other than its own.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ImageFilter {
	/// Smooth: bilinear when the picture is drawn larger or the same, and an exact area average
	/// when it is drawn smaller, so a large factor of shrinking does not drop pixels. The default.
	#[default]
	Smooth,
	/// The nearest source pixel, for crisp pixels (a screenshot of a low-resolution screen, a
	/// pixel-art mock).
	Nearest,
}

impl ImageFilter {
	/// The size, in device pixels, that `image` is resampled to before it is drawn into a destination
	/// of `width` by `height` logical pixels at `scale`: a smooth image drawn smaller than itself is
	/// averaged down to the destination's size (never below one pixel), and every other case keeps
	/// the image's own size and is sampled as drawn. Both backends use it, so they average alike.
	pub fn resample_size(self, image: &Image, width: f64, height: f64, scale: f64) -> (u32, u32) {
		if self == ImageFilter::Nearest {
			return (image.width, image.height);
		}
		let device = |logical: f64, own: u32| ((logical * scale).round().max(1.0) as u32).min(own);
		(device(width, image.width), device(height, image.height))
	}
}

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

impl Image {
	/// An image from straight (not premultiplied) RGBA8 bytes, the form a decoder gives: each
	/// colour channel is multiplied by its alpha, rounded to nearest. `None` when the byte count
	/// does not match the size.
	pub fn from_rgba8(width: u32, height: u32, straight: &[u8]) -> Option<Image> {
		let expected = (width as usize)
			.checked_mul(height as usize)?
			.checked_mul(4)?;
		if straight.len() != expected {
			return None;
		}
		let mut pixels = Vec::with_capacity(expected);
		for pixel in straight.as_chunks::<4>().0 {
			let alpha = u32::from(pixel[3]);
			// (c * a + 127) / 255 is exact rounding for 8-bit values, and integer-only so it is the
			// same on every machine.
			let scale = |channel: u8| ((u32::from(channel) * alpha + 127) / 255) as u8;
			pixels.extend_from_slice(&[
				scale(pixel[0]),
				scale(pixel[1]),
				scale(pixel[2]),
				pixel[3],
			]);
		}
		Image::new(width, height, pixels)
	}

	/// The image averaged down to `width` by `height` pixels, each new pixel the exact area-weighted
	/// mean of the source pixels it covers (integer arithmetic, so the same bytes come out on every
	/// machine). A size larger than the image's own in either direction keeps that direction's
	/// size, and a size of zero gives `None`.
	pub fn downscaled(&self, width: u32, height: u32) -> Option<Image> {
		if width == 0 || height == 0 || self.width == 0 || self.height == 0 {
			return None;
		}
		let (width, height) = (width.min(self.width), height.min(self.height));
		if (width, height) == (self.width, self.height) {
			return Some(self.clone());
		}
		let columns = spans(self.width, width);
		let rows = spans(self.height, height);
		let stride = self.width as usize * 4;
		let area = u64::from(self.width) * u64::from(self.height);
		let mut out = Vec::with_capacity(width as usize * height as usize * 4);
		for row in &rows {
			for column in &columns {
				let mut sum = [0_u64; 4];
				for (y, weight_y) in row {
					for (x, weight_x) in column {
						let weight = u64::from(*weight_x) * u64::from(*weight_y);
						let at = *y as usize * stride + *x as usize * 4;
						for (channel, total) in sum.iter_mut().enumerate() {
							*total += u64::from(self.pixels[at + channel]) * weight;
						}
					}
				}
				for total in sum {
					out.push(((total + area / 2) / area) as u8);
				}
			}
		}
		Image::new(width, height, out)
	}
}

/// For each of `to` new pixels, the source pixels (of `from`) it covers and how much of each, in
/// units of `1 / to` of a source pixel.
type Spans = Vec<Vec<(u32, u32)>>;

fn spans(from: u32, to: u32) -> Spans {
	let (from, to) = (u64::from(from), u64::from(to));
	(0..to)
		.map(|new| {
			// New pixel `new` covers [new * from, (new + 1) * from) in units where a source pixel is
			// `to` wide.
			let (start, end) = (new * from, (new + 1) * from);
			let first = start / to;
			let last = (end - 1) / to;
			(first..=last)
				.map(|source| {
					let (low, high) = (source * to, (source + 1) * to);
					let overlap = end.min(high) - start.max(low);
					(source as u32, overlap as u32)
				})
				.collect()
		})
		.collect()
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

	#[test]
	fn straight_pixels_are_premultiplied_with_rounding() {
		let image = Image::from_rgba8(2, 1, &[200, 100, 50, 128, 255, 255, 255, 0]).unwrap();
		assert_eq!(&*image.pixels, &[100, 50, 25, 128, 0, 0, 0, 0]);
		assert!(Image::from_rgba8(2, 1, &[0; 7]).is_none());
	}

	#[test]
	fn shrinking_averages_every_source_pixel() {
		// Four columns of black and white, shrunk to one pixel: the mean, not a sample.
		let row = [
			0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255,
		];
		let image = Image::new(4, 1, row.to_vec()).unwrap();
		let one = image.downscaled(1, 1).unwrap();
		assert_eq!(&*one.pixels, &[128, 128, 128, 255]);
		let two = image.downscaled(2, 1).unwrap();
		assert_eq!(&*two.pixels, &[128, 128, 128, 255, 128, 128, 128, 255]);
	}

	#[test]
	fn shrinking_by_a_fraction_weights_the_shared_pixel() {
		// Three source pixels (0, 90, 0) into two: each new pixel takes one and a half of them.
		let image = Image::new(3, 1, vec![0, 0, 0, 255, 90, 90, 90, 255, 0, 0, 0, 255]).unwrap();
		let two = image.downscaled(2, 1).unwrap();
		assert_eq!(&*two.pixels, &[30, 30, 30, 255, 30, 30, 30, 255]);
	}

	#[test]
	fn a_size_that_is_not_smaller_keeps_the_images_own() {
		let image = Image::new(2, 2, vec![7; 16]).unwrap();
		assert_eq!(image.downscaled(9, 9).unwrap(), image);
		assert!(image.downscaled(0, 1).is_none());
	}
}
