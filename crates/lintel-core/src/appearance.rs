// What the system says about how the app should look, as the shell reports it to core.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! What the system says about how the app should look, as the shell reports it to core.
//!
//! The shell sends an [`Event::Appearance`](crate::event::Event::Appearance) when a window opens
//! and whenever the system's settings change. Core keeps the latest in [`Appearance`] and every
//! context offers it, and it acts on what it can itself: reduced motion collapses the frame
//! clock's animations and the theme's motion durations, the text scale multiplies every text
//! style a widget asks the contexts for, a light or dark scheme switches the theme when the
//! runtime was told to follow the system, and the app hears of the change through
//! [`App::appearance_changed`](crate::app::App::appearance_changed). The accent colour and the
//! window button settings are for widgets and the app to read.

use lintel_tokens::{Rgba, Scheme};

/// How the system's window buttons are laid out, as the desktop's own setting spells it. Core
/// keeps the text; the chrome widgets turn it into a layout (`ButtonLayout::from_setting`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ButtonLayoutSetting {
	/// GNOME's `button-layout`, such as `appmenu:minimize,maximize,close`.
	Gnome(String),
	/// KDE's `ButtonsOnLeft` and `ButtonsOnRight`, such as `M` and `IAX`.
	Kde {
		/// The letters on the leading side.
		left: String,
		/// The letters on the trailing side.
		right: String,
	},
}

/// What a double, middle and right click on empty title bar space do, by the names the desktop's
/// settings use (`toggle-maximize`, `minimize`, `menu`, `none`, ...); the chrome widgets turn them
/// into actions (`TitlebarActions::from_setting`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitlebarActionSetting {
	/// A double click.
	pub double_click: String,
	/// A middle click.
	pub middle_click: String,
	/// A right click.
	pub right_click: String,
}

/// The system's wishes for how the app looks and behaves.
#[derive(Clone, Debug, PartialEq)]
pub struct Appearance {
	/// Light or dark, if the system says.
	pub scheme: Option<Scheme>,
	/// The user's accent colour as red, green and blue, if the system has one.
	pub accent: Option<[u8; 3]>,
	/// The system asks for reduced motion.
	pub reduced_motion: bool,
	/// The text scale factor, 1.0 for none.
	pub text_scale: f32,
	/// The system asks for more contrast (the portal's `contrast`, GNOME's high-contrast switch).
	/// Core keeps it for widgets and the app; it changes nothing by itself.
	pub high_contrast: bool,
	/// The desktop's window button layout, if it has one.
	pub button_layout: Option<ButtonLayoutSetting>,
	/// What the desktop does for clicks on the title bar, if it says.
	pub titlebar_actions: Option<TitlebarActionSetting>,
}

impl Default for Appearance {
	fn default() -> Self {
		Appearance {
			scheme: None,
			accent: None,
			reduced_motion: false,
			text_scale: 1.0,
			high_contrast: false,
			button_layout: None,
			titlebar_actions: None,
		}
	}
}

impl Appearance {
	/// The accent as a token colour, if the system has one.
	pub fn accent_colour(&self) -> Option<Rgba> {
		self.accent.map(|[r, g, b]| Rgba { r, g, b, a: 255 })
	}

	/// The text scale kept sane: NaN, zero and negative values read as 1, and the rest is held
	/// between a half and three times.
	pub fn clamped_text_scale(&self) -> f32 {
		if self.text_scale.is_finite() && self.text_scale > 0.0 {
			self.text_scale.clamp(0.5, 3.0)
		} else {
			1.0
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn no_preference_is_the_default() {
		let appearance = Appearance::default();
		assert_eq!(appearance.scheme, None);
		assert!(!appearance.reduced_motion);
		assert_eq!(appearance.text_scale, 1.0);
	}

	#[test]
	fn the_text_scale_is_kept_sane() {
		let scale = |text_scale| {
			Appearance {
				text_scale,
				..Appearance::default()
			}
			.clamped_text_scale()
		};
		assert_eq!(scale(1.25), 1.25);
		assert_eq!(scale(f32::NAN), 1.0);
		assert_eq!(scale(0.0), 1.0);
		assert_eq!(scale(-2.0), 1.0);
		assert_eq!(scale(10.0), 3.0);
		assert_eq!(scale(0.1), 0.5);
	}
}
