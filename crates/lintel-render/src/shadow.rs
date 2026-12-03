// The nine-slice shadow images both backends draw.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The nine-slice shadow images, blurred once per theme load, that both backends draw.
//!
//! A shadow is a small image of a blurred rounded box, drawn stretched by the nine-slice rule, so
//! one image serves a shadow of any size and both backends draw the same pixels. The image is made
//! with integer arithmetic only (a supersampled mask and three box blurs, which is how CSS says a
//! Gaussian blur may be approximated), so it is identical on every machine.
//!
//! The image is authored at one image pixel to one logical pixel. At a larger scale the backends
//! stretch it, which a blur does not mind.

use std::collections::HashMap;

use lintel_scene::image::{Image, NineSlice};
use lintel_scene::{Colour, DisplayList, Insets, Rect, Vec2};

/// What a shadow looks like, apart from where it goes and how big it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ShadowSpec {
	/// The corner radius of the box casting the shadow, in logical pixels.
	pub radius: u16,
	/// The blur radius in logical pixels (CSS's `blur-radius`: the blur's standard deviation is
	/// half of it).
	pub blur: u16,
	/// The shadow colour as straight RGBA bytes.
	pub rgba: [u8; 4],
}

impl ShadowSpec {
	/// A spec from a corner radius, a blur radius and a colour.
	pub fn new(radius: f32, blur: f32, colour: Colour) -> ShadowSpec {
		let rgba = colour.to_rgba8();
		ShadowSpec {
			radius: radius.round().clamp(0.0, 256.0) as u16,
			blur: blur.round().clamp(0.0, 256.0) as u16,
			rgba: [rgba.r, rgba.g, rgba.b, rgba.a],
		}
	}

	/// How far the shadow reaches past the edge of the box, in logical pixels.
	pub fn reach(self) -> u32 {
		u32::from(self.blur) + u32::from(self.blur) / 2
	}

	/// The side of the whole image.
	fn side(self) -> u32 {
		4 * self.reach() + 2 * u32::from(self.radius) + 1
	}

	/// How much of each edge of the image is fixed (the stretched middle is one pixel wide).
	fn corner(self) -> u32 {
		2 * self.reach() + u32::from(self.radius)
	}
}

/// Shadow images, made once for each spec and shared after that. Clear it when the theme changes.
#[derive(Debug, Default)]
pub struct ShadowCache {
	images: HashMap<ShadowSpec, NineSlice>,
}

impl ShadowCache {
	/// An empty cache.
	pub fn new() -> ShadowCache {
		ShadowCache::default()
	}

	/// The nine-slice image for `spec`, made on first use. Cloning shares the pixels.
	pub fn get(&mut self, spec: ShadowSpec) -> NineSlice {
		self.images
			.entry(spec)
			.or_insert_with(|| render(spec))
			.clone()
	}

	/// Forgets every image, as a theme load does.
	pub fn clear(&mut self) {
		self.images.clear();
	}

	/// How many images are held.
	pub fn len(&self) -> usize {
		self.images.len()
	}

	/// Whether the cache holds nothing.
	pub fn is_empty(&self) -> bool {
		self.images.is_empty()
	}

	/// Adds the shadow of the box `rect` to `list`, moved by `offset`. Call it before painting the
	/// box itself.
	pub fn draw(&mut self, list: &mut DisplayList, rect: Rect, spec: ShadowSpec, offset: Vec2) {
		let reach = f64::from(spec.reach());
		let dest = rect.inflate(reach, reach) + offset;
		list.nine_slice(self.get(spec), dest);
	}
}

/// Makes the nine-slice image of `spec`.
pub fn render(spec: ShadowSpec) -> NineSlice {
	let side = spec.side() as usize;
	let reach = spec.reach() as usize;
	let radius = spec.radius as usize;
	let core = side - 2 * reach;

	// 0 to 65535 coverage of a rounded box, four by four samples a pixel, in eighths of a pixel.
	let mut mask = vec![0_u32; side * side];
	let box_from = reach * 8;
	let box_to = (reach + core) * 8;
	let (corner_radius, near, far) = (radius * 8, box_from + radius * 8, box_to - radius * 8);
	for y in 0..side {
		for x in 0..side {
			let mut hits = 0_u32;
			for sample_y in 0..4 {
				for sample_x in 0..4 {
					let px = x * 8 + sample_x * 2 + 1;
					let py = y * 8 + sample_y * 2 + 1;
					if inside(px, py, box_from, box_to, corner_radius, near, far) {
						hits += 1;
					}
				}
			}
			mask[y * side + x] = hits * 4095;
		}
	}

	if spec.blur > 0 {
		let sizes = box_sizes(spec.blur);
		let mut scratch = vec![0_u32; side * side];
		for (left, right) in sizes {
			blur_rows(&mask, &mut scratch, side, left, right);
			blur_columns(&scratch, &mut mask, side, left, right);
		}
	}

	let [red, green, blue, alpha] = spec.rgba.map(u32::from);
	let mut pixels = Vec::with_capacity(side * side * 4);
	for coverage in mask {
		let a = (coverage * alpha + 32767) / 65535;
		for channel in [red, green, blue] {
			pixels.push(((channel * a + 127) / 255) as u8);
		}
		pixels.push(a as u8);
	}

	let corner = f64::from(spec.corner());
	NineSlice {
		image: Image::new(side as u32, side as u32, pixels).expect("the pixel count matches"),
		insets: Insets::uniform(corner),
	}
}

/// Whether the sample at (`x`, `y`) is inside the box with rounded corners, all in eighths of a
/// pixel.
fn inside(
	x: usize,
	y: usize,
	from: usize,
	to: usize,
	radius: usize,
	near: usize,
	far: usize,
) -> bool {
	if x < from || x >= to || y < from || y >= to {
		return false;
	}
	let corner_x = if x < near {
		near
	} else if x >= far {
		far
	} else {
		return true;
	};
	let corner_y = if y < near {
		near
	} else if y >= far {
		far
	} else {
		return true;
	};
	let dx = x.abs_diff(corner_x);
	let dy = y.abs_diff(corner_y);
	dx * dx + dy * dy <= radius * radius
}

/// The three box windows, as (cells before, cells after), whose repeated blur approximates a
/// Gaussian of standard deviation `blur / 2` (the SVG filter's rule).
fn box_sizes(blur: u16) -> [(usize, usize); 3] {
	// d = floor(sigma * 3 * sqrt(2 pi) / 4 + 0.5), with sigma = blur / 2 and 3 sqrt(2 pi) / 4 as a
	// decimal constant so no floating point maths is needed.
	let d = ((usize::from(blur) * 18800 + 20000) / 40000).max(1);
	if d % 2 == 1 {
		let half = d / 2;
		[(half, half); 3]
	} else {
		let half = d / 2;
		[(half, half - 1), (half - 1, half), (half, half)]
	}
}

fn blur_rows(source: &[u32], out: &mut [u32], side: usize, left: usize, right: usize) {
	for row in 0..side {
		blur_line(
			|i| source[row * side + i],
			|i, value| out[row * side + i] = value,
			side,
			left,
			right,
		);
	}
}

fn blur_columns(source: &[u32], out: &mut [u32], side: usize, left: usize, right: usize) {
	for column in 0..side {
		blur_line(
			|i| source[i * side + column],
			|i, value| out[i * side + column] = value,
			side,
			left,
			right,
		);
	}
}

/// One box blur over a line, with zeros outside it and rounding division.
fn blur_line(
	read: impl Fn(usize) -> u32,
	mut write: impl FnMut(usize, u32),
	len: usize,
	left: usize,
	right: usize,
) {
	let width = (left + right + 1) as u32;
	// The window for cell i covers i - left to i + right.
	let mut sum: u32 = (0..=right.min(len - 1)).map(&read).sum();
	for i in 0..len {
		write(i, (sum + width / 2) / width);
		let entering = i + right + 1;
		if entering < len {
			sum += read(entering);
		}
		if i >= left {
			sum -= read(i - left);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use lintel_scene::Brush;
	use lintel_scene::paint::rgba8;

	fn black(alpha: u8) -> Colour {
		match rgba8(0, 0, 0, alpha) {
			Brush::Solid(colour) => colour,
			_ => unreachable!(),
		}
	}

	fn alpha_at(slice: &NineSlice, x: u32, y: u32) -> u8 {
		slice.image.pixels[((y * slice.image.width + x) * 4 + 3) as usize]
	}

	#[test]
	fn the_image_is_one_pixel_of_middle_and_fixed_corners() {
		let spec = ShadowSpec::new(12.0, 24.0, black(100));
		let slice = render(spec);
		let side = slice.image.width;
		assert_eq!(side, slice.image.height);
		assert_eq!(f64::from(side), 2.0 * slice.insets.x0 + 1.0);
		assert_eq!(slice.insets, Insets::uniform(f64::from(spec.corner())));
	}

	#[test]
	fn the_shadow_is_strongest_in_the_middle_and_fades_to_nothing_at_the_edge() {
		let spec = ShadowSpec::new(8.0, 16.0, black(255));
		let slice = render(spec);
		let mid = slice.image.width / 2;
		assert_eq!(alpha_at(&slice, mid, mid), 255);
		assert_eq!(alpha_at(&slice, 0, mid), 0);
		assert_eq!(alpha_at(&slice, mid, 0), 0);
		assert_eq!(alpha_at(&slice, 0, 0), 0);
		// Falls monotonically from the middle to the edge along a row.
		let mut last = 255;
		for x in (0..=mid).rev() {
			let alpha = alpha_at(&slice, x, mid);
			assert!(alpha <= last, "x={x}: {alpha} > {last}");
			last = alpha;
		}
	}

	#[test]
	fn the_shadow_is_symmetric() {
		let slice = render(ShadowSpec::new(6.0, 10.0, black(200)));
		let side = slice.image.width;
		for y in 0..side {
			for x in 0..side {
				assert_eq!(
					alpha_at(&slice, x, y),
					alpha_at(&slice, side - 1 - x, y),
					"mirror at {x},{y}"
				);
			}
		}
	}

	#[test]
	fn pixels_are_premultiplied() {
		let spec = ShadowSpec {
			radius: 4,
			blur: 8,
			rgba: [200, 100, 50, 128],
		};
		let slice = render(spec);
		for pixel in slice.image.pixels.as_chunks::<4>().0 {
			assert!(pixel[0] <= pixel[3] && pixel[1] <= pixel[3] && pixel[2] <= pixel[3]);
		}
	}

	#[test]
	fn no_blur_leaves_a_hard_rounded_box() {
		let slice = render(ShadowSpec::new(4.0, 0.0, black(255)));
		assert_eq!(slice.image.width, 9);
		// The corner pixel is outside the rounded box, the middle is inside it.
		assert_eq!(alpha_at(&slice, 0, 0), 0);
		assert_eq!(alpha_at(&slice, 4, 4), 255);
	}

	#[test]
	fn the_cache_makes_each_image_once_and_shares_it() {
		let mut cache = ShadowCache::new();
		let spec = ShadowSpec::new(12.0, 24.0, black(100));
		let first = cache.get(spec);
		let second = cache.get(spec);
		assert_eq!(cache.len(), 1);
		assert!(std::sync::Arc::ptr_eq(
			&first.image.pixels,
			&second.image.pixels
		));
		cache.clear();
		assert!(cache.is_empty());
	}

	#[test]
	fn draw_puts_the_image_around_the_box() {
		let mut cache = ShadowCache::new();
		let mut list = DisplayList::new();
		let spec = ShadowSpec::new(12.0, 20.0, black(80));
		cache.draw(
			&mut list,
			Rect::new(100.0, 100.0, 300.0, 200.0),
			spec,
			Vec2::new(0.0, 4.0),
		);
		assert_eq!(
			list.describe().lines().next().unwrap(),
			format!(
				"nine-slice {side}x{side} at (70,74 260x160)",
				side = spec.side()
			)
		);
	}

	#[test]
	fn the_pixels_are_the_same_every_time() {
		let spec = ShadowSpec::new(12.0, 24.0, black(100));
		assert_eq!(render(spec).image.pixels, render(spec).image.pixels);
	}
}
