// Popups as override-redirect (X11) and tool windows (Windows), made with winit (UIK-212, UIK-213).
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Popups as windows of their own, for X11 and Windows (UIK-212, UIK-213).
//!
//! Neither has a positioner, so the shell does what an `xdg_positioner` does: it places the popup
//! beside its anchor in screen coordinates (the parent's client position plus the window coordinates
//! times the scale) and flips and slides it inside the monitor with [`PopupSpec::resolve`].
//!
//! - **X11.** An override-redirect window of type `POPUP_MENU`: the window manager neither frames nor
//!   focuses it, so the keyboard stays with the parent and keys reach the app as its own.
//! - **Windows.** A `WS_POPUP` window winit makes (undecorated), given `WS_EX_TOOLWINDOW` (no taskbar
//!   button, no Alt-Tab entry) and `WS_EX_NOACTIVATE` (a click on it does not take the activation from
//!   the window), so the parent stays active. **Written and compile-checked for `x86_64-pc-windows-msvc`
//!   and `-gnu`, never run on Windows.**
//! - **No grab.** A click on another application is not seen here. It is seen as the window losing the
//!   focus, which closes the popups ([`Event::WindowDisturbed`]); a click on the bare desktop that does
//!   not change the focus leaves the menu open until the next click. A real X11 pointer grab would close
//!   that gap and is not built.
//! - **No shadow.** The surface has no transparent margin, so the content sits on the window's ground
//!   colour. A layered window with per-pixel alpha would give it the shadow.

use std::sync::Arc;

use lintel_core::geometry::{Point, Rect};
use lintel_core::popup::{PopupFrame, PopupKey, PopupPointer, PopupSpec};
use lintel_render::{Backend, CpuBackend};
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes, WindowId, WindowLevel};

use crate::popup::{PopupComposer, PopupHost, PopupInput, PopupLook, surface_size};
use crate::render::FramePresenter;

/// One popup window.
struct Popup {
	key: PopupKey,
	window: Arc<Window>,
	/// Where the content's top left is, in the parent's window coordinates.
	origin: (f64, f64),
	paint: Paint,
}

// A popup has one of these, and there are never more than a few popups.
#[allow(clippy::large_enum_variant)]
enum Paint {
	Cpu {
		backend: CpuBackend,
		frames: FramePresenter<Arc<Window>, Arc<Window>>,
	},
	#[cfg(feature = "gpu")]
	Gpu(lintel_render::gpu::GpuBackend),
}

/// The popups of one window, as windows of their own.
pub struct WinitPopups {
	parent: Arc<Window>,
	popups: Vec<Popup>,
	composer: PopupComposer,
	/// The pointer's position in the popup it is over, in the popup's own logical pixels.
	at: Option<(PopupKey, (f64, f64))>,
	#[cfg(feature = "gpu")]
	gpu_pool: Vec<lintel_render::gpu::GpuBackend>,
}

impl WinitPopups {
	/// Popups for `parent`.
	pub fn new(parent: &Arc<Window>) -> WinitPopups {
		WinitPopups {
			parent: Arc::clone(parent),
			popups: Vec::new(),
			composer: PopupComposer::default(),
			at: None,
			#[cfg(feature = "gpu")]
			gpu_pool: Vec::new(),
		}
	}

	/// The monitor's rectangle in the parent's window coordinates (logical), or a large one when the
	/// system will not say.
	fn bounds(&self, scale: f64) -> Rect {
		let Some(monitor) = self.parent.current_monitor() else {
			return Rect::new(-1.0e6, -1.0e6, 1.0e6, 1.0e6);
		};
		let inner = self.parent.inner_position().unwrap_or_default();
		let position = monitor.position();
		let size = monitor.size();
		let x0 = f64::from(position.x - inner.x) / scale;
		let y0 = f64::from(position.y - inner.y) / scale;
		Rect::new(
			x0,
			y0,
			x0 + f64::from(size.width) / scale,
			y0 + f64::from(size.height) / scale,
		)
	}

	fn find(&self, key: PopupKey) -> Option<usize> {
		self.popups.iter().position(|popup| popup.key == key)
	}

	fn find_window(&self, id: WindowId) -> Option<usize> {
		self.popups.iter().position(|popup| popup.window.id() == id)
	}
}

/// What only the platform adds to a popup's window attributes.
fn platform_attributes(attributes: WindowAttributes) -> WindowAttributes {
	#[cfg(all(unix, not(target_os = "macos")))]
	{
		use winit::platform::x11::{WindowAttributesExtX11, WindowType};
		attributes
			.with_override_redirect(true)
			.with_x11_window_type(vec![WindowType::PopupMenu])
	}
	#[cfg(windows)]
	{
		use winit::platform::windows::WindowAttributesExtWindows;
		attributes.with_skip_taskbar(true)
	}
	#[cfg(not(any(windows, all(unix, not(target_os = "macos")))))]
	{
		attributes
	}
}

/// After the window exists: on Windows, the extended styles that keep it from taking the activation.
#[cfg(windows)]
#[allow(unsafe_code)]
fn platform_window(window: &Window) {
	use raw_window_handle::{HasWindowHandle, RawWindowHandle};
	const GWL_EXSTYLE: i32 = -20;
	const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
	const WS_EX_NOACTIVATE: isize = 0x0800_0000;
	unsafe extern "system" {
		fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
		fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
	}
	let Ok(handle) = window.window_handle() else {
		return;
	};
	if let RawWindowHandle::Win32(handle) = handle.as_raw() {
		let hwnd = handle.hwnd.get();
		// SAFETY: the handle is the live window's own; this reads and writes only its extended style.
		unsafe {
			let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
			SetWindowLongPtrW(
				hwnd,
				GWL_EXSTYLE,
				style | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
			);
		}
	}
}

#[cfg(not(windows))]
fn platform_window(_window: &Window) {}

impl PopupHost for WinitPopups {
	fn open(
		&mut self,
		event_loop: Option<&ActiveEventLoop>,
		spec: &PopupSpec,
		_parent: Option<Rect>,
		look: &PopupLook,
	) -> Result<Rect, String> {
		let event_loop = event_loop.ok_or("no event loop to make a window with")?;
		let scale = look.scale;
		let placed = spec.resolve(self.bounds(scale));
		let inner = self
			.parent
			.inner_position()
			.map_err(|error| error.to_string())?;
		let screen = PhysicalPosition::new(
			inner.x + (placed.x0 * scale).round() as i32,
			inner.y + (placed.y0 * scale).round() as i32,
		);
		let (width, height) =
			surface_size(Rect::new(0.0, 0.0, spec.size.width, spec.size.height), 0);
		let attributes = platform_attributes(
			Window::default_attributes()
				.with_title("")
				.with_decorations(false)
				.with_resizable(false)
				.with_visible(false)
				.with_active(false)
				.with_window_level(WindowLevel::AlwaysOnTop)
				.with_position(screen)
				.with_inner_size(LogicalSize::new(f64::from(width), f64::from(height))),
		);
		let window = Arc::new(
			event_loop
				.create_window(attributes)
				.map_err(|error| error.to_string())?,
		);
		platform_window(&window);
		window.set_visible(true);
		let paint = self.paint_for(&window, look)?;
		self.popups.push(Popup {
			key: spec.key,
			window,
			origin: (placed.x0, placed.y0),
			paint,
		});
		Ok(Rect::new(
			placed.x0,
			placed.y0,
			placed.x0 + spec.size.width,
			placed.y0 + spec.size.height,
		))
	}

	fn present(&mut self, frame: &PopupFrame, look: &PopupLook) -> Result<bool, String> {
		let index = self.find(frame.spec.key).ok_or("the popup is not open")?;
		let target = self.composer.compose(frame, look.scale, 0, look.ground);
		let popup = &mut self.popups[index];
		match &mut popup.paint {
			Paint::Cpu { backend, frames } => {
				backend
					.render(&self.composer.scratch, target)
					.map_err(|error| error.to_string())?;
				let drawn = backend.read_frame().map_err(|error| error.to_string())?;
				frames.present(&drawn).map_err(|error| error.to_string())?;
			}
			#[cfg(feature = "gpu")]
			Paint::Gpu(gpu) => {
				gpu.render(&self.composer.scratch, target)
					.map_err(|error| error.to_string())?;
				for _ in 0..3 {
					if gpu.present().map_err(|error| error.to_string())? {
						return Ok(true);
					}
				}
				return Ok(false);
			}
		}
		Ok(true)
	}

	fn close(&mut self, key: PopupKey) {
		if let Some(index) = self.find(key) {
			#[cfg_attr(not(feature = "gpu"), allow(unused_variables))]
			let popup = self.popups.remove(index);
			#[cfg(feature = "gpu")]
			if let Paint::Gpu(mut gpu) = popup.paint {
				gpu.detach_window();
				self.gpu_pool.push(gpu);
			}
			if self.at.is_some_and(|(at, _)| at == key) {
				self.at = None;
			}
		}
	}

	fn window_event(&mut self, id: WindowId, event: &WindowEvent) -> Option<Vec<PopupInput>> {
		let index = self.find_window(id)?;
		let popup = &self.popups[index];
		let (key, origin) = (popup.key, popup.origin);
		let scale = popup.window.scale_factor();
		let to_window = |at: (f64, f64)| Point::new(origin.0 + at.0, origin.1 + at.1);
		let mut inputs = Vec::new();
		match event {
			WindowEvent::CursorMoved { position, .. } => {
				let at = (position.x / scale, position.y / scale);
				self.at = Some((key, at));
				inputs.push(PopupInput::Pointer {
					key,
					what: PopupPointer::Moved,
					pos: to_window(at),
				});
			}
			WindowEvent::CursorLeft { .. } => {
				let at = self.at.map_or((0.0, 0.0), |(_, at)| at);
				self.at = None;
				inputs.push(PopupInput::Pointer {
					key,
					what: PopupPointer::Left,
					pos: to_window(at),
				});
			}
			WindowEvent::MouseInput { state, button, .. } => {
				let button = match button {
					MouseButton::Left => lintel_core::event::PointerButton::Primary,
					MouseButton::Right => lintel_core::event::PointerButton::Secondary,
					MouseButton::Middle => lintel_core::event::PointerButton::Middle,
					_ => return Some(inputs),
				};
				let at = self.at.map_or((0.0, 0.0), |(_, at)| at);
				inputs.push(PopupInput::Pointer {
					key,
					what: match state {
						ElementState::Pressed => PopupPointer::Pressed(button),
						ElementState::Released => PopupPointer::Released(button),
					},
					pos: to_window(at),
				});
			}
			_ => {}
		}
		Some(inputs)
	}
}

impl WinitPopups {
	/// What draws into `window`: a GPU backend (kept in a pool when the popup closes) when the window
	/// does, else the CPU.
	fn paint_for(&mut self, window: &Arc<Window>, look: &PopupLook) -> Result<Paint, String> {
		#[cfg(feature = "gpu")]
		if look.gpu {
			let started = match self.gpu_pool.pop() {
				Some(gpu) => Ok(gpu),
				None => lintel_render::gpu::GpuBackend::new(lintel_render::gpu::AdapterPolicy::Any),
			};
			if let Ok(mut gpu) = started {
				let size = window.inner_size();
				if gpu
					.attach_window(Arc::clone(window), size.width, size.height)
					.is_ok()
				{
					return Ok(Paint::Gpu(gpu));
				}
			}
		}
		let _ = look;
		Ok(Paint::Cpu {
			backend: CpuBackend::fast(),
			frames: FramePresenter::new(Arc::clone(window), Arc::clone(window))
				.map_err(|error| error.to_string())?,
		})
	}
}
