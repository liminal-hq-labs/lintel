//! Contrast: each text role on the surfaces it is drawn on, in every theme.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use lintel_tokens::{Rgba, Scheme, Theme, ThemeId, contrast};

/// WCAG 2 AA for text.
const TEXT: f64 = 4.5;
/// WCAG 2 AA for focus rings and other non-text parts.
const NON_TEXT: f64 = 3.0;

/// A pair that misses its target in the vendored design system's own values, with the floor it must
/// still meet. These are findings for the design system, recorded here so the test stays honest.
const KNOWN: &[(&str, &str, &str, f64)] = &[
	("afterglow-light", "status.success", "surface.panel", 4.3),
	("afterglow-light", "status.warning", "surface.panel", 4.3),
	("afterglow-light", "status.success", "surface.sidebar", 4.3),
	("afterglow-light", "status.warning", "surface.sidebar", 4.3),
	("afterglow-light", "status.success", "surface.raised", 4.3),
	("afterglow-light", "status.warning", "surface.raised", 4.3),
	("afterglow-dark", "status.error", "surface.card_hover", 4.2),
	("afterglow-light", "editor.atom", "chrome.bg_shell", 4.0),
];

struct Pair {
	text: (&'static str, Rgba),
	surface: (&'static str, Rgba),
	target: f64,
}

fn pairs(theme: &Theme) -> Vec<Pair> {
	let mut out = Vec::new();
	let flat = |colour: Rgba| theme.flatten(colour);
	let s = &theme.surface;
	let t = &theme.text;
	let mut add = |text: (&'static str, Rgba), surface: (&'static str, Rgba), target: f64| {
		out.push(Pair {
			text: (text.0, flat(text.1)),
			surface: (surface.0, flat(surface.1)),
			target,
		});
	};

	let ordinary = [
		("surface.app", s.app),
		("surface.sidebar", s.sidebar),
		("surface.panel", s.panel),
		("surface.card", s.card),
		("surface.card_hover", s.card_hover),
		("surface.modal", s.modal),
		("surface.input", s.input),
		("surface.raised", s.raised),
		("surface.hover", s.hover),
		("surface.hover_strong", s.hover_strong),
		("surface.chrome", s.chrome),
	];
	for surface in ordinary {
		add(("text.bright", t.bright), surface, TEXT);
		add(("text.primary", t.primary), surface, TEXT);
		add(("text.secondary", t.secondary), surface, TEXT);
		// Dark-theme-only roles: the light theme leaves them at their dark values and does not use them.
		if theme.scheme == Scheme::Dark {
			add(("text.nav", t.nav), surface, TEXT);
			add(("text.soft", t.soft), surface, TEXT);
		}
	}
	// Hints, labels and disabled text sit on the quieter surfaces.
	for surface in &ordinary[..8] {
		add(("text.muted", t.muted), *surface, TEXT);
	}
	for surface in &ordinary[..8] {
		add(("accent.accent", theme.accent.accent), *surface, TEXT);
		add(("text.link", t.link), *surface, TEXT);
		add(
			("accent.interactive", theme.accent.interactive),
			*surface,
			TEXT,
		);
		for (name, colour) in [
			("status.success", theme.status.success),
			("status.warning", theme.status.warning),
			("status.error", theme.status.error),
			("status.info", theme.status.info),
		] {
			add((name, colour), *surface, TEXT);
		}
	}
	// Tooltips and code blocks flip to a dark ground in the light theme.
	let tooltip_text = if theme.scheme == Scheme::Dark {
		t.primary
	} else {
		t.inverse
	};
	add(
		("tooltip text", tooltip_text),
		("surface.tooltip", s.tooltip),
		TEXT,
	);
	for (name, colour) in [
		("syntax.text", theme.syntax.text),
		("syntax.keyword", theme.syntax.keyword),
		("syntax.string", theme.syntax.string),
		("syntax.number", theme.syntax.number),
		("syntax.comment", theme.syntax.comment),
	] {
		add((name, colour), ("surface.code", s.code), TEXT);
	}
	let e = &theme.editor;
	for (name, colour) in [
		("editor.keyword", e.keyword),
		("editor.function", e.function),
		("editor.string", e.string),
		("editor.number", e.number),
		("editor.atom", e.atom),
		("editor.comment", e.comment),
		("editor.definition", e.definition),
		("editor.property", e.property),
		("editor.punct", e.punct),
		("editor.error", e.error),
	] {
		add(
			(name, colour),
			("chrome.bg_shell", theme.chrome.bg_shell),
			TEXT,
		);
	}

	// The sidebar: an unselected item on the rail, under the pointer, and the chosen item's text on its
	// accent wash, each drawn over the rail (`chrome.bg_settings_nav`).
	let rail = flat(theme.chrome.bg_settings_nav);
	let over_rail = |colour: Rgba| colour.over(rail);
	add(("nav text", theme.nav_text()), ("sidebar rail", rail), TEXT);
	add(
		("nav text", theme.nav_text()),
		("sidebar hover", over_rail(theme.surface.hover)),
		TEXT,
	);
	add(
		("text.bright", t.bright),
		("sidebar chosen", over_rail(theme.chrome.accent_soft)),
		TEXT,
	);

	// The chrome.
	let c = &theme.chrome;
	for surface in [
		("chrome.bg_chrome", c.bg_chrome),
		("chrome.bg_menu", c.bg_menu),
		("chrome.bg_raised", c.bg_raised),
		("chrome.bg_shell", c.bg_shell),
		("chrome.bg_settings_pane", c.bg_settings_pane),
		("chrome.bg_settings_nav", c.bg_settings_nav),
		("chrome.field_bg", c.field_bg),
	] {
		add(("chrome.text_primary", c.text_primary), surface, TEXT);
		add(("chrome.text_secondary", c.text_secondary), surface, TEXT);
		add(("chrome.text_muted", c.text_muted), surface, TEXT);
		add(("chrome.accent", c.accent), surface, TEXT);
		add(("chrome.focus_ring", c.focus_ring), surface, NON_TEXT);
	}
	add(
		("chrome.accent_contrast", c.accent_contrast),
		("chrome.accent", c.accent),
		TEXT,
	);
	add(
		("chrome.danger_fg", c.danger_fg),
		("chrome.danger", c.danger),
		TEXT,
	);
	add(
		("chrome.window_close_hover_fg", c.window_close_hover_fg),
		("chrome.window_close_hover_bg", c.window_close_hover_bg),
		TEXT,
	);
	add(
		("chrome.focus_ring_on_accent", c.focus_ring_on_accent),
		("chrome.accent", c.accent),
		NON_TEXT,
	);
	for surface in [
		("surface.app", s.app),
		("surface.panel", s.panel),
		("surface.modal", s.modal),
		("surface.input", s.input),
	] {
		add(
			("accent.focus_ring", theme.accent.focus_ring),
			surface,
			NON_TEXT,
		);
		add(("border.focus", theme.border.focus), surface, NON_TEXT);
	}
	out
}

#[test]
fn every_text_role_meets_its_contrast_on_its_surface_in_every_theme() {
	let mut failures = Vec::new();
	for id in ThemeId::ALL {
		let theme = Theme::load(id).expect("theme loads");
		for pair in pairs(&theme) {
			let ratio = contrast(pair.text.1, pair.surface.1);
			if ratio >= pair.target {
				continue;
			}
			let floor = KNOWN
				.iter()
				.find(|(theme_id, text, surface, _)| {
					*theme_id == id.as_str() && *text == pair.text.0 && *surface == pair.surface.0
				})
				.map(|entry| entry.3);
			match floor {
				Some(floor) if ratio >= floor => {}
				_ => failures.push(format!(
					"{}: {} on {} is {ratio:.2}:1, needs {}",
					id.as_str(),
					pair.text.0,
					pair.surface.0,
					pair.target
				)),
			}
		}
	}
	assert!(
		failures.is_empty(),
		"contrast failures:\n{}",
		failures.join("\n")
	);
}

#[test]
fn the_known_misses_are_still_misses() {
	// If the design system fixes one, the entry should come out of KNOWN.
	for (theme_id, text, surface, _) in KNOWN {
		let theme = Theme::load(ThemeId::parse(theme_id).unwrap()).unwrap();
		let hit = pairs(&theme)
			.into_iter()
			.find(|pair| pair.text.0 == *text && pair.surface.0 == *surface)
			.unwrap_or_else(|| panic!("{theme_id}: {text} on {surface} is not tested"));
		assert!(
			contrast(hit.text.1, hit.surface.1) < hit.target,
			"{theme_id}: {text} on {surface} now passes; remove it from KNOWN"
		);
	}
}
