// Console output for an app built with the `windows` subsystem.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Console output for an app built with `#![windows_subsystem = "windows"]`.
//!
//! A GUI-subsystem program has no console, so `println!` and `eprintln!` go nowhere when it is
//! started from a terminal. [`attach_parent_console`] joins the terminal that started it and, only
//! if its standard handles are not already redirected, points them at that console. Redirected
//! output (a file, a pipe, the VM runner's log) is left alone.

use super::ffi;

fn wide(text: &str) -> Vec<u16> {
	text.encode_utf16().chain(Some(0)).collect()
}

/// Joins the parent process's console for standard output and error. Returns whether a console
/// was attached. Call it first in `main`, before anything prints. Does nothing useful for a
/// console-subsystem build, which already has one.
pub fn attach_parent_console() -> bool {
	// SAFETY: plain process calls; the file name is NUL-terminated and outlives the call, and a
	// handle opened here is deliberately kept for the life of the process as a standard handle.
	unsafe {
		if ffi::AttachConsole(ffi::ATTACH_PARENT_PROCESS) == 0 {
			return false;
		}
		let name = wide("CONOUT$");
		for which in [ffi::STD_OUTPUT_HANDLE, ffi::STD_ERROR_HANDLE] {
			let current = ffi::GetStdHandle(which);
			if current != 0 && current != ffi::INVALID_HANDLE_VALUE {
				continue; // redirected: leave it
			}
			let console = ffi::CreateFileW(
				name.as_ptr(),
				ffi::GENERIC_WRITE,
				ffi::FILE_SHARE_READ_WRITE,
				core::ptr::null(),
				ffi::OPEN_EXISTING,
				0,
				0,
			);
			if console != ffi::INVALID_HANDLE_VALUE {
				ffi::SetStdHandle(which, console);
			}
		}
		true
	}
}
