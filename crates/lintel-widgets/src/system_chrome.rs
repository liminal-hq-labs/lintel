// The seams where a real macOS port would take over the menu bar and the traffic lights.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Placeholder, unverified: the seams a native macOS port would use (UIK-199).
//!
//! Today the `macos` window style is drawn code on every system: the menu bar is the in-window
//! [`MenuBar`](crate::menu_bar::MenuBar), and the traffic lights are the widgets in
//! `window_buttons.rs`. A real macOS build would hand the same [`MenuModel`] to the system menu
//! bar (an `NSMenu`) and either keep the drawn lights or hide them for the system's own. These two
//! traits are those seams. [`DrawnMenuBar`] is the implementation everywhere; the
//! `cfg(target_os = "macos")` types compile but say [`SystemChromeError::NotYetSupported`], and
//! nothing here has run on a Mac. See `docs/macos.md`.

use crate::menu_model::MenuModel;

/// Why a system bar could not be used.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SystemChromeError {
	/// The system's own bar is not built yet; keep drawing the menu in the window.
	NotYetSupported,
}

/// Where an app's menus are shown.
pub trait SystemMenuBar<Msg> {
	/// Hands the system `model` to show at the top of the screen. The widgets keep running the
	/// model's messages; a system bar would send the same ones back.
	fn install(&self, model: &MenuModel<Msg>) -> Result<(), SystemChromeError>;

	/// Whether the system shows the menus, so the window should not draw its own bar.
	fn replaces_window_bar(&self) -> bool;
}

/// The implementation everywhere today: the window draws its own bar, so there is nothing to
/// install.
#[derive(Copy, Clone, Debug, Default)]
pub struct DrawnMenuBar;

impl<Msg> SystemMenuBar<Msg> for DrawnMenuBar {
	fn install(&self, _model: &MenuModel<Msg>) -> Result<(), SystemChromeError> {
		Ok(())
	}

	fn replaces_window_bar(&self) -> bool {
		false
	}
}

/// Placeholder, unverified: the macOS menu bar (`NSMenu`). It would build one `NSMenuItem` per
/// [`MenuModel`] menu on the main thread and map each item's message to a target and action.
#[cfg(target_os = "macos")]
#[derive(Copy, Clone, Debug, Default)]
pub struct NativeMenuBar;

#[cfg(target_os = "macos")]
impl<Msg> SystemMenuBar<Msg> for NativeMenuBar {
	fn install(&self, _model: &MenuModel<Msg>) -> Result<(), SystemChromeError> {
		Err(SystemChromeError::NotYetSupported)
	}

	fn replaces_window_bar(&self) -> bool {
		false
	}
}

/// The menu bar this build uses. On macOS this is still the drawn one until `NativeMenuBar`
/// works.
pub fn menu_bar<Msg>() -> Box<dyn SystemMenuBar<Msg>> {
	Box::new(DrawnMenuBar)
}

/// Who draws the window's close, minimise and zoom buttons.
pub trait TrafficLights {
	/// Asks the system to show its own lights (the window keeps its native buttons) and the
	/// toolkit to draw none.
	fn use_native(&self) -> Result<(), SystemChromeError>;
}

/// Placeholder, unverified: the native lights. A macOS shell would keep the window's own
/// `NSWindow` buttons (`standardWindowButton:`), place them to line up with the toolkit's bar and
/// leave the drawn ones out. The toolkit's lights are always drawn today.
#[derive(Copy, Clone, Debug, Default)]
pub struct NativeTrafficLights;

impl TrafficLights for NativeTrafficLights {
	fn use_native(&self) -> Result<(), SystemChromeError> {
		Err(SystemChromeError::NotYetSupported)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_drawn_bar_is_the_one_everywhere_and_the_native_seams_decline() {
		let model: MenuModel<()> = MenuModel::new([]);
		let bar = menu_bar::<()>();
		assert_eq!(bar.install(&model), Ok(()));
		assert!(!bar.replaces_window_bar());
		assert_eq!(
			NativeTrafficLights.use_native(),
			Err(SystemChromeError::NotYetSupported)
		);
		#[cfg(target_os = "macos")]
		assert_eq!(
			SystemMenuBar::<()>::install(&NativeMenuBar, &model),
			Err(SystemChromeError::NotYetSupported)
		);
	}
}
