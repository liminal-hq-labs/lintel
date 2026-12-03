// Adapter choice and device set-up for the GPU backend.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Choosing a wgpu adapter and starting vello on it.
//!
//! The rules are the ones in "Rendering" of the plan: a low-power adapter; Vulkan then GL on Linux,
//! DX12 then Vulkan then GL on Windows; `WGPU_BACKEND` and `WGPU_ADAPTER_NAME` honoured. A
//! software adapter (lavapipe, llvmpipe, WARP) is a last resort that [`AdapterPolicy::HardwareOnly`]
//! refuses.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use vello::wgpu;
use vello::{AaSupport, Renderer, RendererOptions};

/// What the user's choice allows.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AdapterPolicy {
	/// `auto`: hardware adapters only. A software adapter is refused.
	HardwareOnly,
	/// `gpu`: a hardware adapter if there is one, else a software one. CI tests the GPU path on
	/// lavapipe and WARP this way.
	Any,
}

/// What the backend learned about the adapter it started on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpuInfo {
	/// The adapter's name, such as "AMD Radeon RX 7800 XT (RADV NAVI32)".
	pub name: String,
	/// The graphics API: "Vulkan", "DX12" or "OpenGL".
	pub api: String,
	/// The kind of device: "integrated", "discrete", "virtual", "software" or "other".
	pub device_type: String,
	/// The driver and its version, for bug reports.
	pub driver: String,
	/// Whether the adapter is a software rasteriser (lavapipe, llvmpipe, WARP).
	pub software: bool,
}

impl std::fmt::Display for GpuInfo {
	fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(
			out,
			"{}, {}, {} ({})",
			self.api, self.name, self.device_type, self.driver
		)
	}
}

/// A wgpu device with vello started on it.
pub(crate) struct Setup {
	pub(crate) instance: wgpu::Instance,
	pub(crate) adapter: wgpu::Adapter,
	pub(crate) device: wgpu::Device,
	pub(crate) queue: wgpu::Queue,
	pub(crate) renderer: Renderer,
	pub(crate) info: GpuInfo,
	/// Set by wgpu's device-lost callback, and by an error wgpu could not attribute to a call.
	pub(crate) lost: Arc<AtomicBool>,
}

fn api_name(backend: wgpu::Backend) -> String {
	match backend {
		wgpu::Backend::Vulkan => "Vulkan".to_string(),
		wgpu::Backend::Dx12 => "DX12".to_string(),
		wgpu::Backend::Gl => "OpenGL".to_string(),
		wgpu::Backend::Metal => "Metal".to_string(),
		other => format!("{other:?}"),
	}
}

fn device_type_name(kind: wgpu::DeviceType) -> &'static str {
	match kind {
		wgpu::DeviceType::IntegratedGpu => "integrated",
		wgpu::DeviceType::DiscreteGpu => "discrete",
		wgpu::DeviceType::VirtualGpu => "virtual",
		wgpu::DeviceType::Cpu => "software",
		wgpu::DeviceType::Other => "other",
	}
}

/// The back ends to try, in order. `WGPU_BACKEND` replaces the list.
fn backend_order() -> Vec<wgpu::Backends> {
	if let Some(from_environment) = wgpu::Backends::from_env() {
		return vec![from_environment];
	}
	if cfg!(windows) {
		vec![
			wgpu::Backends::DX12,
			wgpu::Backends::VULKAN,
			wgpu::Backends::GL,
		]
	} else {
		vec![wgpu::Backends::VULKAN, wgpu::Backends::GL]
	}
}

/// Finds an adapter under `policy` and starts vello on it, or says why not in one line.
///
/// Each back end is tried in turn. The first hardware adapter wins; under [`AdapterPolicy::Any`] a
/// software adapter found on the way is kept and used if no back end has a hardware one.
pub(crate) fn find(policy: AdapterPolicy) -> Result<Setup, String> {
	find_named(policy, std::env::var("WGPU_ADAPTER_NAME").ok().as_deref())
}

/// As [`find`], with the adapter name `WGPU_ADAPTER_NAME` would give.
pub(crate) fn find_named(policy: AdapterPolicy, name: Option<&str>) -> Result<Setup, String> {
	let mut reasons = Vec::new();
	let mut software: Option<Setup> = None;
	for backends in backend_order() {
		match try_backends(backends, name) {
			Ok(setup) if !setup.info.software => return Ok(setup),
			Ok(setup) => {
				if policy == AdapterPolicy::HardwareOnly {
					reasons.push(format!(
						"{}: {} is a software adapter",
						api_name_of(backends),
						setup.info.name
					));
				} else if software.is_none() {
					software = Some(setup);
				}
			}
			Err(reason) => reasons.push(format!("{}: {reason}", api_name_of(backends))),
		}
	}
	if let Some(setup) = software {
		return Ok(setup);
	}
	Err(if reasons.is_empty() {
		"no graphics API is available".to_string()
	} else {
		reasons.join("; ")
	})
}

fn api_name_of(backends: wgpu::Backends) -> String {
	format!("{backends:?}")
}

fn try_backends(backends: wgpu::Backends, name: Option<&str>) -> Result<Setup, String> {
	let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
		display: None,
		backends,
		flags: wgpu::InstanceFlags::from_build_config().with_env(),
		memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
		backend_options: wgpu::BackendOptions::from_env_or_default(),
	});
	let adapter = pollster::block_on(async {
		if let Some(wanted) = name {
			// wgpu's own helper panics when nothing matches; a bad name must only mean "no GPU".
			let wanted = wanted.to_lowercase();
			for candidate in instance.enumerate_adapters(backends).await {
				if candidate.get_info().name.to_lowercase().contains(&wanted) {
					return Ok(candidate);
				}
			}
			Err(format!("no adapter is named like {wanted:?}"))
		} else {
			instance
				.request_adapter(&wgpu::RequestAdapterOptions {
					// A desktop tool should not wake a discrete GPU.
					power_preference: wgpu::PowerPreference::LowPower,
					force_fallback_adapter: false,
					compatible_surface: None,
					apply_limit_buckets: false,
				})
				.await
				.map_err(|error| error.to_string())
		}
	})?;
	let adapter_info = adapter.get_info();
	let wanted = wgpu::Features::CLEAR_TEXTURE;
	let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
		label: Some("lintel"),
		required_features: adapter.features() & wanted,
		required_limits: wgpu::Limits::default(),
		..Default::default()
	}))
	.map_err(|error| format!("{} refused a device: {error}", adapter_info.name))?;
	let renderer = Renderer::new(
		&device,
		RendererOptions {
			use_cpu: false,
			antialiasing_support: AaSupport::area_only(),
			num_init_threads: None,
			pipeline_cache: None,
		},
	)
	.map_err(|error| format!("vello cannot start on {}: {error}", adapter_info.name))?;

	let lost = Arc::new(AtomicBool::new(false));
	{
		let lost = lost.clone();
		device.set_device_lost_callback(move |reason, message| {
			eprintln!("lintel: GPU device lost ({reason:?}): {message}");
			lost.store(true, Ordering::SeqCst);
		});
	}
	{
		let lost = lost.clone();
		device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
			eprintln!("lintel: GPU error: {error}");
			// Out of memory cannot be recovered on this device; anything else is only logged.
			if matches!(error, wgpu::Error::OutOfMemory { .. }) {
				lost.store(true, Ordering::SeqCst);
			}
		}));
	}

	let software = adapter_info.device_type == wgpu::DeviceType::Cpu;
	let info = GpuInfo {
		name: adapter_info.name.clone(),
		api: api_name(adapter_info.backend),
		device_type: device_type_name(adapter_info.device_type).to_string(),
		driver: format!("{} {}", adapter_info.driver, adapter_info.driver_info)
			.trim()
			.to_string(),
		software,
	};
	Ok(Setup {
		instance,
		adapter,
		device,
		queue,
		renderer,
		info,
		lost,
	})
}
