//! The shapes of the three JSON files the tokens come from.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::error::TokenError;

/// The vendored design system export, `themes/tokens.json`.
#[derive(Deserialize)]
pub(crate) struct Tokens {
	pub color: ColorSection,
	#[serde(rename = "type")]
	pub typography: TypeSection,
	pub spacing: Group,
	pub radius: Group,
	pub shadow: Group,
	pub blur: Group,
	pub layout: Group,
	#[serde(rename = "font-size")]
	pub font_size: Group,
}

#[derive(Deserialize)]
pub(crate) struct ColorSection {
	pub themes: Vec<ThemeEntry>,
	pub tokens: Vec<ColorToken>,
}

#[derive(Deserialize)]
pub(crate) struct ThemeEntry {
	pub id: String,
	pub name: String,
}

#[derive(Deserialize)]
pub(crate) struct ColorToken {
	pub name: String,
	pub value: ColorValue,
}

/// A colour token is one value for every theme, or a value per theme with `afterglow` as the base.
#[derive(Deserialize, Clone)]
#[serde(untagged)]
pub(crate) enum ColorValue {
	Plain(String),
	ByTheme(BTreeMap<String, String>),
}

impl ColorValue {
	/// The text this value has in `theme`, falling back to the base theme.
	pub fn text_for(&self, theme: &str) -> Option<&str> {
		match self {
			ColorValue::Plain(text) => Some(text),
			ColorValue::ByTheme(by_theme) => by_theme
				.get(theme)
				.or_else(|| by_theme.get(crate::BASE_THEME))
				.map(String::as_str),
		}
	}
}

#[derive(Deserialize)]
pub(crate) struct Group {
	pub tokens: Vec<Plain>,
}

#[derive(Deserialize)]
pub(crate) struct Plain {
	pub name: String,
	pub value: String,
}

#[derive(Deserialize)]
pub(crate) struct TypeSection {
	pub families: BTreeMap<String, String>,
	pub groups: Vec<TypeGroup>,
}

#[derive(Deserialize)]
pub(crate) struct TypeGroup {
	pub name: String,
	pub family: String,
	pub styles: Vec<TypeStyleSource>,
}

/// A line height is a multiple of the size, or a length.
#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum LineHeight {
	Ratio(f32),
	Length(String),
}

#[derive(Deserialize)]
pub(crate) struct TypeStyleSource {
	pub name: String,
	#[serde(rename = "fontSize")]
	pub font_size: String,
	#[serde(rename = "lineHeight")]
	pub line_height: LineHeight,
	#[serde(rename = "fontWeight")]
	pub font_weight: u16,
	#[serde(rename = "letterSpacing")]
	pub letter_spacing: Option<String>,
}

/// `themes/lintel.json`: Lintel's own settings.
#[derive(Deserialize)]
pub(crate) struct Settings {
	#[serde(rename = "base-size")]
	pub base_size: f32,
	pub rem: f32,
	pub window: WindowSettings,
	pub motion: MotionSettings,
	pub chrome: BTreeMap<String, ColorValue>,
	pub editor: BTreeMap<String, ColorValue>,
}

#[derive(Deserialize)]
pub(crate) struct WindowSettings {
	pub radius: f32,
	#[serde(rename = "control-size")]
	pub control_size: f32,
	#[serde(rename = "control-gap")]
	pub control_gap: f32,
	#[serde(rename = "unfocused-control-opacity")]
	pub unfocused_control_opacity: f32,
}

#[derive(Deserialize)]
pub(crate) struct MotionSettings {
	pub fast: u32,
	pub base: u32,
	pub slow: u32,
	#[serde(rename = "ease-out")]
	pub ease_out: [f32; 4],
	#[serde(rename = "ease-in-out")]
	pub ease_in_out: [f32; 4],
}

/// `themes/afterglow-classic.json`, an overlay on the base theme.
#[derive(Deserialize)]
pub(crate) struct Overlay {
	pub id: String,
	pub name: String,
	pub scheme: String,
	pub colors: BTreeMap<String, String>,
}

pub(crate) fn parse<'a, T: Deserialize<'a>>(
	file: &'static str,
	text: &'a str,
) -> Result<T, TokenError> {
	serde_json::from_str(text).map_err(|error| TokenError::Json {
		file,
		message: error.to_string(),
	})
}
