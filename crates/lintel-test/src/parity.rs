// The GPU parity metric and heat maps.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The GPU parity metric and heat maps (UIK-25).
//!
//! For each pixel, `d` is the largest difference in any channel. A GPU frame matches a CPU golden
//! when at most 0.5% of pixels have `d > 2`, at most 0.05% have `d > 16`, and the mean `d` is at
//! most 0.25. The spike's measurements left 2x to 4x headroom on all three, so the constants stay.
//! The GPU backend (WP-UIK-17) wires this to its frames; this package supplies the metric.

use std::fmt::Write as _;

use lintel_render::Frame;

/// The largest share of pixels allowed to differ by more than 2.
pub const MAX_SHARE_OVER_2: f64 = 0.005;
/// The largest share of pixels allowed to differ by more than 16.
pub const MAX_SHARE_OVER_16: f64 = 0.0005;
/// The largest mean difference allowed.
pub const MAX_MEAN: f64 = 0.25;

/// How far one frame is from another.
#[derive(Clone, Debug)]
pub struct Parity {
	/// How many pixels were compared.
	pub pixels: u64,
	/// How many pixels have each `d`, 0 to 255.
	pub histogram: [u64; 256],
	/// The mean `d`.
	pub mean: f64,
	/// The share of pixels with `d > 2`.
	pub share_over_2: f64,
	/// The share of pixels with `d > 16`.
	pub share_over_16: f64,
	/// The largest `d`.
	pub max: u8,
}

fn pixel_distance(a: &[u8; 4], b: &[u8; 4]) -> u8 {
	(0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
}

impl Parity {
	/// Compares two frames of the same size.
	///
	/// # Panics
	///
	/// If the sizes differ.
	pub fn compare(expected: &Frame, actual: &Frame) -> Parity {
		assert_eq!(
			(expected.width, expected.height),
			(actual.width, actual.height),
			"frame sizes differ"
		);
		let mut histogram = [0_u64; 256];
		let mut sum = 0_u64;
		for (a, b) in expected
			.rgba
			.as_chunks::<4>()
			.0
			.iter()
			.zip(actual.rgba.as_chunks::<4>().0)
		{
			let d = pixel_distance(a, b);
			histogram[usize::from(d)] += 1;
			sum += u64::from(d);
		}
		let pixels = histogram.iter().sum::<u64>().max(1);
		let over = |limit: usize| histogram[limit + 1..].iter().sum::<u64>() as f64 / pixels as f64;
		Parity {
			pixels,
			mean: sum as f64 / pixels as f64,
			share_over_2: over(2),
			share_over_16: over(16),
			max: histogram.iter().rposition(|count| *count > 0).unwrap_or(0) as u8,
			histogram,
		}
	}

	/// Whether the frames match within the tolerance.
	pub fn passes(&self) -> bool {
		self.share_over_2 <= MAX_SHARE_OVER_2
			&& self.share_over_16 <= MAX_SHARE_OVER_16
			&& self.mean <= MAX_MEAN
	}

	/// A compact histogram as one line.
	pub fn summary(&self) -> String {
		let bucket = |from: usize, to: usize| self.histogram[from..=to].iter().sum::<u64>();
		let mut text = String::new();
		let _ = write!(
			text,
			"pixels {}; d=0 {}; d=1 {}; d=2 {}; d 3-4 {}; d 5-8 {}; d 9-16 {}; d 17-64 {}; d>64 {}; max d {}; mean {:.4}; share d>2 {:.4}%; share d>16 {:.4}%",
			self.pixels,
			self.histogram[0],
			self.histogram[1],
			self.histogram[2],
			bucket(3, 4),
			bucket(5, 8),
			bucket(9, 16),
			bucket(17, 64),
			bucket(65, 255),
			self.max,
			self.mean,
			self.share_over_2 * 100.0,
			self.share_over_16 * 100.0,
		);
		text
	}
}

/// A heat map of `d`: black where equal, then dark blue (1 to 2), cyan (3 to 16), yellow (17 to 64)
/// and red.
pub fn heat_map(expected: &Frame, actual: &Frame) -> Frame {
	let mut rgba = Vec::with_capacity(expected.rgba.len());
	for (a, b) in expected
		.rgba
		.as_chunks::<4>()
		.0
		.iter()
		.zip(actual.rgba.as_chunks::<4>().0)
	{
		let (r, g, blue) = match pixel_distance(a, b) {
			0 => (0, 0, 0),
			1..=2 => (0, 0, 120),
			3..=16 => (0, 160, 255),
			17..=64 => (255, 220, 0),
			_ => (255, 0, 0),
		};
		rgba.extend_from_slice(&[r, g, blue, 255]);
	}
	Frame {
		width: expected.width,
		height: expected.height,
		rgba,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn flat(width: u32, height: u32, value: u8) -> Frame {
		Frame {
			width,
			height,
			rgba: vec![value; (width * height * 4) as usize],
		}
	}

	#[test]
	fn equal_frames_pass_with_nothing_over_the_limits() {
		let parity = Parity::compare(&flat(10, 10, 7), &flat(10, 10, 7));
		assert!(parity.passes());
		assert_eq!(parity.max, 0);
		assert_eq!(parity.mean, 0.0);
	}

	#[test]
	fn a_small_share_off_by_one_still_passes() {
		let expected = flat(100, 100, 100);
		let mut actual = expected.clone();
		for pixel in actual.rgba.as_chunks_mut::<4>().0.iter_mut().take(50) {
			pixel[0] += 1;
		}
		let parity = Parity::compare(&expected, &actual);
		assert!(parity.passes(), "{}", parity.summary());
		assert_eq!(parity.max, 1);
	}

	#[test]
	fn a_visible_difference_fails() {
		let expected = flat(100, 100, 100);
		let mut actual = expected.clone();
		for pixel in actual.rgba.as_chunks_mut::<4>().0.iter_mut().take(100) {
			pixel[1] += 40;
		}
		let parity = Parity::compare(&expected, &actual);
		assert!(!parity.passes());
		assert_eq!(parity.max, 40);
		assert!((parity.share_over_16 - 0.01).abs() < 1e-9);
	}

	#[test]
	fn the_heat_map_colours_by_distance() {
		let expected = flat(2, 1, 0);
		let mut actual = expected.clone();
		actual.rgba[0] = 2;
		actual.rgba[4] = 200;
		let heat = heat_map(&expected, &actual);
		assert_eq!(&heat.rgba[0..4], &[0, 0, 120, 255]);
		assert_eq!(&heat.rgba[4..8], &[255, 0, 0, 255]);
	}
}
