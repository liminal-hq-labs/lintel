// A small winit app that drives the Windows shell half in the VM and draws what it reports.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Windows shell harness.
//!
//! It is a stand-in for the real app loop (WP-UIK-7's counterpart and the gallery come later): one
//! undecorated winit window with a painted Windows 11 title bar, the shell's `Chrome` attached, an
//! AccessKit tree through accesskit_winit, and a readout of what the system appearance says. The
//! renderer is stubbed: it fills pixels through softbuffer, because `lintel-render`'s backends are
//! built in a separate package and are empty here.
//!
//! The harness is built with the `windows` subsystem in release builds and calls
//! `attach_parent_console` first, which is the pattern the real apps use (decision UIK-80).

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod font;

#[cfg(windows)]
mod app;

#[cfg(windows)]
fn main() {
	lintel_shell::windows::console::attach_parent_console();
	app::run();
}

#[cfg(not(windows))]
fn main() {
	eprintln!("the Windows shell harness runs on Windows only");
}
