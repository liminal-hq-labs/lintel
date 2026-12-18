// The message catalogue: compile-time keys, interpolation, plurals and run-time locale switching.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Every string a Lintel widget shows comes from here.
//!
//! The source catalogue is `messages/en-CA.toml`. The build script turns each key into a constant
//! in [`msg`], so an unknown key fails to compile, and generates the pseudo-locales `en-XA`
//! (accented, 30% longer, bracketed) and `ar-XB` (right to left) from it.
//!
//! ```
//! use lintel_i18n::{msg, t, tn};
//!
//! assert_eq!(t(msg::COMMON_OK).to_string(), "OK");
//! assert_eq!(t(msg::GREETING).arg("name", "Ada").to_string(), "Hello, Ada.");
//! assert_eq!(tn(msg::FILES_COUNT, 1).to_string(), "1 file");
//! assert_eq!(tn(msg::FILES_COUNT, 3).to_string(), "3 files");
//! ```
//!
//! Widgets accept [`UiText`] only. Text that is data rather than copy (a file name, a log line)
//! is wrapped with [`UiText::data`], and `xtask check-i18n` fails on a string literal there.

use std::fmt;
use std::sync::{Arc, PoisonError, RwLock};

use icu_locale_core::Locale as IcuLocale;
use icu_plurals::{PluralCategory, PluralRules, PluralRulesPreferences};

include!(concat!(env!("OUT_DIR"), "/catalogue.rs"));

/// The catalogue every locale falls back to.
pub const SOURCE_LOCALE: &str = "en-CA";

/// One locale's messages, sorted by key. Generated; see `build.rs`.
pub(crate) struct Catalogue {
	pub(crate) tag: &'static str,
	pub(crate) entries: &'static [(&'static str, &'static str)],
}

impl Catalogue {
	fn get(&self, key: &str) -> Option<&'static str> {
		self.entries
			.binary_search_by(|(candidate, _)| (*candidate).cmp(key))
			.ok()
			.map(|index| self.entries[index].1)
	}
}

fn catalogue(tag: &str) -> Option<&'static Catalogue> {
	CATALOGUES.iter().find(|catalogue| catalogue.tag == tag)
}

/// The tags of every catalogue built in, including the pseudo-locales.
pub fn available_locales() -> Vec<&'static str> {
	CATALOGUES.iter().map(|catalogue| catalogue.tag).collect()
}

/// A catalogue key, as generated in [`msg`]. For a plural it is the base: `files.count` stands
/// for `files.count.one`, `files.count.other` and so on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Msg(&'static str);

impl Msg {
	#[doc(hidden)]
	pub const fn new(key: &'static str) -> Self {
		Self(key)
	}

	/// The catalogue key, such as `files.count`.
	pub const fn key(self) -> &'static str {
		self.0
	}
}

/// The reading direction of a locale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
	LeftToRight,
	RightToLeft,
}

/// A locale tag with the catalogues it resolves to and its plural rules.
pub struct Locale {
	tag: String,
	language: String,
	chain: Vec<&'static Catalogue>,
	// ICU's plural rules are not `Sync`, so the parsed tag is kept and the rules, which borrow
	// compiled-in data and are cheap to make, are built where a plural is chosen.
	parsed: IcuLocale,
}

/// The tag is not a well-formed language tag such as `en-CA` or `ar`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidLocale(pub String);

impl fmt::Display for InvalidLocale {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "`{}` is not a language tag", self.0)
	}
}

impl std::error::Error for InvalidLocale {}

/// Languages written right to left.
const RIGHT_TO_LEFT: [&str; 9] = ["ar", "dv", "fa", "he", "ps", "sd", "ug", "ur", "yi"];

impl Locale {
	/// Resolves a tag. Messages come from the catalogue with exactly that tag, then the one for
	/// its language alone (`ar-EG` then `ar`), then `en-CA`. Plural rules and direction follow
	/// the tag's language, so `ar-XB` pluralises as Arabic and reads right to left.
	pub fn new(tag: &str) -> Result<Self, InvalidLocale> {
		let parsed = IcuLocale::try_from_str(tag).map_err(|_| InvalidLocale(tag.to_string()))?;
		let language = parsed.id.language.as_str().to_string();
		let mut chain: Vec<&'static Catalogue> = Vec::new();
		for candidate in [tag, language.as_str(), SOURCE_LOCALE] {
			if let Some(found) = catalogue(candidate)
				&& !chain.iter().any(|have| have.tag == found.tag)
			{
				chain.push(found);
			}
		}
		let locale = Self {
			tag: tag.to_string(),
			language,
			chain,
			parsed,
		};
		locale
			.plural_rules()
			.ok_or_else(|| InvalidLocale(tag.to_string()))?;
		Ok(locale)
	}

	/// The tag as given.
	pub fn tag(&self) -> &str {
		&self.tag
	}

	/// The reading direction of the locale's language.
	pub fn direction(&self) -> Direction {
		if RIGHT_TO_LEFT.contains(&self.language.as_str()) {
			Direction::RightToLeft
		} else {
			Direction::LeftToRight
		}
	}

	fn lookup(&self, key: &str) -> Option<&'static str> {
		self.chain.iter().find_map(|catalogue| catalogue.get(key))
	}

	fn plural_rules(&self) -> Option<PluralRules> {
		PluralRules::try_new_cardinal(PluralRulesPreferences::from(&self.parsed)).ok()
	}

	fn lookup_plural(&self, base: &str, count: u64) -> Option<&'static str> {
		let category = match self.plural_rules() {
			Some(rules) => rules.category_for(count),
			None => PluralCategory::Other,
		};
		let form = match category {
			PluralCategory::Zero => "zero",
			PluralCategory::One => "one",
			PluralCategory::Two => "two",
			PluralCategory::Few => "few",
			PluralCategory::Many => "many",
			PluralCategory::Other => "other",
		};
		self.chain.iter().find_map(|catalogue| {
			catalogue
				.get(&format!("{base}.{form}"))
				.or_else(|| catalogue.get(&format!("{base}.other")))
		})
	}
}

fn current() -> &'static RwLock<Arc<Locale>> {
	static CURRENT: std::sync::OnceLock<RwLock<Arc<Locale>>> = std::sync::OnceLock::new();
	CURRENT.get_or_init(|| {
		let source = Locale::new(SOURCE_LOCALE).expect("the source locale is a language tag");
		RwLock::new(Arc::new(source))
	})
}

/// The active locale. Text already built as [`UiText`] resolves against it when it is shown, so
/// a switch takes effect at the next frame without rebuilding the tree.
pub fn locale() -> Arc<Locale> {
	Arc::clone(&current().read().unwrap_or_else(PoisonError::into_inner))
}

/// Switches the active locale at run time. An unknown but well-formed tag is accepted and
/// falls back as described on [`Locale::new`].
pub fn set_locale(tag: &str) -> Result<(), InvalidLocale> {
	let next = Arc::new(Locale::new(tag)?);
	*current().write().unwrap_or_else(PoisonError::into_inner) = next;
	Ok(())
}

/// The reading direction of the active locale.
pub fn direction() -> Direction {
	locale().direction()
}

/// Text a widget shows: a catalogue message resolved when it is shown, or data passed through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiText(Kind);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
	Message {
		msg: Msg,
		count: Option<u64>,
		args: Vec<(String, String)>,
	},
	Data(String),
}

/// The text of a catalogue message in the active locale.
pub fn t(msg: Msg) -> UiText {
	UiText(Kind::Message {
		msg,
		count: None,
		args: Vec::new(),
	})
}

/// The plural form of a catalogue message for `count`, in the active locale. `{count}` is
/// filled in; other arguments go through [`UiText::arg`].
pub fn tn(msg: Msg, count: u64) -> UiText {
	UiText(Kind::Message {
		msg,
		count: Some(count),
		args: Vec::new(),
	})
}

impl UiText {
	/// Wraps text that is data, not copy: a file name, a log line, user input. It is never
	/// translated. `xtask check-i18n` fails on a string literal here; a literal is copy and
	/// belongs in the catalogue.
	pub fn data(text: impl Into<String>) -> Self {
		Self(Kind::Data(text.into()))
	}

	/// Data text that always reads left to right, inside a right-to-left line: a key name such as
	/// "Ctrl+P", a file name, a number with units. The text is wrapped in a left-to-right
	/// isolate (U+2066 and U+2069), so the surrounding line's direction neither reorders it nor
	/// is changed by it. Any direction marks the text already carries are removed first.
	pub fn data_ltr(text: impl AsRef<str>) -> Self {
		Self(Kind::Data(isolate_ltr(text.as_ref())))
	}

	/// Fills the `{name}` token of a message. Data text ignores it.
	#[must_use]
	pub fn arg(mut self, name: &str, value: impl fmt::Display) -> Self {
		if let Kind::Message { args, .. } = &mut self.0 {
			args.push((name.to_string(), value.to_string()));
		}
		self
	}

	/// True for text made with [`UiText::data`].
	pub fn is_data(&self) -> bool {
		matches!(self.0, Kind::Data(_))
	}

	/// The text in the active locale.
	pub fn resolve(&self) -> String {
		self.resolve_in(&locale())
	}

	/// The text in a given locale.
	pub fn resolve_in(&self, locale: &Locale) -> String {
		match &self.0 {
			Kind::Data(text) => text.clone(),
			Kind::Message { msg, count, args } => {
				let template = match count {
					Some(count) => locale.lookup_plural(msg.key(), *count),
					None => locale
						.lookup(msg.key())
						.or_else(|| locale.lookup_plural(msg.key(), 0)),
				};
				// A generated constant always has an entry in the source catalogue; the key is
				// the visible fallback so a gap is obvious rather than blank.
				let template = template.unwrap_or(msg.key());
				interpolate(template, *count, args)
			}
		}
	}
}

impl fmt::Display for UiText {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.resolve())
	}
}

/// Replaces each `{name}` with its argument. A token with no argument stays as written.
fn interpolate(template: &str, count: Option<u64>, args: &[(String, String)]) -> String {
	let mut out = String::with_capacity(template.len() + 8);
	let mut rest = template;
	while let Some(open) = rest.find('{') {
		out.push_str(&rest[..open]);
		let after = &rest[open + 1..];
		match after.find('}') {
			Some(close) => {
				let name = &after[..close];
				let given = args.iter().rev().find(|(candidate, _)| candidate == name);
				match (given, count) {
					(Some((_, value)), _) => out.push_str(value),
					(None, Some(count)) if name == "count" => out.push_str(&count.to_string()),
					_ => {
						out.push('{');
						out.push_str(name);
						out.push('}');
					}
				}
				rest = &after[close + 1..];
			}
			None => {
				out.push_str(&rest[open..]);
				rest = "";
			}
		}
	}
	out.push_str(rest);
	out
}

/// `text` as one left-to-right run: its own embeddings, overrides and isolates removed, and the
/// whole wrapped in a left-to-right isolate (U+2066 and U+2069).
pub fn isolate_ltr(text: &str) -> String {
	let mut out = String::with_capacity(text.len() + 6);
	out.push('\u{2066}');
	out.extend(text.chars().filter(|c| !is_direction_control(*c)));
	out.push('\u{2069}');
	out
}

/// Whether `c` is a Unicode embedding, override or isolate control (U+202A to U+202E, U+2066 to
/// U+2069).
pub fn is_direction_control(c: char) -> bool {
	matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}
