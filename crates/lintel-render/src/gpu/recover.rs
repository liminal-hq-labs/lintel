// A GPU backend that falls back to the CPU when the device is lost.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! [`RecoveringBackend`]: the GPU backend with the CPU behind it.
//!
//! If the GPU device is lost at run time (a driver reset, an unplugged adapter, out of memory) the
//! backend switches to the CPU backend, redraws the frame it was asked for, and says so on stderr
//! once. [`kind`](Backend::kind) then reports `Cpu`, which is how the shell knows to change how it
//! presents.

use lintel_scene::DisplayList;

use super::backend::GpuBackend;
use crate::backend::{Backend, BackendKind, Frame, RenderError, Target};
use crate::cpu::CpuBackend;

/// The GPU backend until its device is lost, then the CPU backend.
pub struct RecoveringBackend {
	gpu: Option<GpuBackend>,
	cpu: CpuBackend,
	/// Why the GPU was given up, once it was.
	fallen_back: Option<String>,
}

impl RecoveringBackend {
	/// Wraps a GPU backend.
	pub fn new(gpu: GpuBackend) -> RecoveringBackend {
		RecoveringBackend {
			gpu: Some(gpu),
			cpu: CpuBackend::fast(),
			fallen_back: None,
		}
	}

	/// The GPU backend, while it is still in use. The shell attaches its window and presents
	/// through it.
	pub fn gpu_mut(&mut self) -> Option<&mut GpuBackend> {
		self.gpu.as_mut()
	}

	/// Why the GPU was given up, or `None` while it is still in use.
	pub fn fallen_back(&self) -> Option<&str> {
		self.fallen_back.as_deref()
	}

	fn give_up(&mut self, reason: String) {
		eprintln!("lintel: {reason}; switching to the CPU renderer");
		self.gpu = None;
		self.fallen_back = Some(reason);
	}
}

impl Backend for RecoveringBackend {
	fn kind(&self) -> BackendKind {
		if self.gpu.is_some() {
			BackendKind::Gpu
		} else {
			BackendKind::Cpu
		}
	}

	fn describe(&self) -> String {
		match (&self.gpu, &self.fallen_back) {
			(Some(gpu), _) => gpu.describe(),
			(None, Some(_)) => "CPU, after the GPU device was lost".to_string(),
			(None, None) => self.cpu.describe(),
		}
	}

	fn render(&mut self, list: &DisplayList, target: Target) -> Result<(), RenderError> {
		if let Some(gpu) = self.gpu.as_mut() {
			if !gpu.device_lost() {
				match gpu.render(list, target) {
					Ok(()) => return Ok(()),
					Err(error) if !gpu.device_lost() => return Err(error),
					Err(_) => {}
				}
			}
			self.give_up("the GPU device was lost".to_string());
		}
		self.cpu.render(list, target)
	}

	fn read_frame(&mut self) -> Result<Frame, RenderError> {
		match self.gpu.as_mut() {
			Some(gpu) => gpu.read_frame(),
			None => self.cpu.read_frame(),
		}
	}
}
