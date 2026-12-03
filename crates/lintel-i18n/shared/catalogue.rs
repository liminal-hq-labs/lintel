// The catalogue file format, shared by the build script, `xtask check-i18n` and the tests.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Parsing of `messages/*.toml`, and the two pseudo-locale transforms.
//!
//! This file is included by path (`#[path]`) rather than depended on, because the build script
//! cannot depend on the crate it builds. It uses `std` only, and no item here is public API.
#![allow(dead_code)]

/// One catalogue entry: `"key" = "text with {name}"`, with the comment above it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
	pub key: String,
	pub value: String,
	/// The text after `# translator:` on the line or lines above the entry.
	pub translator: Option<String>,
	/// The 1-based line the entry is on.
	pub line: usize,
}

/// A piece of a message: literal text or a `{name}` token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part<'a> {
	Text(&'a str),
	Token(&'a str),
}

/// The plural forms a key may end in, in CLDR order.
pub const PLURAL_FORMS: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

/// Splits `items.count.one` into `("items.count", Some("one"))`; any other key has no form.
pub fn plural_split(key: &str) -> (&str, Option<&str>) {
	if let Some((base, form)) = key.rsplit_once('.')
		&& PLURAL_FORMS.contains(&form)
	{
		return (base, Some(form));
	}
	(key, None)
}

/// The generated constant for a key: `files.count` becomes `FILES_COUNT`.
pub fn const_name(base: &str) -> String {
	base.chars()
		.map(|c| {
			if c.is_ascii_alphanumeric() {
				c.to_ascii_uppercase()
			} else {
				'_'
			}
		})
		.collect()
}

/// Splits a message into text and `{name}` tokens. A token is a brace pair around an identifier;
/// any other brace is an error, so a typo cannot slip into a shipped string.
pub fn split_parts(message: &str) -> Result<Vec<Part<'_>>, String> {
	let mut parts = Vec::new();
	let mut rest = message;
	while let Some(open) = rest.find(['{', '}']) {
		if rest.as_bytes()[open] == b'}' {
			return Err(format!("a `}}` with no `{{` in {message:?}"));
		}
		let Some(close) = rest[open..].find('}') else {
			return Err(format!("a `{{` with no `}}` in {message:?}"));
		};
		let name = &rest[open + 1..open + close];
		let mut chars = name.chars();
		let valid = chars
			.next()
			.is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
			&& chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
		if !valid {
			return Err(format!("`{{{name}}}` is not a token name in {message:?}"));
		}
		if open > 0 {
			parts.push(Part::Text(&rest[..open]));
		}
		parts.push(Part::Token(name));
		rest = &rest[open + close + 1..];
	}
	if !rest.is_empty() {
		parts.push(Part::Text(rest));
	}
	Ok(parts)
}

/// The sorted, distinct token names in a message.
pub fn token_names(message: &str) -> Result<Vec<String>, String> {
	let mut names: Vec<String> = split_parts(message)?
		.into_iter()
		.filter_map(|part| match part {
			Part::Token(name) => Some(name.to_string()),
			Part::Text(_) => None,
		})
		.collect();
	names.sort();
	names.dedup();
	Ok(names)
}

/// Parses a catalogue. Entries are `key = "value"` lines; keys with dots are quoted, since an
/// unquoted dot would start a nested table in TOML. Tables, arrays and multi-line strings are
/// not part of the format.
pub fn parse(source: &str) -> Result<Vec<Entry>, String> {
	let mut entries: Vec<Entry> = Vec::new();
	let mut translator: Option<String> = None;
	for (index, raw) in source.lines().enumerate() {
		let line_number = index + 1;
		let fail = |why: &str| format!("line {line_number}: {why}");
		let line = raw.trim();
		if line.is_empty() {
			translator = None;
			continue;
		}
		if let Some(comment) = line.strip_prefix('#') {
			if let Some(text) = comment.trim().strip_prefix("translator:") {
				let text = text.trim();
				translator = Some(match translator.take() {
					Some(earlier) => format!("{earlier} {text}"),
					None => text.to_string(),
				});
			}
			continue;
		}
		if line.starts_with('[') {
			return Err(fail("tables are not part of the catalogue format"));
		}
		let (key, rest) = if let Some(quoted) = line.strip_prefix('"') {
			let (key, after) = read_basic_string(quoted).map_err(|why| fail(&why))?;
			(key, after)
		} else {
			let end = line
				.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
				.unwrap_or(line.len());
			(line[..end].to_string(), &line[end..])
		};
		if key.is_empty() {
			return Err(fail("an entry needs a key"));
		}
		let Some(rest) = rest.trim_start().strip_prefix('=') else {
			return Err(fail(
				"expected `=` after the key (quote keys that contain dots)",
			));
		};
		let rest = rest.trim_start();
		let (value, after) = if let Some(quoted) = rest.strip_prefix('"') {
			read_basic_string(quoted).map_err(|why| fail(&why))?
		} else if let Some(literal) = rest.strip_prefix('\'') {
			let Some(end) = literal.find('\'') else {
				return Err(fail("a literal string is not closed"));
			};
			(literal[..end].to_string(), &literal[end + 1..])
		} else {
			return Err(fail("the value must be a string"));
		};
		let after = after.trim();
		if !after.is_empty() && !after.starts_with('#') {
			return Err(fail("unexpected text after the value"));
		}
		validate_key(&key).map_err(|why| fail(&why))?;
		if entries.iter().any(|entry| entry.key == key) {
			return Err(fail(&format!("`{key}` is defined twice")));
		}
		split_parts(&value).map_err(|why| fail(&why))?;
		entries.push(Entry {
			key,
			value,
			translator: translator.take(),
			line: line_number,
		});
	}
	Ok(entries)
}

fn validate_key(key: &str) -> Result<(), String> {
	let ok = key.split('.').all(|segment| {
		!segment.is_empty()
			&& segment
				.chars()
				.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
	}) && key.starts_with(|c: char| c.is_ascii_lowercase());
	if ok {
		Ok(())
	} else {
		Err(format!(
			"`{key}` is not a key: use lower-case dotted segments such as `area.thing`"
		))
	}
}

/// Reads a TOML basic string whose opening quote is already consumed; returns it and the rest.
fn read_basic_string(input: &str) -> Result<(String, &str), String> {
	let mut out = String::new();
	let mut chars = input.char_indices();
	while let Some((at, c)) = chars.next() {
		match c {
			'"' => return Ok((out, &input[at + 1..])),
			'\\' => {
				let Some((_, escape)) = chars.next() else {
					return Err("a string ends in a lone backslash".into());
				};
				match escape {
					'"' => out.push('"'),
					'\\' => out.push('\\'),
					'n' => out.push('\n'),
					't' => out.push('\t'),
					'r' => out.push('\r'),
					'u' | 'U' => {
						let count = if escape == 'u' { 4 } else { 8 };
						let mut code = 0u32;
						for _ in 0..count {
							let digit = chars.next().and_then(|(_, h)| h.to_digit(16));
							let Some(digit) = digit else {
								return Err("a \\u escape needs hexadecimal digits".into());
							};
							code = code * 16 + digit;
						}
						let Some(ch) = char::from_u32(code) else {
							return Err("a \\u escape is not a character".into());
						};
						out.push(ch);
					}
					other => return Err(format!("unknown escape `\\{other}`")),
				}
			}
			other => out.push(other),
		}
	}
	Err("a string is not closed".into())
}

/// How much longer than English the accented pseudo-locale runs; German and Finnish do this.
pub const EXPANSION_PERCENT: usize = 30;

const PLAIN: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
const ACCENTED: &str = "àƀçďéƒĝĥîĵķĺḿñöþǫŕšţûṽŵẋýžÀƁÇĎÉƑĜĤÎĴĶĹḾÑÖÞǪŔŠŢÛṼŴẊÝŽ";

fn accent_char(c: char) -> char {
	match PLAIN.chars().position(|plain| plain == c) {
		Some(index) => ACCENTED.chars().nth(index).unwrap_or(c),
		None => c,
	}
}

/// en-XA: accented letters, at least 30% more text and `[` `]` at both ends. Text that is not
/// from the catalogue shows up unmarked, clipped text loses its closing bracket, and the layout
/// meets the longer strings of other languages. `{name}` tokens are left alone.
pub fn accent_message(message: &str) -> String {
	let parts = split_parts(message).unwrap_or_else(|_| vec![Part::Text(message)]);
	let mut visible = 0;
	let mut body = String::new();
	for part in parts {
		match part {
			Part::Token(name) => {
				body.push('{');
				body.push_str(name);
				body.push('}');
			}
			Part::Text(text) => {
				visible += text.chars().count();
				body.extend(text.chars().map(accent_char));
			}
		}
	}
	let padding = (visible * EXPANSION_PERCENT).div_ceil(100);
	if padding > 0 {
		body.push(' ');
		body.extend(std::iter::repeat_n('·', padding));
	}
	format!("[{body}]")
}

pub const RIGHT_TO_LEFT_EMBEDDING: char = '\u{202B}';
pub const POP_DIRECTIONAL_FORMATTING: char = '\u{202C}';
pub const RIGHT_TO_LEFT_MARK: char = '\u{200F}';

fn arabic_punctuation(c: char) -> char {
	match c {
		'?' => '؟',
		',' => '،',
		';' => '؛',
		other => other,
	}
}

/// ar-XB: the English wrapped in a right-to-left embedding so the line runs from the right, with
/// the Arabic question mark, comma and semicolon, and a right-to-left mark around each `{name}`
/// token. The words stay readable.
pub fn right_to_left_message(message: &str) -> String {
	let parts = split_parts(message).unwrap_or_else(|_| vec![Part::Text(message)]);
	let mut out = String::new();
	out.push(RIGHT_TO_LEFT_EMBEDDING);
	for part in parts {
		match part {
			Part::Token(name) => {
				out.push(RIGHT_TO_LEFT_MARK);
				out.push('{');
				out.push_str(name);
				out.push('}');
				out.push(RIGHT_TO_LEFT_MARK);
			}
			Part::Text(text) => out.extend(text.chars().map(arabic_punctuation)),
		}
	}
	out.push(POP_DIRECTIONAL_FORMATTING);
	out
}

/// A pseudo-locale transform.
pub type Transform = fn(&str) -> String;

/// The pseudo-locales generated from the source catalogue, by tag.
pub const PSEUDO_LOCALES: [(&str, Transform); 2] =
	[("en-XA", accent_message), ("ar-XB", right_to_left_message)];
