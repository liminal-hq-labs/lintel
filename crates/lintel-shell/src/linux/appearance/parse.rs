// Parsers for the text the desktop's tools print: GVariant text, gsettings values and INI files.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Parsers for the text the desktop's tools print.
//!
//! Nothing here touches the system, so each source is tested from fixture text: the portal's
//! `ReadAll` reply as `gdbus` prints it (GVariant text), a `gsettings get` value, and the INI files
//! KDE writes (`kwinrc`, `kdeglobals`, `kcmfonts`).

use std::collections::HashMap;

use lintel_tokens::Scheme;

/// A GVariant, as its text form spells it. Number types are folded: the reader asks for the kind it
/// wants and the parser says what it found.
#[derive(Clone, Debug, PartialEq)]
pub enum Variant {
	/// A string, object path or signature.
	Str(String),
	/// Any integer type.
	Int(i64),
	/// A double.
	Float(f64),
	/// A boolean.
	Bool(bool),
	/// A tuple: `(a, b)`.
	Tuple(Vec<Variant>),
	/// An array: `[a, b]`.
	Array(Vec<Variant>),
	/// A dictionary: `{k: v}`.
	Dict(Vec<(Variant, Variant)>),
	/// A variant wrapping another value: `<v>`.
	Boxed(Box<Variant>),
}

impl Variant {
	/// The value with any variant wrapping looked through.
	pub fn unboxed(&self) -> &Variant {
		match self {
			Variant::Boxed(inner) => inner.unboxed(),
			other => other,
		}
	}

	/// A string.
	pub fn as_str(&self) -> Option<&str> {
		match self.unboxed() {
			Variant::Str(text) => Some(text),
			_ => None,
		}
	}

	/// An unsigned 32-bit integer.
	pub fn as_u32(&self) -> Option<u32> {
		match self.unboxed() {
			Variant::Int(number) => u32::try_from(*number).ok(),
			_ => None,
		}
	}

	/// A double (an integer reads as one).
	pub fn as_f64(&self) -> Option<f64> {
		match self.unboxed() {
			Variant::Float(number) => Some(*number),
			Variant::Int(number) => Some(*number as f64),
			_ => None,
		}
	}

	/// A boolean.
	pub fn as_bool(&self) -> Option<bool> {
		match self.unboxed() {
			Variant::Bool(flag) => Some(*flag),
			_ => None,
		}
	}

	/// Three doubles, as the portal's accent colour `(ddd)`.
	pub fn as_triple(&self) -> Option<(f64, f64, f64)> {
		match self.unboxed() {
			Variant::Tuple(fields) => match fields.as_slice() {
				[red, green, blue] => Some((red.as_f64()?, green.as_f64()?, blue.as_f64()?)),
				_ => None,
			},
			_ => None,
		}
	}
}

/// What a portal `ReadAll` answers: namespace, then key, then value.
pub type Namespaces = HashMap<String, HashMap<String, Variant>>;

struct Parser<'a> {
	text: &'a [u8],
	at: usize,
}

/// The type words GVariant text puts before a number or string.
const TYPE_WORDS: [&str; 13] = [
	"byte",
	"int16",
	"uint16",
	"int32",
	"uint32",
	"int64",
	"uint64",
	"handle",
	"double",
	"objectpath",
	"signature",
	"boolean",
	"string",
];

impl Parser<'_> {
	fn skip_space(&mut self) {
		while self.at < self.text.len() && self.text[self.at].is_ascii_whitespace() {
			self.at += 1;
		}
	}

	fn peek(&mut self) -> Option<u8> {
		self.skip_space();
		self.text.get(self.at).copied()
	}

	fn eat(&mut self, byte: u8) -> bool {
		if self.peek() == Some(byte) {
			self.at += 1;
			true
		} else {
			false
		}
	}

	fn expect(&mut self, byte: u8) -> Option<()> {
		self.eat(byte).then_some(())
	}

	/// Items up to `close`, separated by commas with an optional trailing one.
	fn items<T>(
		&mut self,
		close: u8,
		mut item: impl FnMut(&mut Self) -> Option<T>,
	) -> Option<Vec<T>> {
		let mut found = Vec::new();
		loop {
			if self.eat(close) {
				return Some(found);
			}
			found.push(item(self)?);
			if !self.eat(b',') {
				self.expect(close)?;
				return Some(found);
			}
		}
	}

	fn value(&mut self) -> Option<Variant> {
		match self.peek()? {
			b'(' => {
				self.at += 1;
				Some(Variant::Tuple(self.items(b')', Self::value)?))
			}
			b'[' => {
				self.at += 1;
				Some(Variant::Array(self.items(b']', Self::value)?))
			}
			b'{' => {
				self.at += 1;
				Some(Variant::Dict(self.items(b'}', |parser| {
					let key = parser.value()?;
					parser.expect(b':')?;
					Some((key, parser.value()?))
				})?))
			}
			b'<' => {
				self.at += 1;
				let inner = self.value()?;
				self.expect(b'>')?;
				Some(Variant::Boxed(Box::new(inner)))
			}
			quote @ (b'\'' | b'"') => {
				self.at += 1;
				self.string(quote)
			}
			b'@' => {
				// A type annotation such as `@a{sv}` or `@s`: no spaces inside it.
				while self.at < self.text.len() && !self.text[self.at].is_ascii_whitespace() {
					self.at += 1;
				}
				self.value()
			}
			_ => self.word(),
		}
	}

	fn string(&mut self, quote: u8) -> Option<Variant> {
		let mut bytes = Vec::new();
		while let Some(&byte) = self.text.get(self.at) {
			self.at += 1;
			match byte {
				b'\\' => {
					let escaped = *self.text.get(self.at)?;
					self.at += 1;
					bytes.push(match escaped {
						b'n' => b'\n',
						b't' => b'\t',
						other => other,
					});
				}
				byte if byte == quote => {
					return Some(Variant::Str(String::from_utf8_lossy(&bytes).into_owned()));
				}
				byte => bytes.push(byte),
			}
		}
		None
	}

	fn word(&mut self) -> Option<Variant> {
		let start = self.at;
		while self.at < self.text.len()
			&& !matches!(
				self.text[self.at],
				b',' | b')' | b']' | b'}' | b'>' | b':' | b' ' | b'\t' | b'\n'
			) {
			self.at += 1;
		}
		let word = std::str::from_utf8(&self.text[start..self.at]).ok()?;
		match word {
			"true" => return Some(Variant::Bool(true)),
			"false" => return Some(Variant::Bool(false)),
			"inf" => return Some(Variant::Float(f64::INFINITY)),
			"nan" => return Some(Variant::Float(f64::NAN)),
			_ => {}
		}
		if TYPE_WORDS.contains(&word) {
			return self.value();
		}
		if let Some(hex) = word.strip_prefix("0x") {
			return i64::from_str_radix(hex, 16).ok().map(Variant::Int);
		}
		if let Ok(number) = word.parse::<i64>() {
			return Some(Variant::Int(number));
		}
		word.parse::<f64>().ok().map(Variant::Float)
	}
}

/// Parses GVariant text, such as `gdbus call` prints. `None` for anything it does not understand.
pub fn variant(text: &str) -> Option<Variant> {
	let mut parser = Parser {
		text: text.as_bytes(),
		at: 0,
	};
	let value = parser.value()?;
	parser.peek().is_none().then_some(value)
}

/// Turns a portal `ReadAll` reply (as `gdbus call` prints it) into namespaces.
pub fn portal_reply(text: &str) -> Option<Namespaces> {
	let value = variant(text)?;
	let reply = match value {
		Variant::Tuple(mut fields) if fields.len() == 1 => fields.remove(0),
		other => other,
	};
	let Variant::Dict(namespaces) = reply else {
		return None;
	};
	let mut result = Namespaces::new();
	for (name, keys) in namespaces {
		let (Some(name), Variant::Dict(keys)) = (name.as_str().map(str::to_owned), keys) else {
			continue;
		};
		let entry = result.entry(name).or_default();
		for (key, value) in keys {
			if let Some(key) = key.as_str() {
				entry.insert(key.to_owned(), value);
			}
		}
	}
	Some(result)
}

/// Strips the GVariant text quoting that `gsettings get` prints around a string.
pub fn unquote(value: &str) -> &str {
	let value = value.trim();
	let value = value.strip_prefix("@s ").unwrap_or(value);
	for quote in ['\'', '"'] {
		if let Some(inner) = value
			.strip_prefix(quote)
			.and_then(|rest| rest.strip_suffix(quote))
		{
			return inner;
		}
	}
	value
}

/// A `gsettings get` boolean.
pub fn gsettings_bool(value: &str) -> Option<bool> {
	match value.trim() {
		"true" => Some(true),
		"false" => Some(false),
		_ => None,
	}
}

/// A `gsettings get` double (`1.25`, or `double 1.25` when typed).
pub fn gsettings_f64(value: &str) -> Option<f64> {
	let value = value.trim();
	value
		.strip_prefix("double ")
		.unwrap_or(value)
		.parse::<f64>()
		.ok()
}

/// A text scale worth believing: NaN, zero, negative and absurd values are a misread.
pub fn text_scale(value: f64) -> Option<f32> {
	(value.is_finite() && (0.25..=8.0).contains(&value)).then_some(value as f32)
}

/// The portal's `color-scheme`: 1 prefers dark, 2 prefers light, anything else has no preference.
pub fn portal_scheme(value: u32) -> Option<Scheme> {
	match value {
		1 => Some(Scheme::Dark),
		2 => Some(Scheme::Light),
		_ => None,
	}
}

/// A `color-scheme` string: `prefer-dark`, `prefer-light`, or `default` for no preference.
pub fn named_scheme(value: &str) -> Option<Scheme> {
	match unquote(value) {
		"prefer-dark" => Some(Scheme::Dark),
		"prefer-light" => Some(Scheme::Light),
		_ => None,
	}
}

/// The portal's accent colour, three channels in `0.0..=1.0`. Anything outside that range is the
/// portal's way of saying the user set none.
pub fn portal_accent((red, green, blue): (f64, f64, f64)) -> Option<[u8; 3]> {
	let channel = |value: f64| {
		(value.is_finite() && (0.0..=1.0).contains(&value)).then(|| (value * 255.0).round() as u8)
	};
	Some([channel(red)?, channel(green)?, channel(blue)?])
}

/// The colour libadwaita draws a GNOME accent name in.
pub fn gnome_accent(name: &str) -> Option<[u8; 3]> {
	Some(match unquote(name) {
		"blue" => [0x35, 0x84, 0xe4],
		"teal" => [0x21, 0x90, 0xa4],
		"green" => [0x3a, 0x94, 0x4a],
		"yellow" => [0xc8, 0x88, 0x00],
		"orange" => [0xed, 0x5b, 0x00],
		"red" => [0xe6, 0x2d, 0x42],
		"pink" => [0xd5, 0x61, 0x99],
		"purple" => [0x91, 0x41, 0xac],
		"slate" => [0x6f, 0x83, 0x96],
		_ => return None,
	})
}

/// The value of `key` inside `[section]` of INI text, trimmed. Later duplicates are ignored.
pub fn ini_value(text: &str, section: &str, key: &str) -> Option<String> {
	let mut in_section = false;
	for line in text.lines() {
		let line = line.trim();
		if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
			continue;
		}
		if let Some(name) = line
			.strip_prefix('[')
			.and_then(|rest| rest.strip_suffix(']'))
		{
			in_section = name == section;
		} else if in_section
			&& let Some((name, value)) = line.split_once('=')
			&& name.trim() == key
		{
			return Some(value.trim().to_string());
		}
	}
	None
}

/// An `r,g,b` triplet as KDE writes colours (an alpha channel after it is allowed).
pub fn kde_rgb(value: &str) -> Option<[u8; 3]> {
	let mut channels = value.split(',').map(|part| part.trim().parse::<u8>());
	let red = channels.next()?.ok()?;
	let green = channels.next()?.ok()?;
	let blue = channels.next()?.ok()?;
	channels
		.next()
		.is_none_or(|alpha| alpha.is_ok())
		.then_some([red, green, blue])
}

/// Whether an sRGB colour is dark, by its relative luminance.
pub fn is_dark([red, green, blue]: [u8; 3]) -> bool {
	let linear = |channel: u8| {
		let value = f64::from(channel) / 255.0;
		if value <= 0.03928 {
			value / 12.92
		} else {
			((value + 0.055) / 1.055).powf(2.4)
		}
	};
	0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue) < 0.18
}

/// What KDE's `kdeglobals` says; each field is `None` when the file does not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KdeGlobals {
	/// Light or dark, from the window background (a custom scheme counts by what it paints; the
	/// scheme's name is the fallback).
	pub scheme: Option<Scheme>,
	/// The accent colour.
	pub accent: Option<[u8; 3]>,
	/// Whether animations are off (`AnimationDurationFactor` of zero).
	pub reduced_motion: Option<bool>,
}

/// Reads `kdeglobals` text.
pub fn kde_globals(text: &str) -> KdeGlobals {
	let scheme = ini_value(text, "Colors:Window", "BackgroundNormal")
		.and_then(|value| kde_rgb(&value))
		.map(|colour| {
			if is_dark(colour) {
				Scheme::Dark
			} else {
				Scheme::Light
			}
		})
		.or_else(|| {
			ini_value(text, "General", "ColorScheme").map(|name| {
				if name.to_ascii_lowercase().contains("dark") {
					Scheme::Dark
				} else {
					Scheme::Light
				}
			})
		});
	KdeGlobals {
		scheme,
		accent: ini_value(text, "General", "AccentColor").and_then(|value| kde_rgb(&value)),
		reduced_motion: ini_value(text, "KDE", "AnimationDurationFactor")
			.and_then(|value| value.parse::<f64>().ok())
			.map(|factor| factor <= 0.0),
	}
}

/// The text scale from KDE's `kcmfonts`: `[General] forceFontDPI` over 96. A DPI of 0 is KDE's
/// "use the system's", a scale of 1. Without the key the file does not say.
pub fn kde_text_scale(text: &str) -> Option<f32> {
	let dpi = ini_value(text, "General", "forceFontDPI")?
		.parse::<f64>()
		.ok()?;
	if dpi == 0.0 {
		Some(1.0)
	} else {
		text_scale(dpi / 96.0)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// What `gdbus call ... ReadAll` prints on GNOME 47, trimmed.
	const GNOME_REPLY: &str = "({'org.freedesktop.appearance': {'color-scheme': <uint32 1>, \
		'accent-color': <(0.20784313725490197, 0.51764705882352946, 0.89411764705882357)>, \
		'contrast': <uint32 0>}, 'org.gnome.desktop.wm.preferences': {'button-layout': \
		<'appmenu:minimize,maximize,close'>, 'action-double-click-titlebar': <'toggle-maximize'>}, \
		'org.gnome.desktop.interface': {'text-scaling-factor': <1.25>, 'enable-animations': \
		<true>}},)\n";

	#[test]
	fn a_portal_reply_parses_into_namespaces() {
		let namespaces = portal_reply(GNOME_REPLY).expect("a reply");
		let appearance = &namespaces["org.freedesktop.appearance"];
		assert_eq!(appearance["color-scheme"].as_u32(), Some(1));
		assert_eq!(appearance["contrast"].as_u32(), Some(0));
		assert_eq!(
			portal_accent(appearance["accent-color"].as_triple().expect("a triple")),
			Some([53, 132, 228])
		);
		let wm = &namespaces["org.gnome.desktop.wm.preferences"];
		assert_eq!(
			wm["button-layout"].as_str(),
			Some("appmenu:minimize,maximize,close")
		);
		let interface = &namespaces["org.gnome.desktop.interface"];
		assert_eq!(interface["text-scaling-factor"].as_f64(), Some(1.25));
		assert_eq!(interface["enable-animations"].as_bool(), Some(true));
	}

	#[test]
	fn an_empty_portal_reply_is_no_namespaces() {
		assert_eq!(portal_reply("({},)").map(|found| found.len()), Some(0));
		assert_eq!(
			portal_reply("(@a{sa{sv}} {},)").map(|found| found.len()),
			Some(0)
		);
	}

	#[test]
	fn text_that_is_not_gvariant_is_refused() {
		assert!(
			portal_reply("Error: GDBus.Error:org.freedesktop.DBus.Error.ServiceUnknown").is_none()
		);
		assert!(portal_reply("({'a': ").is_none());
		assert!(portal_reply("").is_none());
		assert!(portal_reply("(1, 2) trailing").is_none());
	}

	#[test]
	fn strings_keep_their_escapes_and_quotes() {
		assert_eq!(variant(r"'it\'s'"), Some(Variant::Str("it's".into())));
		assert_eq!(variant(r#""a\nb""#), Some(Variant::Str("a\nb".into())));
		assert_eq!(
			variant("<<'x'>>").and_then(|v| v.as_str().map(str::to_owned)),
			Some("x".into())
		);
	}

	#[test]
	fn numbers_carry_their_type_words() {
		assert_eq!(variant("uint32 2"), Some(Variant::Int(2)));
		assert_eq!(variant("int32 -3"), Some(Variant::Int(-3)));
		assert_eq!(variant("double 1.5"), Some(Variant::Float(1.5)));
		assert_eq!(variant("0x10"), Some(Variant::Int(16)));
		assert_eq!(
			variant("[1, 2, 3,]"),
			Some(Variant::Array(vec![
				Variant::Int(1),
				Variant::Int(2),
				Variant::Int(3)
			]))
		);
	}

	#[test]
	fn gsettings_values_read() {
		assert_eq!(named_scheme("'prefer-dark'"), Some(Scheme::Dark));
		assert_eq!(named_scheme("'prefer-light'"), Some(Scheme::Light));
		assert_eq!(named_scheme("'default'"), None);
		assert_eq!(gsettings_bool("true"), Some(true));
		assert_eq!(gsettings_bool("maybe"), None);
		assert_eq!(gsettings_f64("1.25"), Some(1.25));
		assert_eq!(gsettings_f64("double 2.0"), Some(2.0));
		assert_eq!(unquote("@s 'x'"), "x");
		assert_eq!(gnome_accent("'teal'"), Some([0x21, 0x90, 0xa4]));
		assert_eq!(gnome_accent("'plaid'"), None);
	}

	#[test]
	fn the_portal_accent_outside_the_range_is_no_accent() {
		assert_eq!(portal_accent((0.0, 0.5, 1.0)), Some([0, 128, 255]));
		assert_eq!(portal_accent((-1.0, -1.0, -1.0)), None);
		assert_eq!(portal_accent((f64::NAN, 0.0, 0.0)), None);
	}

	#[test]
	fn the_text_scale_is_sane_or_nothing() {
		assert_eq!(text_scale(1.5), Some(1.5));
		assert_eq!(text_scale(0.0), None);
		assert_eq!(text_scale(f64::NAN), None);
		assert_eq!(text_scale(40.0), None);
	}

	#[test]
	fn ini_values_come_from_their_section() {
		let text = "# note\n[A]\nKey = one\n[B]\nKey=two\nOther=3\n";
		assert_eq!(ini_value(text, "A", "Key").as_deref(), Some("one"));
		assert_eq!(ini_value(text, "B", "Key").as_deref(), Some("two"));
		assert_eq!(ini_value(text, "B", "Missing"), None);
		assert_eq!(ini_value(text, "C", "Key"), None);
	}

	#[test]
	fn kdeglobals_gives_scheme_accent_and_animations() {
		let dark = "[Colors:Window]\nBackgroundNormal=35,38,41\n[General]\nAccentColor=61,174,233\nColorScheme=BreezeLight\n[KDE]\nAnimationDurationFactor=0\n";
		let found = kde_globals(dark);
		assert_eq!(
			found.scheme,
			Some(Scheme::Dark),
			"the colour wins over the name"
		);
		assert_eq!(found.accent, Some([61, 174, 233]));
		assert_eq!(found.reduced_motion, Some(true));
		let named = kde_globals("[General]\nColorScheme=BreezeDark\n");
		assert_eq!(named.scheme, Some(Scheme::Dark));
		assert_eq!(named.accent, None);
		assert_eq!(named.reduced_motion, None);
		assert_eq!(
			kde_globals("[KDE]\nAnimationDurationFactor=1.0\n").reduced_motion,
			Some(false)
		);
		assert_eq!(kde_globals(""), KdeGlobals::default());
	}

	#[test]
	fn kde_text_scale_is_the_font_dpi_over_96() {
		assert_eq!(kde_text_scale("[General]\nforceFontDPI=120\n"), Some(1.25));
		assert_eq!(kde_text_scale("[General]\nforceFontDPI=0\n"), Some(1.0));
		assert_eq!(kde_text_scale("[General]\n"), None);
	}
}
