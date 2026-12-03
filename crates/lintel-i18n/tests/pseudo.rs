// The generated pseudo-locales: en-XA is longer, accented and bracketed; ar-XB reads right to left.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

use lintel_i18n::{Locale, Msg, msg, t, tn};

#[path = "../shared/catalogue.rs"]
mod catalogue;

fn source_entries() -> Vec<catalogue::Entry> {
	let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../messages/en-CA.toml");
	catalogue::parse(&std::fs::read_to_string(path).expect("the source catalogue"))
		.expect("it parses")
}

fn locale(tag: &str) -> Locale {
	Locale::new(tag).expect("a language tag")
}

fn visible_length(message: &str) -> usize {
	catalogue::split_parts(message)
		.expect("a valid message")
		.iter()
		.map(|part| match part {
			catalogue::Part::Text(text) => text.chars().count(),
			catalogue::Part::Token(_) => 0,
		})
		.sum()
}

#[test]
fn en_xa_is_at_least_30_percent_longer_with_brackets_on_every_message() {
	for entry in source_entries() {
		let made = catalogue::accent_message(&entry.value);
		assert!(made.starts_with('[') && made.ends_with(']'), "{made}");
		let before = visible_length(&entry.value);
		let after = visible_length(&made);
		assert!(
			after * 100 >= before * 130,
			"{}: {before} became {after}: {made}",
			entry.key
		);
	}
}

#[test]
fn en_xa_accents_letters_and_keeps_tokens() {
	assert_eq!(catalogue::accent_message("OK"), "[ÖĶ ·]");
	let made = catalogue::accent_message("Hello, {name}.");
	assert!(made.contains("{name}"), "{made}");
	assert!(made.starts_with("[Ĥéĺĺö, "), "{made}");
	assert!(made.chars().filter(|c| *c == '·').count() >= 3, "{made}");
}

#[test]
fn the_built_en_xa_catalogue_matches_the_transform() {
	let xa = locale("en-XA");
	for entry in source_entries()
		.iter()
		.filter(|e| catalogue::plural_split(&e.key).1.is_none())
	{
		let built = t(Msg::new(Box::leak(entry.key.clone().into_boxed_str()))).resolve_in(&xa);
		assert_eq!(
			built,
			catalogue::accent_message(&entry.value),
			"{}",
			entry.key
		);
	}
	assert_eq!(
		t(msg::GREETING)
			.arg("name", "Ada")
			.resolve_in(&xa)
			.matches("Ada")
			.count(),
		1
	);
}

#[test]
fn en_xa_plurals_still_pick_the_right_form() {
	let xa = locale("en-XA");
	let one = tn(msg::FILES_COUNT, 1).resolve_in(&xa);
	let other = tn(msg::FILES_COUNT, 5).resolve_in(&xa);
	assert!(one.starts_with("[1 ƒîĺé"), "{one}");
	assert!(other.starts_with("[5 ƒîĺéš"), "{other}");
}

#[test]
fn ar_xb_wraps_every_message_in_a_right_to_left_embedding() {
	for entry in source_entries() {
		let made = catalogue::right_to_left_message(&entry.value);
		assert!(
			made.starts_with(catalogue::RIGHT_TO_LEFT_EMBEDDING),
			"{}",
			entry.key
		);
		assert!(
			made.ends_with(catalogue::POP_DIRECTIONAL_FORMATTING),
			"{}",
			entry.key
		);
	}
}

#[test]
fn ar_xb_marks_tokens_and_uses_arabic_punctuation() {
	let made = catalogue::right_to_left_message("Delete {name}? Yes, no; maybe.");
	assert_eq!(
		made,
		"\u{202B}Delete \u{200F}{name}\u{200F}؟ Yes، no؛ maybe.\u{202C}"
	);
}

#[test]
fn the_built_ar_xb_catalogue_has_the_marks() {
	let xb = locale("ar-XB");
	let question = t(msg::QUESTION_DELETE).arg("name", "a.txt").resolve_in(&xb);
	assert_eq!(question, "\u{202B}Delete \u{200F}a.txt\u{200F}؟\u{202C}");
	let count = tn(msg::FILES_COUNT, 1).resolve_in(&xb);
	assert!(
		count.starts_with('\u{202B}') && count.ends_with('\u{202C}'),
		"{count:?}"
	);
}

#[test]
fn the_parser_reads_comments_and_escapes() {
	let parsed = catalogue::parse(
		"# translator: One\n# translator: two.\n\"a.b\" = \"x\\ty\\u00e9\" # trailing\nplain = 'raw {n}'\n",
	)
	.expect("parses");
	assert_eq!(parsed[0].key, "a.b");
	assert_eq!(parsed[0].value, "x\ty\u{e9}");
	assert_eq!(parsed[0].translator.as_deref(), Some("One two."));
	assert_eq!(parsed[1].value, "raw {n}");
	assert_eq!(parsed[1].translator, None);
}

#[test]
fn the_parser_refuses_bad_input() {
	for bad in [
		"a.b = \"x\"",
		"[t]",
		"\"A\" = \"x\"",
		"\"a\" = \"{oops\"",
		"\"a\" = \"x\"\n\"a\" = \"y\"",
		"\"a\" = 3",
	] {
		assert!(catalogue::parse(bad).is_err(), "{bad:?} should not parse");
	}
}
