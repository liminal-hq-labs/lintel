//! Resolution, the shipped themes and the owner's decisions, as tests.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use std::time::Instant;

use lintel_tokens::{Rgba, Scheme, Theme, ThemeId};

fn load(id: ThemeId) -> Theme {
	Theme::load(id).expect("theme loads")
}

#[test]
fn every_token_and_role_resolves_in_every_theme() {
	let mut counts = Vec::new();
	for id in ThemeId::ALL {
		// `load` resolves all colour tokens, the chrome slots and the editor colours, and fails on a
		// dangling `{reference}`, a loop or an unreadable value.
		let theme = load(id);
		counts.push(theme.colour_names().count());
		let roles = theme.surface.entries().len()
			+ theme.text.entries().len()
			+ theme.border.entries().len()
			+ theme.accent.entries().len()
			+ theme.status.entries().len()
			+ theme.syntax.entries().len()
			+ theme.chrome.entries().len()
			+ theme.editor.entries().len();
		assert!(roles == 88, "{}: {roles} roles, expected 88", id.as_str());
	}
	assert!(counts.iter().all(|count| *count == counts[0]), "{counts:?}");
	assert!(counts[0] > 300);
}

#[test]
fn the_default_is_afterglow_and_the_system_picks_light_or_dark() {
	assert_eq!(ThemeId::default(), ThemeId::Afterglow);
	assert_eq!(ThemeId::for_system(Scheme::Dark), ThemeId::AfterglowDark);
	assert_eq!(ThemeId::for_system(Scheme::Light), ThemeId::AfterglowLight);
	assert_eq!(load(ThemeId::AfterglowLight).scheme, Scheme::Light);
	for id in [
		ThemeId::Afterglow,
		ThemeId::AfterglowDark,
		ThemeId::AfterglowCharcoal,
		ThemeId::AfterglowClassic,
	] {
		assert_eq!(load(id).scheme, Scheme::Dark);
	}
	for id in ThemeId::ALL {
		assert_eq!(ThemeId::parse(id.as_str()).unwrap(), id);
	}
	assert!(ThemeId::parse("afterglow-blue").is_err());
}

#[test]
fn the_ladder_runs_from_light_to_darkest_by_the_ground() {
	let grounds: Vec<f64> = ThemeId::LADDER
		.into_iter()
		.map(|id| load(id).surface.app.luminance())
		.collect();
	assert!(
		grounds.windows(2).all(|pair| pair[0] > pair[1]),
		"the ground gets darker down the ladder: {grounds:?}"
	);
	assert_eq!(ThemeId::LADDER[0], ThemeId::AfterglowLight);
	assert_eq!(ThemeId::LADDER[3], ThemeId::Afterglow);
	assert!(!ThemeId::LADDER.contains(&ThemeId::AfterglowClassic));
	for id in ThemeId::LADDER {
		assert!(ThemeId::ALL.contains(&id));
	}
}

#[test]
fn afterglow_charcoal_is_a_neutral_grey_with_the_orange_accent() {
	let theme = load(ThemeId::AfterglowCharcoal);
	assert_eq!(theme.name, "Afterglow charcoal");
	assert_eq!(theme.surface.app, Rgba::rgb(0x1f, 0x1f, 0x1f));
	assert_eq!(theme.accent.accent, theme.colour("brand-orange").unwrap());
	assert_eq!(theme.accent.focus_ring, theme.accent.accent);
	// Every opaque surface is neutral: red, green and blue agree.
	for (name, colour) in theme.surface.entries() {
		if colour.a == 255 && !name.starts_with("bg-deep") {
			assert!(
				colour.r == colour.g && colour.g == colour.b,
				"{name} is {colour}, not a neutral grey"
			);
		}
	}
	for (name, colour) in [
		("text-secondary", theme.text.secondary),
		("text-muted", theme.text.muted),
		("text-nav", theme.text.nav),
	] {
		assert!(
			colour.r == colour.g && colour.g == colour.b,
			"{name} is {colour}"
		);
	}
	// Between Dark and Light: lighter than Afterglow dark's ground, darker than the light theme's.
	let ground = theme.surface.app.luminance();
	assert!(ground > load(ThemeId::AfterglowDark).surface.app.luminance());
	assert!(ground < load(ThemeId::AfterglowLight).surface.app.luminance());
}

#[test]
fn afterglow_has_the_documented_values() {
	let theme = load(ThemeId::Afterglow);
	assert_eq!(theme.surface.app, Rgba::rgb(0x05, 0x05, 0x07));
	assert_eq!(theme.accent.accent, Rgba::rgb(0xff, 0xaa, 0x40));
	assert_eq!(theme.status.error, Rgba::rgb(0xf4, 0x3f, 0x5e));
	assert_eq!(theme.name, "Afterglow");
}

#[test]
fn the_light_theme_overrides_and_the_dark_variants_inherit() {
	let light = load(ThemeId::AfterglowLight);
	assert_eq!(light.surface.app, Rgba::rgb(0xfb, 0xfa, 0xf6));
	assert_eq!(light.status.success, Rgba::rgb(0x15, 0x80, 0x3d));
	// `afterglow-dark` has no value of its own for success, so it takes the base theme's.
	let dark = load(ThemeId::AfterglowDark);
	assert_eq!(dark.status.success, Rgba::rgb(0x2e, 0xc6, 0x6a));
	// References resolve in the theme asked for: accent is `{brand-purple}` there.
	assert_eq!(dark.accent.accent, dark.colour("brand-purple").unwrap());
}

#[test]
fn afterglow_classic_is_navy_cream_and_gold() {
	let theme = load(ThemeId::AfterglowClassic);
	assert_eq!(theme.name, "Afterglow classic");
	assert_eq!(theme.surface.app, Rgba::rgb(0x12, 0x17, 0x41));
	assert_eq!(theme.text.primary, Rgba::rgb(0xff, 0xf3, 0xde));
	assert_eq!(theme.accent.accent, Rgba::rgb(0xe8, 0x99, 0x30));
	assert_eq!(theme.chrome.accent, theme.accent.accent);
	// Every surface, text, border, accent and status role is the classic palette's own, never
	// an inherited Afterglow value.
	let base = load(ThemeId::Afterglow);
	let classic_groups = [
		(theme.surface.entries(), base.surface.entries()),
		(theme.text.entries(), base.text.entries()),
		(theme.border.entries(), base.border.entries()),
		(theme.status.entries(), base.status.entries()),
	];
	for (classic, original) in classic_groups {
		for ((name, value), (_, was)) in classic.into_iter().zip(original) {
			assert_ne!(value, was, "{name} is still Afterglow's");
		}
	}
	for (name, value) in [
		("accent", theme.accent.accent),
		("interactive", theme.accent.interactive),
		("focus-ring", theme.accent.focus_ring),
	] {
		let original = match name {
			"accent" => base.accent.accent,
			"interactive" => base.accent.interactive,
			_ => base.accent.focus_ring,
		};
		assert_ne!(value, original, "{name} is still Afterglow's");
	}
}

#[test]
fn the_owners_sizes_hold() {
	for id in ThemeId::ALL {
		let theme = load(id);
		assert_eq!(theme.base_size, 13.0);
		assert_eq!(theme.font_size.base, 13.0);
		assert_eq!(theme.type_style("ui-base").unwrap().size, 13.0);
		assert_eq!(theme.window.radius, 12.0);
		assert_eq!(theme.window.title_bar_height, 40.0);
		assert_eq!(theme.window.control_size, 28.0);
		assert_eq!(theme.window.settings_nav_width, 220.0);
		assert_eq!(theme.window.status_bar_height, 28.0);
		assert_eq!(theme.spacing.s1, 4.0);
		assert_eq!(theme.radius.card, 16.0);
		assert_eq!(theme.motion.fast_ms, 120);
		assert_eq!(theme.motion.reduced().base_ms, 0);
		assert_eq!(theme.shadow.card.blur, 12.0);
		assert_eq!(theme.shadow.card.colour, Rgba::new(0, 0, 0, 89));
		assert!(theme.fonts.body.starts_with("'Inter'"));
		assert!(theme.fonts.heading.starts_with("'Space Grotesk'"));
		assert!(theme.fonts.mono.starts_with("'JetBrains Mono'"));
	}
}

#[test]
fn chrome_slots_follow_the_theme() {
	let dark = load(ThemeId::Afterglow);
	assert_eq!(dark.chrome.bg_chrome, dark.surface.sidebar);
	assert_eq!(
		dark.chrome.accent_soft,
		dark.accent.accent.with_opacity(0.1)
	);
	assert_eq!(
		dark.chrome.window_close_hover_bg,
		Rgba::rgb(0xc4, 0x2b, 0x1c)
	);
	let light = load(ThemeId::AfterglowLight);
	assert_eq!(light.chrome.bg_chrome, light.surface.sidebar);
	assert_ne!(light.chrome.accent, dark.chrome.accent);
	assert_eq!(light.editor.number, Rgba::rgb(0xb4, 0x23, 0x6b));
}

#[test]
fn loading_takes_two_milliseconds_or_less() {
	// The first load parses the three files; the budget covers it. Debug builds are not held to it.
	let started = Instant::now();
	let theme = load(ThemeId::Afterglow);
	let first = started.elapsed();
	let started = Instant::now();
	let _ = load(ThemeId::AfterglowLight);
	let second = started.elapsed();
	assert!(theme.colour("accent").is_some());
	println!("first load {first:?}, second load {second:?}");
	if !cfg!(debug_assertions) {
		assert!(first.as_micros() <= 2000, "first load took {first:?}");
		assert!(second.as_micros() <= 2000, "second load took {second:?}");
	}
}
