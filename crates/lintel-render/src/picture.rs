// A picture of a view with no window and no GPU: draw on the CPU, write a PNG.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A picture with no window and no GPU: [`draw`] a runtime's display list on the CPU backend and
//! [`encode_png`] the frame. `examples/headless_png.rs` is the whole program.

use lintel_scene::{Brush, DisplayList, Rect};

use crate::backend::{Backend, Frame, RenderError, Target};
use crate::cpu::CpuBackend;

/// Draws `list` over `ground` (red, green, blue, alpha; what a window's shell paints behind the
/// widgets) for a window of `width` by `height` logical pixels at `scale`, on the CPU backend in
/// its golden mode, whose pixels are the same on every machine.
///
/// # Errors
///
/// When the backend cannot draw, such as a size with no area.
pub fn draw(
	list: &DisplayList,
	ground: [u8; 4],
	width: f64,
	height: f64,
	scale: f64,
) -> Result<Frame, RenderError> {
	let [red, green, blue, alpha] = ground;
	let mut whole = DisplayList::new();
	whole.fill(
		Rect::new(0.0, 0.0, width, height),
		Brush::Solid(lintel_scene::Colour::from_rgba8(red, green, blue, alpha)),
	);
	for item in list.items() {
		whole.push(item.clone());
	}
	let mut backend = CpuBackend::golden();
	backend.render(&whole, Target::from_logical(width, height, scale))?;
	backend.read_frame()
}

/// The frame as an 8-bit RGBA PNG with straight alpha.
pub fn encode_png(frame: &Frame) -> Vec<u8> {
	let mut out = Vec::new();
	let mut encoder = png::Encoder::new(&mut out, frame.width, frame.height);
	encoder.set_color(png::ColorType::Rgba);
	encoder.set_depth(png::BitDepth::Eight);
	encoder.set_compression(png::Compression::Default);
	let mut writer = encoder
		.write_header()
		.expect("writing to memory cannot fail");
	writer
		.write_image_data(&frame.to_straight())
		.expect("the data is the size the header says");
	writer.finish().expect("writing to memory cannot fail");
	out
}
