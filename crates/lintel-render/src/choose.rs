// How the app picks a renderer: `auto`, `cpu` or `gpu`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! How the app picks a renderer: `auto`, `cpu` or `gpu`, with `LINTEL_RENDERER` and `--renderer`
//! overrides (UIK-27).
//!
//! - `auto` (the default) uses the GPU backend when there is a hardware adapter vello starts on,
//!   and the CPU backend otherwise. A software adapter (lavapipe, llvmpipe, WARP) counts as no GPU,
//!   because vello_cpu is expected to be faster there.
//! - `cpu` always uses the CPU backend.
//! - `gpu` insists on the GPU backend, software adapters included, which is how CI tests the GPU
//!   path. If there is no adapter at all it is an error, not a quiet fall back.
//!
//! The function [`choose`] is pure: it takes what [`probe_gpu`] found and returns a [`Decision`]
//! with a one-line reason fit for the log. The GPU half of the probe is a stub until WP-UIK-17
//! (GPU backend and parity checks) replaces [`probe_gpu`]'s body.

use std::fmt;
use std::str::FromStr;

use crate::backend::{Backend, BackendKind, RenderError};
use crate::cpu::CpuBackend;

/// What the user asked for.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum RendererChoice {
	/// The GPU if a hardware adapter works, else the CPU.
	#[default]
	Auto,
	/// The CPU backend.
	Cpu,
	/// The GPU backend, software adapters included.
	Gpu,
}

impl FromStr for RendererChoice {
	type Err = ChooseError;

	fn from_str(text: &str) -> Result<RendererChoice, ChooseError> {
		match text.trim().to_ascii_lowercase().as_str() {
			"auto" => Ok(RendererChoice::Auto),
			"cpu" => Ok(RendererChoice::Cpu),
			"gpu" => Ok(RendererChoice::Gpu),
			other => Err(ChooseError::Unknown(other.to_string())),
		}
	}
}

impl RendererChoice {
	/// The choice from a `--renderer` value and the `LINTEL_RENDERER` value: the flag wins over
	/// the environment, which wins over `auto`. An empty value counts as absent.
	pub fn resolve(
		flag: Option<&str>,
		environment: Option<&str>,
	) -> Result<RendererChoice, ChooseError> {
		match flag
			.or(environment)
			.filter(|value| !value.trim().is_empty())
		{
			Some(value) => value.parse(),
			None => Ok(RendererChoice::Auto),
		}
	}

	/// As [`resolve`](RendererChoice::resolve), reading `LINTEL_RENDERER` from the environment.
	pub fn from_environment(flag: Option<&str>) -> Result<RendererChoice, ChooseError> {
		RendererChoice::resolve(flag, std::env::var("LINTEL_RENDERER").ok().as_deref())
	}
}

/// What a probe of the GPU found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GpuProbe {
	/// A hardware adapter vello started on.
	Hardware {
		/// The adapter's name, for the log and About dialog.
		adapter: String,
		/// The graphics API, such as "Vulkan" or "DX12".
		api: String,
	},
	/// A software adapter (lavapipe, llvmpipe, WARP) vello started on.
	Software {
		/// The adapter's name.
		adapter: String,
		/// The graphics API.
		api: String,
	},
	/// No adapter, or vello's set-up failed.
	Unavailable {
		/// Why, in a phrase.
		reason: String,
	},
}

/// Looks for a GPU. A stub until WP-UIK-17 lands the GPU backend: it says there is none, so `auto`
/// picks the CPU backend.
pub fn probe_gpu() -> GpuProbe {
	GpuProbe::Unavailable {
		reason: "the GPU backend is not built yet".to_string(),
	}
}

/// What to use, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
	/// The backend to make.
	pub kind: BackendKind,
	/// What the app should log, on one line.
	pub reason: String,
	/// The line for an About dialog: "Renderer: CPU" or "Renderer: GPU, Vulkan, <adapter>".
	pub about: String,
}

/// Why no renderer was chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChooseError {
	/// The value is not `auto`, `cpu` or `gpu`.
	Unknown(String),
	/// `gpu` was asked for and there is no adapter.
	GpuUnavailable(String),
}

impl fmt::Display for ChooseError {
	fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			ChooseError::Unknown(value) => {
				write!(out, "unknown renderer {value:?}; use auto, cpu or gpu")
			}
			ChooseError::GpuUnavailable(reason) => {
				write!(
					out,
					"the GPU renderer was asked for but is unavailable: {reason}"
				)
			}
		}
	}
}

impl std::error::Error for ChooseError {}

/// Picks a renderer from what was asked for and what the GPU probe found.
pub fn choose(choice: RendererChoice, probe: &GpuProbe) -> Result<Decision, ChooseError> {
	let cpu = |reason: String| Decision {
		kind: BackendKind::Cpu,
		reason,
		about: "Renderer: CPU".to_string(),
	};
	let gpu = |reason: String, adapter: &str, api: &str| Decision {
		kind: BackendKind::Gpu,
		reason,
		about: format!("Renderer: GPU, {api}, {adapter}"),
	};
	match (choice, probe) {
		(RendererChoice::Cpu, _) => Ok(cpu("renderer: CPU, as asked".to_string())),
		(RendererChoice::Auto, GpuProbe::Hardware { adapter, api }) => Ok(gpu(
			format!("renderer: GPU, {api}, {adapter}"),
			adapter,
			api,
		)),
		(RendererChoice::Auto, GpuProbe::Software { adapter, .. }) => Ok(cpu(format!(
			"renderer: CPU, because the only GPU is a software adapter ({adapter})"
		))),
		(RendererChoice::Auto, GpuProbe::Unavailable { reason }) => {
			Ok(cpu(format!("renderer: CPU, because {reason}")))
		}
		(
			RendererChoice::Gpu,
			GpuProbe::Hardware { adapter, api } | GpuProbe::Software { adapter, api },
		) => Ok(gpu(
			format!("renderer: GPU, {api}, {adapter}, as asked"),
			adapter,
			api,
		)),
		(RendererChoice::Gpu, GpuProbe::Unavailable { reason }) => {
			Err(ChooseError::GpuUnavailable(reason.clone()))
		}
	}
}

/// Makes the backend a decision names. The CPU backend is in its fast mode, for the screen. The
/// GPU arm is a stub until WP-UIK-17.
pub fn create(decision: &Decision) -> Result<Box<dyn Backend>, RenderError> {
	match decision.kind {
		BackendKind::Cpu => Ok(Box::new(CpuBackend::fast())),
		BackendKind::Gpu => Err(RenderError::Unimplemented),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn hardware() -> GpuProbe {
		GpuProbe::Hardware {
			adapter: "Test GPU".into(),
			api: "Vulkan".into(),
		}
	}

	fn software() -> GpuProbe {
		GpuProbe::Software {
			adapter: "llvmpipe".into(),
			api: "Vulkan".into(),
		}
	}

	fn none() -> GpuProbe {
		GpuProbe::Unavailable {
			reason: "no Vulkan driver was found".into(),
		}
	}

	#[test]
	fn auto_takes_a_hardware_adapter() {
		let decision = choose(RendererChoice::Auto, &hardware()).unwrap();
		assert_eq!(decision.kind, BackendKind::Gpu);
		assert_eq!(decision.about, "Renderer: GPU, Vulkan, Test GPU");
	}

	#[test]
	fn auto_treats_a_software_adapter_as_no_gpu() {
		let decision = choose(RendererChoice::Auto, &software()).unwrap();
		assert_eq!(decision.kind, BackendKind::Cpu);
		assert!(decision.reason.contains("llvmpipe"));
		assert_eq!(decision.about, "Renderer: CPU");
	}

	#[test]
	fn auto_falls_back_with_the_reason() {
		let decision = choose(RendererChoice::Auto, &none()).unwrap();
		assert_eq!(decision.kind, BackendKind::Cpu);
		assert_eq!(
			decision.reason,
			"renderer: CPU, because no Vulkan driver was found"
		);
	}

	#[test]
	fn cpu_is_cpu_whatever_the_probe_found() {
		for probe in [hardware(), software(), none()] {
			assert_eq!(
				choose(RendererChoice::Cpu, &probe).unwrap().kind,
				BackendKind::Cpu
			);
		}
	}

	#[test]
	fn gpu_accepts_a_software_adapter_and_refuses_none() {
		let decision = choose(RendererChoice::Gpu, &software()).unwrap();
		assert_eq!(decision.kind, BackendKind::Gpu);
		assert_eq!(decision.about, "Renderer: GPU, Vulkan, llvmpipe");
		assert_eq!(
			choose(RendererChoice::Gpu, &none()),
			Err(ChooseError::GpuUnavailable(
				"no Vulkan driver was found".into()
			))
		);
	}

	#[test]
	fn the_flag_beats_the_environment_beats_auto() {
		use RendererChoice::*;
		assert_eq!(RendererChoice::resolve(None, None), Ok(Auto));
		assert_eq!(RendererChoice::resolve(None, Some("cpu")), Ok(Cpu));
		assert_eq!(RendererChoice::resolve(Some("gpu"), Some("cpu")), Ok(Gpu));
		assert_eq!(RendererChoice::resolve(None, Some("")), Ok(Auto));
		assert_eq!(RendererChoice::resolve(None, Some(" CPU ")), Ok(Cpu));
		assert_eq!(
			RendererChoice::resolve(Some("vulkan"), None),
			Err(ChooseError::Unknown("vulkan".into()))
		);
	}

	#[test]
	fn the_stub_probe_makes_auto_pick_the_cpu() {
		let decision = choose(RendererChoice::Auto, &probe_gpu()).unwrap();
		assert_eq!(decision.kind, BackendKind::Cpu);
		let backend = create(&decision).unwrap();
		assert_eq!(backend.kind(), BackendKind::Cpu);
		assert_eq!(backend.describe(), "CPU");
	}

	#[test]
	fn the_gpu_arm_is_a_stub() {
		let decision = choose(RendererChoice::Gpu, &hardware()).unwrap();
		assert!(matches!(create(&decision), Err(RenderError::Unimplemented)));
	}
}
