// The shell's presenter: a renderer backend drawing a window's frame, shown through the GPU surface or softbuffer.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The shell's presenter, shared by the Linux and Windows halves: a `lintel-render` backend draws
//! each display list and shows it in the window (UIK-125, UIK-180).
//!
//! The app's list never paints the window's ground, so the presenter paints it first, over the
//! whole window. The backend comes from `lintel-render`'s `choose`, so `LINTEL_RENDERER` (and
//! [`set_renderer_flag`], for a `--renderer` argument) is honoured:
//!
//! - **GPU:** a [`RecoveringBackend`] over vello on wgpu, with the window attached to it. Each
//!   frame is drawn to a texture and blitted to the window's surface. If the device is lost, the
//!   backend turns into the CPU backend, and the presenter creates the softbuffer surface the CPU
//!   frames need, once, and says so in the log.
//! - **CPU:** the CPU backend, with its frame put in the window through softbuffer.
//!
//! `auto` never picks a software adapter (lavapipe, llvmpipe, WARP): `choose` calls that no GPU and
//! the CPU draws. `gpu` accepts one, so the GPU path can be tested on a machine without a GPU. A
//! child window (a dialog) always draws on the CPU, so a small window does not start a second GPU
//! device. If the GPU cannot present to the window, that window draws on the CPU, with the reason
//! in the log.
//!
//! **Shadow (UIK-202).** On Wayland a window can have a transparent margin in which the frame's
//! shadow is drawn, as GTK's and Firefox's windows do. The GPU surface asks for a premultiplied
//! composite alpha mode, and the CPU frame goes to the compositor as an `ARGB8888` `wl_shm` buffer of
//! the shell's own, because softbuffer 0.4.8 presents a Wayland surface as XRGB. `can_be_transparent`
//! says which of the two this window has; when neither does, the shell drops the margin and the
//! frame is square and shadowless, as before. The frame is drawn at an offset (`Target::origin`)
//! with the shadow and the rounded ground around it, all in the one display list.

use std::sync::{Arc, OnceLock};

use lintel_render::backend::{Backend, BackendKind, Target};
#[cfg(not(feature = "gpu"))]
use lintel_render::choose::create;
use lintel_render::choose::{Decision, RendererChoice, choose, probe_gpu};
use lintel_render::cpu::CpuBackend;
pub(crate) use lintel_render::cpu::Presenter as FramePresenter;
use lintel_render::shadow::{ShadowCache, ShadowSpec};
use lintel_scene::{Brush, Colour, DisplayList, Rect, Shape, Vec2};
use winit::window::Window;

use crate::window::{FrameInfo, PresentError, Presenter};

#[cfg(all(unix, not(target_os = "macos")))]
use crate::linux::wayland_surface::{Region, WaylandSurface};

#[cfg(feature = "gpu")]
use lintel_render::gpu::{AdapterPolicy, GpuBackend, RecoveringBackend, take_probed};

/// The `--renderer` value the app was given, which wins over `LINTEL_RENDERER`.
static RENDERER_FLAG: OnceLock<String> = OnceLock::new();

/// Records the app's `--renderer` argument (`auto`, `cpu` or `gpu`). The first call wins; call it
/// before the shell runs.
pub fn set_renderer_flag(value: &str) {
	let _ = RENDERER_FLAG.set(value.to_string());
}

/// How many times a frame is shown again when the surface asks for it (a resize in flight).
const PRESENT_TRIES: usize = 3;

/// What draws the frames.
enum Drawing {
	/// The GPU backend with the CPU behind it, until the device is lost.
	#[cfg(feature = "gpu")]
	Recovering(Box<RecoveringBackend>),
	/// A backend whose frames are read back and shown by softbuffer.
	Plain(Box<dyn Backend>),
}

impl Drawing {
	fn backend(&mut self) -> &mut dyn Backend {
		match self {
			#[cfg(feature = "gpu")]
			Drawing::Recovering(backend) => backend.as_mut(),
			Drawing::Plain(backend) => backend.as_mut(),
		}
	}

	/// The GPU backend, while it is still the one drawing.
	#[cfg(feature = "gpu")]
	fn gpu(&mut self) -> Option<&mut GpuBackend> {
		match self {
			Drawing::Recovering(backend) => backend.gpu_mut(),
			Drawing::Plain(_) => None,
		}
	}

	#[cfg(not(feature = "gpu"))]
	fn gpu(&mut self) -> Option<&mut NoGpu> {
		None
	}
}

/// Stands in for the GPU backend in a build without one, which never has it.
#[cfg(not(feature = "gpu"))]
struct NoGpu;

#[cfg(not(feature = "gpu"))]
impl NoGpu {
	fn present(&mut self) -> Result<bool, lintel_render::RenderError> {
		Ok(true)
	}

	fn device_lost(&self) -> bool {
		false
	}

	fn simulate_device_loss(&self) {}

	fn can_show_alpha(&self) -> bool {
		false
	}

	fn alpha_mode(&self) -> Option<&'static str> {
		None
	}
}

/// A presenter over a `lintel-render` backend, shown through the GPU surface or softbuffer.
pub struct BackendPresenter {
	window: Arc<Window>,
	drawing: Drawing,
	/// The softbuffer surface, made the first time a CPU frame is shown. A window that draws on the
	/// GPU never makes one, because a window takes one kind of surface.
	frames: Option<FramePresenter<Arc<Window>, Arc<Window>>>,
	ground: [u8; 3],
	composer: Composer,
	description: String,
	/// Whether the move from the GPU to the CPU has been said.
	said_fallback: bool,
	/// The frame (counting from 1) on which to destroy the GPU device, to watch the fall back in a
	/// real window (`LINTEL_SHELL_SIMULATE_DEVICE_LOSS`).
	loss_on_frame: Option<u64>,
	drawn_frames: u64,
	times: crate::frame_stats::PresentTimes,
	/// The window's own Wayland surface, for its regions and (on the CPU) its ARGB buffers.
	#[cfg(all(unix, not(target_os = "macos")))]
	wayland: Option<WaylandSurface>,
	/// Whether this window can show a transparent margin.
	alpha: bool,
}

/// The window's corner radius with a shadow, in logical pixels (UIK-51).
const WINDOW_RADIUS: f64 = 12.0;

/// One layer of the window shadow, as CSS writes it: offset down, blur, spread and an alpha.
struct ShadowLayer {
	down: f64,
	blur: f32,
	spread: f64,
	alpha: u8,
}

/// libadwaita's window shadow (UIK-202): focused is `0 3px 9px 1px` at .5 and `0 2px 6px 2px` at
/// .2; unfocused is `0 2px 6px 1px` at .2 and `0 1px 3px 1px` at .1.
const FOCUSED_SHADOW: [ShadowLayer; 2] = [
	ShadowLayer {
		down: 3.0,
		blur: 9.0,
		spread: 1.0,
		alpha: 128,
	},
	ShadowLayer {
		down: 2.0,
		blur: 6.0,
		spread: 2.0,
		alpha: 51,
	},
];
const UNFOCUSED_SHADOW: [ShadowLayer; 2] = [
	ShadowLayer {
		down: 2.0,
		blur: 6.0,
		spread: 1.0,
		alpha: 51,
	},
	ShadowLayer {
		down: 1.0,
		blur: 3.0,
		spread: 1.0,
		alpha: 26,
	},
];
/// The 1 px outline around the frame, `rgba(0, 0, 0, .23)`.
const OUTLINE_ALPHA: u8 = 59;

/// Builds the list a window shows: the app's frame, and with a shadow margin the shadow, the
/// rounded ground and the outline around it (UIK-202).
#[derive(Default)]
struct Composer {
	/// The shadow images, made once.
	shadows: ShadowCache,
	scratch: DisplayList,
}

impl Composer {
	/// Fills `self.scratch` for `frame` and says where the list lands in the window.
	fn compose(&mut self, list: &DisplayList, frame: &FrameInfo, ground: [u8; 3]) -> Target {
		let scale = frame.scale;
		let ground = Brush::Solid(Colour::from_rgba8(ground[0], ground[1], ground[2], 255));
		self.scratch.clear();
		// Whole physical pixels, so the frame's edges land on the pixel grid at any scale.
		let margin_px = (frame.margin * scale).round().max(0.0) as u32;
		let margin = f64::from(margin_px) / scale;
		let origin = [margin_px as f32, margin_px as f32];
		let logical_width = f64::from(frame.width) / scale - 2.0 * margin;
		let logical_height = f64::from(frame.height) / scale - 2.0 * margin;
		let body = Rect::new(0.0, 0.0, logical_width, logical_height);
		if margin_px > 0 {
			// The shadow, the rounded ground, the app's frame clipped to the corners, the outline.
			let layers = if frame.focused {
				&FOCUSED_SHADOW
			} else {
				&UNFOCUSED_SHADOW
			};
			for layer in layers {
				let spec = ShadowSpec::new(
					(WINDOW_RADIUS + layer.spread) as f32,
					layer.blur,
					Colour::from_rgba8(0, 0, 0, layer.alpha),
				);
				self.shadows.draw(
					&mut self.scratch,
					body.inflate(layer.spread, layer.spread),
					spec,
					Vec2::new(0.0, layer.down),
				);
			}
			let rounded = Shape::rounded(body, WINDOW_RADIUS);
			self.scratch.fill(rounded.clone(), ground);
			self.scratch.push_clip(rounded);
			for item in list.items() {
				self.scratch.push(item.clone());
			}
			self.scratch.pop_clip();
			self.scratch.stroke(
				Shape::rounded(body.inflate(0.5, 0.5), WINDOW_RADIUS + 0.5),
				1.0,
				Brush::Solid(Colour::from_rgba8(0, 0, 0, OUTLINE_ALPHA)),
			);
		} else {
			self.scratch.fill(body, ground);
			for item in list.items() {
				self.scratch.push(item.clone());
			}
		}
		Target {
			width: frame.width,
			height: frame.height,
			scale: scale as f32,
			origin,
		}
	}
}

impl BackendPresenter {
	/// A presenter for `window`, painting `ground` (red, green, blue) behind each frame. The
	/// renderer is the one the `--renderer` flag or `LINTEL_RENDERER` asks for, or `auto`. `child`
	/// is true for a dialog, which draws on the CPU.
	pub fn new(
		window: Arc<Window>,
		ground: [u8; 3],
		child: bool,
	) -> Result<BackendPresenter, String> {
		let (drawing, note) = pick(&window, child)?;
		let mut presenter = BackendPresenter {
			window,
			description: String::new(),
			drawing,
			frames: None,
			ground,
			composer: Composer::default(),
			said_fallback: false,
			loss_on_frame: std::env::var("LINTEL_SHELL_SIMULATE_DEVICE_LOSS")
				.ok()
				.and_then(|value| value.parse().ok()),
			drawn_frames: 0,
			times: Default::default(),
			#[cfg(all(unix, not(target_os = "macos")))]
			wayland: None,
			alpha: false,
		};
		#[cfg(all(unix, not(target_os = "macos")))]
		{
			presenter.wayland = WaylandSurface::new(&presenter.window);
		}
		let gpu_alpha = presenter
			.drawing
			.gpu()
			.map(|gpu| (gpu.can_show_alpha(), gpu.alpha_mode()));
		let wayland = presenter.has_wayland();
		presenter.alpha = match gpu_alpha {
			Some((can, _)) => can,
			None => wayland,
		};
		presenter.description = format!("{} ({note})", presenter.drawing.backend().describe());
		if let Some((_, mode)) = gpu_alpha {
			presenter.description += &format!(", surface alpha {}", mode.unwrap_or("none"));
		} else if wayland {
			presenter.description += ", ARGB shared-memory buffers";
		}
		if presenter.drawing.gpu().is_none() && !wayland {
			// The CPU path makes its surface now, so a window system that cannot show it is
			// reported when the window opens and not at the first frame.
			presenter.cpu_frames().map_err(|error| error.to_string())?;
		}
		Ok(presenter)
	}

	fn has_wayland(&self) -> bool {
		#[cfg(all(unix, not(target_os = "macos")))]
		{
			self.wayland.is_some()
		}
		#[cfg(not(all(unix, not(target_os = "macos"))))]
		{
			false
		}
	}

	/// Tells the compositor what is opaque and where the window takes input.
	#[cfg(all(unix, not(target_os = "macos")))]
	fn set_regions(&self, frame: &FrameInfo) {
		let Some(wayland) = &self.wayland else {
			return;
		};
		let width = (f64::from(frame.width) / frame.scale).round() as i32;
		let height = (f64::from(frame.height) / frame.scale).round() as i32;
		if frame.margin <= 0.0 {
			wayland.set_regions(&[(0, 0, width, height)], None);
			return;
		}
		let margin = frame.margin.round() as i32;
		let radius = WINDOW_RADIUS as i32;
		let (inner_width, inner_height) = (width - 2 * margin, height - 2 * margin);
		let opaque: [Region; 3] = [
			(
				margin + radius,
				margin,
				inner_width - 2 * radius,
				inner_height,
			),
			(margin, margin + radius, radius, inner_height - 2 * radius),
			(
				margin + inner_width - radius,
				margin + radius,
				radius,
				inner_height - 2 * radius,
			),
		];
		let reach = margin.min(crate::window::RESIZE_OUTSIDE as i32);
		let input = (
			margin - reach,
			margin - reach,
			inner_width + 2 * reach,
			inner_height + 2 * reach,
		);
		wayland.set_regions(&opaque, Some(input));
	}

	/// The softbuffer surface, made on first use.
	fn cpu_frames(
		&mut self,
	) -> Result<&mut FramePresenter<Arc<Window>, Arc<Window>>, lintel_render::RenderError> {
		if self.frames.is_none() {
			self.frames = Some(FramePresenter::new(
				Arc::clone(&self.window),
				Arc::clone(&self.window),
			)?);
		}
		Ok(self.frames.as_mut().expect("just made"))
	}

	/// Shows the frame the GPU backend just drew. `Ok(false)` from the surface (it was outdated and
	/// is configured again, or the window is hidden) is tried again; a window that stays unable
	/// takes the next frame.
	fn present_gpu(&mut self) -> Result<(), PresentError> {
		let Some(gpu) = self.drawing.gpu() else {
			return Err(PresentError::Failed("the GPU backend is gone".into()));
		};
		for _ in 0..PRESENT_TRIES {
			match gpu.present() {
				Ok(true) => return Ok(()),
				Ok(false) => {}
				Err(error) => return Err(PresentError::Failed(error.to_string())),
			}
		}
		Ok(())
	}

	/// Reads the frame back and shows it through softbuffer.
	fn present_cpu(&mut self) -> Result<(), PresentError> {
		let drawn = self
			.drawing
			.backend()
			.read_frame()
			.map_err(|error| PresentError::Failed(error.to_string()))?;
		#[cfg(all(unix, not(target_os = "macos")))]
		if let Some(wayland) = self.wayland.as_mut() {
			return wayland
				.present(&drawn.rgba, drawn.width, drawn.height)
				.map_err(PresentError::Failed);
		}
		self.cpu_frames()
			.and_then(|frames| frames.present(&drawn))
			.map_err(|error| PresentError::Failed(error.to_string()))
	}
}

/// The backend to draw with, and a phrase saying why.
fn pick(window: &Arc<Window>, child: bool) -> Result<(Drawing, String), String> {
	let flag = RENDERER_FLAG.get().map(String::as_str);
	let choice = RendererChoice::from_environment(flag).map_err(|error| error.to_string())?;
	if child {
		let note = "a dialog draws on the CPU".to_string();
		return Ok((Drawing::Plain(Box::new(CpuBackend::fast())), note));
	}
	let decision = choose(choice, &probe_gpu()).map_err(|error| error.to_string())?;
	Ok(make_drawing(&decision, Some(window)))
}

/// Makes what a decision names. The GPU is attached to `window` when there is one; a GPU that
/// cannot be made or cannot present to the window gives the CPU backend, and the phrase says why.
fn make_drawing(decision: &Decision, window: Option<&Arc<Window>>) -> (Drawing, String) {
	let cpu = |note: String| (Drawing::Plain(Box::new(CpuBackend::fast())), note);
	if decision.kind == BackendKind::Cpu {
		release_probe();
		return cpu(decision.reason.clone());
	}
	#[cfg(feature = "gpu")]
	{
		let started = match take_probed() {
			Some(gpu) => Ok(gpu),
			None => GpuBackend::new(AdapterPolicy::Any),
		};
		let mut gpu = match started {
			Ok(gpu) => gpu,
			Err(error) => return cpu(format!("{}; {error}, so the CPU backend", decision.reason)),
		};
		if let Some(window) = window {
			let size = window.inner_size();
			if let Err(error) = gpu.attach_window(Arc::clone(window), size.width, size.height) {
				return cpu(format!("{}; {error}, so the CPU backend", decision.reason));
			}
		}
		(
			Drawing::Recovering(Box::new(RecoveringBackend::new(gpu))),
			decision.reason.clone(),
		)
	}
	#[cfg(not(feature = "gpu"))]
	{
		let _ = window;
		match create(decision) {
			Ok(backend) => (Drawing::Plain(backend), decision.reason.clone()),
			Err(error) => cpu(format!("{}; {error}, so the CPU backend", decision.reason)),
		}
	}
}

/// Lets go of the GPU a probe started when the decision does not use it (a software adapter under
/// `auto`), so its device does not sit idle for the life of the app.
fn release_probe() {
	#[cfg(feature = "gpu")]
	drop(take_probed());
}

impl Presenter for BackendPresenter {
	fn can_be_transparent(&self) -> bool {
		self.alpha
	}

	fn uses_gpu(&self) -> bool {
		#[cfg(feature = "gpu")]
		{
			matches!(&self.drawing, Drawing::Recovering(backend) if backend.fallen_back().is_none())
		}
		#[cfg(not(feature = "gpu"))]
		{
			false
		}
	}

	fn describe(&self) -> String {
		self.description.clone()
	}

	fn last_times(&self) -> crate::frame_stats::PresentTimes {
		self.times
	}

	fn present(&mut self, list: &DisplayList, frame: FrameInfo) -> Result<(), PresentError> {
		if frame.width == 0 || frame.height == 0 {
			return Err(PresentError::NoArea);
		}
		let ground = frame.ground.unwrap_or(self.ground);
		let target = self.composer.compose(list, &frame, ground);
		#[cfg(all(unix, not(target_os = "macos")))]
		self.set_regions(&frame);
		self.drawn_frames += 1;
		if self.loss_on_frame == Some(self.drawn_frames)
			&& let Some(gpu) = self.drawing.gpu()
		{
			eprintln!(
				"lintel: destroying the GPU device on frame {}",
				self.drawn_frames
			);
			gpu.simulate_device_loss();
		}
		// Twice: a GPU that is lost while presenting turns the backend into the CPU, and the same
		// frame is drawn again on the CPU.
		for attempt in 0..2 {
			let started = std::time::Instant::now();
			self.drawing
				.backend()
				.render(&self.composer.scratch, target)
				.map_err(|error| PresentError::Failed(error.to_string()))?;
			self.times.render = started.elapsed();
			let shown = std::time::Instant::now();
			if self.drawing.gpu().is_none() {
				self.note_fallback();
				let result = self.present_cpu();
				self.times.show = shown.elapsed();
				return result;
			}
			let result = self.present_gpu();
			self.times.show = shown.elapsed();
			match result {
				Ok(()) => return Ok(()),
				Err(error) => {
					let lost = self.drawing.gpu().is_some_and(|gpu| gpu.device_lost());
					if !lost || attempt == 1 {
						return Err(error);
					}
				}
			}
		}
		Err(PresentError::Failed("the frame was not shown".into()))
	}
}

impl BackendPresenter {
	/// After the GPU backend has turned into the CPU: say so once and describe the new state.
	fn note_fallback(&mut self) {
		if self.said_fallback || !self.description.starts_with("GPU") {
			return;
		}
		self.said_fallback = true;
		self.description = format!(
			"{} (the GPU device was lost)",
			self.drawing.backend().describe()
		);
		eprintln!("lintel: presenting on the CPU now: {}", self.description);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use lintel_render::choose::GpuProbe;

	fn composed(margin: f64, focused: bool, scale: f64) -> (lintel_render::backend::Frame, Target) {
		let (frame_width, frame_height) = (200.0, 120.0);
		let (width, height) = (
			((frame_width + 2.0 * margin) * scale) as u32,
			((frame_height + 2.0 * margin) * scale) as u32,
		);
		let info = FrameInfo {
			width,
			height,
			scale,
			margin,
			focused,
			ground: None,
		};
		let mut app = DisplayList::new();
		app.fill(
			Rect::new(0.0, 0.0, frame_width, frame_height),
			Brush::Solid(Colour::from_rgba8(200, 30, 30, 255)),
		);
		let mut composer = Composer::default();
		let target = composer.compose(&app, &info, [10, 10, 10]);
		let mut backend = CpuBackend::fast();
		backend
			.render(&composer.scratch, target)
			.expect("the list draws");
		(backend.read_frame().expect("a frame"), target)
	}

	fn alpha(frame: &lintel_render::backend::Frame, x: u32, y: u32) -> u8 {
		frame.rgba[((y * frame.width + x) * 4 + 3) as usize]
	}

	#[test]
	fn a_window_with_a_margin_is_transparent_at_its_corners_and_opaque_in_the_frame() {
		let (frame, target) = composed(24.0, true, 1.0);
		assert_eq!(target.origin, [24.0, 24.0]);
		// The window's own corner and the far shadow are clear; the frame's centre is solid; the
		// frame's rounded corner leaves its outermost pixel to the shadow, not the ground.
		assert_eq!(alpha(&frame, 0, 0), 0);
		assert_eq!(alpha(&frame, 124, 84), 255);
		assert!(alpha(&frame, 24, 24) < 255, "the frame's corner is rounded");
		// Just below the frame there is shadow: partly opaque, not clear and not solid.
		let below = alpha(&frame, 124, 24 + 120 + 3);
		assert!((40..255).contains(&below), "shadow alpha {below}");
		// And it fades out before the window's edge.
		assert!(alpha(&frame, 124, 24 + 120 + 22) < below);
	}

	#[test]
	fn a_focused_window_casts_a_darker_shadow_than_an_unfocused_one() {
		let (focused, _) = composed(24.0, true, 1.0);
		let (unfocused, _) = composed(24.0, false, 1.0);
		let at = |frame| alpha(frame, 124, 24 + 120 + 4);
		assert!(at(&focused) > at(&unfocused));
	}

	#[test]
	fn with_no_margin_the_frame_fills_the_window_and_nothing_is_clear() {
		let (frame, target) = composed(0.0, true, 1.0);
		assert_eq!(target.origin, [0.0, 0.0]);
		assert_eq!(alpha(&frame, 0, 0), 255);
		assert_eq!(alpha(&frame, 199, 119), 255);
	}

	#[test]
	fn the_margin_is_a_whole_number_of_physical_pixels_at_a_fractional_scale() {
		let (frame, target) = composed(24.0, true, 1.5);
		assert_eq!(target.origin, [36.0, 36.0]);
		assert_eq!(alpha(&frame, 0, 0), 0);
		assert_eq!(alpha(&frame, 36 + 150, 36 + 90), 255);
	}

	fn kind_of(drawing: &mut Drawing) -> BackendKind {
		drawing.backend().kind()
	}

	#[test]
	fn a_software_adapter_under_auto_draws_on_the_cpu() {
		let decision = choose(
			RendererChoice::Auto,
			&GpuProbe::Software {
				adapter: "llvmpipe".into(),
				api: "Vulkan".into(),
			},
		)
		.expect("a decision");
		let (mut drawing, note) = make_drawing(&decision, None);
		assert_eq!(kind_of(&mut drawing), BackendKind::Cpu);
		assert!(note.contains("software adapter"), "{note}");
	}

	#[test]
	fn no_gpu_under_auto_draws_on_the_cpu_with_the_reason() {
		let decision = choose(
			RendererChoice::Auto,
			&GpuProbe::Unavailable {
				reason: "none".into(),
			},
		)
		.expect("a decision");
		let (mut drawing, note) = make_drawing(&decision, None);
		assert_eq!(kind_of(&mut drawing), BackendKind::Cpu);
		assert!(note.contains("because none"), "{note}");
	}

	#[test]
	fn a_forced_cpu_is_the_cpu_whatever_the_probe_found() {
		let decision = choose(
			RendererChoice::Cpu,
			&GpuProbe::Hardware {
				adapter: "Test".into(),
				api: "Vulkan".into(),
			},
		)
		.expect("a decision");
		let (mut drawing, _) = make_drawing(&decision, None);
		assert_eq!(kind_of(&mut drawing), BackendKind::Cpu);
	}

	/// The real probe, whatever this machine has: `gpu` makes a recovering GPU backend that
	/// switches to the CPU when its device is destroyed, and says so; no adapter is an error.
	#[cfg(feature = "gpu")]
	#[test]
	fn a_forced_gpu_is_a_recovering_backend_that_falls_to_the_cpu_when_the_device_is_lost() {
		let Ok(decision) = choose(RendererChoice::Gpu, &probe_gpu()) else {
			eprintln!("skipped: no GPU adapter, software included");
			return;
		};
		let (mut drawing, note) = make_drawing(&decision, None);
		assert!(note.contains("as asked"), "{note}");
		assert_eq!(kind_of(&mut drawing), BackendKind::Gpu);
		let Drawing::Recovering(recovering) = &mut drawing else {
			panic!("a GPU choice is a recovering backend");
		};
		recovering
			.gpu_mut()
			.expect("the GPU")
			.simulate_device_loss();
		let mut list = DisplayList::new();
		list.fill(
			Rect::new(0.0, 0.0, 8.0, 8.0),
			Brush::Solid(Colour::from_rgba8(255, 0, 0, 255)),
		);
		drawing
			.backend()
			.render(
				&list,
				Target {
					width: 8,
					height: 8,
					scale: 1.0,
					origin: [0.0, 0.0],
				},
			)
			.expect("the CPU draws the frame the lost device could not");
		assert_eq!(kind_of(&mut drawing), BackendKind::Cpu);
		assert!(drawing.gpu().is_none());
		assert_eq!(
			drawing.backend().read_frame().expect("a frame").rgba[..4],
			[255, 0, 0, 255]
		);
	}
}
