//! Themes: loading, reference resolution and the resolved result.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::sync::OnceLock;

use crate::colour::Rgba;
use crate::error::TokenError;
use crate::metrics::{
	Blur, FontSizes, Fonts, Layout, Motion, Radius, Shadows, Spacing, TypeStyle, WindowMetrics,
	build_type_styles,
};
use crate::overrides::{OverrideError, ThemeOverride, contrast_findings};
use crate::roles::{Accents, Borders, Chrome, Editor, Status, Surfaces, Syntax, TextColours};
use crate::source::{self, ColorValue, Overlay, Settings, Tokens};

const TOKENS_JSON: &str = include_str!("../../../themes/tokens.json");
const SETTINGS_JSON: &str = include_str!("../../../themes/lintel.json");
const CLASSIC_JSON: &str = include_str!("../../../themes/afterglow-classic.json");
const CHARCOAL_JSON: &str = include_str!("../../../themes/afterglow-charcoal.json");

/// The deepest chain of `{reference}` values the resolver follows.
const MAX_DEPTH: u32 = 16;

/// The themes Lintel ships.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ThemeId {
	/// The default: dark, from the design system's base theme.
	#[default]
	Afterglow,
	/// The Dark theme: indigo-black surfaces with a purple accent.
	AfterglowDark,
	/// A neutral grey ground with the orange accent, between Dark and Light.
	AfterglowCharcoal,
	/// The light theme, which the default follows when the system is light.
	AfterglowLight,
	/// The boot palette: navy, cream and gold. Opt-in.
	AfterglowClassic,
}

impl ThemeId {
	/// Every shipped theme, the default first.
	pub const ALL: [ThemeId; 5] = [
		ThemeId::Afterglow,
		ThemeId::AfterglowDark,
		ThemeId::AfterglowCharcoal,
		ThemeId::AfterglowLight,
		ThemeId::AfterglowClassic,
	];

	/// The id as written in the files and in settings.
	pub const fn as_str(self) -> &'static str {
		match self {
			ThemeId::Afterglow => "afterglow",
			ThemeId::AfterglowDark => "afterglow-dark",
			ThemeId::AfterglowCharcoal => "afterglow-charcoal",
			ThemeId::AfterglowLight => "afterglow-light",
			ThemeId::AfterglowClassic => "afterglow-classic",
		}
	}

	/// Reads an id, as [`as_str`](ThemeId::as_str) writes it.
	pub fn parse(id: &str) -> Result<ThemeId, TokenError> {
		ThemeId::ALL
			.into_iter()
			.find(|candidate| candidate.as_str() == id)
			.ok_or_else(|| TokenError::UnknownTheme { id: id.to_string() })
	}

	/// Whether the theme is light or dark.
	pub const fn scheme(self) -> Scheme {
		match self {
			ThemeId::AfterglowLight => Scheme::Light,
			_ => Scheme::Dark,
		}
	}

	/// The ladder a theme menu offers, lightest to darkest: Afterglow light, Afterglow charcoal,
	/// Afterglow dark, Afterglow. The opt-in classic palette is not on it.
	pub const LADDER: [ThemeId; 4] = [
		ThemeId::AfterglowLight,
		ThemeId::AfterglowCharcoal,
		ThemeId::AfterglowDark,
		ThemeId::Afterglow,
	];

	/// The theme "system" means: Afterglow dark for a dark desktop, Afterglow light for a light one.
	pub const fn for_system(scheme: Scheme) -> ThemeId {
		match scheme {
			Scheme::Dark => ThemeId::AfterglowDark,
			Scheme::Light => ThemeId::AfterglowLight,
		}
	}
}

/// Light or dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scheme {
	/// A dark theme.
	Dark,
	/// A light theme.
	Light,
}

/// Everything parsed once from the three files.
struct Sources {
	tokens: Tokens,
	settings: Settings,
	classic: Overlay,
	charcoal: Overlay,
}

impl Sources {
	/// The overlay file a theme is carried in, when it is not one of the design system's own themes.
	fn overlay(&self, id: ThemeId) -> Option<&Overlay> {
		match id {
			ThemeId::AfterglowClassic => Some(&self.classic),
			ThemeId::AfterglowCharcoal => Some(&self.charcoal),
			_ => None,
		}
	}
}

fn sources() -> Result<&'static Sources, TokenError> {
	static SOURCES: OnceLock<Result<Sources, String>> = OnceLock::new();
	let loaded = SOURCES.get_or_init(|| {
		let read = || -> Result<Sources, TokenError> {
			Ok(Sources {
				tokens: source::parse("themes/tokens.json", TOKENS_JSON)?,
				settings: source::parse("themes/lintel.json", SETTINGS_JSON)?,
				classic: source::parse("themes/afterglow-classic.json", CLASSIC_JSON)?,
				charcoal: source::parse("themes/afterglow-charcoal.json", CHARCOAL_JSON)?,
			})
		};
		read().map_err(|error| error.to_string())
	});
	match loaded {
		Ok(sources) => Ok(sources),
		Err(message) => Err(TokenError::Json {
			file: "themes",
			message: message.clone(),
		}),
	}
}

/// What a value is read against: the token list, one theme's overrides and its id.
struct Context<'a> {
	tokens: HashMap<&'a str, &'a ColorValue>,
	overlay: Option<&'a BTreeMap<String, String>>,
	theme: &'a str,
}

impl Context<'_> {
	fn token_text(&self, name: &str) -> Option<&str> {
		if let Some(text) = self.overlay.and_then(|overlay| overlay.get(name)) {
			return Some(text);
		}
		self.tokens.get(name)?.text_for(self.theme)
	}

	/// Reads a colour expression: a colour, a `{reference}`, or `mix(expression N%, expression)`.
	fn eval(&self, text: &str, name: &str, depth: u32) -> Result<Rgba, TokenError> {
		if depth > MAX_DEPTH {
			return Err(TokenError::ReferenceLoop {
				name: name.to_string(),
			});
		}
		let text = text.trim();
		let bad = || TokenError::BadValue {
			name: name.to_string(),
			value: text.to_string(),
		};
		if let Some(reference) = text
			.strip_prefix('{')
			.and_then(|rest| rest.strip_suffix('}'))
		{
			let next = self
				.token_text(reference)
				.ok_or_else(|| TokenError::Missing {
					name: reference.to_string(),
				})?;
			return self.eval(next, reference, depth + 1);
		}
		if let Some(inner) = text
			.strip_prefix("mix(")
			.and_then(|rest| rest.strip_suffix(')'))
		{
			let (first, second) = split_top_level(inner).ok_or_else(bad)?;
			let (expression, percent) = first.trim().rsplit_once(' ').ok_or_else(bad)?;
			let percent: f32 = percent
				.trim()
				.strip_suffix('%')
				.and_then(|number| number.parse().ok())
				.ok_or_else(bad)?;
			let first = self.eval(expression, name, depth + 1)?;
			let second = self.eval(second, name, depth + 1)?;
			return Ok(first.mix(percent, second));
		}
		Rgba::parse(text).ok_or_else(bad)
	}

	fn eval_value(&self, name: &str, value: &ColorValue) -> Result<Rgba, TokenError> {
		let text = value
			.text_for(self.theme)
			.ok_or_else(|| TokenError::Missing {
				name: name.to_string(),
			})?;
		self.eval(text, name, 0)
	}
}

/// Splits `a, b` at the first comma outside parentheses.
fn split_top_level(text: &str) -> Option<(&str, &str)> {
	let mut depth = 0u32;
	for (index, character) in text.char_indices() {
		match character {
			'(' => depth += 1,
			')' => depth = depth.checked_sub(1)?,
			',' if depth == 0 => return Some((&text[..index], &text[index + 1..])),
			_ => {}
		}
	}
	None
}

/// A fully resolved theme: colours by role, and the measures every theme shares.
#[derive(Clone, Debug)]
pub struct Theme {
	/// Which theme this is.
	pub id: ThemeId,
	/// Its display name, such as `Afterglow light`.
	pub name: String,
	/// Light or dark.
	pub scheme: Scheme,
	/// Backgrounds.
	pub surface: Surfaces,
	/// Text colours.
	pub text: TextColours,
	/// Borders.
	pub border: Borders,
	/// Accent, interactive, focus and brand colours.
	pub accent: Accents,
	/// Status colours.
	pub status: Status,
	/// Syntax colours for code blocks.
	pub syntax: Syntax,
	/// The window chrome's colour slots (`--lic-*`).
	pub chrome: Chrome,
	/// The editor's syntax colours.
	pub editor: Editor,
	/// The 4 px spacing grid, in pixels.
	pub spacing: Spacing,
	/// Corner radii, in pixels.
	pub radius: Radius,
	/// Fixed layout measures, in pixels.
	pub layout: Layout,
	/// The font size scale, in pixels.
	pub font_size: FontSizes,
	/// Backdrop blur radii, in pixels.
	pub blur: Blur,
	/// Shadows.
	pub shadow: Shadows,
	/// Font families.
	pub fonts: Fonts,
	/// Every named text style.
	pub type_styles: Vec<TypeStyle>,
	/// Motion durations and curves.
	pub motion: Motion,
	/// The window frame and title bar measures.
	pub window: WindowMetrics,
	/// The interface's base text size in pixels (13).
	pub base_size: f32,
	colours: BTreeMap<String, Rgba>,
	overridden: bool,
}

impl Theme {
	/// Loads and resolves a theme. Every colour token is resolved, so a dangling reference fails here.
	pub fn load(id: ThemeId) -> Result<Theme, TokenError> {
		Theme::resolve(id, None)
	}

	/// Loads a theme with an app-level override laid over it, or none. The resolved result is
	/// checked: an override that takes text below 4.5:1 or the focus ring below 3:1, and so makes
	/// the theme worse than it was, is an [`OverrideError::Contrast`] naming each pair, and no
	/// theme is returned. An empty override is no override.
	pub fn load_with(
		id: ThemeId,
		theme_override: Option<&ThemeOverride>,
	) -> Result<Theme, OverrideError> {
		let Some(theme_override) = theme_override.filter(|over| !over.is_empty()) else {
			return Ok(Theme::load(id)?);
		};
		let base = Theme::load(id)?;
		let theme = Theme::resolve(id, Some(theme_override))?;
		let findings = contrast_findings(&theme, &base);
		if findings.is_empty() {
			Ok(theme)
		} else {
			Err(OverrideError::Contrast {
				theme: id.as_str().to_string(),
				findings,
			})
		}
	}

	/// Whether an app-level override is applied over this theme.
	pub fn override_applied(&self) -> bool {
		self.overridden
	}

	fn resolve(id: ThemeId, theme_override: Option<&ThemeOverride>) -> Result<Theme, TokenError> {
		let loaded = sources()?;
		let (tokens, settings) = (&loaded.tokens, &loaded.settings);
		for (file, expected) in [
			(&loaded.classic, ThemeId::AfterglowClassic),
			(&loaded.charcoal, ThemeId::AfterglowCharcoal),
		] {
			if file.id != expected.as_str() {
				return Err(TokenError::UnknownTheme {
					id: file.id.clone(),
				});
			}
		}
		let overlay = loaded.overlay(id);
		// The theme's own overlay, then the app's token-level changes over it.
		let changes = theme_override.map(ThemeOverride::token_changes);
		let merged = changes
			.filter(|changes| !changes.is_empty())
			.map(|changes| {
				let mut merged = overlay.map(|file| file.colors.clone()).unwrap_or_default();
				merged.extend(changes);
				merged
			});
		let context = Context {
			tokens: tokens
				.color
				.tokens
				.iter()
				.map(|token| (token.name.as_str(), &token.value))
				.collect(),
			overlay: merged.as_ref().or(overlay.map(|file| &file.colors)),
			theme: id.as_str(),
		};
		let mut colours = BTreeMap::new();
		for token in &tokens.color.tokens {
			let text = context
				.token_text(&token.name)
				.ok_or_else(|| TokenError::Missing {
					name: token.name.clone(),
				})?;
			colours.insert(token.name.clone(), context.eval(text, &token.name, 0)?);
		}
		let colour = |name: &str| -> Result<Rgba, TokenError> {
			colours
				.get(name)
				.copied()
				.ok_or_else(|| TokenError::Missing {
					name: name.to_string(),
				})
		};
		let slot = |table: &BTreeMap<String, ColorValue>, name: &str| -> Result<Rgba, TokenError> {
			let value = table.get(name).ok_or_else(|| TokenError::Missing {
				name: name.to_string(),
			})?;
			context.eval_value(name, value)
		};

		let rem = settings.rem;
		let spacing = Spacing::build(&tokens.spacing, rem)?;
		let radius = Radius::build(&tokens.radius, rem)?;
		let layout = Layout::build(&tokens.layout, rem)?;
		let shadow = Shadows::build(&tokens.shadow, rem)?;
		let window = WindowMetrics {
			radius: settings.window.radius,
			title_bar_height: layout.topbar_height,
			control_size: settings.window.control_size,
			control_gap: settings.window.control_gap,
			unfocused_control_opacity: settings.window.unfocused_control_opacity,
			settings_nav_width: layout.sidebar_width,
			status_bar_height: layout.statusbar_height,
			shadow_menu: shadow.panel,
			shadow_dialog: shadow.modal,
		};
		let (name, scheme) = match overlay {
			Some(file) => (file.name.clone(), scheme_of(&file.scheme)),
			None => {
				let entry = tokens
					.color
					.themes
					.iter()
					.find(|entry| entry.id == id.as_str())
					.ok_or_else(|| TokenError::UnknownTheme {
						id: id.as_str().to_string(),
					})?;
				(entry.name.clone(), id.scheme())
			}
		};
		let mut theme = Theme {
			id,
			name,
			scheme,
			surface: Surfaces::build(colour)?,
			text: TextColours::build(colour)?,
			border: Borders::build(colour)?,
			accent: Accents::build(colour)?,
			status: Status::build(colour)?,
			syntax: Syntax::build(colour)?,
			chrome: Chrome::build(|key| slot(&settings.chrome, key))?,
			editor: Editor::build(|key| slot(&settings.editor, key))?,
			font_size: FontSizes::build(&tokens.font_size, rem)?,
			blur: Blur::build(&tokens.blur, rem)?,
			fonts: Fonts::build(&tokens.typography)?,
			type_styles: build_type_styles(&tokens.typography, rem)?,
			motion: Motion::build(&settings.motion),
			spacing,
			radius,
			layout,
			shadow,
			window,
			base_size: settings.base_size,
			colours,
			overridden: theme_override.is_some_and(|over| !over.is_empty()),
		};
		if let Some(over) = theme_override {
			over.apply_slots(&mut theme);
		}
		Ok(theme)
	}

	/// The theme for the desktop's colour scheme: Afterglow dark, or Afterglow light.
	pub fn for_system(scheme: Scheme) -> Result<Theme, TokenError> {
		Theme::load(ThemeId::for_system(scheme))
	}

	/// Any colour token by its design system name, such as `brand-purple` or `orange-300`.
	pub fn colour(&self, name: &str) -> Option<Rgba> {
		self.colours.get(name).copied()
	}

	/// Every colour token's name, sorted.
	pub fn colour_names(&self) -> impl Iterator<Item = &str> {
		self.colours.keys().map(String::as_str)
	}

	/// A named text style, such as `ui-base`.
	pub fn type_style(&self, name: &str) -> Option<&TypeStyle> {
		self.type_styles.iter().find(|style| style.name == name)
	}

	/// The ground a translucent surface is judged against: `surface.app`, solid.
	pub fn ground(&self) -> Rgba {
		self.surface.app
	}

	/// The colour of an unselected navigation item. The dark themes keep the design system's own
	/// `text-nav`, which reads 2.2:1 on the light theme's sidebar, so the light theme takes the
	/// secondary text role instead.
	pub fn nav_text(&self) -> Rgba {
		match self.scheme {
			Scheme::Dark => self.text.nav,
			Scheme::Light => self.text.secondary,
		}
	}

	/// A surface as it looks on screen: painted over the app ground when translucent.
	pub fn flatten(&self, colour: Rgba) -> Rgba {
		colour.over(self.ground())
	}

	/// The theme as stable text: every role, measure and style. The snapshot test pins this.
	pub fn snapshot(&self) -> String {
		let mut out = String::new();
		let mut line = |text: String| {
			out.push_str(&text);
			out.push('\n');
		};
		line(format!(
			"theme {} ({}, {:?})",
			self.id.as_str(),
			self.name,
			self.scheme
		));
		line(format!("base-size {}px", self.base_size));
		let groups: [(&str, Vec<(&'static str, Rgba)>); 8] = [
			("surface", self.surface.entries()),
			("text", self.text.entries()),
			("border", self.border.entries()),
			("accent", self.accent.entries()),
			("status", self.status.entries()),
			("syntax", self.syntax.entries()),
			("chrome", self.chrome.entries()),
			("editor", self.editor.entries()),
		];
		for (group, entries) in groups {
			line(format!("[{group}]"));
			for (name, colour) in entries {
				line(format!("{name} = {colour}"));
			}
		}
		for (group, entries) in [
			("spacing", self.spacing.entries()),
			("radius", self.radius.entries()),
			("layout", self.layout.entries()),
			("font-size", self.font_size.entries()),
			("blur", self.blur.entries()),
		] {
			line(format!("[{group}]"));
			for (name, pixels) in entries {
				line(format!("{name} = {pixels}px"));
			}
		}
		line("[shadow]".to_string());
		for (name, shadow) in self.shadow.entries() {
			line(format!(
				"{name} = {} {} {} {} {}",
				shadow.offset_x, shadow.offset_y, shadow.blur, shadow.spread, shadow.colour
			));
		}
		line("[font]".to_string());
		line(format!("heading = {}", self.fonts.heading));
		line(format!("body = {}", self.fonts.body));
		line(format!("mono = {}", self.fonts.mono));
		line("[type]".to_string());
		for style in &self.type_styles {
			let mut text = format!(
				"{} = {} {}px/{} w{}",
				style.name, style.family, style.size, style.line_height, style.weight
			);
			if let Some(tracking) = style.letter_spacing_em {
				let _ = write!(text, " tracking {tracking}em");
			}
			line(text);
		}
		line("[motion]".to_string());
		line(format!(
			"fast {}ms, base {}ms, slow {}ms",
			self.motion.fast_ms, self.motion.base_ms, self.motion.slow_ms
		));
		line(format!("ease-out {:?}", self.motion.ease_out.0));
		line(format!("ease-in-out {:?}", self.motion.ease_in_out.0));
		line("[window]".to_string());
		let window = &self.window;
		line(format!("radius = {}px", window.radius));
		line(format!("title-bar-height = {}px", window.title_bar_height));
		line(format!("control-size = {}px", window.control_size));
		line(format!("control-gap = {}px", window.control_gap));
		line(format!(
			"unfocused-control-opacity = {}",
			window.unfocused_control_opacity
		));
		line(format!(
			"settings-nav-width = {}px",
			window.settings_nav_width
		));
		line(format!(
			"status-bar-height = {}px",
			window.status_bar_height
		));
		out
	}
}

fn scheme_of(text: &str) -> Scheme {
	if text == "light" {
		Scheme::Light
	} else {
		Scheme::Dark
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn context<'a>(tokens: &'a [(&'a str, ColorValue)]) -> Context<'a> {
		Context {
			tokens: tokens.iter().map(|(name, value)| (*name, value)).collect(),
			overlay: None,
			theme: "afterglow",
		}
	}

	fn plain(text: &str) -> ColorValue {
		ColorValue::Plain(text.to_string())
	}

	#[test]
	fn a_dangling_reference_is_an_error() {
		let tokens = [("a", plain("{nowhere}"))];
		let result = context(&tokens).eval("{a}", "a", 0);
		assert!(matches!(result, Err(TokenError::Missing { name }) if name == "nowhere"));
	}

	#[test]
	fn a_reference_loop_is_an_error() {
		let tokens = [("a", plain("{b}")), ("b", plain("{a}"))];
		let result = context(&tokens).eval("{a}", "a", 0);
		assert!(matches!(result, Err(TokenError::ReferenceLoop { .. })));
	}

	#[test]
	fn references_and_mixes_resolve() {
		let tokens = [("a", plain("{b}")), ("b", plain("#102030"))];
		let context = context(&tokens);
		assert_eq!(context.eval("{a}", "a", 0).unwrap(), Rgba::rgb(16, 32, 48));
		let mixed = context.eval("mix({a} 50%, #000000)", "m", 0).unwrap();
		assert_eq!(mixed, Rgba::rgb(8, 16, 24));
		assert!(context.eval("mix({a} fifty, #000000)", "m", 0).is_err());
	}

	#[test]
	fn a_per_theme_value_falls_back_to_the_base_theme() {
		let by_theme = ColorValue::ByTheme(BTreeMap::from([
			("afterglow".to_string(), "#111111".to_string()),
			("afterglow-light".to_string(), "#eeeeee".to_string()),
		]));
		assert_eq!(by_theme.text_for("afterglow-light"), Some("#eeeeee"));
		assert_eq!(by_theme.text_for("afterglow-dark"), Some("#111111"));
	}
}
