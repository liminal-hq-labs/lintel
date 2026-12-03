// The shell's presenter: a renderer backend drawing a window's frame and softbuffer showing it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The shell's presenter, shared by the Linux and Windows halves: a `lintel-render` backend draws
//! each display list and [`cpu::Presenter`](lintel_render::cpu::Presenter) puts the frame in the
//! window (UIK-125).
//!
//! The app's list never paints the window's ground, so the presenter paints it first, over the
//! whole window. The backend comes from `lintel-render`'s `choose` and `create`, so
//! `LINTEL_RENDERER` is honoured; a GPU choice draws on the CPU backend, with a line in the log,
//! because softbuffer shows CPU frames and the GPU window path is not wired into the shell yet.
//!
//! softbuffer 0.4.8 presents a Wayland surface as XRGB, with no alpha, so this presenter cannot
//! show the transparent shadow margin (UIK-36, UIK-46). It says so through `can_be_transparent`,
//! the shell drops the margin, and the frame it is asked to draw never has one.

use std::sync::Arc;

use lintel_render::backend::{Backend, BackendKind, Target};
use lintel_render::choose::{Decision, RendererChoice, choose, create, probe_gpu};
use lintel_render::cpu::{CpuBackend, Presenter as FramePresenter};
use lintel_scene::{Brush, Colour, DisplayList, Rect};
use winit::window::Window;

use crate::window::{FrameInfo, PresentError, Presenter};

/// A presenter over a `lintel-render` backend and a softbuffer surface.
pub struct BackendPresenter {
	backend: Box<dyn Backend>,
	frames: FramePresenter<Arc<Window>, Arc<Window>>,
	ground: [u8; 3],
	scratch: DisplayList,
	description: String,
}

impl BackendPresenter {
	/// A presenter for `window`, painting `ground` (red, green, blue) behind each frame. The
	/// renderer is the one `LINTEL_RENDERER` asks for, or the CPU backend.
	pub fn new(window: Arc<Window>, ground: [u8; 3]) -> Result<BackendPresenter, String> {
		let (backend, note) = pick_backend()?;
		let frames =
			FramePresenter::new(Arc::clone(&window), window).map_err(|error| error.to_string())?;
		let description = format!("{} ({note})", backend.describe());
		Ok(BackendPresenter {
			backend,
			frames,
			ground,
			scratch: DisplayList::new(),
			description,
		})
	}
}

/// The backend to draw with, and a phrase saying why.
fn pick_backend() -> Result<(Box<dyn Backend>, String), String> {
	let choice = RendererChoice::from_environment(None).map_err(|error| error.to_string())?;
	let decision = choose(choice, &probe_gpu()).map_err(|error| error.to_string())?;
	Ok(make_backend(&decision))
}

fn make_backend(decision: &Decision) -> (Box<dyn Backend>, String) {
	// A GPU frame cannot be read back for softbuffer; the shell presents the GPU backend through
	// `attach_window` when that is wired in, so until then a GPU choice draws on the CPU backend.
	if decision.kind != BackendKind::Cpu {
		return (
			Box::new(CpuBackend::fast()),
			format!(
				"{}; the shell does not present GPU frames yet, so the CPU backend",
				decision.reason
			),
		);
	}
	match create(decision) {
		Ok(backend) => (backend, decision.reason.clone()),
		Err(error) => (
			Box::new(CpuBackend::fast()),
			format!("{}; {error}, so the CPU backend", decision.reason),
		),
	}
}

impl Presenter for BackendPresenter {
	fn can_be_transparent(&self) -> bool {
		false
	}

	fn describe(&self) -> String {
		self.description.clone()
	}

	fn present(&mut self, list: &DisplayList, frame: FrameInfo) -> Result<(), PresentError> {
		if frame.width == 0 || frame.height == 0 {
			return Err(PresentError::NoArea);
		}
		let scale = frame.scale;
		let logical_width = f64::from(frame.width) / scale;
		let logical_height = f64::from(frame.height) / scale;
		self.scratch.clear();
		self.scratch.fill(
			Rect::new(0.0, 0.0, logical_width, logical_height),
			Brush::Solid(Colour::from_rgba8(
				self.ground[0],
				self.ground[1],
				self.ground[2],
				255,
			)),
		);
		for item in list.items() {
			self.scratch.push(item.clone());
		}
		let target = Target {
			width: frame.width,
			height: frame.height,
			scale: scale as f32,
		};
		self.backend
			.render(&self.scratch, target)
			.map_err(|error| PresentError::Failed(error.to_string()))?;
		let drawn = self
			.backend
			.read_frame()
			.map_err(|error| PresentError::Failed(error.to_string()))?;
		self.frames
			.present(&drawn)
			.map_err(|error| PresentError::Failed(error.to_string()))
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use lintel_render::choose::GpuProbe;

	#[test]
	fn the_gpu_choice_falls_back_to_the_cpu_backend_with_a_reason() {
		let decision = choose(
			RendererChoice::Gpu,
			&GpuProbe::Hardware {
				adapter: "Test".into(),
				api: "Vulkan".into(),
			},
		)
		.expect("a decision");
		let (backend, note) = make_backend(&decision);
		assert_eq!(backend.kind(), lintel_render::backend::BackendKind::Cpu);
		assert!(note.contains("CPU backend"), "{note}");
	}

	#[test]
	fn the_default_choice_is_the_cpu_backend() {
		let decision = choose(
			RendererChoice::Auto,
			&GpuProbe::Unavailable {
				reason: "none".into(),
			},
		)
		.expect("a decision");
		let (backend, _) = make_backend(&decision);
		assert_eq!(backend.kind(), lintel_render::backend::BackendKind::Cpu);
	}
}
