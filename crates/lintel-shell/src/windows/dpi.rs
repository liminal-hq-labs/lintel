// Per-monitor DPI: the process mode, and the scale of one window.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Per-monitor DPI. winit makes the process per-monitor-aware (version 2) when it creates its
//! event loop; [`ensure_per_monitor_v2`] says the same thing explicitly for an app that builds a
//! window another way, and [`is_per_monitor_v2`] proves what a window actually got. Window
//! geometry in this module's callers is logical pixels, converted with the window's own DPI each
//! time, so a window dragged between monitors of different scales keeps its title bar's hit boxes
//! in the right place without being told.

use super::ffi;
use super::geometry::scale_for_dpi;

/// Asks for per-monitor-aware (version 2) DPI for the whole process. It must run before the first
/// window exists. Returns whether the request took: `false` means a mode was already set, by the
/// manifest or by winit, which is fine.
pub fn ensure_per_monitor_v2() -> bool {
	// SAFETY: a plain process-wide call with a documented pseudo-handle.
	let took = unsafe {
		ffi::SetProcessDpiAwarenessContext(ffi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
	};
	took != 0
}

/// Whether a window is per-monitor-aware version 2.
pub fn is_per_monitor_v2(hwnd: isize) -> bool {
	// SAFETY: plain queries; the second is a pseudo-handle, not a resource.
	unsafe {
		ffi::AreDpiAwarenessContextsEqual(
			ffi::GetWindowDpiAwarenessContext(hwnd),
			ffi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
		) != 0
	}
}

/// The window's DPI now (96 is 100%). 96 when the window is gone.
pub fn dpi(hwnd: isize) -> u32 {
	// SAFETY: a plain query; a bad handle returns 0.
	unsafe { ffi::GetDpiForWindow(hwnd) }.max(96)
}

/// The window's scale now, physical pixels per logical pixel.
pub fn scale(hwnd: isize) -> f64 {
	scale_for_dpi(dpi(hwnd))
}
