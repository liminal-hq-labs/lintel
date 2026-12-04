// The `Backend` trait both renderers implement.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The `Backend` trait both renderers implement, and the [`Frame`] a backend can hand back.

use std::fmt;

use lintel_scene::DisplayList;

/// Which renderer a backend is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendKind {
	/// vello_cpu through softbuffer.
	Cpu,
	/// vello on wgpu.
	Gpu,
}

impl BackendKind {
	/// The name as written in `LINTEL_RENDERER` and in logs: `cpu` or `gpu`.
	pub const fn as_str(self) -> &'static str {
		match self {
			BackendKind::Cpu => "cpu",
			BackendKind::Gpu => "gpu",
		}
	}
}

/// The pixels a frame is drawn into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
	/// Width in physical pixels.
	pub width: u32,
	/// Height in physical pixels.
	pub height: u32,
	/// Physical pixels per logical pixel.
	pub scale: f32,
	/// Where the list's origin lands in the target, in physical pixels. The shell uses it to draw
	/// a frame inside the window's shadow margin; whole pixels keep the rounding of edges.
	pub origin: [f32; 2],
}

impl Target {
	/// A target of the logical size `width` by `height` at `scale`, rounded up to whole pixels.
	pub fn from_logical(width: f64, height: f64, scale: f64) -> Target {
		Target {
			width: (width * scale).ceil() as u32,
			height: (height * scale).ceil() as u32,
			scale: scale as f32,
			origin: [0.0, 0.0],
		}
	}
}

/// Why a frame could not be drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
	/// The backend is not implemented yet.
	Unimplemented,
	/// The backend cannot do this, such as reading pixels back from a window surface.
	Unsupported,
	/// The target has no pixels, or is larger than the backend can draw.
	BadTarget {
		/// Width asked for.
		width: u32,
		/// Height asked for.
		height: u32,
	},
	/// No frame has been drawn yet.
	NoFrame,
	/// The backend failed, with a reason fit for a log line.
	Failed(String),
}

impl fmt::Display for RenderError {
	fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			RenderError::Unimplemented => out.write_str("the backend is not implemented yet"),
			RenderError::Unsupported => out.write_str("the backend does not support this"),
			RenderError::BadTarget { width, height } => {
				write!(out, "cannot draw into a {width} by {height} target")
			}
			RenderError::NoFrame => out.write_str("no frame has been drawn yet"),
			RenderError::Failed(reason) => out.write_str(reason),
		}
	}
}

impl std::error::Error for RenderError {}

/// A finished frame: premultiplied RGBA, 8 bits a channel, rows from top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
	/// Width in physical pixels.
	pub width: u32,
	/// Height in physical pixels.
	pub height: u32,
	/// `width * height * 4` bytes, premultiplied.
	pub rgba: Vec<u8>,
}

impl Frame {
	/// The pixels with straight (unpremultiplied) alpha, the form a PNG stores. The same function
	/// is used when writing and comparing goldens, so the rounding never differs.
	pub fn to_straight(&self) -> Vec<u8> {
		let mut straight = self.rgba.clone();
		for pixel in straight.as_chunks_mut::<4>().0 {
			let alpha = u32::from(pixel[3]);
			if alpha != 0 && alpha != 255 {
				for channel in &mut pixel[..3] {
					*channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
				}
			}
		}
		straight
	}

	/// A frame from straight-alpha pixels, premultiplying them.
	pub fn from_straight(width: u32, height: u32, mut rgba: Vec<u8>) -> Frame {
		for pixel in rgba.as_chunks_mut::<4>().0 {
			let alpha = u32::from(pixel[3]);
			if alpha != 255 {
				for channel in &mut pixel[..3] {
					*channel = ((u32::from(*channel) * alpha + 127) / 255) as u8;
				}
			}
		}
		Frame {
			width,
			height,
			rgba,
		}
	}
}

/// A renderer that draws a display list.
pub trait Backend {
	/// Which renderer this is.
	fn kind(&self) -> BackendKind;

	/// A one-line description for the log and the About dialog, such as "CPU".
	fn describe(&self) -> String;

	/// Draws `list` (in logical pixels) into `target`.
	fn render(&mut self, list: &DisplayList, target: Target) -> Result<(), RenderError>;

	/// The pixels of the last frame drawn, for tests and screenshots. A backend that cannot read
	/// its frame back says [`RenderError::Unsupported`].
	fn read_frame(&mut self) -> Result<Frame, RenderError> {
		Err(RenderError::Unsupported)
	}
}
