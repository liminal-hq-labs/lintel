// The few Win32 declarations the Windows shell needs, so no windows-sys dependency is added.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The few Win32 declarations the Windows shell needs, written out by hand so the shell adds no
//! `windows-sys` dependency (the crate's manifest belongs to the cross-platform package).

#![allow(non_snake_case, clippy::upper_case_acronyms, missing_docs)]

use core::ffi::c_void;

pub type Hwnd = isize;

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Point {
	pub x: i32,
	pub y: i32,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct Rect {
	pub left: i32,
	pub top: i32,
	pub right: i32,
	pub bottom: i32,
}

#[repr(C)]
pub struct TrackMouseEvent {
	pub size: u32,
	pub flags: u32,
	pub hwnd: Hwnd,
	pub hover_time: u32,
}

pub type SubclassProc = unsafe extern "system" fn(Hwnd, u32, usize, isize, usize, usize) -> isize;

pub const WM_TIMER: u32 = 0x0113;
pub const WM_NCDESTROY: u32 = 0x0082;
pub const WM_NCHITTEST: u32 = 0x0084;
pub const WM_NCMOUSEMOVE: u32 = 0x00a0;
pub const WM_NCLBUTTONDOWN: u32 = 0x00a1;
pub const WM_NCLBUTTONUP: u32 = 0x00a2;
pub const WM_NCLBUTTONDBLCLK: u32 = 0x00a3;
pub const WM_SETTINGCHANGE: u32 = 0x001a;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_SYSCOMMAND: u32 = 0x0112;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_NCMOUSELEAVE: u32 = 0x02a2;
pub const WM_MOUSELEAVE: u32 = 0x02a3;
pub const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;

pub const MK_LBUTTON: usize = 0x0001;
pub const HTCAPTION: isize = 2;
pub const HTMAXBUTTON: isize = 9;
pub const HTLEFT: isize = 10;
pub const HTRIGHT: isize = 11;
pub const HTTOP: isize = 12;
pub const HTTOPLEFT: isize = 13;
pub const HTTOPRIGHT: isize = 14;
pub const HTBOTTOM: isize = 15;
pub const HTBOTTOMLEFT: isize = 16;
pub const HTBOTTOMRIGHT: isize = 17;

pub const TME_LEAVE: u32 = 0x2;
pub const TME_NONCLIENT: u32 = 0x10;

pub const GWL_STYLE: i32 = -16;
pub const WS_CAPTION: u32 = 0x00c0_0000;
pub const WS_SIZEBOX: u32 = 0x0004_0000;
pub const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
pub const WS_MINIMIZEBOX: u32 = 0x0002_0000;
pub const WS_SYSMENU: u32 = 0x0008_0000;

pub const SC_MINIMIZE: usize = 0xf020;
pub const SC_MAXIMIZE: usize = 0xf030;
pub const SC_RESTORE: usize = 0xf120;

pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const HWND_TOPMOST: isize = -1;
pub const HWND_NOTOPMOST: isize = -2;

pub const TPM_RETURNCMD: u32 = 0x0100;
pub const TPM_RIGHTBUTTON: u32 = 0x0002;

pub const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;

pub const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
pub const DWMWCP_ROUND: i32 = 2;

pub const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
pub const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
pub const ERROR_SUCCESS: i32 = 0;

pub const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

pub const ATTACH_PARENT_PROCESS: u32 = 0xffff_ffff;
pub const STD_OUTPUT_HANDLE: u32 = 0xffff_fff5;
pub const STD_ERROR_HANDLE: u32 = 0xffff_fff4;
pub const GENERIC_WRITE: u32 = 0x4000_0000;
pub const FILE_SHARE_READ_WRITE: u32 = 0x3;
pub const OPEN_EXISTING: u32 = 3;
pub const INVALID_HANDLE_VALUE: isize = -1;

/// `MONITORINFO`.
#[repr(C)]
pub struct MonitorInfo {
	pub size: u32,
	pub monitor: Rect,
	pub work: Rect,
	pub flags: u32,
}

/// `HIGHCONTRASTW`.
#[repr(C)]
pub struct HighContrast {
	pub size: u32,
	pub flags: u32,
	pub default_scheme: *mut u16,
}

pub const MONITOR_DEFAULTTONEAREST: u32 = 2;
pub const SPI_GETHIGHCONTRAST: u32 = 0x0042;
pub const HCF_HIGHCONTRASTON: u32 = 0x0001;

#[link(name = "user32")]
unsafe extern "system" {
	pub fn MonitorFromPoint(point: Point, flags: u32) -> isize;
	pub fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
	pub fn ScreenToClient(hwnd: Hwnd, point: *mut Point) -> i32;
	pub fn ClientToScreen(hwnd: Hwnd, point: *mut Point) -> i32;
	pub fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
	pub fn PostMessageW(hwnd: Hwnd, message: u32, wparam: usize, lparam: isize) -> i32;
	pub fn GetDpiForWindow(hwnd: Hwnd) -> u32;
	pub fn TrackMouseEvent(track: *mut TrackMouseEvent) -> i32;
	pub fn GetCursorPos(point: *mut Point) -> i32;
	pub fn IsIconic(hwnd: Hwnd) -> i32;
	pub fn IsZoomed(hwnd: Hwnd) -> i32;
	pub fn GetWindowLongPtrW(hwnd: Hwnd, index: i32) -> isize;
	pub fn SetWindowPos(
		hwnd: Hwnd,
		after: isize,
		x: i32,
		y: i32,
		cx: i32,
		cy: i32,
		flags: u32,
	) -> i32;
	pub fn ReleaseCapture() -> i32;
	pub fn SetTimer(hwnd: Hwnd, id: usize, millis: u32, proc: usize) -> usize;
	pub fn KillTimer(hwnd: Hwnd, id: usize) -> i32;
	pub fn GetForegroundWindow() -> Hwnd;
	pub fn GetSystemMenu(hwnd: Hwnd, revert: i32) -> isize;
	pub fn TrackPopupMenu(
		menu: isize,
		flags: u32,
		x: i32,
		y: i32,
		reserved: i32,
		hwnd: Hwnd,
		rect: *const Rect,
	) -> i32;
	pub fn SystemParametersInfoW(action: u32, param: u32, value: *mut c_void, update: u32) -> i32;
	pub fn SetProcessDpiAwarenessContext(context: isize) -> i32;
	pub fn GetWindowDpiAwarenessContext(hwnd: Hwnd) -> isize;
	pub fn AreDpiAwarenessContextsEqual(first: isize, second: isize) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
	pub fn AttachConsole(process: u32) -> i32;
	pub fn GetStdHandle(which: u32) -> isize;
	pub fn SetStdHandle(which: u32, handle: isize) -> i32;
	pub fn CreateFileW(
		name: *const u16,
		access: u32,
		share: u32,
		security: *const c_void,
		disposition: u32,
		flags: u32,
		template: isize,
	) -> isize;
}

#[link(name = "comctl32")]
unsafe extern "system" {
	pub fn SetWindowSubclass(hwnd: Hwnd, proc: Option<SubclassProc>, id: usize, data: usize)
	-> i32;
	pub fn RemoveWindowSubclass(hwnd: Hwnd, proc: Option<SubclassProc>, id: usize) -> i32;
	pub fn DefSubclassProc(hwnd: Hwnd, message: u32, wparam: usize, lparam: isize) -> isize;
}

#[link(name = "dwmapi")]
unsafe extern "system" {
	pub fn DwmSetWindowAttribute(
		hwnd: Hwnd,
		attribute: u32,
		value: *const c_void,
		size: u32,
	) -> i32;
}

pub const KEY_NOTIFY: u32 = 0x0010;
#[cfg(test)]
pub const KEY_SET_VALUE: u32 = 0x0002;
pub const REG_NOTIFY_CHANGE_LAST_SET: u32 = 0x0000_0004;
#[cfg(test)]
pub const REG_DWORD: u32 = 4;
pub const INFINITE: u32 = 0xffff_ffff;
pub const WAIT_OBJECT_0: u32 = 0;
pub const WAIT_TIMEOUT: u32 = 0x102;

#[link(name = "kernel32")]
unsafe extern "system" {
	pub fn CreateEventW(
		attributes: *const c_void,
		manual_reset: i32,
		initial: i32,
		name: *const u16,
	) -> isize;
	pub fn SetEvent(event: isize) -> i32;
	pub fn ResetEvent(event: isize) -> i32;
	pub fn CloseHandle(handle: isize) -> i32;
	pub fn WaitForMultipleObjects(
		count: u32,
		handles: *const isize,
		wait_all: i32,
		millis: u32,
	) -> u32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
	pub fn RegOpenKeyExW(
		key: isize,
		sub_key: *const u16,
		options: u32,
		access: u32,
		opened: *mut isize,
	) -> i32;
	pub fn RegCloseKey(key: isize) -> i32;
	pub fn RegNotifyChangeKeyValue(
		key: isize,
		watch_subtree: i32,
		filter: u32,
		event: isize,
		asynchronous: i32,
	) -> i32;
	pub fn RegGetValueW(
		key: isize,
		sub_key: *const u16,
		value: *const u16,
		flags: u32,
		kind: *mut u32,
		data: *mut c_void,
		size: *mut u32,
	) -> i32;
}

// Only the tests write to the registry.
#[cfg(test)]
#[link(name = "advapi32")]
unsafe extern "system" {
	pub fn RegCreateKeyExW(
		key: isize,
		sub_key: *const u16,
		reserved: u32,
		class: *const u16,
		options: u32,
		access: u32,
		attributes: *const c_void,
		opened: *mut isize,
		disposition: *mut u32,
	) -> i32;
	pub fn RegSetValueExW(
		key: isize,
		value: *const u16,
		reserved: u32,
		kind: u32,
		data: *const u8,
		size: u32,
	) -> i32;
	pub fn RegDeleteTreeW(key: isize, sub_key: *const u16) -> i32;
}
