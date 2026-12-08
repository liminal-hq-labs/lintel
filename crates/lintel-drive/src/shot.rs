// Screenshots drawn from the display list.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Screenshots.
//!
//! A screenshot is not read back from the screen. The window's display list (with the ground and
//! any popups) is drawn again on the CPU backend in its golden mode, so the picture is exact,
//! matches the goldens byte for byte, and does not need a window. Crop and scale-down happen on
//! the pixels afterwards.

use lintel_render::{Backend, CpuBackend, Frame, Target};
use lintel_scene::{Brush, Colour, DisplayList, Rect};

use crate::protocol::{Bounds, DriveError, ErrorCode, MAX_SHOT_SIDE};
use crate::target::Drawing;

/// A finished picture.
#[derive(Clone, Debug)]
pub struct Shot {
	/// Width in pixels.
	pub width: u32,
	/// Height in pixels.
	pub height: u32,
	/// The PNG file's bytes.
	pub png: Vec<u8>,
}

/// What to draw and how.
#[derive(Clone, Debug)]
pub struct ShotSpec {
	/// Device pixels per logical pixel (1 or 2).
	pub scale: f64,
	/// A logical box to crop to.
	pub region: Option<Bounds>,
	/// Scale the picture down to at most this many pixels wide.
	pub max_width: Option<u32>,
	/// Draw popups.
	pub popups: bool,
}

impl Default for ShotSpec {
	fn default() -> Self {
		ShotSpec {
			scale: 1.0,
			region: None,
			max_width: None,
			popups: true,
		}
	}
}

/// The display list a window's picture is drawn from: the ground, the content, then popups.
pub fn compose(drawing: &Drawing, popups: bool) -> DisplayList {
	let mut list = DisplayList::new();
	if let Some([r, g, b, a]) = drawing.ground {
		list.fill(
			Rect::new(0.0, 0.0, drawing.width, drawing.height),
			Brush::Solid(Colour::from_rgba8(r, g, b, a)),
		);
	}
	for item in drawing.main.items() {
		list.push(item.clone());
	}
	if popups {
		for popup in &drawing.popups {
			for item in popup.items() {
				list.push(item.clone());
			}
		}
	}
	list
}

/// Draws `drawing` as the spec says.
///
/// # Errors
///
/// `bad_request` for a scale other than 1 or 2 or an empty region, `too_large` for a picture
/// over 8,192 pixels on a side.
pub fn take(drawing: &Drawing, spec: &ShotSpec) -> Result<Shot, DriveError> {
	if !(spec.scale == 1.0 || spec.scale == 2.0) {
		return Err(DriveError::bad("scale is 1 or 2"));
	}
	let target = Target::from_logical(drawing.width, drawing.height, spec.scale);
	if target.width == 0 || target.height == 0 {
		return Err(DriveError::new(
			ErrorCode::NoWindow,
			"the window has no size",
		));
	}
	if target.width > MAX_SHOT_SIDE || target.height > MAX_SHOT_SIDE {
		return Err(DriveError::new(
			ErrorCode::TooLarge,
			format!("a screenshot is at most {MAX_SHOT_SIDE} pixels on a side"),
		));
	}
	let list = compose(drawing, spec.popups);
	let mut backend = CpuBackend::golden();
	backend
		.render(&list, target)
		.map_err(|error| DriveError::bad(format!("could not draw: {error:?}")))?;
	let frame = backend
		.read_frame()
		.map_err(|error| DriveError::bad(format!("nothing was drawn: {error:?}")))?;
	let mut pixels = Pixels {
		width: frame.width,
		height: frame.height,
		rgba: frame.to_straight(),
	};
	if let Some(region) = spec.region {
		pixels = pixels.crop(region, spec.scale)?;
	}
	if let Some(max) = spec.max_width
		&& max > 0
		&& pixels.width > max
	{
		pixels = pixels.shrink_to(max);
	}
	Ok(Shot {
		width: pixels.width,
		height: pixels.height,
		png: encode(&pixels),
	})
}

/// Straight-alpha RGBA.
struct Pixels {
	width: u32,
	height: u32,
	rgba: Vec<u8>,
}

impl Pixels {
	fn crop(&self, region: Bounds, scale: f64) -> Result<Pixels, DriveError> {
		let x0 = (region.x * scale).floor().max(0.0) as u32;
		let y0 = (region.y * scale).floor().max(0.0) as u32;
		let x1 = ((region.right() * scale).ceil().max(0.0) as u32).min(self.width);
		let y1 = ((region.bottom() * scale).ceil().max(0.0) as u32).min(self.height);
		if x1 <= x0 || y1 <= y0 {
			return Err(DriveError::bad("the region is outside the window"));
		}
		let (w, h) = (x1 - x0, y1 - y0);
		let mut rgba = Vec::with_capacity((w * h * 4) as usize);
		for y in y0..y1 {
			let start = ((y * self.width + x0) * 4) as usize;
			rgba.extend_from_slice(&self.rgba[start..start + (w * 4) as usize]);
		}
		Ok(Pixels {
			width: w,
			height: h,
			rgba,
		})
	}

	/// A box-filter shrink to `width`, keeping the aspect ratio.
	fn shrink_to(&self, width: u32) -> Pixels {
		let height =
			((u64::from(self.height) * u64::from(width)) / u64::from(self.width)).max(1) as u32;
		let mut rgba = vec![0u8; (width * height * 4) as usize];
		let (sx, sy) = (
			f64::from(self.width) / f64::from(width),
			f64::from(self.height) / f64::from(height),
		);
		for y in 0..height {
			let (y0, y1) = (
				(f64::from(y) * sy) as u32,
				(((f64::from(y) + 1.0) * sy).ceil() as u32)
					.min(self.height)
					.max((f64::from(y) * sy) as u32 + 1),
			);
			for x in 0..width {
				let (x0, x1) = (
					(f64::from(x) * sx) as u32,
					(((f64::from(x) + 1.0) * sx).ceil() as u32)
						.min(self.width)
						.max((f64::from(x) * sx) as u32 + 1),
				);
				let mut sum = [0u64; 4];
				let mut n = 0u64;
				for yy in y0..y1 {
					for xx in x0..x1 {
						let at = ((yy * self.width + xx) * 4) as usize;
						let alpha = u64::from(self.rgba[at + 3]);
						sum[0] += u64::from(self.rgba[at]) * alpha;
						sum[1] += u64::from(self.rgba[at + 1]) * alpha;
						sum[2] += u64::from(self.rgba[at + 2]) * alpha;
						sum[3] += alpha;
						n += 1;
					}
				}
				let out = ((y * width + x) * 4) as usize;
				for c in 0..3 {
					rgba[out + c] = sum[c].checked_div(sum[3]).unwrap_or(0) as u8;
				}
				rgba[out + 3] = (sum[3] / n.max(1)) as u8;
			}
		}
		Pixels {
			width,
			height,
			rgba,
		}
	}
}

fn encode(pixels: &Pixels) -> Vec<u8> {
	let mut out = Vec::new();
	let mut encoder = png::Encoder::new(&mut out, pixels.width, pixels.height);
	encoder.set_color(png::ColorType::Rgba);
	encoder.set_depth(png::BitDepth::Eight);
	encoder.set_compression(png::Compression::Fast);
	if let Ok(mut writer) = encoder.write_header() {
		let _ = writer.write_image_data(&pixels.rgba);
		let _ = writer.finish();
	}
	out
}

/// Draws a frame straight to a PNG, with the encoder the goldens use (for comparison in tests).
pub fn frame_png(frame: &Frame) -> Vec<u8> {
	encode(&Pixels {
		width: frame.width,
		height: frame.height,
		rgba: frame.to_straight(),
	})
}

/// Decodes a PNG made by [`take`]: its size and straight RGBA bytes.
///
/// # Errors
///
/// A message when the bytes are not an 8-bit RGBA PNG.
pub fn decode(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
	let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
	let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
	let mut buffer = vec![0; reader.output_buffer_size()];
	let info = reader
		.next_frame(&mut buffer)
		.map_err(|error| error.to_string())?;
	buffer.truncate(info.buffer_size());
	Ok((info.width, info.height, buffer))
}

/// Standard base64, with padding.
pub fn base64(bytes: &[u8]) -> String {
	const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
	let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
	for chunk in bytes.chunks(3) {
		let n = (u32::from(chunk[0]) << 16)
			| (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
			| u32::from(*chunk.get(2).unwrap_or(&0));
		out.push(TABLE[(n >> 18) as usize & 63] as char);
		out.push(TABLE[(n >> 12) as usize & 63] as char);
		out.push(if chunk.len() > 1 {
			TABLE[(n >> 6) as usize & 63] as char
		} else {
			'='
		});
		out.push(if chunk.len() > 2 {
			TABLE[n as usize & 63] as char
		} else {
			'='
		});
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	fn drawing() -> Drawing {
		let mut main = DisplayList::new();
		main.fill(
			Rect::new(10.0, 10.0, 50.0, 30.0),
			Brush::Solid(Colour::from_rgba8(200, 0, 0, 255)),
		);
		Drawing {
			width: 100.0,
			height: 60.0,
			ground: Some([0, 0, 255, 255]),
			main,
			popups: vec![{
				let mut popup = DisplayList::new();
				popup.fill(
					Rect::new(60.0, 40.0, 90.0, 55.0),
					Brush::Solid(Colour::from_rgba8(0, 200, 0, 255)),
				);
				popup
			}],
		}
	}

	fn pixel(shot: &Shot, x: u32, y: u32) -> [u8; 4] {
		let (w, _, rgba) = decode(&shot.png).expect("png");
		let at = ((y * w + x) * 4) as usize;
		[rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
	}

	#[test]
	fn a_screenshot_is_the_display_list_drawn_on_the_golden_backend() {
		let drawing = drawing();
		let shot = take(&drawing, &ShotSpec::default()).expect("a shot");
		assert_eq!((shot.width, shot.height), (100, 60));
		// Identical to drawing the composed list directly, with the goldens' encoder settings.
		let mut backend = CpuBackend::golden();
		backend
			.render(
				&compose(&drawing, true),
				Target::from_logical(100.0, 60.0, 1.0),
			)
			.expect("draws");
		let frame = backend.read_frame().expect("frame");
		let (_, _, direct) = decode(&frame_png(&frame)).expect("png");
		let (_, _, shot_pixels) = decode(&shot.png).expect("png");
		assert_eq!(shot_pixels, direct);
		assert_eq!(pixel(&shot, 20, 20), [200, 0, 0, 255]);
		assert_eq!(pixel(&shot, 2, 2), [0, 0, 255, 255]);
		assert_eq!(pixel(&shot, 70, 45), [0, 200, 0, 255], "the popup is drawn");
	}

	#[test]
	fn popups_can_be_left_out_and_scale_two_doubles_the_pixels() {
		let drawing = drawing();
		let plain = take(
			&drawing,
			&ShotSpec {
				popups: false,
				..ShotSpec::default()
			},
		)
		.expect("a shot");
		assert_eq!(pixel(&plain, 70, 45), [0, 0, 255, 255]);
		let twice = take(
			&drawing,
			&ShotSpec {
				scale: 2.0,
				..ShotSpec::default()
			},
		)
		.expect("a shot");
		assert_eq!((twice.width, twice.height), (200, 120));
		assert_eq!(pixel(&twice, 40, 40), [200, 0, 0, 255]);
	}

	#[test]
	fn a_region_crops_in_logical_pixels_and_max_width_shrinks() {
		let drawing = drawing();
		let cropped = take(
			&drawing,
			&ShotSpec {
				region: Some(Bounds {
					x: 10.0,
					y: 10.0,
					w: 40.0,
					h: 20.0,
				}),
				..ShotSpec::default()
			},
		)
		.expect("a shot");
		assert_eq!((cropped.width, cropped.height), (40, 20));
		assert_eq!(pixel(&cropped, 1, 1), [200, 0, 0, 255]);
		let small = take(
			&drawing,
			&ShotSpec {
				max_width: Some(50),
				..ShotSpec::default()
			},
		)
		.expect("a shot");
		assert_eq!((small.width, small.height), (50, 30));
	}

	#[test]
	fn bad_scales_empty_regions_and_huge_windows_are_refused() {
		let drawing = drawing();
		let bad_scale = take(
			&drawing,
			&ShotSpec {
				scale: 3.0,
				..ShotSpec::default()
			},
		);
		assert_eq!(bad_scale.expect_err("refused").code, ErrorCode::BadRequest);
		let outside = take(
			&drawing,
			&ShotSpec {
				region: Some(Bounds {
					x: 500.0,
					y: 500.0,
					w: 10.0,
					h: 10.0,
				}),
				..ShotSpec::default()
			},
		);
		assert_eq!(outside.expect_err("refused").code, ErrorCode::BadRequest);
		let huge = Drawing {
			width: 9000.0,
			..drawing
		};
		assert_eq!(
			take(&huge, &ShotSpec::default()).expect_err("refused").code,
			ErrorCode::TooLarge
		);
	}

	#[test]
	fn base64_matches_the_standard_vectors() {
		assert_eq!(base64(b""), "");
		assert_eq!(base64(b"f"), "Zg==");
		assert_eq!(base64(b"fo"), "Zm8=");
		assert_eq!(base64(b"foo"), "Zm9v");
		assert_eq!(base64(b"foobar"), "Zm9vYmFy");
	}
}
