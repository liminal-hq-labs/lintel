// The active locale changes at run time, and text built earlier follows it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

use lintel_i18n::{Direction, direction, locale, msg, set_locale, t, tn};

// One test, because the active locale is process-wide and tests in a file run in parallel.
#[test]
fn switching_the_locale_changes_text_already_built() {
	assert_eq!(locale().tag(), "en-CA");
	let ok = t(msg::COMMON_OK);
	let files = tn(msg::FILES_COUNT, 2);
	assert_eq!(ok.to_string(), "OK");
	assert_eq!(files.to_string(), "2 files");
	assert_eq!(direction(), Direction::LeftToRight);

	set_locale("ar").expect("a language tag");
	assert_eq!(ok.to_string(), "موافق");
	assert_eq!(files.to_string(), "ملفان");
	assert_eq!(direction(), Direction::RightToLeft);

	set_locale("en-XA").expect("a language tag");
	assert_eq!(ok.to_string(), "[ÖĶ ·]");
	assert_eq!(direction(), Direction::LeftToRight);

	assert!(set_locale("???").is_err());
	assert_eq!(
		locale().tag(),
		"en-XA",
		"a refused switch leaves the locale alone"
	);

	set_locale("en-CA").expect("a language tag");
	assert_eq!(ok.to_string(), "OK");
}
