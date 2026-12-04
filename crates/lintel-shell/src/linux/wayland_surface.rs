// A window's own Wayland surface: opaque and input regions, and ARGB buffers for the CPU backend.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! What winit and softbuffer cannot do for a window with a shadow (UIK-202).
//!
//! The window's `wl_surface` comes from `raw-window-handle`; this module makes a second proxy for
//! it on the window's own connection (the way softbuffer does), on a queue of its own. Two jobs:
//!
//! - **Regions.** `wl_surface.set_opaque_region` over the window's body, so the compositor can skip
//!   blending it, and `set_input_region` over the frame and a few pixels around it for resizing, so
//!   a click in the rest of the shadow reaches the window behind. Both are applied at the next
//!   commit, whoever makes it (the GPU's swap chain, or this module's own buffer).
//! - **ARGB buffers.** softbuffer 0.4.8 presents a Wayland surface as `XRGB`, with no alpha. The CPU
//!   backend's frame is premultiplied RGBA, which is `ARGB8888` once packed, so the CPU path on
//!   Wayland puts it in a `wl_shm` buffer of its own.

#![allow(unsafe_code)]

use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
	wl_buffer, wl_compositor, wl_region, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use winit::window::Window;

/// A rectangle in surface-local logical pixels: x, y, width, height.
pub type Region = (i32, i32, i32, i32);

/// The most buffers kept in flight before a frame is skipped.
const MAX_BUFFERS: usize = 6;

struct State;

/// One `wl_shm` buffer.
pub(super) struct ShmBuffer {
	pool: wl_shm_pool::WlShmPool,
	pub(super) buffer: wl_buffer::WlBuffer,
	map: *mut u8,
	len: usize,
	pub(super) width: i32,
	pub(super) height: i32,
	pub(super) released: Arc<AtomicBool>,
}

impl ShmBuffer {
	pub(super) fn new<D>(
		shm: &wl_shm::WlShm,
		qh: &QueueHandle<D>,
		width: i32,
		height: i32,
	) -> Option<Self>
	where
		D: Dispatch<wl_shm_pool::WlShmPool, ()>
			+ Dispatch<wl_buffer::WlBuffer, Arc<AtomicBool>>
			+ 'static,
	{
		let len = (width as usize)
			.checked_mul(height as usize)?
			.checked_mul(4)?;
		// SAFETY: plain system calls with checked results; the memfd is owned and closed below.
		let (fd, map) = unsafe {
			let raw = libc::memfd_create(c"lintel-shm".as_ptr(), libc::MFD_CLOEXEC);
			if raw < 0 {
				return None;
			}
			let fd = OwnedFd::from_raw_fd(raw);
			if libc::ftruncate(raw, len as libc::off_t) != 0 {
				return None;
			}
			let map = libc::mmap(
				std::ptr::null_mut(),
				len,
				libc::PROT_READ | libc::PROT_WRITE,
				libc::MAP_SHARED,
				raw,
				0,
			);
			if map == libc::MAP_FAILED {
				return None;
			}
			(fd, map.cast::<u8>())
		};
		let pool = shm.create_pool(fd.as_fd(), len as i32, qh, ());
		let released = Arc::new(AtomicBool::new(true));
		let buffer = pool.create_buffer(
			0,
			width,
			height,
			width * 4,
			wl_shm::Format::Argb8888,
			qh,
			Arc::clone(&released),
		);
		Some(ShmBuffer {
			pool,
			buffer,
			map,
			len,
			width,
			height,
			released,
		})
	}

	pub(super) fn pixels(&mut self) -> &mut [u8] {
		// SAFETY: `map` is a live mapping of `len` bytes owned by this buffer until it drops.
		unsafe { std::slice::from_raw_parts_mut(self.map, self.len) }
	}
}

impl Drop for ShmBuffer {
	fn drop(&mut self) {
		self.buffer.destroy();
		self.pool.destroy();
		// SAFETY: unmaps the mapping made in `new`, once.
		unsafe {
			libc::munmap(self.map.cast(), self.len);
		}
	}
}

/// A window's `wl_surface` on the window's connection.
pub struct WaylandSurface {
	connection: Connection,
	queue: EventQueue<State>,
	qh: QueueHandle<State>,
	surface: wl_surface::WlSurface,
	compositor: wl_compositor::WlCompositor,
	shm: wl_shm::WlShm,
	buffers: Vec<ShmBuffer>,
	/// Keeps the window, and so the display, alive until this has gone (fields drop in order).
	_window: Arc<Window>,
}

impl WaylandSurface {
	/// The surface of `window`, or `None` when it is not a Wayland window or the compositor lacks
	/// `wl_shm` or `wl_compositor`.
	pub fn new(window: &Arc<Window>) -> Option<WaylandSurface> {
		let RawDisplayHandle::Wayland(display) = window.display_handle().ok()?.as_raw() else {
			return None;
		};
		let RawWindowHandle::Wayland(handle) = window.window_handle().ok()?.as_raw() else {
			return None;
		};
		// SAFETY: both pointers are the window's own, valid while `window` lives, which this keeps.
		let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
		let connection = Connection::from_backend(backend);
		let (globals, queue) = registry_queue_init::<State>(&connection).ok()?;
		let qh = queue.handle();
		let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 1..=1, ()).ok()?;
		let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ()).ok()?;
		// SAFETY: `surface` is the window's live `wl_surface`.
		let id = unsafe {
			ObjectId::from_ptr(
				wl_surface::WlSurface::interface(),
				handle.surface.as_ptr().cast(),
			)
		}
		.ok()?;
		let surface = wl_surface::WlSurface::from_id(&connection, id).ok()?;
		Some(WaylandSurface {
			connection,
			queue,
			qh,
			surface,
			compositor,
			shm,
			buffers: Vec::new(),
			_window: Arc::clone(window),
		})
	}

	/// Sets what the compositor may treat as opaque (`None` for nothing: the whole window blends)
	/// and where the window takes input (`None` for everywhere). Applied at the next commit.
	pub fn set_regions(&self, opaque: &[Region], input: Option<Region>) {
		let region = |rects: &[Region]| {
			let region = self.compositor.create_region(&self.qh, ());
			for &(x, y, width, height) in rects {
				region.add(x, y, width, height);
			}
			region
		};
		let opaque_region = region(opaque);
		self.surface.set_opaque_region(Some(&opaque_region));
		opaque_region.destroy();
		match input {
			Some(rect) => {
				let input_region = region(&[rect]);
				self.surface.set_input_region(Some(&input_region));
				input_region.destroy();
			}
			None => self.surface.set_input_region(None),
		}
		let _ = self.connection.flush();
	}

	/// Shows `rgba` (premultiplied, `width` by `height`) as an `ARGB8888` buffer and commits. A frame
	/// is skipped, with an error, when the compositor holds every buffer.
	pub fn present(&mut self, rgba: &[u8], width: u32, height: u32) -> Result<(), String> {
		let (Ok(w), Ok(h)) = (i32::try_from(width), i32::try_from(height)) else {
			return Err("the window is too large for a shared-memory buffer".into());
		};
		if rgba.len() < width as usize * height as usize * 4 {
			return Err("the frame is smaller than its size".into());
		}
		let _ = self.queue.dispatch_pending(&mut State);
		// Buffers of another size are dropped once the compositor has let go of them.
		self.buffers.retain(|buffer| {
			!(buffer.released.load(Ordering::SeqCst) && (buffer.width, buffer.height) != (w, h))
		});
		let index = match self
			.buffers
			.iter()
			.position(|buffer| buffer.released.load(Ordering::SeqCst))
		{
			Some(index) => index,
			None if self.buffers.len() < MAX_BUFFERS => {
				let buffer = ShmBuffer::new(&self.shm, &self.qh, w, h)
					.ok_or("cannot make a shared-memory buffer")?;
				self.buffers.push(buffer);
				self.buffers.len() - 1
			}
			None => return Err("the compositor holds every buffer".into()),
		};
		let buffer = &mut self.buffers[index];
		// Premultiplied RGBA bytes to ARGB8888, which is B, G, R, A in memory.
		for (out, pixel) in buffer
			.pixels()
			.as_chunks_mut::<4>()
			.0
			.iter_mut()
			.zip(rgba.as_chunks::<4>().0)
		{
			*out = [pixel[2], pixel[1], pixel[0], pixel[3]];
		}
		buffer.released.store(false, Ordering::SeqCst);
		self.surface.attach(Some(&buffer.buffer), 0, 0);
		self.surface.damage_buffer(0, 0, w, h);
		self.surface.commit();
		let _ = self.connection.flush();
		Ok(())
	}
}

impl Drop for WaylandSurface {
	fn drop(&mut self) {
		self.buffers.clear();
		let _ = self.connection.flush();
	}
}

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
	wl_region::WlRegion,
	wl_surface::WlSurface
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
