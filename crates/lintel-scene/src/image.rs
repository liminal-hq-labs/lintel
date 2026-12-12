// Raster images, including the nine-slice shadow images.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Raster images, including the nine-slice shadow images.
//!
//! Shadows are blurred once per theme load on the CPU and drawn as nine-slice images by both
//! backends, so they are deterministic and cheap. The display list only carries them.

use std::ops::Range;
use std::sync::Arc;

use crate::shape::Insets;

pub use crate::live::{LiveImage, LiveTag, RowBands};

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
	/// Set on a snapshot of a [`LiveImage`]: which live image it is and what changed lately.
	pub(crate) live: Option<Arc<LiveTag>>,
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
			live: None,
		})
	}

	/// The live image this is a snapshot of, with its generation and recent changes, or `None` for
	/// a plain image. Backends key a live image by its id and update their copy in place.
	pub fn live(&self) -> Option<&LiveTag> {
		self.live.as_deref()
	}
}

/// Multiplies a straight RGBA8 pixel by its alpha, rounded to nearest.
pub(crate) fn premultiplied(pixel: [u8; 4]) -> [u8; 4] {
	let alpha = u32::from(pixel[3]);
	// (c * a + 127) / 255 is exact rounding for 8-bit values, and integer-only so it is the
	// same on every machine.
	let scale = |channel: u8| ((u32::from(channel) * alpha + 127) / 255) as u8;
	[scale(pixel[0]), scale(pixel[1]), scale(pixel[2]), pixel[3]]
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
			pixels.extend_from_slice(&premultiplied(*pixel));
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
		let mut out = vec![0_u8; width as usize * height as usize * 4];
		self.downscaled_rows(width, height, 0..height, &mut out);
		Image::new(width, height, out)
	}

	/// Averages the output rows `rows` of the `width` by `height` average of this image into `into`,
	/// the whole output's `width * height * 4` bytes, and leaves the other rows alone. It is the
	/// code [`downscaled`](Image::downscaled) runs, so a band of rows is byte for byte what the
	/// whole average holds there, and it allocates nothing. Returns `false` and writes nothing
	/// when the size is zero or larger than the image's own, when `into` is the wrong length or
	/// when `rows` reaches past `height`.
	pub fn downscaled_rows(
		&self,
		width: u32,
		height: u32,
		rows: Range<u32>,
		into: &mut [u8],
	) -> bool {
		let wanted = width as usize * height as usize * 4;
		if width == 0
			|| height == 0
			|| width > self.width
			|| height > self.height
			|| into.len() != wanted
			|| rows.end > height
		{
			return false;
		}
		let stride = self.width as usize * 4;
		let area = u64::from(self.width) * u64::from(self.height);
		let (from_x, to_x) = (u64::from(self.width), u64::from(width));
		let (from_y, to_y) = (u64::from(self.height), u64::from(height));
		for row in rows {
			let (first_y, last_y, start_y, end_y) = cover(u64::from(row), from_y, to_y);
			// The columns are walked in order, so each one's first source pixel follows from the
			// last of the one before and no division is needed per pixel.
			let mut last_x = 0_u64;
			for column in 0..width {
				let start_x = u64::from(column) * from_x;
				let end_x = start_x + from_x;
				let first_x = if column == 0 {
					0
				} else {
					last_x + u64::from((last_x + 1) * to_x <= start_x)
				};
				last_x = first_x;
				while (last_x + 1) * to_x < end_x {
					last_x += 1;
				}
				let mut sum = [0_u64; 4];
				for y in first_y..=last_y {
					let weight_y = overlap(y, to_y, start_y, end_y);
					let line = y as usize * stride;
					let span =
						&self.pixels[line + first_x as usize * 4..line + (last_x as usize + 1) * 4];
					for (x, pixel) in (first_x..=last_x).zip(span.as_chunks::<4>().0) {
						let weight = overlap(x, to_x, start_x, end_x) * weight_y;
						for (total, channel) in sum.iter_mut().zip(pixel) {
							*total += u64::from(*channel) * weight;
						}
					}
				}
				let at = (row as usize * width as usize + column as usize) * 4;
				for (channel, total) in sum.into_iter().enumerate() {
					into[at + channel] = ((total + area / 2) / area) as u8;
				}
			}
		}
		true
	}
}

/// The source pixels new pixel `new` of `to` covers out of `from`: the first and last, and the
/// span in units where a source pixel is `to` wide.
fn cover(new: u64, from: u64, to: u64) -> (u64, u64, u64, u64) {
	let (start, end) = (new * from, (new + 1) * from);
	(start / to, (end - 1) / to, start, end)
}

/// How much of source pixel `source` the span `start..end` covers, in units of `1 / to` of a
/// source pixel.
fn overlap(source: u64, to: u64, start: u64, end: u64) -> u64 {
	end.min((source + 1) * to) - start.max(source * to)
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

	/// A deterministic spread of bytes, so band tests need no random number crate.
	fn noise(len: usize, mut seed: u32) -> Vec<u8> {
		(0..len)
			.map(|_| {
				seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
				(seed >> 24) as u8
			})
			.collect()
	}

	#[test]
	fn bands_of_rows_average_to_the_same_bytes_as_the_whole() {
		for (from, to, seed) in [
			((37, 53), (11, 7), 1),
			((64, 64), (63, 1), 2),
			((10, 90), (10, 31), 3),
			((101, 5), (100, 5), 4),
			((9, 9), (4, 4), 5),
		] {
			let image =
				Image::new(from.0, from.1, noise((from.0 * from.1 * 4) as usize, seed)).unwrap();
			let whole = image.downscaled(to.0, to.1).unwrap();
			let (width, height) = (whole.width, whole.height);
			// Start from garbage and fill the output in uneven bands, out of order.
			let mut out = vec![0xAB_u8; (width * height * 4) as usize];
			let cuts = [0, 1.min(height), height / 3, height / 2, height];
			let mut bands: Vec<_> = cuts.windows(2).map(|pair| pair[0]..pair[1]).collect();
			bands.reverse();
			for band in bands {
				assert!(image.downscaled_rows(width, height, band, &mut out));
			}
			assert_eq!(&*whole.pixels, &out[..], "{from:?} to {to:?}");
		}
	}

	#[test]
	fn a_band_writes_only_its_rows_and_bad_arguments_write_nothing() {
		let image = Image::new(4, 4, noise(64, 9)).unwrap();
		let mut out = vec![0_u8; 2 * 2 * 4];
		assert!(image.downscaled_rows(2, 2, 1..2, &mut out));
		assert_eq!(&out[..8], &[0; 8]);
		assert_ne!(&out[8..], &[0; 8]);
		let mut out = vec![0_u8; 16];
		assert!(!image.downscaled_rows(2, 2, 0..2, &mut out[..15]));
		assert!(!image.downscaled_rows(2, 2, 0..3, &mut out));
		assert!(!image.downscaled_rows(5, 2, 0..1, &mut [0; 40]));
		assert!(!image.downscaled_rows(0, 2, 0..1, &mut []));
		assert_eq!(out, vec![0; 16]);
	}
}
