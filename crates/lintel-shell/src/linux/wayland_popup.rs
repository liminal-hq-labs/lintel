// Popups on Wayland: xdg_popup surfaces, with a grab, a viewport and a shadow margin (UIK-211).
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Popups on Wayland (UIK-211).
//!
//! Each popup is a `wl_surface` made on the window's own connection, given the `xdg_popup` role
//! with an `xdg_positioner` (the anchor rectangle, which corner of it, which way the popup grows,
//! and the constraint adjustment: slide and flip), and a grab on the seat so that a click outside
//! the app dismisses it. The compositor places it, which a client cannot see the screen to do, and
//! says where it landed in `xdg_popup.configure`; that goes back to the app as a
//! [`PopupInput::Placed`] and the widget lays out from it.
//!
//! - **Margin and scale.** The surface is the content plus a transparent shadow margin
//!   ([`MARGIN`]), whose window geometry is the content, so the compositor places the content and
//!   leaves the shadow out. A `wp_viewport` sets its logical size, so a buffer at 1.25 or 1.5 times
//!   is shown whole.
//! - **Drawing.** On the CPU the frame goes to an ARGB `wl_shm` buffer; on the GPU a wgpu surface
//!   is made over the `wl_surface`. GPU backends are kept when a popup closes, so the next menu
//!   does not start vello again.
//! - **Input.** The window's pointer events reach the popup surface, which winit does not know, so
//!   this module has a `wl_pointer` of its own on its own queue and turns what it sees into
//!   [`PopupInput`]s with window coordinates. The keyboard focus that a grab moves to the popup is
//!   declared to winit (`add_popup_surface`, in the vendored patch), so keys typed over a menu
//!   reach the window's own logic, and moving the focus there and back is not a loss of focus.
//! - **Queue.** There is no thread: winit's loop reads the socket and the events of this queue
//!   wait in it until [`poll`](PopupHost::poll), which the loop calls each time it is about to
//!   wait.

#![allow(unsafe_code)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::os::fd::AsRawFd;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lintel_core::geometry::{Point, Rect};
use lintel_core::popup::{Hook, PopupFrame, PopupKey, PopupKind, PopupPointer, PopupSpec};
use lintel_render::{Backend, CpuBackend};
use raw_window_handle::{
	DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
	RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle, WindowHandle,
};
use wayland_backend::client::{Backend as WlBackend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
	wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool,
	wl_surface,
};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::cursor_shape::v1::client::{
	wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::shell::client::{xdg_popup, xdg_positioner, xdg_surface, xdg_wm_base};
use winit::platform::wayland::WindowExtWayland;
use winit::window::Window;

use super::wayland_surface::ShmBuffer;
use crate::popup::{MARGIN, PopupComposer, PopupHost, PopupInput, PopupLook, surface_size};

/// How long to wait for the compositor to configure a new popup.
const CONFIGURE_WAIT: Duration = Duration::from_millis(400);

/// Linux input event codes for the pointer buttons.
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;

/// What the queue's objects know about one popup.
struct PopupData {
	key: PopupKey,
	parent: Option<Arc<PopupData>>,
	margin: u32,
	/// The content's logical size, as the widget measured it.
	size: (f64, f64),
	state: Mutex<PopupState>,
}

#[derive(Default)]
struct PopupState {
	/// The content's top left, relative to the parent's geometry, from `xdg_popup.configure`.
	rel: (i32, i32),
	configured: bool,
	done: bool,
}

impl PopupData {
	/// The content's top left in window coordinates.
	fn origin(&self) -> (f64, f64) {
		let (x, y) = self.state.lock().map(|state| state.rel).unwrap_or((0, 0));
		let (px, py) = self
			.parent
			.as_ref()
			.map_or((0.0, 0.0), |parent| parent.origin());
		(px + f64::from(x), py + f64::from(y))
	}

	fn rect(&self) -> Rect {
		let (x, y) = self.origin();
		Rect::new(x, y, x + self.size.0, y + self.size.1)
	}
}

/// What the queue's handlers keep.
struct State {
	inputs: Vec<PopupInput>,
	surfaces: HashMap<ObjectId, Arc<PopupData>>,
	/// The serial of the latest button press or key, which a grab asks for.
	serial: u32,
	pointer: Option<wl_pointer::WlPointer>,
	keyboard: Option<wl_keyboard::WlKeyboard>,
	cursor_manager: Option<wp_cursor_shape_manager_v1::WpCursorShapeManagerV1>,
	cursor_device: Option<wp_cursor_shape_device_v1::WpCursorShapeDeviceV1>,
	focus: Option<Arc<PopupData>>,
	/// The pointer's position over the focused popup, surface-local.
	at: (f64, f64),
}

/// One popup surface and what draws it.
struct Popup {
	data: Arc<PopupData>,
	surface: wl_surface::WlSurface,
	xdg_surface: xdg_surface::XdgSurface,
	popup: xdg_popup::XdgPopup,
	viewport: wp_viewport::WpViewport,
	paint: Option<Paint>,
	/// The surface's logical size.
	logical: (u32, u32),
}

// A popup has one of these, and there are never more than a few popups.
#[allow(clippy::large_enum_variant)]
enum Paint {
	Cpu {
		backend: CpuBackend,
		buffers: Vec<ShmBuffer>,
	},
	#[cfg(feature = "gpu")]
	Gpu(lintel_render::gpu::GpuBackend),
}

/// The popups of one window.
pub struct WaylandPopups {
	connection: Connection,
	queue: EventQueue<State>,
	qh: QueueHandle<State>,
	state: State,
	compositor: wl_compositor::WlCompositor,
	shm: wl_shm::WlShm,
	wm_base: xdg_wm_base::XdgWmBase,
	viewporter: wp_viewporter::WpViewporter,
	seat: wl_seat::WlSeat,
	parent: xdg_surface::XdgSurface,
	#[cfg_attr(not(feature = "gpu"), allow(dead_code))]
	display: NonNull<c_void>,
	popups: Vec<Popup>,
	composer: PopupComposer,
	/// GPU backends of popups that have closed, kept so the next one starts at once.
	#[cfg(feature = "gpu")]
	gpu_pool: Vec<lintel_render::gpu::GpuBackend>,
	/// Last, so the window, and with it the display the connection borrows, outlives everything
	/// above (fields drop in order).
	window: Arc<Window>,
}

impl WaylandPopups {
	/// Popups for `window`, or `None` when it is not a Wayland window or the compositor lacks
	/// `xdg_wm_base`, `wp_viewporter` or a seat.
	pub fn new(window: &Arc<Window>) -> Option<WaylandPopups> {
		let RawDisplayHandle::Wayland(display) = window.display_handle().ok()?.as_raw() else {
			return None;
		};
		// SAFETY: the display pointer is the window's own, valid while `window` lives, which this keeps.
		let backend = unsafe { WlBackend::from_foreign_display(display.display.as_ptr().cast()) };
		let connection = Connection::from_backend(backend);
		let (globals, mut queue) = registry_queue_init::<State>(&connection).ok()?;
		let qh = queue.handle();
		let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 1..=4, ()).ok()?;
		let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ()).ok()?;
		let wm_base: xdg_wm_base::XdgWmBase = globals.bind(&qh, 1..=4, ()).ok()?;
		let viewporter: wp_viewporter::WpViewporter = globals.bind(&qh, 1..=1, ()).ok()?;
		let seat: wl_seat::WlSeat = globals.bind(&qh, 1..=5, ()).ok()?;
		let cursor_manager = globals.bind(&qh, 1..=1, ()).ok();
		let xdg = window.xdg_surface()?;
		// SAFETY: the window's live `xdg_surface`.
		let id = unsafe {
			ObjectId::from_ptr(xdg_surface::XdgSurface::interface(), xdg.as_ptr().cast())
		}
		.ok()?;
		let parent = xdg_surface::XdgSurface::from_id(&connection, id).ok()?;
		let mut state = State {
			inputs: Vec::new(),
			surfaces: HashMap::new(),
			serial: 0,
			pointer: None,
			keyboard: None,
			cursor_manager,
			cursor_device: None,
			focus: None,
			at: (0.0, 0.0),
		};
		// The seat's capabilities, then the pointer and keyboard they bring.
		queue.roundtrip(&mut state).ok()?;
		queue.roundtrip(&mut state).ok()?;
		Some(WaylandPopups {
			window: Arc::clone(window),
			connection,
			queue,
			qh,
			state,
			compositor,
			shm,
			wm_base,
			viewporter,
			seat,
			parent,
			display: display.display,
			popups: Vec::new(),
			composer: PopupComposer::default(),
			#[cfg(feature = "gpu")]
			gpu_pool: Vec::new(),
		})
	}

	fn find(&self, key: PopupKey) -> Option<usize> {
		self.popups.iter().position(|popup| popup.data.key == key)
	}

	fn paint_for(&mut self, surface: &wl_surface::WlSurface, look: &PopupLook) -> Paint {
		#[cfg(feature = "gpu")]
		if look.gpu {
			let started = match self.gpu_pool.pop() {
				Some(gpu) => Ok(gpu),
				None => lintel_render::gpu::GpuBackend::new(lintel_render::gpu::AdapterPolicy::Any),
			};
			match started {
				Ok(mut gpu) => {
					let handle = Arc::new(RawSurface {
						display: self.display,
						surface: NonNull::new(surface.id().as_ptr().cast())
							.expect("a live surface has a pointer"),
					});
					match gpu.attach_window(handle, 1, 1) {
						Ok(()) => return Paint::Gpu(gpu),
						Err(error) => {
							if crate::app::logging() {
								eprintln!("shell: popup GPU surface: {error}; drawing on the CPU");
							}
						}
					}
				}
				Err(error) => {
					if crate::app::logging() {
						eprintln!("shell: popup GPU backend: {error}; drawing on the CPU");
					}
				}
			}
		}
		#[cfg(not(feature = "gpu"))]
		let _ = (surface, look);
		Paint::Cpu {
			backend: CpuBackend::fast(),
			buffers: Vec::new(),
		}
	}

	fn destroy(&mut self, index: usize) {
		let mut popup = self.popups.remove(index);
		#[cfg(feature = "gpu")]
		if let Some(Paint::Gpu(mut gpu)) = popup.paint.take() {
			// The surface goes before the `wl_surface` it was made over.
			gpu.detach_window();
			self.gpu_pool.push(gpu);
		}
		popup.paint = None;
		if let Some(pointer) = NonNull::new(popup.surface.id().as_ptr().cast::<c_void>()) {
			self.window.remove_popup_surface(pointer);
		}
		self.state.surfaces.remove(&popup.surface.id());
		if self
			.state
			.focus
			.as_ref()
			.is_some_and(|focus| Arc::ptr_eq(focus, &popup.data))
		{
			self.state.focus = None;
		}
		popup.popup.destroy();
		popup.xdg_surface.destroy();
		popup.viewport.destroy();
		popup.surface.destroy();
		let _ = self.connection.flush();
	}
}

fn anchor_of(hook: Hook) -> xdg_positioner::Anchor {
	use xdg_positioner::Anchor;
	match hook {
		Hook::Centre => Anchor::None,
		Hook::Top => Anchor::Top,
		Hook::Bottom => Anchor::Bottom,
		Hook::Left => Anchor::Left,
		Hook::Right => Anchor::Right,
		Hook::TopLeft => Anchor::TopLeft,
		Hook::BottomLeft => Anchor::BottomLeft,
		Hook::TopRight => Anchor::TopRight,
		Hook::BottomRight => Anchor::BottomRight,
	}
}

fn gravity_of(hook: Hook) -> xdg_positioner::Gravity {
	use xdg_positioner::Gravity;
	match hook {
		Hook::Centre => Gravity::None,
		Hook::Top => Gravity::Top,
		Hook::Bottom => Gravity::Bottom,
		Hook::Left => Gravity::Left,
		Hook::Right => Gravity::Right,
		Hook::TopLeft => Gravity::TopLeft,
		Hook::BottomLeft => Gravity::BottomLeft,
		Hook::TopRight => Gravity::TopRight,
		Hook::BottomRight => Gravity::BottomRight,
	}
}

/// `xdg_positioner`'s constraint adjustment bits.
fn adjustment_of(adjust: lintel_core::popup::Adjust) -> xdg_positioner::ConstraintAdjustment {
	use xdg_positioner::ConstraintAdjustment as Bits;
	let mut bits = Bits::None;
	if adjust.slide_x {
		bits |= Bits::SlideX;
	}
	if adjust.slide_y {
		bits |= Bits::SlideY;
	}
	if adjust.flip_x {
		bits |= Bits::FlipX;
	}
	if adjust.flip_y {
		bits |= Bits::FlipY;
	}
	bits
}

impl PopupHost for WaylandPopups {
	fn open(
		&mut self,
		_event_loop: Option<&winit::event_loop::ActiveEventLoop>,
		spec: &PopupSpec,
		parent: Option<Rect>,
		look: &PopupLook,
	) -> Result<Rect, String> {
		let parent_popup = match spec.parent {
			Some(key) => Some(self.find(key).ok_or("the parent popup is not open")?),
			None => None,
		};
		let origin = parent.map_or((0.0, 0.0), |rect| (rect.x0, rect.y0));
		let content_width = spec.size.width.ceil() as i32;
		let content_height = spec.size.height.ceil() as i32;
		let (width, height) = surface_size(
			Rect::new(0.0, 0.0, spec.size.width, spec.size.height),
			MARGIN,
		);
		let data = Arc::new(PopupData {
			key: spec.key,
			parent: parent_popup.map(|index| Arc::clone(&self.popups[index].data)),
			margin: MARGIN,
			size: (spec.size.width, spec.size.height),
			state: Mutex::new(PopupState::default()),
		});
		let surface = self.compositor.create_surface(&self.qh, ());
		let xdg = self
			.wm_base
			.get_xdg_surface(&surface, &self.qh, Arc::clone(&data));
		let positioner = self.wm_base.create_positioner(&self.qh, ());
		positioner.set_size(content_width.max(1), content_height.max(1));
		// The anchor is in the parent's geometry: the window's frame, or the parent popup's content.
		let anchor = spec.anchor;
		positioner.set_anchor_rect(
			(anchor.x0 - origin.0).round() as i32,
			(anchor.y0 - origin.1).round() as i32,
			// A positive size is required, so a point is a pixel.
			anchor.width().round().max(1.0) as i32,
			anchor.height().round().max(1.0) as i32,
		);
		positioner.set_anchor(anchor_of(spec.hook));
		positioner.set_gravity(gravity_of(spec.gravity));
		positioner.set_constraint_adjustment(adjustment_of(spec.adjust));
		let parent_surface = match parent_popup {
			Some(index) => &self.popups[index].xdg_surface,
			None => &self.parent,
		};
		let popup = xdg.get_popup(
			Some(parent_surface),
			&positioner,
			&self.qh,
			Arc::clone(&data),
		);
		positioner.destroy();
		xdg.set_window_geometry(
			MARGIN as i32,
			MARGIN as i32,
			content_width.max(1),
			content_height.max(1),
		);
		let viewport = self.viewporter.get_viewport(&surface, &self.qh, ());
		viewport.set_destination(width as i32, height as i32);
		if let Some(pointer) = NonNull::new(surface.id().as_ptr().cast::<c_void>()) {
			// Before the grab moves the keyboard focus, so winit does not count it as lost.
			self.window.add_popup_surface(pointer);
		}
		if crate::app::logging() {
			eprintln!("shell: popup grab serial {}", self.state.serial);
		}
		if spec.kind != PopupKind::Tooltip && self.state.serial != 0 {
			popup.grab(&self.seat, self.state.serial);
		}
		self.state.surfaces.insert(surface.id(), Arc::clone(&data));
		surface.commit();
		let _ = self.connection.flush();
		let _ = look;
		// Wait for the compositor to place and configure it (a round trip, normally under a
		// millisecond), reading the socket ourselves.
		let started = Instant::now();
		loop {
			let _ = self.queue.dispatch_pending(&mut self.state);
			let state = data.state.lock().map_err(|_| "poisoned")?;
			if state.done {
				drop(state);
				self.popups.push(Popup {
					data,
					surface,
					xdg_surface: xdg,
					popup,
					viewport,
					paint: None,
					logical: (width, height),
				});
				let last = self.popups.len() - 1;
				self.destroy(last);
				return Err("the compositor dismissed the popup at once".into());
			}
			if state.configured {
				break;
			}
			drop(state);
			if started.elapsed() > CONFIGURE_WAIT {
				self.popups.push(Popup {
					data,
					surface,
					xdg_surface: xdg,
					popup,
					viewport,
					paint: None,
					logical: (width, height),
				});
				let last = self.popups.len() - 1;
				self.destroy(last);
				return Err("the compositor did not configure the popup".into());
			}
			self.connection.flush().map_err(|error| error.to_string())?;
			if let Some(guard) = self.connection.prepare_read() {
				let mut poll = libc::pollfd {
					fd: guard.connection_fd().as_raw_fd(),
					events: libc::POLLIN,
					revents: 0,
				};
				// SAFETY: one valid pollfd, a short timeout.
				let ready = unsafe { libc::poll(&mut poll, 1, 20) };
				if ready > 0 {
					let _ = guard.read();
				}
			}
		}
		let rect = data.rect();
		let mut popup = Popup {
			data,
			surface,
			xdg_surface: xdg,
			popup,
			viewport,
			paint: None,
			logical: (width, height),
		};
		let started = Instant::now();
		popup.paint = Some(self.paint_for(&popup.surface, look));
		if crate::app::logging() {
			#[cfg(feature = "gpu")]
			let drawn_on = match popup.paint {
				Some(Paint::Gpu(_)) => "the GPU",
				_ => "the CPU",
			};
			#[cfg(not(feature = "gpu"))]
			let drawn_on = "the CPU";
			eprintln!(
				"shell: popup {} draws on {drawn_on} (ready in {} ms)",
				spec.key.slot,
				started.elapsed().as_millis()
			);
		}
		self.popups.push(popup);
		Ok(rect)
	}

	fn present(&mut self, frame: &PopupFrame, look: &PopupLook) -> Result<bool, String> {
		let index = self.find(frame.spec.key).ok_or("the popup is not open")?;
		let target = self
			.composer
			.compose(frame, look.scale, MARGIN, look.ground);
		let popup = &mut self.popups[index];
		let Some(paint) = popup.paint.as_mut() else {
			return Err("the popup has nothing to draw with".into());
		};
		match paint {
			#[cfg(feature = "gpu")]
			Paint::Gpu(gpu) => {
				gpu.render(&self.composer.scratch, target)
					.map_err(|error| error.to_string())?;
				let mut shown = false;
				for _ in 0..3 {
					if gpu.present().map_err(|error| error.to_string())? {
						shown = true;
						break;
					}
				}
				if !shown {
					return Ok(false);
				}
			}
			Paint::Cpu { backend, buffers } => {
				backend
					.render(&self.composer.scratch, target)
					.map_err(|error| error.to_string())?;
				let drawn = backend.read_frame().map_err(|error| error.to_string())?;
				let (w, h) = (drawn.width as i32, drawn.height as i32);
				if let Some(dir) = std::env::var_os("LINTEL_POPUP_DUMP") {
					// A debugging aid: the popup's premultiplied pixels, `w` by `h` RGBA.
					let bytes = drawn.rgba.clone();
					let path = std::path::Path::new(&dir)
						.join(format!("popup-{}-{w}x{h}.rgba", frame.spec.key.slot));
					let _ = std::fs::write(path, bytes);
				}
				let _ = self.queue.dispatch_pending(&mut self.state);
				buffers.retain(|buffer| {
					!(buffer.released.load(Ordering::SeqCst)
						&& (buffer.width, buffer.height) != (w, h))
				});
				let slot = match buffers
					.iter()
					.position(|buffer| buffer.released.load(Ordering::SeqCst))
				{
					Some(slot) => slot,
					None if buffers.len() < 4 => {
						buffers.push(
							ShmBuffer::new(&self.shm, &self.qh, w, h)
								.ok_or("cannot make a shared-memory buffer")?,
						);
						buffers.len() - 1
					}
					None => return Err("the compositor holds every buffer".into()),
				};
				let buffer = &mut buffers[slot];
				for (out, pixel) in buffer
					.pixels()
					.as_chunks_mut::<4>()
					.0
					.iter_mut()
					.zip(drawn.rgba.as_chunks::<4>().0)
				{
					*out = [pixel[2], pixel[1], pixel[0], pixel[3]];
				}
				buffer.released.store(false, Ordering::SeqCst);
				let (cw, ch) = (
					popup.data.size.0.ceil().max(1.0) as i32,
					popup.data.size.1.ceil().max(1.0) as i32,
				);
				popup
					.xdg_surface
					.set_window_geometry(MARGIN as i32, MARGIN as i32, cw, ch);
				popup.surface.attach(Some(&buffer.buffer), 0, 0);
				popup.surface.damage_buffer(0, 0, w, h);
				popup.surface.commit();
			}
		}
		let _ = popup.logical;
		let _ = self.connection.flush();
		Ok(true)
	}

	fn close(&mut self, key: PopupKey) {
		if let Some(index) = self.find(key) {
			self.destroy(index);
		}
	}

	fn poll(&mut self) -> Vec<PopupInput> {
		let _ = self.connection.flush();
		if let Some(guard) = self.connection.prepare_read() {
			// Whatever the socket holds for this queue is read now, and for winit's queues too.
			let mut poll = libc::pollfd {
				fd: guard.connection_fd().as_raw_fd(),
				events: libc::POLLIN,
				revents: 0,
			};
			// SAFETY: one valid pollfd and no wait.
			let ready = unsafe { libc::poll(&mut poll, 1, 0) };
			if ready > 0 {
				let _ = guard.read();
			}
		}
		let _ = self.queue.dispatch_pending(&mut self.state);
		if crate::app::logging() {
			for input in &self.state.inputs {
				if !matches!(
					input,
					PopupInput::Pointer {
						what: PopupPointer::Moved,
						..
					}
				) {
					eprintln!("shell: popup input {input:?}");
				}
			}
		}
		std::mem::take(&mut self.state.inputs)
	}
}

impl Drop for WaylandPopups {
	fn drop(&mut self) {
		while !self.popups.is_empty() {
			self.destroy(self.popups.len() - 1);
		}
		#[cfg(feature = "gpu")]
		self.gpu_pool.clear();
	}
}

/// A `wl_surface` as a window for wgpu.
#[cfg_attr(not(feature = "gpu"), allow(dead_code))]
struct RawSurface {
	display: NonNull<c_void>,
	surface: NonNull<c_void>,
}

// SAFETY: the pointers name Wayland objects that are valid while the popup lives, and wgpu only
// reads them to make a surface.
unsafe impl Send for RawSurface {}
// SAFETY: as above.
unsafe impl Sync for RawSurface {}

impl HasWindowHandle for RawSurface {
	fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
		let raw = RawWindowHandle::Wayland(WaylandWindowHandle::new(self.surface));
		// SAFETY: the surface outlives the handle (see `Popup`: the GPU backend lets go of it first).
		Ok(unsafe { WindowHandle::borrow_raw(raw) })
	}
}

impl HasDisplayHandle for RawSurface {
	fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
		let raw = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(self.display));
		// SAFETY: the display outlives the popups, which the window keeps alive.
		Ok(unsafe { DisplayHandle::borrow_raw(raw) })
	}
}

// --- The queue's handlers ---------------------------------------------------------------

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
	fn event(
		_: &mut State,
		_: &wl_registry::WlRegistry,
		_: wl_registry::Event,
		_: &GlobalListContents,
		_: &Connection,
		_: &QueueHandle<State>,
	) {
	}
}

macro_rules! ignore_events {
	($($proxy:ty),*) => {$(
		impl Dispatch<$proxy, ()> for State {
			fn event(
				_: &mut State,
				_: &$proxy,
				_: <$proxy as Proxy>::Event,
				_: &(),
				_: &Connection,
				_: &QueueHandle<State>,
			) {
			}
		}
	)*};
}

ignore_events!(
	wl_compositor::WlCompositor,
	wl_shm::WlShm,
	wl_shm_pool::WlShmPool,
	wl_surface::WlSurface,
	xdg_positioner::XdgPositioner,
	wp_viewporter::WpViewporter,
	wp_viewport::WpViewport,
	wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
	wp_cursor_shape_device_v1::WpCursorShapeDeviceV1
);

impl Dispatch<wl_buffer::WlBuffer, Arc<AtomicBool>> for State {
	fn event(
		_: &mut State,
		_: &wl_buffer::WlBuffer,
		event: wl_buffer::Event,
		released: &Arc<AtomicBool>,
		_: &Connection,
		_: &QueueHandle<State>,
	) {
		if let wl_buffer::Event::Release = event {
			released.store(true, Ordering::SeqCst);
		}
	}
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
	fn event(
		_: &mut State,
		wm_base: &xdg_wm_base::XdgWmBase,
		event: xdg_wm_base::Event,
		_: &(),
		_: &Connection,
		_: &QueueHandle<State>,
	) {
		if let xdg_wm_base::Event::Ping { serial } = event {
			wm_base.pong(serial);
		}
	}
}

impl Dispatch<xdg_surface::XdgSurface, Arc<PopupData>> for State {
	fn event(
		_: &mut State,
		surface: &xdg_surface::XdgSurface,
		event: xdg_surface::Event,
		data: &Arc<PopupData>,
		_: &Connection,
		_: &QueueHandle<State>,
	) {
		if let xdg_surface::Event::Configure { serial } = event {
			surface.ack_configure(serial);
			if let Ok(mut state) = data.state.lock() {
				state.configured = true;
			}
		}
	}
}

impl Dispatch<xdg_popup::XdgPopup, Arc<PopupData>> for State {
	fn event(
		state: &mut State,
		_: &xdg_popup::XdgPopup,
		event: xdg_popup::Event,
		data: &Arc<PopupData>,
		_: &Connection,
		_: &QueueHandle<State>,
	) {
		match event {
			xdg_popup::Event::Configure { x, y, .. } => {
				let moved = data.state.lock().is_ok_and(|mut inner| {
					let changed = inner.rel != (x, y) && inner.configured;
					inner.rel = (x, y);
					changed
				});
				if moved {
					state.inputs.push(PopupInput::Placed {
						key: data.key,
						rect: data.rect(),
					});
				}
			}
			xdg_popup::Event::PopupDone => {
				if let Ok(mut inner) = data.state.lock() {
					inner.done = true;
				}
				state.inputs.push(PopupInput::Done { key: data.key });
			}
			_ => {}
		}
	}
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
	fn event(
		state: &mut State,
		seat: &wl_seat::WlSeat,
		event: wl_seat::Event,
		_: &(),
		_: &Connection,
		qh: &QueueHandle<State>,
	) {
		let wl_seat::Event::Capabilities {
			capabilities: WEnum::Value(capabilities),
		} = event
		else {
			return;
		};
		if capabilities.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
			let pointer = seat.get_pointer(qh, ());
			if let Some(manager) = &state.cursor_manager {
				state.cursor_device = Some(manager.get_pointer(&pointer, qh, ()));
			}
			state.pointer = Some(pointer);
		}
		if capabilities.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
			state.keyboard = Some(seat.get_keyboard(qh, ()));
		}
	}
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
	fn event(
		state: &mut State,
		_: &wl_keyboard::WlKeyboard,
		event: wl_keyboard::Event,
		_: &(),
		_: &Connection,
		_: &QueueHandle<State>,
	) {
		if let wl_keyboard::Event::Key { serial, .. } = event {
			state.serial = serial;
		}
	}
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
	fn event(
		state: &mut State,
		_: &wl_pointer::WlPointer,
		event: wl_pointer::Event,
		_: &(),
		_: &Connection,
		_: &QueueHandle<State>,
	) {
		let window_pos = |popup: &PopupData, at: (f64, f64)| {
			let (x, y) = popup.origin();
			Point::new(
				x + at.0 - f64::from(popup.margin),
				y + at.1 - f64::from(popup.margin),
			)
		};
		match event {
			wl_pointer::Event::Enter {
				serial,
				surface,
				surface_x,
				surface_y,
			} => {
				state.at = (surface_x, surface_y);
				state.focus = state.surfaces.get(&surface.id()).cloned();
				if let Some(popup) = state.focus.clone() {
					if let Some(device) = &state.cursor_device {
						device.set_shape(serial, wp_cursor_shape_device_v1::Shape::Default);
					}
					state.inputs.push(PopupInput::Pointer {
						key: popup.key,
						what: PopupPointer::Moved,
						pos: window_pos(&popup, state.at),
					});
				}
			}
			wl_pointer::Event::Leave { surface, .. } => {
				if let Some(popup) = state.surfaces.get(&surface.id()).cloned() {
					state.inputs.push(PopupInput::Pointer {
						key: popup.key,
						what: PopupPointer::Left,
						pos: window_pos(&popup, state.at),
					});
				}
				state.focus = None;
			}
			wl_pointer::Event::Motion {
				surface_x,
				surface_y,
				..
			} => {
				state.at = (surface_x, surface_y);
				if let Some(popup) = state.focus.clone() {
					state.inputs.push(PopupInput::Pointer {
						key: popup.key,
						what: PopupPointer::Moved,
						pos: window_pos(&popup, state.at),
					});
				}
			}
			wl_pointer::Event::Button {
				serial,
				button,
				state: WEnum::Value(pressed),
				..
			} => {
				// Whichever surface it is over, this is the serial a grab will ask for.
				if pressed == wl_pointer::ButtonState::Pressed {
					state.serial = serial;
				}
				let Some(popup) = state.focus.clone() else {
					return;
				};
				let button = match button {
					BTN_LEFT => lintel_core::event::PointerButton::Primary,
					BTN_RIGHT => lintel_core::event::PointerButton::Secondary,
					BTN_MIDDLE => lintel_core::event::PointerButton::Middle,
					_ => return,
				};
				state.inputs.push(PopupInput::Pointer {
					key: popup.key,
					what: if pressed == wl_pointer::ButtonState::Pressed {
						PopupPointer::Pressed(button)
					} else {
						PopupPointer::Released(button)
					},
					pos: window_pos(&popup, state.at),
				});
			}
			_ => {}
		}
	}
}
