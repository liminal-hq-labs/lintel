// The platform shell: the only crate that touches the OS window.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The platform shell: the only Lintel crate that touches the OS window.
//!
//! The cross-platform modules below sit over a [`Platform`] trait. `linux` and `windows` are the
//! two halves that implement it (`macos` is a placeholder); they are built at the same time by separate packages and touch
//! no file in each other's folder.
//!
//! A stub: the modules are registered and empty.

pub mod app;
pub mod child;
pub mod clipboard;
pub mod dialog_window;
#[cfg(feature = "drive")]
pub mod drive;
pub mod frame_stats;
pub mod headless;
pub mod ime;
pub mod platform;
pub mod popup;
pub mod proxy;
pub mod render;
pub mod window;
#[cfg(not(target_os = "macos"))]
pub mod winit_popup;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;

pub use platform::{Appearance, Platform, PlatformKind};

/// The platform this build runs on.
#[cfg(target_os = "linux")]
pub type Native = linux::LinuxPlatform;
/// The platform this build runs on.
#[cfg(windows)]
pub type Native = windows::WindowsPlatform;
/// The platform this build runs on (a placeholder).
#[cfg(target_os = "macos")]
pub type Native = macos::MacOsPlatform;

/// Runs an app on the platform this build runs on.
#[cfg(target_os = "linux")]
pub use linux::run;
/// Runs an app on the platform this build runs on (a placeholder).
#[cfg(target_os = "macos")]
pub use macos::run;
/// Runs an app on the platform this build runs on.
#[cfg(windows)]
pub use windows::run;
