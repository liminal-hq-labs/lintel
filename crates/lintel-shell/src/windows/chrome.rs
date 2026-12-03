// The window subclass: caption hit testing, snap layouts, resize edges and change notification.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The window subclass that gives an undecorated winit window Windows' own caption behaviour.
//!
//! The window is winit's: no decorations, with `WS_CAPTION`, `WS_SIZEBOX` and the maximise and
//! minimise styles kept so the system still draws the shadow, rounds the corners (Windows 11) and
//! offers Aero snap and Win+arrow. This module adds what winit cannot:
//!
//! - `WM_NCHITTEST` answers from the [`ChromeLayout`]: `HTMAXBUTTON` over the maximise button,
//!   which is what makes Windows 11 show the snap layouts flyout; the system resize codes on the
//!   edges, so the system draws its cursors and runs its sizing loop; and `HTCAPTION` over the
//!   empty title bar, so the system drags, snaps and maximises on a double click.
//! - Non-client mouse messages over the maximise button never reach winit, so they are turned back
//!   into the client-area mouse messages the app already understands. The app's own hover,
//!   pressed and click handling runs unchanged and paints the button.
//! - `WM_SETTINGCHANGE` and the colourisation message re-read the system appearance and tell the
//!   observer when it changed.
//!
//! The subclass keeps its state per window, in an [`Arc`] shared with the [`Chrome`] handle, and
//! releases it when the window is destroyed.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::appearance::{self, WindowsAppearance};
use super::dpi;
use super::ffi;
use super::geometry::{ChromeLayout, Edge, Hit};

const SUBCLASS_ID: usize = 0x4c49_4e54; // "LINT"
/// The timer that watches for the pointer leaving the maximise button while the snap flyout has it.
const LEAVE_TIMER: usize = 0x4c49_4e55;
const LEAVE_POLL_MS: u32 = 50;

/// Why a window could not be subclassed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttachError;

impl core::fmt::Display for AttachError {
	fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
		f.write_str("SetWindowSubclass failed")
	}
}

impl std::error::Error for AttachError {}

/// Which of the styles that keep the system's shadow, rounding and snap a window has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameReport {
	/// The raw `GWL_STYLE` value.
	pub style: u32,
	/// `WS_CAPTION`: with it the system keeps the shadow and the rounded corners.
	pub caption: bool,
	/// `WS_SIZEBOX`: edge resize and Aero snap.
	pub size_box: bool,
	/// `WS_MAXIMIZEBOX`: maximise, snap layouts and Win+Up.
	pub maximise_box: bool,
	/// `WS_MINIMIZEBOX`: minimise.
	pub minimise_box: bool,
	/// `WS_SYSMENU`: the window menu (Alt+Space).
	pub system_menu: bool,
}

impl FrameReport {
	/// Whether every style that keeps the system behaviour is present.
	pub fn complete(&self) -> bool {
		self.caption && self.size_box && self.maximise_box && self.minimise_box && self.system_menu
	}
}

type Observer = Box<dyn FnMut(WindowsAppearance) + Send>;

/// The state a window's subclass shares with its [`Chrome`] handle.
pub(super) struct State {
	pub(super) layout: Mutex<ChromeLayout>,
	/// The pointer is over the maximise button.
	hovering: AtomicBool,
	/// This module's own `WM_MOUSELEAVE` is in the queue, so it is not swallowed.
	synthetic_leave: AtomicBool,
	observer: Mutex<Option<Observer>>,
	last_appearance: Mutex<WindowsAppearance>,
	trace: bool,
}

/// A window's caption behaviour. Keep it for as long as the window lives; dropping it does not
/// undo the subclass, which ends with the window.
pub struct Chrome {
	hwnd: isize,
	state: Arc<State>,
}

impl Chrome {
	/// Subclasses the top-level window `hwnd` (from `raw-window-handle`'s `Win32WindowHandle`) and
	/// sets the DWM corner preference to round. Call it once, on the thread that owns the window,
	/// after the window is created. Set `LINTEL_LOG_STATE` to log the non-client mouse messages.
	pub fn attach(hwnd: isize, layout: ChromeLayout) -> Result<Self, AttachError> {
		let state = Arc::new(State {
			layout: Mutex::new(layout),
			hovering: AtomicBool::new(false),
			synthetic_leave: AtomicBool::new(false),
			observer: Mutex::new(None),
			last_appearance: Mutex::new(appearance::read_full()),
			trace: std::env::var_os("LINTEL_LOG_STATE").is_some(),
		});
		let data = Arc::into_raw(Arc::clone(&state)) as usize;
		// SAFETY: `hwnd` is a window of this thread (the caller's contract); `data` is an owned
		// `Arc` count the subclass releases at `WM_NCDESTROY` or in `detach`.
		let ok = unsafe { ffi::SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, data) };
		if ok == 0 {
			// SAFETY: reclaims the count `into_raw` just leaked, since nothing took it.
			drop(unsafe { Arc::from_raw(data as *const State) });
			return Err(AttachError);
		}
		prefer_round_corners(hwnd);
		Ok(Self { hwnd, state })
	}

	/// The window handle.
	pub fn hwnd(&self) -> isize {
		self.hwnd
	}

	/// Replaces the layout, for a window whose title bar changed (a different control set, or a
	/// right-to-left locale).
	pub fn set_layout(&self, layout: ChromeLayout) {
		if let Ok(mut current) = self.state.layout.lock() {
			*current = layout;
		}
	}

	/// A copy of the current layout.
	pub fn layout(&self) -> ChromeLayout {
		self.state
			.layout
			.lock()
			.map(|l| l.clone())
			.unwrap_or_default()
	}

	/// What the system hit test would answer for a physical client point, for tests and logs.
	pub fn hit_at_client(&self, x: i32, y: i32) -> Hit {
		hit_for_client_point(self.hwnd, &self.state, x, y)
	}

	/// Sets the function called, on the window's thread, when the system's appearance changes. It
	/// is called with the new appearance, never for a message that changed nothing.
	pub fn on_appearance_change(&self, observer: impl FnMut(WindowsAppearance) + Send + 'static) {
		if let Ok(mut slot) = self.state.observer.lock() {
			*slot = Some(Box::new(observer));
		}
	}

	/// Which frame styles the window has now.
	pub fn frame_report(&self) -> FrameReport {
		frame_report(self.hwnd)
	}

	/// Window controls that act on this window and read this layout.
	pub fn controls(&self) -> super::controls::WindowsControls {
		super::controls::WindowsControls::with_state(self.hwnd, Arc::clone(&self.state))
	}

	/// Removes the subclass now, for a window that outlives the shell's interest in it.
	pub fn detach(self) {
		// SAFETY: removing the subclass this module installed; on success its `Arc` count is
		// released here instead of at `WM_NCDESTROY`.
		let removed =
			unsafe { ffi::RemoveWindowSubclass(self.hwnd, Some(subclass_proc), SUBCLASS_ID) };
		if removed != 0 {
			// SAFETY: `attach` leaked exactly one count for this pointer and it is still ours.
			drop(unsafe { Arc::from_raw(Arc::as_ptr(&self.state)) });
		}
	}
}

impl State {
	pub(super) fn native_caption(&self) -> bool {
		self.layout
			.lock()
			.map(|l| l.native_caption)
			.unwrap_or(false)
	}
}

/// Reads the frame styles of a window.
pub fn frame_report(hwnd: isize) -> FrameReport {
	// SAFETY: a plain query of a window the caller owns; a bad handle returns 0.
	let style = unsafe { ffi::GetWindowLongPtrW(hwnd, ffi::GWL_STYLE) } as u32;
	FrameReport {
		style,
		caption: style & ffi::WS_CAPTION == ffi::WS_CAPTION,
		size_box: style & ffi::WS_SIZEBOX != 0,
		maximise_box: style & ffi::WS_MAXIMIZEBOX != 0,
		minimise_box: style & ffi::WS_MINIMIZEBOX != 0,
		system_menu: style & ffi::WS_SYSMENU != 0,
	}
}

/// Asks DWM for round corners (the Windows 11 default, set so it does not depend on the default).
/// Windows 10 has no such attribute and the call fails harmlessly.
fn prefer_round_corners(hwnd: isize) {
	let preference: i32 = ffi::DWMWCP_ROUND;
	// SAFETY: a 4-byte value and its size, as the attribute expects.
	unsafe {
		ffi::DwmSetWindowAttribute(
			hwnd,
			ffi::DWMWA_WINDOW_CORNER_PREFERENCE,
			(&preference as *const i32).cast::<core::ffi::c_void>(),
			size_of::<i32>() as u32,
		);
	}
}

fn xy(lparam: isize) -> (i32, i32) {
	(
		(lparam & 0xffff) as u16 as i16 as i32,
		((lparam >> 16) & 0xffff) as u16 as i16 as i32,
	)
}

fn make_lparam(x: i32, y: i32) -> isize {
	(((y as u16 as u32) << 16) | x as u16 as u32) as isize
}

fn client_size(hwnd: isize) -> (f64, f64, f64) {
	let mut client = ffi::Rect::default();
	// SAFETY: writes one `RECT` we own.
	unsafe { ffi::GetClientRect(hwnd, &mut client) };
	let scale = dpi::scale(hwnd);
	(
		f64::from(client.right) / scale,
		f64::from(client.bottom) / scale,
		scale,
	)
}

/// A screen point as a physical client point.
fn to_client(hwnd: isize, lparam: isize) -> ffi::Point {
	let (x, y) = xy(lparam);
	let mut point = ffi::Point { x, y };
	// SAFETY: converts one `POINT` we own.
	unsafe { ffi::ScreenToClient(hwnd, &mut point) };
	point
}

fn hit_for_client_point(hwnd: isize, state: &State, x: i32, y: i32) -> Hit {
	let (width, height, scale) = client_size(hwnd);
	// SAFETY: plain state queries.
	let (maximised, minimised) = unsafe { (ffi::IsZoomed(hwnd) != 0, ffi::IsIconic(hwnd) != 0) };
	if minimised {
		return Hit::Client;
	}
	let Ok(layout) = state.layout.lock() else {
		return Hit::Client;
	};
	layout.hit_test(
		width,
		height,
		f64::from(x) / scale,
		f64::from(y) / scale,
		maximised,
	)
}

fn hit_code(hit: Hit) -> Option<isize> {
	Some(match hit {
		Hit::Client => return None,
		Hit::Caption => ffi::HTCAPTION,
		Hit::MaximiseButton => ffi::HTMAXBUTTON,
		Hit::Resize(Edge::Left) => ffi::HTLEFT,
		Hit::Resize(Edge::Right) => ffi::HTRIGHT,
		Hit::Resize(Edge::Top) => ffi::HTTOP,
		Hit::Resize(Edge::Bottom) => ffi::HTBOTTOM,
		Hit::Resize(Edge::TopLeft) => ffi::HTTOPLEFT,
		Hit::Resize(Edge::TopRight) => ffi::HTTOPRIGHT,
		Hit::Resize(Edge::BottomLeft) => ffi::HTBOTTOMLEFT,
		Hit::Resize(Edge::BottomRight) => ffi::HTBOTTOMRIGHT,
	})
}

fn over_maximise(hwnd: isize, state: &State, screen: isize) -> bool {
	let point = to_client(hwnd, screen);
	hit_for_client_point(hwnd, state, point.x, point.y) == Hit::MaximiseButton
}

fn track_leave(hwnd: isize) {
	let mut track = ffi::TrackMouseEvent {
		size: size_of::<ffi::TrackMouseEvent>() as u32,
		flags: ffi::TME_LEAVE | ffi::TME_NONCLIENT,
		hwnd,
		hover_time: 0,
	};
	// SAFETY: a fully initialised struct we own, with its size set.
	unsafe { ffi::TrackMouseEvent(&mut track) };
}

fn cursor_over_maximise(hwnd: isize, state: &State) -> bool {
	let mut cursor = ffi::Point::default();
	// SAFETY: writes one `POINT` we own.
	let have = unsafe { ffi::GetCursorPos(&mut cursor) } != 0;
	have && over_maximise(hwnd, state, make_lparam(cursor.x, cursor.y))
}

/// The pointer has really left the maximise button: stop watching and tell the app.
fn end_hover(hwnd: isize, state: &State) {
	// SAFETY: killing our own timer and posting a plain message to our own window.
	unsafe {
		ffi::KillTimer(hwnd, LEAVE_TIMER);
		if state.hovering.swap(false, Ordering::SeqCst) {
			state.synthetic_leave.store(true, Ordering::SeqCst);
			ffi::PostMessageW(hwnd, ffi::WM_MOUSELEAVE, 0, 0);
		}
	}
}

fn check_appearance(state: &State) {
	let now = appearance::read_full();
	let changed = match state.last_appearance.lock() {
		Ok(mut last) => {
			let changed = *last != now;
			*last = now;
			changed
		}
		Err(_) => false,
	};
	if changed
		&& let Ok(mut slot) = state.observer.try_lock()
		&& let Some(observer) = slot.as_mut()
	{
		observer(now);
	}
}

unsafe extern "system" fn subclass_proc(
	hwnd: isize,
	message: u32,
	wparam: usize,
	lparam: isize,
	_id: usize,
	data: usize,
) -> isize {
	// SAFETY: `data` is the pointer `attach` leaked from an `Arc<State>`; it stays valid until this
	// proc releases it at `WM_NCDESTROY`, and the proc only runs on the window's thread.
	let state = unsafe { &*(data as *const State) };
	if state.trace
		&& matches!(
			message,
			ffi::WM_NCMOUSEMOVE
				| ffi::WM_NCLBUTTONDOWN
				| ffi::WM_NCLBUTTONUP
				| ffi::WM_NCMOUSELEAVE
		) {
		eprintln!("windows: message {message:#06x} hit={wparam}");
	}
	match message {
		ffi::WM_NCHITTEST => {
			let point = to_client(hwnd, lparam);
			if let Some(code) = hit_code(hit_for_client_point(hwnd, state, point.x, point.y)) {
				return code;
			}
		}
		ffi::WM_NCMOUSEMOVE if wparam as isize == ffi::HTMAXBUTTON => {
			let point = to_client(hwnd, lparam);
			// SAFETY: posting plain messages to our own window.
			unsafe {
				ffi::PostMessageW(hwnd, ffi::WM_MOUSEMOVE, 0, make_lparam(point.x, point.y));
			}
			if !state.hovering.swap(true, Ordering::SeqCst) {
				track_leave(hwnd);
			}
			// The system's own handling is what starts the snap layouts flyout.
			// SAFETY: forwarding the message unchanged.
			return unsafe { ffi::DefSubclassProc(hwnd, message, wparam, lparam) };
		}
		ffi::WM_NCMOUSEMOVE if state.hovering.load(Ordering::SeqCst) => {
			// Moving from the maximise button onto the rest of the caption stays non-client, so
			// no leave message comes: this is the leave.
			end_hover(hwnd, state);
		}
		ffi::WM_MOUSELEAVE => {
			// winit asks for a client-area leave notification, and Windows sends it at once while the
			// pointer is on the maximise button, which is non-client. Swallow that one.
			if !state.synthetic_leave.swap(false, Ordering::SeqCst)
				&& cursor_over_maximise(hwnd, state)
			{
				return 0;
			}
		}
		ffi::WM_NCMOUSELEAVE => {
			// The snap layouts flyout takes the pointer when it opens, which reads as a leave while
			// the pointer is still on the button. Re-arming the leave tracking at once would be
			// answered at once, in a loop, so a timer watches for the real exit instead.
			if cursor_over_maximise(hwnd, state) {
				// SAFETY: a plain timer on our own window, replaced if already set.
				unsafe { ffi::SetTimer(hwnd, LEAVE_TIMER, LEAVE_POLL_MS, 0) };
			} else {
				end_hover(hwnd, state);
			}
		}
		ffi::WM_TIMER if wparam == LEAVE_TIMER => {
			if !cursor_over_maximise(hwnd, state) {
				end_hover(hwnd, state);
			}
			return 0;
		}
		ffi::WM_NCLBUTTONDOWN | ffi::WM_NCLBUTTONDBLCLK if wparam as isize == ffi::HTMAXBUTTON => {
			let point = to_client(hwnd, lparam);
			// SAFETY: posting plain messages to our own window.
			unsafe {
				ffi::PostMessageW(hwnd, ffi::WM_MOUSEMOVE, 0, make_lparam(point.x, point.y));
				ffi::PostMessageW(
					hwnd,
					ffi::WM_LBUTTONDOWN,
					ffi::MK_LBUTTON,
					make_lparam(point.x, point.y),
				);
			}
			return 0;
		}
		ffi::WM_NCLBUTTONUP if wparam as isize == ffi::HTMAXBUTTON => {
			let point = to_client(hwnd, lparam);
			// SAFETY: posting a plain message to our own window.
			unsafe {
				ffi::PostMessageW(hwnd, ffi::WM_LBUTTONUP, 0, make_lparam(point.x, point.y));
			}
			return 0;
		}
		ffi::WM_SETTINGCHANGE | ffi::WM_DWMCOLORIZATIONCOLORCHANGED => {
			// SAFETY: forwarding first, so the system's own handling is done before the observer runs.
			let result = unsafe { ffi::DefSubclassProc(hwnd, message, wparam, lparam) };
			check_appearance(state);
			return result;
		}
		ffi::WM_NCDESTROY => {
			// SAFETY: removes our subclass, then releases the count `attach` leaked. The state is
			// not used after this arm returns through the next proc in the chain.
			unsafe {
				ffi::RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID);
				let result = ffi::DefSubclassProc(hwnd, message, wparam, lparam);
				drop(Arc::from_raw(data as *const State));
				return result;
			}
		}
		_ => {}
	}
	// SAFETY: forwarding the message unchanged.
	unsafe { ffi::DefSubclassProc(hwnd, message, wparam, lparam) }
}
