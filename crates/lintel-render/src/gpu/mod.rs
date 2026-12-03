// The GPU backend: vello on wgpu.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The GPU backend: vello on wgpu, rendered to a texture and blitted to the window surface.
//!
//! - [`adapter`]: which adapter to use (low power; Vulkan then GL on Linux, DX12 then Vulkan then
//!   GL on Windows; software adapters only when GPU is forced).
//! - [`GpuBackend`]: draws a display list into a texture, reads it back, presents it to a window.
//! - [`RecoveringBackend`]: the GPU backend with the CPU behind it, for device loss.
//! - [`probe`] and [`take_probed`]: what `auto` asks first, and the backend that answer started, so
//!   that vello is not started twice.

mod adapter;
mod backend;
mod recover;
mod translate;

use std::sync::Mutex;

pub use adapter::{AdapterPolicy, GpuInfo};
pub use backend::GpuBackend;
pub use recover::RecoveringBackend;

use crate::choose::GpuProbe;

/// The backend a probe started, kept for [`create`](crate::choose::create) to take.
static PROBED: Mutex<Option<GpuBackend>> = Mutex::new(None);

fn probed() -> std::sync::MutexGuard<'static, Option<GpuBackend>> {
	PROBED
		.lock()
		.unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn describe(info: &GpuInfo) -> GpuProbe {
	if info.software {
		GpuProbe::Software {
			adapter: info.name.clone(),
			api: info.api.clone(),
		}
	} else {
		GpuProbe::Hardware {
			adapter: info.name.clone(),
			api: info.api.clone(),
		}
	}
}

/// Looks for a GPU and starts vello on it. A hardware adapter is preferred; a software one is
/// reported as such (`auto` then uses the CPU, `gpu` accepts it). The started backend is kept for
/// [`take_probed`].
pub fn probe() -> GpuProbe {
	let mut slot = probed();
	if let Some(backend) = slot.as_ref() {
		return describe(backend.info());
	}
	match GpuBackend::new(AdapterPolicy::Any) {
		Ok(backend) => {
			let result = describe(backend.info());
			*slot = Some(backend);
			result
		}
		Err(reason) => GpuProbe::Unavailable { reason },
	}
}

/// The backend the last [`probe`] started, if any, so the app does not start vello twice.
pub fn take_probed() -> Option<GpuBackend> {
	probed().take()
}

#[cfg(test)]
mod tests;
