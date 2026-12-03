// Windows system appearance: app theme, accent, reduced motion and text scale.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Windows system appearance: light or dark from the app-theme setting, the accent colour,
//! reduced motion and text scale.
//!
//! [`read`] answers the platform trait's [`Appearance`], accent colour included. Reading is split
//! in two so the rules are tested without a
//! registry: [`Raw`] holds the values as Windows stores them and [`Raw::interpret`] turns them
//! into the appearance.
//!
//! Where each value lives, for a reader who wants to check:
//!
//! - Light or dark: `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`,
//!   `AppsUseLightTheme` (0 is dark). It is the app setting, not `SystemUsesLightTheme`, which
//!   governs the taskbar.
//! - Accent: `HKCU\Software\Microsoft\Windows\DWM`, `AccentColor`, stored as `0xAABBGGRR`.
//! - Reduced motion: `SystemParametersInfo(SPI_GETCLIENTAREAANIMATION)`, the "Animation effects"
//!   switch in Settings. Off means reduced motion.
//! - Text scale: `HKCU\Software\Microsoft\Accessibility`, `TextScaleFactor`, a percentage from 100
//!   to 225 (the "Text size" slider). Missing means 100.

use core::ffi::c_void;

use lintel_tokens::Scheme;

use super::ffi;
use crate::platform::Appearance;

/// The accent colour as red, green and blue.
pub type Accent = [u8; 3];

/// The system's appearance with the parts [`Appearance`] has no field for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowsAppearance {
	/// What the platform trait reports.
	pub appearance: Appearance,
	/// The user's accent colour, if Windows reports one: the same value as `appearance.accent`,
	/// kept here for the code that read it before the trait had the field.
	pub accent: Option<Accent>,
}

/// The values as Windows stores them, before any interpretation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Raw {
	/// `AppsUseLightTheme`.
	pub apps_use_light_theme: Option<u32>,
	/// `AccentColor`, `0xAABBGGRR`.
	pub accent_abgr: Option<u32>,
	/// The animation-effects switch: `Some(false)` is off.
	pub client_area_animation: Option<bool>,
	/// `TextScaleFactor`, in percent.
	pub text_scale_percent: Option<u32>,
}

impl Raw {
	/// Turns the stored values into an appearance.
	pub fn interpret(self) -> WindowsAppearance {
		let scheme = self.apps_use_light_theme.map(|light| {
			if light == 0 {
				Scheme::Dark
			} else {
				Scheme::Light
			}
		});
		let text_scale = self
			.text_scale_percent
			.map_or(1.0, |percent| percent.clamp(100, 225) as f32 / 100.0);
		let accent = self.accent_abgr.map(|abgr| {
			[
				(abgr & 0xff) as u8,
				((abgr >> 8) & 0xff) as u8,
				((abgr >> 16) & 0xff) as u8,
			]
		});
		WindowsAppearance {
			appearance: Appearance {
				scheme,
				reduced_motion: self.client_area_animation == Some(false),
				text_scale,
				accent,
			},
			accent,
		}
	}
}

fn wide(text: &str) -> Vec<u16> {
	text.encode_utf16().chain(Some(0)).collect()
}

fn registry_dword(sub_key: &str, value: &str) -> Option<u32> {
	let sub_key = wide(sub_key);
	let value = wide(value);
	let mut data: u32 = 0;
	let mut size = size_of::<u32>() as u32;
	// SAFETY: both strings are NUL-terminated and outlive the call; `data` is a `u32`-sized
	// buffer and `size` says so.
	let status = unsafe {
		ffi::RegGetValueW(
			ffi::HKEY_CURRENT_USER,
			sub_key.as_ptr(),
			value.as_ptr(),
			ffi::RRF_RT_REG_DWORD,
			core::ptr::null_mut(),
			(&mut data as *mut u32).cast::<c_void>(),
			&mut size,
		)
	};
	(status == ffi::ERROR_SUCCESS).then_some(data)
}

fn client_area_animation() -> Option<bool> {
	let mut on: i32 = 1;
	// SAFETY: the buffer is a 4-byte BOOL, as `SPI_GETCLIENTAREAANIMATION` writes.
	let ok = unsafe {
		ffi::SystemParametersInfoW(
			ffi::SPI_GETCLIENTAREAANIMATION,
			0,
			(&mut on as *mut i32).cast::<c_void>(),
			0,
		)
	};
	(ok != 0).then_some(on != 0)
}

/// Reads the stored values from the system.
pub fn read_raw() -> Raw {
	Raw {
		apps_use_light_theme: registry_dword(
			r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
			"AppsUseLightTheme",
		),
		accent_abgr: registry_dword(r"Software\Microsoft\Windows\DWM", "AccentColor"),
		client_area_animation: client_area_animation(),
		text_scale_percent: registry_dword(r"Software\Microsoft\Accessibility", "TextScaleFactor"),
	}
}

/// Reads the system's appearance with the accent colour.
pub fn read_full() -> WindowsAppearance {
	read_raw().interpret()
}

/// Reads the system's appearance for the platform trait.
pub fn read() -> Appearance {
	read_full().appearance
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn nothing_stored_means_no_preference() {
		let result = Raw::default().interpret();
		assert_eq!(result.appearance, Appearance::default());
		assert_eq!(result.accent, None);
		assert_eq!(result.appearance.accent, None);
	}

	#[test]
	fn app_theme_zero_is_dark_and_one_is_light() {
		let dark = Raw {
			apps_use_light_theme: Some(0),
			..Raw::default()
		};
		let light = Raw {
			apps_use_light_theme: Some(1),
			..Raw::default()
		};
		assert_eq!(dark.interpret().appearance.scheme, Some(Scheme::Dark));
		assert_eq!(light.interpret().appearance.scheme, Some(Scheme::Light));
	}

	#[test]
	fn animation_effects_off_is_reduced_motion() {
		let off = Raw {
			client_area_animation: Some(false),
			..Raw::default()
		};
		let on = Raw {
			client_area_animation: Some(true),
			..Raw::default()
		};
		assert!(off.interpret().appearance.reduced_motion);
		assert!(!on.interpret().appearance.reduced_motion);
		assert!(!Raw::default().interpret().appearance.reduced_motion);
	}

	#[test]
	fn text_scale_is_a_clamped_percentage() {
		let scale = |percent| {
			Raw {
				text_scale_percent: Some(percent),
				..Raw::default()
			}
			.interpret()
			.appearance
			.text_scale
		};
		assert_eq!(scale(100), 1.0);
		assert_eq!(scale(150), 1.5);
		assert_eq!(scale(225), 2.25);
		assert_eq!(scale(50), 1.0);
		assert_eq!(scale(400), 2.25);
	}

	#[test]
	fn the_accent_is_stored_blue_first() {
		let raw = Raw {
			accent_abgr: Some(0xff_d7_78_00),
			..Raw::default()
		};
		// 0xAABBGGRR: blue 0xd7, green 0x78, red 0x00 is Windows blue #0078d7.
		assert_eq!(raw.interpret().accent, Some([0x00, 0x78, 0xd7]));
		assert_eq!(raw.interpret().appearance.accent, Some([0x00, 0x78, 0xd7]));
	}

	/// The real registry answers without failing, on any machine.
	#[test]
	fn the_system_can_be_read() {
		let appearance = read_full().appearance;
		assert!((1.0..=2.25).contains(&appearance.text_scale));
	}
}
