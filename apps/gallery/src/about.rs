// The gallery's About window: what it says, and how its links open.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The gallery's About window (UIK-229): the [`AboutModel`] the toolkit's `AboutDialog` shows, and
//! the function that opens its links in the desktop's own browser.

use lintel_i18n::{UiText, msg, t};
use lintel_widgets::about::{AboutArt, AboutModel};

use crate::settings::Settings;

/// The master of the Lintel icon the About window's art draws (`assets/icon.svg`).
const ICON_MASTER: &str = include_str!("../../../assets/icon.svg");

/// What the gallery's About window says, for the running settings.
pub fn model(settings: &Settings) -> AboutModel {
	let platform = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
	model_on(settings, platform)
}

/// [`model`] for a named platform, so a golden drawn on one system is the same on another.
pub fn model_on(settings: &Settings, platform: String) -> AboutModel {
	let version = env!("CARGO_PKG_VERSION");
	let build = if cfg!(debug_assertions) {
		"debug"
	} else {
		"release"
	};
	let renderer = t(settings.renderer.label()).resolve();
	AboutModel {
		title: t(msg::GALLERY_ABOUT_TITLE),
		name: t(msg::GALLERY_ABOUT_NAME),
		tagline: t(msg::GALLERY_ABOUT_TAGLINE),
		art: AboutArt::Mark(ICON_MASTER),
		version: format!(
			"{} {version} ({build})",
			t(msg::GALLERY_ABOUT_FACT_VERSION).resolve()
		),
		copy_text: format!("Lintel {version} ({build}) · {platform} · {renderer}"),
		summary: t(msg::GALLERY_ABOUT_SUMMARY),
		facts: vec![
			(t(msg::GALLERY_ABOUT_FACT_VERSION), version.to_string()),
			(t(msg::GALLERY_ABOUT_FACT_BUILD), build.to_string()),
			(t(msg::GALLERY_ABOUT_FACT_RENDERER), renderer),
			(t(msg::GALLERY_ABOUT_FACT_PLATFORM), platform),
		],
		credits: vec![
			(
				t(msg::GALLERY_ABOUT_ROLE_DESIGN),
				t(msg::GALLERY_ABOUT_CREDIT_DESIGN),
			),
			(
				t(msg::GALLERY_ABOUT_ROLE_CODE),
				t(msg::GALLERY_ABOUT_CREDIT_CODE),
			),
			(
				t(msg::GALLERY_ABOUT_ROLE_FONTS),
				t(msg::GALLERY_ABOUT_CREDIT_FONTS),
			),
			(
				t(msg::GALLERY_ABOUT_ROLE_RENDERING),
				t(msg::GALLERY_ABOUT_CREDIT_RENDERING),
			),
			(
				t(msg::GALLERY_ABOUT_ROLE_ACCESSIBILITY),
				t(msg::GALLERY_ABOUT_CREDIT_ACCESSIBILITY),
			),
		],
		licence: t(msg::GALLERY_ABOUT_LICENCE),
		licence_notes: vec![t(msg::GALLERY_ABOUT_LICENCE_FONTS)],
		third_party: Vec::new(),
		links: vec![
			(
				t(msg::GALLERY_ABOUT_LINK_SOURCE),
				"https://github.com/liminal-hq-labs/lintel".to_string(),
			),
			(
				t(msg::GALLERY_ABOUT_LINK_CHARTER),
				"https://github.com/liminal-hq-labs/.github/blob/main/docs/labs-charter.md"
					.to_string(),
			),
			(
				t(msg::GALLERY_ABOUT_LINK_HOME),
				"https://github.com/liminal-hq".to_string(),
			),
		],
		footer: t(msg::GALLERY_ABOUT_FOOTER),
	}
}

/// Opens `url` in the desktop's browser: `xdg-open` on Linux, `start` on Windows, `open` on
/// macOS. It does not wait, and a desktop with no opener does nothing.
pub fn open_url(url: &str) {
	#[cfg(target_os = "windows")]
	let opener = std::process::Command::new("cmd")
		.args(["/C", "start", "", url])
		.spawn();
	#[cfg(target_os = "macos")]
	let opener = std::process::Command::new("open").arg(url).spawn();
	#[cfg(all(unix, not(target_os = "macos")))]
	let opener = std::process::Command::new("xdg-open").arg(url).spawn();
	if let Err(error) = opener {
		eprintln!("could not open {url}: {error}");
	}
}

/// The About window's title, for the tests that look for it.
pub fn title() -> UiText {
	t(msg::GALLERY_ABOUT_TITLE)
}
