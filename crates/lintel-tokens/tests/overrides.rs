//! App-level overrides: validation, propagation, and the contrast gate on the resolved result.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use lintel_tokens::{OverrideError, Rgba, Theme, ThemeId, ThemeOverride, contrast};

fn with(pairs: &[(&str, &str)]) -> ThemeOverride {
	ThemeOverride::from_pairs(pairs.iter().copied()).expect("a valid override")
}

#[test]
fn no_override_and_an_empty_one_leave_every_theme_as_it_was() {
	for id in ThemeId::ALL {
		let plain = Theme::load(id).unwrap();
		for over in [None, Some(&ThemeOverride::new())] {
			let theme = Theme::load_with(id, over).expect("loads");
			assert_eq!(theme.snapshot(), plain.snapshot(), "{}", id.as_str());
			assert!(!theme.override_applied());
		}
	}
}

#[test]
fn an_override_applies_over_every_theme() {
	// A brand colour no text sits in, so it holds on the light theme as well as the dark ones.
	let over = with(&[("accent.brand_pink", "#40c0ff")]);
	for id in ThemeId::ALL {
		let theme = Theme::load_with(id, Some(&over)).expect("a brand colour is fine");
		assert!(theme.override_applied(), "{}", id.as_str());
		assert_eq!(theme.accent.brand_pink, Rgba::rgb(0x40, 0xc0, 0xff));
	}
}

#[test]
fn a_token_role_carries_what_is_derived_from_it() {
	let over = with(&[("accent.accent", "#40c0ff")]);
	let theme = Theme::load_with(ThemeId::AfterglowCharcoal, Some(&over)).unwrap();
	let accent = Rgba::rgb(0x40, 0xc0, 0xff);
	assert_eq!(theme.chrome.accent, accent);
	assert_eq!(theme.chrome.accent_soft, accent.with_opacity(0.1));
	assert_eq!(theme.colour("accent"), Some(accent));
	// Focus and brand orange are their own tokens and stay as they were.
	assert_eq!(
		theme.accent.focus_ring,
		Theme::load(ThemeId::AfterglowCharcoal)
			.unwrap()
			.accent
			.focus_ring
	);
}

#[test]
fn a_chrome_slot_changes_only_that_slot() {
	let over = with(&[("chrome.accent", "#40c0ff")]);
	let theme = Theme::load_with(ThemeId::Afterglow, Some(&over)).unwrap();
	let plain = Theme::load(ThemeId::Afterglow).unwrap();
	assert_eq!(theme.chrome.accent, Rgba::rgb(0x40, 0xc0, 0xff));
	assert_eq!(theme.accent.accent, plain.accent.accent);
	assert_eq!(theme.chrome.accent_soft, plain.chrome.accent_soft);
}

#[test]
fn true_black_is_an_override_that_passes_on_the_dark_themes() {
	let over = with(&[("surface.app", "#000000")]);
	for id in [
		ThemeId::Afterglow,
		ThemeId::AfterglowDark,
		ThemeId::AfterglowCharcoal,
		ThemeId::AfterglowClassic,
	] {
		let theme = Theme::load_with(id, Some(&over))
			.unwrap_or_else(|error| panic!("{}: {error}", id.as_str()));
		assert_eq!(theme.surface.app, Rgba::rgb(0, 0, 0));
		assert_eq!(theme.chrome.bg_shell, Rgba::rgb(0, 0, 0), "chrome follows");
	}
}

#[test]
fn the_other_charcoal_ground_passes_too_and_the_rest_of_the_palette_follows_it() {
	let over = with(&[("surface.app", "#2b2b2b")]);
	let theme = Theme::load_with(ThemeId::AfterglowCharcoal, Some(&over)).expect("passes");
	let plain = Theme::load(ThemeId::AfterglowCharcoal).unwrap();
	assert_eq!(theme.surface.app, Rgba::rgb(0x2b, 0x2b, 0x2b));
	// Everything mixed from the ground is lighter by the same steps.
	assert!(theme.surface.panel.luminance() > plain.surface.panel.luminance());
	assert!(theme.surface.modal.luminance() > plain.surface.modal.luminance());
}

#[test]
fn an_unknown_role_and_an_unreadable_colour_are_rejected_when_the_override_is_built() {
	let mut over = ThemeOverride::new();
	assert!(matches!(
		over.set_text("surface.floor", "#000"),
		Err(OverrideError::UnknownRole { name }) if name == "surface.floor"
	));
	assert!(matches!(
		over.set_text("surface.app", "#12"),
		Err(OverrideError::BadColour { .. })
	));
	assert!(over.is_empty());
	assert!(ThemeOverride::roles().contains(&"chrome.focus_ring".to_string()));
}

#[test]
fn text_that_disappears_into_its_ground_is_rejected_and_reported() {
	let over = with(&[("text.primary", "#202020")]);
	let Err(OverrideError::Contrast { theme, findings }) =
		Theme::load_with(ThemeId::AfterglowCharcoal, Some(&over))
	else {
		panic!("dark text on a dark ground must not be accepted");
	};
	assert_eq!(theme, "afterglow-charcoal");
	assert!(
		findings
			.iter()
			.any(|f| f.foreground == "text.primary" && f.background == "surface.app")
	);
	for finding in &findings {
		assert!(finding.ratio < finding.needs && finding.ratio < finding.was);
	}
	let text = OverrideError::Contrast { theme, findings }.to_string();
	assert!(text.contains("text.primary on surface.app"), "{text}");
}

#[test]
fn a_focus_ring_that_cannot_be_seen_is_rejected() {
	let over = with(&[("accent.focus_ring", "#202020")]);
	let Err(OverrideError::Contrast { findings, .. }) =
		Theme::load_with(ThemeId::AfterglowCharcoal, Some(&over))
	else {
		panic!("a ring the colour of the ground must not be accepted");
	};
	assert!(
		findings
			.iter()
			.any(|f| f.foreground == "accent.focus_ring" && f.needs == 3.0)
	);
	let over = with(&[("chrome.focus_ring", "#202020")]);
	assert!(matches!(
		Theme::load_with(ThemeId::Afterglow, Some(&over)),
		Err(OverrideError::Contrast { .. })
	));
}

#[test]
fn a_ground_that_breaks_the_text_on_it_is_rejected_whichever_way_round() {
	// A white ground under the light text of a dark theme, and a black one under the light theme's text.
	for (id, ground) in [
		(ThemeId::Afterglow, "#ffffff"),
		(ThemeId::AfterglowLight, "#000000"),
	] {
		let over = with(&[("surface.app", ground)]);
		assert!(
			matches!(
				Theme::load_with(id, Some(&over)),
				Err(OverrideError::Contrast { .. })
			),
			"{} on {ground}",
			id.as_str()
		);
	}
}

#[test]
fn a_pair_the_theme_already_misses_is_not_asked_to_improve_but_may_not_get_worse() {
	// Afterglow light's success text on the panel is a known 4.3:1 (see contrast.rs): untouched here.
	assert!(
		Theme::load_with(
			ThemeId::AfterglowLight,
			Some(&with(&[("accent.accent", "#1a56c4")]))
		)
		.is_ok()
	);
	let worse = with(&[("status.success", "#4ca06a")]);
	let Err(OverrideError::Contrast { findings, .. }) =
		Theme::load_with(ThemeId::AfterglowLight, Some(&worse))
	else {
		panic!("a paler success green on paper is worse than the shipped one");
	};
	assert!(findings.iter().all(|f| f.foreground == "status.success"));
}

#[test]
fn the_resolved_result_is_what_is_checked() {
	// Overriding the ground moves the chrome's shell too: the check sees the chrome's text on it.
	let over = with(&[("surface.app", "#9a9a9a")]);
	let result = Theme::load_with(ThemeId::AfterglowCharcoal, Some(&over));
	let Err(OverrideError::Contrast { findings, .. }) = result else {
		panic!("a mid grey ground cannot hold light text");
	};
	assert!(
		findings
			.iter()
			.any(|f| f.background == "chrome.bg_shell" || f.background == "surface.app")
	);
	let plain = Theme::load(ThemeId::AfterglowCharcoal).unwrap();
	assert!(contrast(plain.text.primary, plain.surface.app) > 4.5);
}
