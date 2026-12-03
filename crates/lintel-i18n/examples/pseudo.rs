// Prints every message in each locale: `cargo run -p lintel-i18n --example pseudo`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

use lintel_i18n::{Locale, msg, t, tn};

fn main() {
	for tag in ["en-CA", "en-XA", "ar-XB", "ar"] {
		let locale = Locale::new(tag).expect("a language tag");
		println!("{tag} ({:?})", locale.direction());
		println!(
			"  common.ok         {}",
			t(msg::COMMON_OK).resolve_in(&locale)
		);
		println!(
			"  common.cancel     {}",
			t(msg::COMMON_CANCEL).resolve_in(&locale)
		);
		println!(
			"  common.close      {}",
			t(msg::COMMON_CLOSE).resolve_in(&locale)
		);
		println!(
			"  greeting          {}",
			t(msg::GREETING).arg("name", "Ada").resolve_in(&locale)
		);
		println!(
			"  question.delete   {}",
			t(msg::QUESTION_DELETE)
				.arg("name", "notes.txt")
				.resolve_in(&locale)
		);
		for count in [0, 1, 2, 3, 11, 100] {
			println!(
				"  files.count({count:>3}) {}",
				tn(msg::FILES_COUNT, count).resolve_in(&locale)
			);
		}
	}
}
