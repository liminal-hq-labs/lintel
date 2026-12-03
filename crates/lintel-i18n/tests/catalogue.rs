// Interpolation, plurals in English and Arabic, locale fallback and direction.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

use lintel_i18n::{Direction, Locale, UiText, available_locales, msg, t, tn};

fn locale(tag: &str) -> Locale {
	Locale::new(tag).expect("a language tag")
}

#[test]
fn a_message_resolves_in_the_source_locale() {
	let en = locale("en-CA");
	assert_eq!(t(msg::COMMON_OK).resolve_in(&en), "OK");
	assert_eq!(t(msg::COMMON_CANCEL).resolve_in(&en), "Cancel");
	assert_eq!(t(msg::COMMON_CLOSE).resolve_in(&en), "Close");
}

#[test]
fn arguments_are_interpolated() {
	let en = locale("en-CA");
	assert_eq!(
		t(msg::GREETING).arg("name", "Ada").resolve_in(&en),
		"Hello, Ada."
	);
	assert_eq!(
		t(msg::QUESTION_DELETE).arg("name", 42).resolve_in(&en),
		"Delete 42?"
	);
}

#[test]
fn a_token_with_no_argument_stays_visible() {
	assert_eq!(
		t(msg::GREETING).resolve_in(&locale("en-CA")),
		"Hello, {name}."
	);
}

#[test]
fn the_last_argument_for_a_name_wins() {
	let text = t(msg::GREETING).arg("name", "Ada").arg("name", "Grace");
	assert_eq!(text.resolve_in(&locale("en-CA")), "Hello, Grace.");
}

#[test]
fn english_plurals_pick_one_and_other() {
	let en = locale("en-CA");
	assert_eq!(tn(msg::FILES_COUNT, 0).resolve_in(&en), "0 files");
	assert_eq!(tn(msg::FILES_COUNT, 1).resolve_in(&en), "1 file");
	assert_eq!(tn(msg::FILES_COUNT, 2).resolve_in(&en), "2 files");
	assert_eq!(tn(msg::FILES_COUNT, 1000).resolve_in(&en), "1000 files");
}

#[test]
fn arabic_plurals_use_all_six_categories() {
	let ar = locale("ar");
	let said = |n: u64| tn(msg::FILES_COUNT, n).resolve_in(&ar);
	assert_eq!(said(0), "لا ملفات");
	assert_eq!(said(1), "ملف واحد");
	assert_eq!(said(2), "ملفان");
	assert_eq!(said(3), "3 ملفات");
	assert_eq!(said(10), "10 ملفات");
	assert_eq!(said(11), "11 ملفًا");
	assert_eq!(said(99), "99 ملفًا");
	assert_eq!(said(100), "100 ملف");
	assert_eq!(said(102), "102 ملف");
}

#[test]
fn a_regional_tag_uses_its_language_catalogue() {
	let egypt = locale("ar-EG");
	assert_eq!(t(msg::COMMON_OK).resolve_in(&egypt), "موافق");
	assert_eq!(tn(msg::FILES_COUNT, 2).resolve_in(&egypt), "ملفان");
}

#[test]
fn a_missing_message_falls_back_to_english() {
	// ar.toml has no `greeting`.
	assert_eq!(
		t(msg::GREETING)
			.arg("name", "Ada")
			.resolve_in(&locale("ar")),
		"Hello, Ada."
	);
}

#[test]
fn an_unknown_locale_falls_back_to_the_source_catalogue() {
	let american = locale("en-US");
	assert_eq!(t(msg::COMMON_OK).resolve_in(&american), "OK");
	assert_eq!(tn(msg::FILES_COUNT, 1).resolve_in(&american), "1 file");
	assert_eq!(american.tag(), "en-US");
}

#[test]
fn a_malformed_tag_is_refused() {
	assert!(Locale::new("not a tag!").is_err());
}

#[test]
fn data_text_is_never_translated_or_interpolated() {
	let name = String::from("{name}.txt");
	let text = UiText::data(name).arg("name", "x");
	assert!(text.is_data());
	assert_eq!(text.resolve_in(&locale("ar-XB")), "{name}.txt");
}

#[test]
fn direction_follows_the_language() {
	assert_eq!(locale("en-CA").direction(), Direction::LeftToRight);
	assert_eq!(locale("en-XA").direction(), Direction::LeftToRight);
	assert_eq!(locale("ar").direction(), Direction::RightToLeft);
	assert_eq!(locale("ar-XB").direction(), Direction::RightToLeft);
	assert_eq!(locale("he-IL").direction(), Direction::RightToLeft);
}

#[test]
fn the_built_in_locales_are_listed() {
	let tags = available_locales();
	for expected in ["en-CA", "en-XA", "ar-XB", "ar"] {
		assert!(tags.contains(&expected), "{expected} missing from {tags:?}");
	}
}
