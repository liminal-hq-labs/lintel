//! App-level colour overrides: a partial map of roles to colours, laid over any theme.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use std::collections::BTreeMap;
use std::fmt;

use crate::colour::{Rgba, contrast};
use crate::error::TokenError;
use crate::roles::{Accents, Borders, Chrome, Editor, Status, Surfaces, Syntax, TextColours};
use crate::theme::{Scheme, Theme};

/// WCAG 2 AA for text.
const TEXT: f64 = 4.5;
/// WCAG 2 AA for the focus ring and other non-text parts.
const NON_TEXT: f64 = 3.0;

/// How close to a pair's starting ratio counts as no worse (rounding in the eighth bit).
const SLACK: f64 = 0.005;

/// The groups of roles an override can name, and the token (or slot) names of each.
const GROUPS: [(&str, &[&str], &[&str]); 8] = [
	("surface", Surfaces::FIELDS, Surfaces::KEYS),
	("text", TextColours::FIELDS, TextColours::KEYS),
	("border", Borders::FIELDS, Borders::KEYS),
	("accent", Accents::FIELDS, Accents::KEYS),
	("status", Status::FIELDS, Status::KEYS),
	("syntax", Syntax::FIELDS, Syntax::KEYS),
	("chrome", Chrome::FIELDS, Chrome::KEYS),
	("editor", Editor::FIELDS, Editor::KEYS),
];

/// A partial map of roles to colours, applied over any theme.
///
/// A role is named `group.field`, as the theme's own fields are: `surface.app`, `text.primary`,
/// `accent.focus_ring`, `chrome.accent`. A hyphen reads as an underscore (`accent.focus-ring`), and
/// case is ignored. The groups are `surface`, `text`, `border`, `accent`, `status`, `syntax`,
/// `chrome` and `editor`; [`ThemeOverride::roles`] lists every name.
///
/// An override of a `surface`, `text`, `border`, `accent`, `status` or `syntax` role changes the
/// design token behind it, so everything derived from that token follows: overriding
/// `surface.app` moves the colours mixed from it, and overriding `accent.accent` moves the chrome's
/// accent and its soft wash. An override of a `chrome` or `editor` role changes that one slot only,
/// and wins over a change that reached it through its token.
///
/// Apply one with [`Theme::load_with`], or give it to a running app with
/// `Command::set_theme_override`. It is re-applied each time the theme changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThemeOverride {
	colours: BTreeMap<String, Rgba>,
}

impl ThemeOverride {
	/// An override that changes nothing.
	pub fn new() -> ThemeOverride {
		ThemeOverride::default()
	}

	/// Every role name an override accepts, as `group.field`.
	pub fn roles() -> Vec<String> {
		GROUPS
			.iter()
			.flat_map(|(group, fields, _)| {
				fields.iter().map(move |field| format!("{group}.{field}"))
			})
			.collect()
	}

	/// Sets a role to a colour. Fails for a role name that is not one of [`roles`](Self::roles).
	pub fn set(&mut self, role: &str, colour: Rgba) -> Result<(), OverrideError> {
		let name = canonical(role)?;
		self.colours.insert(name, colour);
		Ok(())
	}

	/// Sets a role to a colour written as `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(...)` or
	/// `rgba(...)`. Fails for an unknown role or an unreadable colour.
	pub fn set_text(&mut self, role: &str, colour: &str) -> Result<(), OverrideError> {
		let name = canonical(role)?;
		let parsed = Rgba::parse(colour).ok_or_else(|| OverrideError::BadColour {
			role: name.clone(),
			value: colour.to_string(),
		})?;
		self.colours.insert(name, parsed);
		Ok(())
	}

	/// An override from `(role, colour text)` pairs. The first bad entry is the error; use
	/// [`ThemeOverride::set_text`] one by one to collect them all.
	pub fn from_pairs<'a>(
		pairs: impl IntoIterator<Item = (&'a str, &'a str)>,
	) -> Result<ThemeOverride, OverrideError> {
		let mut out = ThemeOverride::new();
		for (role, colour) in pairs {
			out.set_text(role, colour)?;
		}
		Ok(out)
	}

	/// Takes a role back out. Returns whether it was set.
	pub fn remove(&mut self, role: &str) -> bool {
		canonical(role).is_ok_and(|name| self.colours.remove(&name).is_some())
	}

	/// The colour set for a role, if any.
	pub fn get(&self, role: &str) -> Option<Rgba> {
		self.colours.get(&canonical(role).ok()?).copied()
	}

	/// Every role set, with its colour, sorted by name.
	pub fn entries(&self) -> impl Iterator<Item = (&str, Rgba)> {
		self.colours
			.iter()
			.map(|(name, colour)| (name.as_str(), *colour))
	}

	/// How many roles are set.
	pub fn len(&self) -> usize {
		self.colours.len()
	}

	/// Whether no role is set.
	pub fn is_empty(&self) -> bool {
		self.colours.is_empty()
	}

	/// The token-level changes: design token name to colour text. These go under the theme's own
	/// values, so references and mixes resolve against them.
	pub(crate) fn token_changes(&self) -> BTreeMap<String, String> {
		let mut out = BTreeMap::new();
		for (name, colour) in &self.colours {
			let Some((group, field)) = name.split_once('.') else {
				continue;
			};
			if matches!(group, "chrome" | "editor") {
				continue;
			}
			if let Some(key) = key_of(group, field) {
				out.insert(key.to_string(), colour.to_hex());
			}
		}
		out
	}

	/// Sets the `chrome` and `editor` slots on a resolved theme.
	pub(crate) fn apply_slots(&self, theme: &mut Theme) {
		for (name, colour) in &self.colours {
			match name.split_once('.') {
				Some(("chrome", field)) => {
					theme.chrome.set(field, *colour);
				}
				Some(("editor", field)) => {
					theme.editor.set(field, *colour);
				}
				_ => {}
			}
		}
	}
}

/// The design token (or slot) name behind `group.field`.
fn key_of(group: &str, field: &str) -> Option<&'static str> {
	let (_, fields, keys) = GROUPS.iter().find(|(name, ..)| *name == group)?;
	let index = fields.iter().position(|candidate| *candidate == field)?;
	Some(keys[index])
}

/// A role name as written in an override, in its canonical `group.field` form.
fn canonical(role: &str) -> Result<String, OverrideError> {
	let name = role.trim().to_ascii_lowercase().replace('-', "_");
	let known = name
		.split_once('.')
		.is_some_and(|(group, field)| key_of(group, field).is_some());
	if known {
		Ok(name)
	} else {
		Err(OverrideError::UnknownRole {
			name: role.to_string(),
		})
	}
}

/// One text or focus-ring pair an override pushed below its minimum.
#[derive(Clone, Debug, PartialEq)]
pub struct ContrastFinding {
	/// The foreground role, such as `text.primary`.
	pub foreground: &'static str,
	/// The ground it is drawn on, such as `surface.panel`.
	pub background: &'static str,
	/// The contrast ratio the resolved theme has.
	pub ratio: f64,
	/// The ratio this pair needs: 4.5 for text, 3 for the focus ring.
	pub needs: f64,
	/// The ratio the theme had without the override.
	pub was: f64,
}

impl fmt::Display for ContrastFinding {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(
			f,
			"{} on {} is {:.2}:1 (was {:.2}:1, needs {})",
			self.foreground, self.background, self.ratio, self.was, self.needs
		)
	}
}

/// Why an override was not applied.
#[derive(Clone, Debug, PartialEq)]
pub enum OverrideError {
	/// A role name that is not one of [`ThemeOverride::roles`].
	UnknownRole {
		/// The name as given.
		name: String,
	},
	/// A colour that cannot be read.
	BadColour {
		/// The role.
		role: String,
		/// The text as given.
		value: String,
	},
	/// The resolved theme has text or a focus ring below its minimum, and worse than the theme
	/// without the override.
	Contrast {
		/// The theme the override was checked on.
		theme: String,
		/// Every pair that broke.
		findings: Vec<ContrastFinding>,
	},
	/// The theme itself did not load.
	Theme(String),
}

impl fmt::Display for OverrideError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			OverrideError::UnknownRole { name } => {
				write!(
					f,
					"`{name}` is not a theme role (a role is `group.field`, such as `surface.app`)"
				)
			}
			OverrideError::BadColour { role, value } => {
				write!(f, "`{role}` is set to `{value}`, which is not a colour")
			}
			OverrideError::Contrast { theme, findings } => {
				write!(
					f,
					"the override breaks contrast on {theme}: {}",
					findings
						.iter()
						.map(ToString::to_string)
						.collect::<Vec<_>>()
						.join("; ")
				)
			}
			OverrideError::Theme(message) => write!(f, "{message}"),
		}
	}
}

impl std::error::Error for OverrideError {}

impl From<TokenError> for OverrideError {
	fn from(error: TokenError) -> OverrideError {
		OverrideError::Theme(error.to_string())
	}
}

struct Pair {
	foreground: &'static str,
	background: &'static str,
	ratio: f64,
	needs: f64,
}

/// The text and focus ring pairs a theme must keep: the roles for body, secondary and muted text,
/// links, the accent and the status colours on the surfaces they sit on, the window chrome's own
/// text, and the focus ring.
fn pairs(theme: &Theme) -> Vec<Pair> {
	let mut out = Vec::new();
	let flat = |colour: Rgba| theme.flatten(colour);
	let mut add =
		|foreground: (&'static str, Rgba), background: (&'static str, Rgba), needs: f64| {
			out.push(Pair {
				foreground: foreground.0,
				background: background.0,
				ratio: contrast(flat(foreground.1), flat(background.1)),
				needs,
			});
		};
	let (s, t, c, a) = (&theme.surface, &theme.text, &theme.chrome, &theme.accent);
	let ordinary = [
		("surface.app", s.app),
		("surface.sidebar", s.sidebar),
		("surface.panel", s.panel),
		("surface.card", s.card),
		("surface.card_hover", s.card_hover),
		("surface.modal", s.modal),
		("surface.input", s.input),
		("surface.raised", s.raised),
	];
	for surface in ordinary {
		add(("text.bright", t.bright), surface, TEXT);
		add(("text.primary", t.primary), surface, TEXT);
		add(("text.secondary", t.secondary), surface, TEXT);
		add(("text.muted", t.muted), surface, TEXT);
		add(("text.link", t.link), surface, TEXT);
		add(("accent.accent", a.accent), surface, TEXT);
		for (name, colour) in [
			("status.success", theme.status.success),
			("status.warning", theme.status.warning),
			("status.error", theme.status.error),
			("status.info", theme.status.info),
		] {
			add((name, colour), surface, TEXT);
		}
	}
	let tooltip_text = if theme.scheme == Scheme::Dark {
		t.primary
	} else {
		t.inverse
	};
	add(
		("text.primary", tooltip_text),
		("surface.tooltip", s.tooltip),
		TEXT,
	);
	let chrome_surfaces = [
		("chrome.bg_chrome", c.bg_chrome),
		("chrome.bg_menu", c.bg_menu),
		("chrome.bg_raised", c.bg_raised),
		("chrome.bg_shell", c.bg_shell),
		("chrome.bg_settings_pane", c.bg_settings_pane),
		("chrome.bg_settings_nav", c.bg_settings_nav),
		("chrome.field_bg", c.field_bg),
	];
	for surface in chrome_surfaces {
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
		add(("accent.focus_ring", a.focus_ring), surface, NON_TEXT);
		add(("border.focus", theme.border.focus), surface, NON_TEXT);
	}
	out
}

/// The text and focus ring pairs in `theme` that fall below their minimum (4.5:1 for text, 3:1
/// for the focus ring) and are worse than they are in `baseline`, the same theme without an
/// override. A pair the shipped theme already misses is held where it was, not asked to improve.
pub fn contrast_findings(theme: &Theme, baseline: &Theme) -> Vec<ContrastFinding> {
	let before = pairs(baseline);
	pairs(theme)
		.into_iter()
		.filter_map(|pair| {
			let was = before
				.iter()
				.find(|old| old.foreground == pair.foreground && old.background == pair.background)
				.map_or(f64::INFINITY, |old| old.ratio);
			(pair.ratio < pair.needs && pair.ratio < was - SLACK).then_some(ContrastFinding {
				foreground: pair.foreground,
				background: pair.background,
				ratio: pair.ratio,
				needs: pair.needs,
				was,
			})
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_role_name_is_listed_once() {
		let roles = ThemeOverride::roles();
		assert_eq!(roles.len(), 88);
		let mut sorted = roles.clone();
		sorted.sort();
		sorted.dedup();
		assert_eq!(sorted.len(), 88);
		assert!(roles.contains(&"surface.app".to_string()));
		assert!(roles.contains(&"accent.focus_ring".to_string()));
	}

	#[test]
	fn names_are_checked_and_tidied() {
		let mut over = ThemeOverride::new();
		over.set_text("Accent.Focus-Ring", "#ffffff").unwrap();
		assert_eq!(
			over.get("accent.focus_ring"),
			Some(Rgba::rgb(255, 255, 255))
		);
		assert!(matches!(
			over.set_text("surface.nowhere", "#fff"),
			Err(OverrideError::UnknownRole { .. })
		));
		assert!(matches!(
			over.set_text("app", "#fff"),
			Err(OverrideError::UnknownRole { .. })
		));
		assert!(matches!(
			over.set_text("surface.app", "mauve"),
			Err(OverrideError::BadColour { .. })
		));
		assert_eq!(over.len(), 1);
		assert!(over.remove("accent.focus_ring"));
		assert!(over.is_empty());
	}
}
