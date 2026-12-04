// The GPU backend: vello on wgpu, drawing to a texture.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! [`GpuBackend`]: vello on wgpu. It draws a display list into an offscreen texture, reads it back
//! for tests and screenshots, and blits it to a window surface when one is attached.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use lintel_scene::DisplayList;
use vello::wgpu::{self, util::TextureBlitter};
use vello::{AaConfig, RenderParams};

use super::adapter::{self, AdapterPolicy, GpuInfo, Setup};
use super::translate::Translator;
use crate::backend::{Backend, BackendKind, Frame, RenderError, Target};

struct Offscreen {
	texture: wgpu::Texture,
	view: wgpu::TextureView,
	width: u32,
	height: u32,
}

struct SurfaceState {
	surface: wgpu::Surface<'static>,
	config: wgpu::SurfaceConfiguration,
	blitter: TextureBlitter,
}

/// The GPU backend.
pub struct GpuBackend {
	setup: Setup,
	translator: Translator,
	scene: vello::Scene,
	target: Option<Offscreen>,
	surface: Option<SurfaceState>,
	drawn: bool,
}

impl GpuBackend {
	/// Starts vello on an adapter that `policy` allows, trying the back ends in the plan's order.
	/// The error is one line fit for the log.
	pub fn new(policy: AdapterPolicy) -> Result<GpuBackend, String> {
		adapter::find(policy).map(GpuBackend::from_setup)
	}

	pub(crate) fn from_setup(setup: Setup) -> GpuBackend {
		GpuBackend {
			setup,
			translator: Translator::default(),
			scene: vello::Scene::new(),
			target: None,
			surface: None,
			drawn: false,
		}
	}

	/// What was learned about the adapter.
	pub fn info(&self) -> &GpuInfo {
		&self.setup.info
	}

	/// Whether the device is gone (a driver reset, an unplugged adapter, out of memory). A lost
	/// backend draws nothing more; [`RecoveringBackend`](super::RecoveringBackend) then switches to
	/// the CPU.
	pub fn device_lost(&self) -> bool {
		self.setup.lost.load(Ordering::SeqCst)
	}

	/// Destroys the device, which loses it exactly as a driver reset does. For the device-lost test.
	pub fn simulate_device_loss(&self) {
		self.setup.device.destroy();
		// wgpu reports the loss from the callback, which may run a moment later; wait for it.
		let _ = self.setup.device.poll(wgpu::PollType::wait_indefinitely());
		for _ in 0..100 {
			if self.device_lost() {
				return;
			}
			std::thread::sleep(std::time::Duration::from_millis(10));
		}
	}

	/// Lets the window show what the backend draws. Needs `window` to hand out its raw handles
	/// (winit's `Window` does). Fails when this adapter cannot present to the window; the app then
	/// falls back to the CPU.
	pub fn attach_window<W>(
		&mut self,
		window: Arc<W>,
		width: u32,
		height: u32,
	) -> Result<(), String>
	where
		W: raw_window_handle::HasWindowHandle
			+ raw_window_handle::HasDisplayHandle
			+ Send
			+ Sync
			+ 'static,
	{
		let surface = self
			.setup
			.instance
			.create_surface(window)
			.map_err(|error| format!("cannot make a surface: {error}"))?;
		if !self.setup.adapter.is_surface_supported(&surface) {
			return Err(format!(
				"{} cannot present to this window",
				self.setup.info.name
			));
		}
		let capabilities = surface.get_capabilities(&self.setup.adapter);
		let format = capabilities
			.formats
			.iter()
			.copied()
			.find(|format| {
				matches!(
					format,
					wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm
				)
			})
			.ok_or("the surface offers no 8-bit format")?;
		let alpha_mode = if capabilities
			.alpha_modes
			.contains(&wgpu::CompositeAlphaMode::PreMultiplied)
		{
			wgpu::CompositeAlphaMode::PreMultiplied
		} else {
			wgpu::CompositeAlphaMode::Auto
		};
		let config = wgpu::SurfaceConfiguration {
			usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
			format,
			width: width.max(1),
			height: height.max(1),
			present_mode: match std::env::var("LINTEL_PRESENT_MODE").as_deref() {
				Ok("immediate") => wgpu::PresentMode::AutoNoVsync,
				_ => wgpu::PresentMode::AutoVsync,
			},
			color_space: wgpu::SurfaceColorSpace::Auto,
			desired_maximum_frame_latency: 2,
			alpha_mode,
			view_formats: vec![],
		};
		surface.configure(&self.setup.device, &config);
		let blitter = TextureBlitter::new(&self.setup.device, format);
		self.surface = Some(SurfaceState {
			surface,
			config,
			blitter,
		});
		Ok(())
	}

	/// Lets go of the window's surface, so that the window can be destroyed while the backend is
	/// kept to draw into another one (a popup's).
	pub fn detach_window(&mut self) {
		self.surface = None;
	}

	/// The composite alpha mode the window's surface was configured with, if one is attached. A
	/// window can show a transparent margin (a client-side shadow) only with a premultiplied or
	/// post-multiplied mode; the frame is drawn premultiplied.
	pub fn alpha_mode(&self) -> Option<&'static str> {
		self.surface
			.as_ref()
			.map(|state| match state.config.alpha_mode {
				wgpu::CompositeAlphaMode::PreMultiplied => "premultiplied",
				wgpu::CompositeAlphaMode::PostMultiplied => "postmultiplied",
				wgpu::CompositeAlphaMode::Inherit => "inherit",
				_ => "opaque",
			})
	}

	/// Whether the attached window's surface blends with what is behind it, so a transparent
	/// margin shows the desktop.
	pub fn can_show_alpha(&self) -> bool {
		self.surface
			.as_ref()
			.is_some_and(|state| state.config.alpha_mode == wgpu::CompositeAlphaMode::PreMultiplied)
	}

	/// Shows the last frame in the window. `Ok(false)` means the window cannot take a frame right
	/// now (it was resized, or is hidden) and the caller should draw again.
	pub fn present(&mut self) -> Result<bool, RenderError> {
		let (Some(state), Some(target)) = (self.surface.as_mut(), self.target.as_ref()) else {
			return Err(RenderError::NoFrame);
		};
		if state.config.width != target.width || state.config.height != target.height {
			state.config.width = target.width;
			state.config.height = target.height;
			state.surface.configure(&self.setup.device, &state.config);
		}
		let surface_texture = match state.surface.get_current_texture() {
			wgpu::CurrentSurfaceTexture::Success(texture)
			| wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
			wgpu::CurrentSurfaceTexture::Outdated => {
				state.surface.configure(&self.setup.device, &state.config);
				return Ok(false);
			}
			wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
				return Ok(false);
			}
			other => {
				return Err(RenderError::Failed(format!(
					"the surface is unusable: {other:?}"
				)));
			}
		};
		let view = surface_texture
			.texture
			.create_view(&wgpu::TextureViewDescriptor::default());
		let mut encoder =
			self.setup
				.device
				.create_command_encoder(&wgpu::CommandEncoderDescriptor {
					label: Some("lintel blit"),
				});
		state
			.blitter
			.copy(&self.setup.device, &mut encoder, &target.view, &view);
		self.setup.queue.submit([encoder.finish()]);
		self.setup.queue.present(surface_texture);
		Ok(true)
	}

	/// Waits for the GPU to finish what was submitted. For timing.
	pub fn wait_idle(&self) {
		let _ = self.setup.device.poll(wgpu::PollType::wait_indefinitely());
	}

	fn ensure_target(&mut self, width: u32, height: u32) {
		if self
			.target
			.as_ref()
			.is_some_and(|target| target.width == width && target.height == height)
		{
			return;
		}
		let texture = self.setup.device.create_texture(&wgpu::TextureDescriptor {
			label: Some("lintel target"),
			size: wgpu::Extent3d {
				width,
				height,
				depth_or_array_layers: 1,
			},
			mip_level_count: 1,
			sample_count: 1,
			dimension: wgpu::TextureDimension::D2,
			usage: wgpu::TextureUsages::STORAGE_BINDING
				| wgpu::TextureUsages::TEXTURE_BINDING
				| wgpu::TextureUsages::COPY_SRC,
			format: wgpu::TextureFormat::Rgba8Unorm,
			view_formats: &[],
		});
		let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
		self.target = Some(Offscreen {
			texture,
			view,
			width,
			height,
		});
	}
}

impl Backend for GpuBackend {
	fn kind(&self) -> BackendKind {
		BackendKind::Gpu
	}

	fn describe(&self) -> String {
		format!("GPU, {}, {}", self.setup.info.api, self.setup.info.name)
	}

	fn render(&mut self, list: &DisplayList, target: Target) -> Result<(), RenderError> {
		let bad = || RenderError::BadTarget {
			width: target.width,
			height: target.height,
		};
		let largest = self.setup.device.limits().max_texture_dimension_2d;
		if target.width == 0
			|| target.height == 0
			|| target.width > largest
			|| target.height > largest
			|| target.scale.is_nan()
			|| target.scale <= 0.0
		{
			return Err(bad());
		}
		if self.device_lost() {
			return Err(RenderError::Failed("the GPU device was lost".to_string()));
		}
		self.translator.build(
			&mut self.scene,
			list,
			f64::from(target.scale),
			target.origin,
			target.width,
			target.height,
		);
		self.ensure_target(target.width, target.height);
		let offscreen = self.target.as_ref().expect("the target was just made");
		self.setup
			.renderer
			.render_to_texture(
				&self.setup.device,
				&self.setup.queue,
				&self.scene,
				&offscreen.view,
				&RenderParams {
					base_color: vello::peniko::color::palette::css::TRANSPARENT,
					width: target.width,
					height: target.height,
					antialiasing_method: AaConfig::Area,
				},
			)
			.map_err(|error| RenderError::Failed(format!("vello failed: {error}")))?;
		self.drawn = true;
		Ok(())
	}

	fn read_frame(&mut self) -> Result<Frame, RenderError> {
		let (Some(target), true) = (self.target.as_ref(), self.drawn) else {
			return Err(RenderError::NoFrame);
		};
		if self.device_lost() {
			return Err(RenderError::Failed("the GPU device was lost".to_string()));
		}
		let (width, height) = (target.width, target.height);
		let padded_row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
		let device = &self.setup.device;
		let buffer = device.create_buffer(&wgpu::BufferDescriptor {
			label: Some("lintel readback"),
			size: u64::from(padded_row) * u64::from(height),
			usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
			mapped_at_creation: false,
		});
		let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
			label: Some("lintel readback"),
		});
		encoder.copy_texture_to_buffer(
			wgpu::TexelCopyTextureInfo {
				texture: &target.texture,
				mip_level: 0,
				origin: wgpu::Origin3d::ZERO,
				aspect: wgpu::TextureAspect::All,
			},
			wgpu::TexelCopyBufferInfo {
				buffer: &buffer,
				layout: wgpu::TexelCopyBufferLayout {
					offset: 0,
					bytes_per_row: Some(padded_row),
					rows_per_image: Some(height),
				},
			},
			wgpu::Extent3d {
				width,
				height,
				depth_or_array_layers: 1,
			},
		);
		self.setup.queue.submit([encoder.finish()]);
		let (sender, receiver) = std::sync::mpsc::channel();
		buffer
			.slice(..)
			.map_async(wgpu::MapMode::Read, move |result| {
				let _ = sender.send(result);
			});
		device
			.poll(wgpu::PollType::wait_indefinitely())
			.map_err(|error| RenderError::Failed(format!("poll failed: {error}")))?;
		receiver
			.recv()
			.map_err(|error| RenderError::Failed(error.to_string()))?
			.map_err(|error| RenderError::Failed(format!("readback failed: {error}")))?;
		let mapped = buffer
			.slice(..)
			.get_mapped_range()
			.map_err(|error| RenderError::Failed(error.to_string()))?;
		let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
		for row in 0..height as usize {
			let start = row * padded_row as usize;
			rgba.extend_from_slice(&mapped[start..start + width as usize * 4]);
		}
		drop(mapped);
		buffer.unmap();
		Ok(Frame {
			width,
			height,
			rgba,
		})
	}
}
