// The `Backend` trait both renderers implement.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The `Backend` trait both renderers implement.

use lintel_scene::DisplayList;

/// Which renderer a backend is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendKind {
	/// vello_cpu through softbuffer.
	Cpu,
	/// vello on wgpu.
	Gpu,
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
}

/// Why a frame could not be drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
	/// The backend is not implemented yet.
	Unimplemented,
}

/// A renderer that draws a display list.
pub trait Backend {
	/// Which renderer this is.
	fn kind(&self) -> BackendKind;

	/// A one-line description for the log and the About dialog, such as "CPU".
	fn describe(&self) -> String;

	/// Draws `list` into `target`.
	fn render(&mut self, list: &DisplayList, target: Target) -> Result<(), RenderError>;
}
