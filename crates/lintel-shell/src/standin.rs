// A stand-in presenter: a small software rasteriser through softbuffer.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A stand-in presenter, shared by the Linux and Windows halves, so the shell can be driven before
//! `lintel-render`'s CPU backend can put pixels on a window.
//!
//! `lintel-render`'s `Backend::render` takes a display list and a target size and hands nothing
//! back, so there is nothing yet for the shell to present. Until the renderer package merges, this
//! rasteriser fills and strokes rectangles and rounded rectangles with solid brushes, honours clips
//! and opacity layers, and shows each glyph as a small ink block, so a screenshot shows layout, not
//! typography. It is not a renderer: no paths, gradients or images, and no real text. When the
//! renderer package merges, one `impl Presenter` over its CPU backend replaces this module and
//! nothing else changes (UIK-91).
//!
//! softbuffer 0.4.8 presents a Wayland surface as XRGB, with no alpha, so this presenter cannot show
//! the transparent shadow margin (UIK-36, UIK-46). It says so through `can_be_transparent`.

use std::num::NonZeroU32;
use std::sync::Arc;

use lintel_scene::{Brush, DisplayList, Item, Shape};
use winit::window::Window;

use crate::window::{FrameInfo, PresentError, Presenter};

/// An opaque pixel, packed as softbuffer wants it: `0x00RRGGBB`.
pub type Pixel = u32;

/// The stand-in presenter over a softbuffer surface.
pub struct StandInPresenter {
	surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
	clear: [u8; 3],
}

impl StandInPresenter {
	/// A presenter for `window`, clearing each frame to `clear` (red, green, blue).
	pub fn new(window: Arc<Window>, clear: [u8; 3]) -> Result<StandInPresenter, String> {
		let context =
			softbuffer::Context::new(window.clone()).map_err(|error| error.to_string())?;
		let surface =
			softbuffer::Surface::new(&context, window).map_err(|error| error.to_string())?;
		Ok(StandInPresenter { surface, clear })
	}
}

impl Presenter for StandInPresenter {
	fn can_be_transparent(&self) -> bool {
		// softbuffer cannot show alpha on Wayland. `LINTEL_STANDIN_MARGIN=1` pretends it can, and the
		// margin is then drawn as a flat grey band, so the margin's geometry and its resize zones can
		// be tested on a window that has them.
		std::env::var_os("LINTEL_STANDIN_MARGIN").is_some()
	}

	fn describe(&self) -> String {
		"CPU stand-in (softbuffer)".to_string()
	}

	fn present(&mut self, list: &DisplayList, frame: FrameInfo) -> Result<(), PresentError> {
		let (Some(width), Some(height)) =
			(NonZeroU32::new(frame.width), NonZeroU32::new(frame.height))
		else {
			return Err(PresentError::NoArea);
		};
		self.surface
			.resize(width, height)
			.map_err(|error| PresentError::Failed(error.to_string()))?;
		let mut buffer = self
			.surface
			.buffer_mut()
			.map_err(|error| PresentError::Failed(error.to_string()))?;
		rasterise(list, frame, self.clear, &mut buffer);
		buffer
			.present()
			.map_err(|error| PresentError::Failed(error.to_string()))
	}
}

#[derive(Clone, Copy)]
struct ClipBox {
	x0: f64,
	y0: f64,
	x1: f64,
	y1: f64,
}

/// Rasterises `list` into `out` (`frame.width * frame.height` pixels). The list's origin is
/// `frame.margin` logical pixels in from the window's top left corner.
pub fn rasterise(list: &DisplayList, frame: FrameInfo, clear: [u8; 3], out: &mut [Pixel]) {
	let clear_pixel = pack(clear);
	out.fill(clear_pixel);
	let margin_pixels = (frame.margin * frame.scale).round() as usize;
	if margin_pixels > 0 {
		let band = 0x0030_3030;
		let (width, height) = (frame.width as usize, frame.height as usize);
		if out.len() >= width * height {
			for y in 0..height {
				for x in 0..width {
					let inside = x >= margin_pixels
						&& y >= margin_pixels
						&& x < width.saturating_sub(margin_pixels)
						&& y < height.saturating_sub(margin_pixels);
					if !inside {
						out[y * width + x] = band;
					}
				}
			}
		}
	}
	let width = frame.width as usize;
	let height = frame.height as usize;
	if out.len() < width * height {
		return;
	}
	let scale = frame.scale;
	let origin = frame.margin * scale;
	let full = ClipBox {
		x0: 0.0,
		y0: 0.0,
		x1: frame.width as f64,
		y1: frame.height as f64,
	};
	let mut clips = vec![full];
	let mut opacity = vec![1.0_f32];
	for item in list.items() {
		let clip = *clips.last().unwrap_or(&full);
		let alpha_scale = *opacity.last().unwrap_or(&1.0);
		match item {
			Item::Fill { shape, brush } => {
				if let Some((rgb, alpha)) = solid(brush) {
					fill_shape(
						out,
						width,
						height,
						shape,
						scale,
						origin,
						clip,
						rgb,
						alpha * alpha_scale,
						None,
					);
				}
			}
			Item::Stroke {
				shape,
				width: line,
				brush,
			} => {
				if let Some((rgb, alpha)) = solid(brush) {
					fill_shape(
						out,
						width,
						height,
						shape,
						scale,
						origin,
						clip,
						rgb,
						alpha * alpha_scale,
						Some(line * scale),
					);
				}
			}
			Item::Glyphs(run) => {
				if let Some((rgb, alpha)) = solid(&run.brush) {
					// The stand-in cannot draw outlines: one ink block per glyph, three quarters of the
					// em tall and half an em wide.
					let size = f64::from(run.size);
					for glyph in run.glyphs.iter() {
						let left = run.origin.x + f64::from(glyph.x);
						let baseline = run.origin.y + f64::from(glyph.y);
						let shape = Shape::Rect(lintel_scene::Rect::new(
							left + size * 0.08,
							baseline - size * 0.7,
							left + size * 0.42,
							baseline,
						));
						fill_shape(
							out,
							width,
							height,
							&shape,
							scale,
							origin,
							clip,
							rgb,
							alpha.max(0.6) * alpha_scale,
							None,
						);
					}
				}
			}
			Item::PushClip(shape) => {
				let bounds = shape.bounding_box();
				let next = ClipBox {
					x0: (bounds.x0 * scale + origin).max(clip.x0),
					y0: (bounds.y0 * scale + origin).max(clip.y0),
					x1: (bounds.x1 * scale + origin).min(clip.x1),
					y1: (bounds.y1 * scale + origin).min(clip.y1),
				};
				clips.push(next);
			}
			Item::PopClip => {
				if clips.len() > 1 {
					clips.pop();
				}
			}
			Item::PushLayer(layer) => opacity.push(alpha_scale * layer.opacity),
			Item::PopLayer => {
				if opacity.len() > 1 {
					opacity.pop();
				}
			}
			Item::Image { .. } | Item::NineSlice { .. } => {}
		}
	}
}

fn pack(rgb: [u8; 3]) -> Pixel {
	(u32::from(rgb[0]) << 16) | (u32::from(rgb[1]) << 8) | u32::from(rgb[2])
}

fn solid(brush: &Brush) -> Option<([u8; 3], f32)> {
	match brush {
		Brush::Solid(colour) => {
			let rgba = colour.to_rgba8();
			Some(([rgba.r, rgba.g, rgba.b], f32::from(rgba.a) / 255.0))
		}
		_ => None,
	}
}

/// How far `(x, y)` is outside a rounded rectangle; negative inside. Radii are top left, top
/// right, bottom right, bottom left.
fn rounded_distance(x: f64, y: f64, rect: [f64; 4], radii: [f64; 4]) -> f64 {
	let [x0, y0, x1, y1] = rect;
	let centre_x = (x0 + x1) / 2.0;
	let centre_y = (y0 + y1) / 2.0;
	let radius = match (x < centre_x, y < centre_y) {
		(true, true) => radii[0],
		(false, true) => radii[1],
		(false, false) => radii[2],
		(true, false) => radii[3],
	}
	.min((x1 - x0) / 2.0)
	.min((y1 - y0) / 2.0)
	.max(0.0);
	let half_w = (x1 - x0) / 2.0 - radius;
	let half_h = (y1 - y0) / 2.0 - radius;
	let dx = (x - centre_x).abs() - half_w;
	let dy = (y - centre_y).abs() - half_h;
	let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
	outside + dx.max(dy).min(0.0) - radius
}

#[allow(clippy::too_many_arguments)]
fn fill_shape(
	out: &mut [Pixel],
	width: usize,
	height: usize,
	shape: &Shape,
	scale: f64,
	origin: f64,
	clip: ClipBox,
	rgb: [u8; 3],
	alpha: f32,
	stroke: Option<f64>,
) {
	let (rect, radii) = match shape {
		Shape::Rect(rect) => (*rect, [0.0; 4]),
		Shape::RoundedRect(rounded) => {
			let radii = rounded.radii();
			(
				rounded.rect(),
				[
					radii.top_left,
					radii.top_right,
					radii.bottom_right,
					radii.bottom_left,
				],
			)
		}
		Shape::Path(_) => return,
	};
	let physical = [
		rect.x0 * scale + origin,
		rect.y0 * scale + origin,
		rect.x1 * scale + origin,
		rect.y1 * scale + origin,
	];
	let radii = radii.map(|radius| radius * scale);
	let pad = stroke.map_or(0.0, |line| line / 2.0) + 1.0;
	let x_start = (physical[0] - pad).floor().max(clip.x0).max(0.0) as usize;
	let y_start = (physical[1] - pad).floor().max(clip.y0).max(0.0) as usize;
	let x_end = ((physical[2] + pad).ceil().min(clip.x1).min(width as f64)).max(0.0) as usize;
	let y_end = ((physical[3] + pad).ceil().min(clip.y1).min(height as f64)).max(0.0) as usize;
	for y in y_start..y_end {
		for x in x_start..x_end {
			let distance = rounded_distance(x as f64 + 0.5, y as f64 + 0.5, physical, radii);
			let coverage = match stroke {
				None => (0.5 - distance).clamp(0.0, 1.0),
				Some(line) => (0.5 - (distance.abs() - line / 2.0)).clamp(0.0, 1.0),
			};
			if coverage <= 0.0 {
				continue;
			}
			let weight = coverage as f32 * alpha;
			let below = out[y * width + x];
			let blend = |shift: u32, above: u8| -> u32 {
				let under = f32::from(((below >> shift) & 0xff) as u8);
				(under + (f32::from(above) - under) * weight)
					.round()
					.clamp(0.0, 255.0) as u32
			};
			out[y * width + x] =
				(blend(16, rgb[0]) << 16) | (blend(8, rgb[1]) << 8) | blend(0, rgb[2]);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use lintel_scene::paint::rgba8;
	use lintel_scene::{Rect, RoundedRect};

	fn frame(width: u32, height: u32, scale: f64, margin: f64) -> FrameInfo {
		FrameInfo {
			width,
			height,
			scale,
			margin,
		}
	}

	fn render(list: &DisplayList, info: FrameInfo) -> Vec<Pixel> {
		let mut out = vec![0; (info.width * info.height) as usize];
		rasterise(list, info, [0x10, 0x20, 0x30], &mut out);
		out
	}

	#[test]
	fn an_empty_list_is_the_clear_colour() {
		let pixels = render(&DisplayList::new(), frame(4, 3, 1.0, 0.0));
		assert!(pixels.iter().all(|pixel| *pixel == 0x0010_2030));
	}

	#[test]
	fn a_filled_rectangle_covers_exactly_its_pixels() {
		let mut list = DisplayList::new();
		list.fill(Rect::new(1.0, 1.0, 3.0, 2.0), rgba8(255, 0, 0, 255));
		let pixels = render(&list, frame(4, 3, 1.0, 0.0));
		assert_eq!(pixels[4 + 1], 0x00ff_0000);
		assert_eq!(pixels[4 + 2], 0x00ff_0000);
		assert_eq!(pixels[0], 0x0010_2030);
		assert_eq!(pixels[4 + 3], 0x0010_2030);
		assert_eq!(pixels[2 * 4 + 1], 0x0010_2030);
	}

	#[test]
	fn the_margin_moves_the_origin_and_the_scale_multiplies() {
		let mut list = DisplayList::new();
		list.fill(Rect::new(0.0, 0.0, 1.0, 1.0), rgba8(0, 255, 0, 255));
		// A logical pixel at scale 2 with a 1 px (logical) margin covers physical pixels 2 and 3.
		let pixels = render(&list, frame(6, 6, 2.0, 1.0));
		assert_eq!(pixels[2 * 6 + 2], 0x0000_ff00);
		assert_eq!(pixels[3 * 6 + 3], 0x0000_ff00);
		// The margin is the grey band, not the clear colour.
		assert_eq!(pixels[6 + 1], 0x0030_3030);
		assert_eq!(pixels[4 * 6 + 4], 0x0030_3030);
	}

	#[test]
	fn a_clip_stops_painting_outside_it_and_pop_restores() {
		let mut list = DisplayList::new();
		list.push_clip(Rect::new(0.0, 0.0, 2.0, 2.0));
		list.fill(Rect::new(0.0, 0.0, 4.0, 4.0), rgba8(255, 255, 255, 255));
		list.pop_clip();
		list.fill(Rect::new(3.0, 3.0, 4.0, 4.0), rgba8(0, 0, 255, 255));
		let pixels = render(&list, frame(4, 4, 1.0, 0.0));
		assert_eq!(pixels[0], 0x00ff_ffff);
		assert_eq!(pixels[2 * 4 + 2], 0x0010_2030);
		assert_eq!(pixels[3 * 4 + 3], 0x0000_00ff);
	}

	#[test]
	fn a_layer_fades_what_is_inside_it() {
		let mut list = DisplayList::new();
		list.push_layer(0.5);
		list.fill(Rect::new(0.0, 0.0, 1.0, 1.0), rgba8(255, 255, 255, 255));
		list.pop_layer();
		let pixels = render(&list, frame(1, 1, 1.0, 0.0));
		let red = (pixels[0] >> 16) & 0xff;
		assert!((0x87..=0x8a).contains(&red), "red was {red:#x}");
	}

	#[test]
	fn rounded_corners_leave_the_corner_pixel_clear() {
		let mut list = DisplayList::new();
		list.fill(
			RoundedRect::new(0.0, 0.0, 10.0, 10.0, 5.0),
			rgba8(255, 255, 255, 255),
		);
		let pixels = render(&list, frame(10, 10, 1.0, 0.0));
		assert_eq!(pixels[0], 0x0010_2030);
		assert_eq!(pixels[5 * 10 + 5], 0x00ff_ffff);
	}

	#[test]
	fn a_stroke_draws_the_outline_and_not_the_middle() {
		let mut list = DisplayList::new();
		list.stroke(Rect::new(1.0, 1.0, 9.0, 9.0), 2.0, rgba8(255, 0, 0, 255));
		let pixels = render(&list, frame(10, 10, 1.0, 0.0));
		assert_eq!(pixels[5 * 10 + 1], 0x00ff_0000);
		assert_eq!(pixels[5 * 10 + 5], 0x0010_2030);
	}

	#[test]
	fn a_list_that_does_not_fit_the_buffer_changes_nothing() {
		let mut list = DisplayList::new();
		list.fill(Rect::new(0.0, 0.0, 100.0, 100.0), rgba8(255, 0, 0, 255));
		let mut out = vec![7_u32; 2];
		rasterise(&list, frame(4, 4, 1.0, 0.0), [1, 2, 3], &mut out);
		assert_eq!(out.len(), 2);
	}
}
