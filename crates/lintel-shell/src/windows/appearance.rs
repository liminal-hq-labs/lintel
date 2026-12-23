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
//! - High contrast: `SystemParametersInfo(SPI_GETHIGHCONTRAST)`; a change also writes
//!   `HKCU\Control Panel\Accessibility\HighContrast`.

use core::ffi::c_void;
use std::thread::JoinHandle;

use lintel_tokens::Scheme;

use super::ffi;
use crate::app::AppearanceNotify;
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
	/// A high contrast theme is on.
	pub high_contrast: bool,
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
	/// `HCF_HIGHCONTRASTON` from `SPI_GETHIGHCONTRAST`.
	pub high_contrast: Option<bool>,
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
			high_contrast: self.high_contrast == Some(true),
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

fn high_contrast() -> Option<bool> {
	let mut info = ffi::HighContrast {
		size: size_of::<ffi::HighContrast>() as u32,
		flags: 0,
		default_scheme: core::ptr::null_mut(),
	};
	// SAFETY: a `HIGHCONTRASTW` we own with its size set; the scheme name it points to is the
	// system's and is not read.
	let ok = unsafe {
		ffi::SystemParametersInfoW(
			ffi::SPI_GETHIGHCONTRAST,
			info.size,
			(&mut info as *mut ffi::HighContrast).cast::<c_void>(),
			0,
		)
	};
	(ok != 0).then_some(info.flags & ffi::HCF_HIGHCONTRASTON != 0)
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
		high_contrast: high_contrast(),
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

/// The appearance as core takes it.
pub fn read_core() -> lintel_core::appearance::Appearance {
	let full = read_full();
	let read = full.appearance;
	lintel_core::appearance::Appearance {
		scheme: read.scheme,
		accent: read.accent,
		reduced_motion: read.reduced_motion,
		text_scale: read.text_scale,
		high_contrast: full.high_contrast,
		..Default::default()
	}
}

// --- Change notification ---------------------------------------------------------------------

/// The registry keys a change to the system's appearance lands in, under `HKEY_CURRENT_USER`: the
/// app theme, the accent colour, the text size, the desktop preferences that hold the
/// animation-effects switch, and the high contrast setting.
pub const WATCHED_KEYS: [&str; 5] = [
	r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
	r"Software\Microsoft\Windows\DWM",
	r"Software\Microsoft\Accessibility",
	r"Control Panel\Desktop",
	r"Control Panel\Accessibility\HighContrast",
];

/// How long after a change the read waits, so a burst (Windows writes several values for one
/// setting) is one read.
const SETTLE_MILLIS: u32 = 120;
/// How often a key that did not exist yet is tried again (`Accessibility` appears the first time
/// the text size is moved).
const RETRY_MILLIS: u32 = 5000;

/// Watches the registry for appearance changes and tells `notify` of each that changes the
/// reading. Dropping it stops the thread.
pub struct Watcher {
	stop: isize,
	thread: Option<JoinHandle<()>>,
}

impl Drop for Watcher {
	fn drop(&mut self) {
		// SAFETY: `stop` is an event this value created; the thread is joined before it closes.
		unsafe {
			ffi::SetEvent(self.stop);
		}
		if let Some(thread) = self.thread.take() {
			let _ = thread.join();
		}
		// SAFETY: the thread that waited on the event has ended.
		unsafe {
			ffi::CloseHandle(self.stop);
		}
	}
}

/// One watched key: its path, and while it is open, its handle and the event it signals.
struct Watch {
	path: Vec<u16>,
	key: isize,
	event: isize,
}

impl Watch {
	fn new(path: &str) -> Watch {
		// SAFETY: a manual-reset, unnamed event with default security. Manual, so a poll of it
		// does not clear it: the thread clears it itself, just before it asks to be told again.
		let event = unsafe { ffi::CreateEventW(core::ptr::null(), 1, 0, core::ptr::null()) };
		Watch {
			path: wide(path),
			key: 0,
			event,
		}
	}

	/// Opens the key and asks to be told of the next change, if it is not already.
	fn arm(&mut self) {
		if self.key == 0 {
			let mut key: isize = 0;
			// SAFETY: the path is NUL-terminated and `key` receives the handle.
			let status = unsafe {
				ffi::RegOpenKeyExW(
					ffi::HKEY_CURRENT_USER,
					self.path.as_ptr(),
					0,
					ffi::KEY_NOTIFY,
					&mut key,
				)
			};
			if status != ffi::ERROR_SUCCESS {
				return;
			}
			self.key = key;
		}
		// SAFETY: `key` is open with KEY_NOTIFY and `event` is a live event; the registration
		// fires the event once, on the next change to a value of the key.
		let status = unsafe {
			ffi::RegNotifyChangeKeyValue(
				self.key,
				0,
				ffi::REG_NOTIFY_CHANGE_LAST_SET,
				self.event,
				1,
			)
		};
		if status != ffi::ERROR_SUCCESS {
			// The key was deleted or the hive unloaded: open it afresh next time.
			// SAFETY: `key` is a handle this value opened.
			unsafe {
				ffi::RegCloseKey(self.key);
			}
			self.key = 0;
		}
	}
}

impl Drop for Watch {
	fn drop(&mut self) {
		// SAFETY: both handles are this value's own.
		unsafe {
			if self.key != 0 {
				ffi::RegCloseKey(self.key);
			}
			ffi::CloseHandle(self.event);
		}
	}
}

/// Watches `keys` under `HKEY_CURRENT_USER`; `read` is called after each settled change and
/// `notify` when it answers something other than the last answer.
pub fn watch_keys<T: PartialEq + Clone + Send + 'static>(
	keys: &[&str],
	initial: T,
	read: impl Fn() -> T + Send + 'static,
	notify: impl Fn(T) + Send + 'static,
) -> Watcher {
	// SAFETY: a manual-reset, unnamed event with default security.
	let stop = unsafe { ffi::CreateEventW(core::ptr::null(), 1, 0, core::ptr::null()) };
	let mut watches: Vec<Watch> = keys.iter().map(|path| Watch::new(path)).collect();
	for watch in &mut watches {
		watch.arm();
	}
	let thread = std::thread::spawn(move || {
		let mut last = initial;
		// A change between the app's reading and the keys being armed would otherwise be lost.
		let now = read();
		if now != last {
			last = now.clone();
			notify(now);
		}
		loop {
			// The stop event first, then each key's.
			let mut handles = vec![stop];
			handles.extend(watches.iter().map(|watch| watch.event));
			let missing = watches.iter().any(|watch| watch.key == 0);
			let wait = if missing { RETRY_MILLIS } else { ffi::INFINITE };
			// SAFETY: `handles` holds live events and its length is passed.
			let woken = unsafe {
				ffi::WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, wait)
			};
			if woken == ffi::WAIT_OBJECT_0 {
				return;
			}
			if woken == ffi::WAIT_TIMEOUT {
				for watch in watches.iter_mut().filter(|watch| watch.key == 0) {
					watch.arm();
				}
				continue;
			}
			// A key changed: let the burst settle (the stop event cuts it short), re-arm what
			// fired, and read.
			// SAFETY: `stop` is live until the watcher joins this thread.
			let settled = unsafe { ffi::WaitForMultipleObjects(1, &stop, 0, SETTLE_MILLIS) };
			if settled == ffi::WAIT_OBJECT_0 {
				return;
			}
			for watch in &mut watches {
				// SAFETY: zero-timeout poll of an event this thread owns.
				let fired = unsafe { ffi::WaitForMultipleObjects(1, &watch.event, 0, 0) }
					== ffi::WAIT_OBJECT_0;
				if fired {
					// SAFETY: an event this watch owns.
					unsafe {
						ffi::ResetEvent(watch.event);
					}
					watch.arm();
				}
			}
			let now = read();
			if now != last {
				last = now.clone();
				notify(now);
			}
		}
	});
	Watcher {
		stop,
		thread: Some(thread),
	}
}

/// Starts telling `notify` of changes to the system's appearance. `initial` is what the app was
/// last told. Reading again after the keys are armed means a change between the first read and
/// now is not lost.
pub fn watch(initial: lintel_core::appearance::Appearance, notify: AppearanceNotify) -> Watcher {
	watch_keys(&WATCHED_KEYS, initial, read_core, notify)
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
	fn high_contrast_is_on_only_when_the_system_says_so() {
		let on = Raw {
			high_contrast: Some(true),
			..Raw::default()
		};
		assert!(on.interpret().high_contrast);
		assert!(!Raw::default().interpret().high_contrast);
		assert!(WATCHED_KEYS.contains(&r"Control Panel\Accessibility\HighContrast"));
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

	/// A value set on a watched key reaches `notify`, and a value that does not change the reading
	/// does not. The key is a private one under `Software\LintelTest`.
	#[test]
	fn a_registry_change_is_reported_once() {
		use std::sync::mpsc;
		use std::time::Duration;

		let path = format!(r"Software\LintelTest\Watch{}", std::process::id());
		let set = |name: &str, value: u32| {
			let path = wide(&path);
			let name = wide(name);
			let mut key: isize = 0;
			let mut disposition = 0u32;
			// SAFETY: NUL-terminated strings, out-pointers to locals, and a 4-byte DWORD buffer.
			unsafe {
				assert_eq!(
					ffi::RegCreateKeyExW(
						ffi::HKEY_CURRENT_USER,
						path.as_ptr(),
						0,
						core::ptr::null(),
						0,
						ffi::KEY_SET_VALUE | ffi::KEY_NOTIFY,
						core::ptr::null(),
						&mut key,
						&mut disposition,
					),
					ffi::ERROR_SUCCESS
				);
				assert_eq!(
					ffi::RegSetValueExW(
						key,
						name.as_ptr(),
						0,
						ffi::REG_DWORD,
						(&value as *const u32).cast::<u8>(),
						4,
					),
					ffi::ERROR_SUCCESS
				);
				ffi::RegCloseKey(key);
			}
		};
		set("Shown", 1);
		set("Ignored", 1);
		let read_path = path.clone();
		let (told, heard) = mpsc::channel();
		let watcher = watch_keys(
			&[&path],
			1u32,
			move || registry_dword(&read_path, "Shown").unwrap_or(0),
			move |value| {
				let _ = told.send(value);
			},
		);
		set("Ignored", 7);
		assert!(heard.recv_timeout(Duration::from_millis(800)).is_err());
		set("Shown", 2);
		assert_eq!(heard.recv_timeout(Duration::from_secs(3)), Ok(2));
		set("Shown", 3);
		assert_eq!(heard.recv_timeout(Duration::from_secs(3)), Ok(3));
		let started = std::time::Instant::now();
		drop(watcher);
		assert!(started.elapsed() < Duration::from_secs(2));
		let root = wide(r"Software\LintelTest");
		// SAFETY: a NUL-terminated key path under the current user.
		unsafe {
			ffi::RegDeleteTreeW(ffi::HKEY_CURRENT_USER, root.as_ptr());
		}
	}

	/// Flips the real app theme and watches the real keys report it, then puts it back. It changes
	/// the user's setting for a moment, so it runs only on request (`--ignored`), in the VM.
	#[test]
	#[ignore = "changes the real app theme for a moment; run with --ignored in a VM"]
	fn live_theme_change_is_reported_through_the_real_keys() {
		use std::sync::mpsc;
		use std::time::Duration;

		let key = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
		let set = |light: u32| {
			let path = wide(key);
			let name = wide("AppsUseLightTheme");
			let mut opened: isize = 0;
			let mut disposition = 0u32;
			// SAFETY: NUL-terminated strings, out-pointers to locals, and a 4-byte DWORD buffer.
			unsafe {
				assert_eq!(
					ffi::RegCreateKeyExW(
						ffi::HKEY_CURRENT_USER,
						path.as_ptr(),
						0,
						core::ptr::null(),
						0,
						ffi::KEY_SET_VALUE | ffi::KEY_NOTIFY,
						core::ptr::null(),
						&mut opened,
						&mut disposition,
					),
					ffi::ERROR_SUCCESS
				);
				ffi::RegSetValueExW(
					opened,
					name.as_ptr(),
					0,
					ffi::REG_DWORD,
					(&light as *const u32).cast::<u8>(),
					4,
				);
				ffi::RegCloseKey(opened);
			}
		};
		let original = registry_dword(key, "AppsUseLightTheme").unwrap_or(1);
		let flipped = if original == 0 { 1 } else { 0 };
		let (told, heard) = mpsc::channel();
		let watcher = watch(
			read_core(),
			Box::new(move |appearance| {
				let _ = told.send(appearance.scheme);
			}),
		);
		set(flipped);
		let scheme = heard.recv_timeout(Duration::from_secs(5));
		set(original);
		let back = heard.recv_timeout(Duration::from_secs(5));
		drop(watcher);
		let (first, second) = if flipped == 0 {
			(Scheme::Dark, Scheme::Light)
		} else {
			(Scheme::Light, Scheme::Dark)
		};
		assert_eq!(scheme, Ok(Some(first)));
		assert_eq!(back, Ok(Some(second)));
	}

	/// The real registry answers without failing, on any machine.
	#[test]
	fn the_system_can_be_read() {
		let appearance = read_full().appearance;
		assert!((1.0..=2.25).contains(&appearance.text_scale));
	}
}
