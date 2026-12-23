// Shaping, bidi, caret and fallback tests over the bundled fonts.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Shaping, bidi, caret and fallback tests over the bundled fonts.

use lintel_core::text_measure::TextMeasure;
use lintel_text::fonts::NOTO_SANS_ARABIC;
use lintel_text::{Affinity, Face, TextStyle, TextSystem};

const MIXED: &str = "Hello \u{645}\u{631}\u{62D}\u{628}\u{627} world";
const ARABIC_WORD: &str = "\u{645}\u{631}\u{62D}\u{628}\u{627}";

fn body(size: f32) -> TextStyle {
	TextStyle::new(Face::Body, size)
}

#[test]
fn a_mixed_arabic_and_english_line_is_in_visual_order() {
	let system = TextSystem::default();
	let shaped = system.shape(MIXED, &body(16.0), None);
	assert!(!shaped.is_rtl(), "the paragraph starts with English");

	let runs = shaped.direction_runs();
	assert_eq!(runs.len(), 3, "English, Arabic, English: {runs:?}");
	let directions: Vec<bool> = runs.iter().map(|run| run.is_rtl).collect();
	assert_eq!(directions, [false, true, false]);

	// On screen the three runs run left to right as they are written, and they tile the line.
	assert!(runs[0].x < runs[1].x && runs[1].x < runs[2].x, "{runs:?}");
	for pair in runs.windows(2) {
		let gap = (pair[0].x + pair[0].width - pair[1].x).abs();
		assert!(gap < 0.01, "runs are not contiguous: {pair:?}");
	}
	assert_eq!(&MIXED[runs[1].text_range.clone()], ARABIC_WORD);

	// The Arabic reads right to left inside its run.
	let visual = shaped.visual_text();
	let reversed: String = ARABIC_WORD.chars().rev().collect();
	assert_eq!(visual, format!("Hello {reversed} world"));
}

#[test]
fn a_right_to_left_paragraph_puts_its_first_run_on_the_right() {
	let system = TextSystem::default();
	let text = format!("{ARABIC_WORD} Hello");
	let shaped = system.shape(&text, &body(16.0), None);
	assert!(shaped.is_rtl(), "the paragraph starts with Arabic");
	let runs = shaped.direction_runs();
	assert_eq!(runs.len(), 2, "{runs:?}");
	// Visual order, left to right: the English first, then the Arabic that was written first.
	assert!(!runs[0].is_rtl && runs[1].is_rtl, "{runs:?}");
	assert_eq!(&text[runs[1].text_range.clone()], format!("{ARABIC_WORD} "));
}

#[test]
fn arabic_falls_back_to_the_bundled_noto_font_and_has_no_missing_glyphs() {
	let system = TextSystem::default();
	let shaped = system.shape(MIXED, &body(16.0), None);
	assert_eq!(shaped.missing_glyphs(), 0);
	let runs = shaped.glyph_runs();
	let arabic = runs.iter().find(|run| run.is_rtl).expect("an Arabic run");
	let english = runs.iter().find(|run| !run.is_rtl).expect("an English run");
	assert_eq!(
		arabic.font.data.as_ref(),
		NOTO_SANS_ARABIC,
		"Arabic comes from Noto Sans Arabic"
	);
	assert_ne!(
		english.font.data.as_ref(),
		NOTO_SANS_ARABIC,
		"English stays in Inter"
	);
}

#[test]
fn caret_stops_run_across_a_ligature() {
	// Inter turns `->` into one arrow glyph: two characters, one glyph, and still a caret stop
	// between them, halfway.
	let system = TextSystem::default();
	let shaped = system.shape("a->b", &body(24.0), None);
	let glyphs: usize = shaped.glyph_runs().iter().map(|run| run.glyphs.len()).sum();
	assert_eq!(glyphs, 3, "a, the arrow ligature, b");

	let stops = shaped.caret_stops();
	let indexes: Vec<usize> = stops.iter().map(|stop| stop.index).collect();
	assert_eq!(
		indexes,
		[0, 1, 2, 3, 4],
		"a stop per character, plus the end"
	);
	let arrow_start = stops[1].x;
	let arrow_middle = stops[2].x;
	let arrow_end = stops[3].x;
	assert!(
		arrow_start < arrow_middle && arrow_middle < arrow_end,
		"{stops:?}"
	);
	assert!(
		((arrow_start + arrow_end) / 2.0 - arrow_middle).abs() < 0.01,
		"the ligature's advance splits evenly: {stops:?}"
	);
	// Clicking in the left half of the arrow lands before the hyphen, in the right half after it.
	assert_eq!(shaped.caret_at_point(arrow_start + 1.0, 4.0).index(), 1);
	assert_eq!(shaped.caret_at_point(arrow_end - 1.0, 4.0).index(), 3);
	// Walking right visits every stop, including the one inside the ligature.
	let mut caret = shaped.caret_at(0, Affinity::Downstream);
	let mut visited = vec![caret.index()];
	loop {
		let next = shaped.caret_right(caret);
		if next == caret {
			break;
		}
		caret = next;
		visited.push(caret.index());
	}
	assert_eq!(visited, [0, 1, 2, 3, 4]);
}

#[test]
fn caret_stops_in_right_to_left_text_run_from_the_right_edge() {
	let system = TextSystem::default();
	let text = "\u{644}\u{627}\u{644}\u{627}";
	let shaped = system.shape(text, &body(24.0), None);
	let stops = shaped.caret_stops();
	let indexes: Vec<usize> = stops.iter().map(|stop| stop.index).collect();
	assert_eq!(indexes, [0, 2, 4, 6, 8]);
	for pair in stops.windows(2) {
		assert!(
			pair[0].x > pair[1].x,
			"later text sits further left: {stops:?}"
		);
	}
	assert!((stops[0].x - shaped.width()).abs() < 0.01 && stops[4].x.abs() < 0.01);
}

#[test]
#[cfg(feature = "mono-font")]
fn caret_stops_across_a_contextual_run_in_the_mono_face_stay_in_even_cells() {
	let system = TextSystem::default();
	let shaped = system.shape("a=>b", &TextStyle::new(Face::Mono, 20.0), None);
	let stops = shaped.caret_stops();
	let indexes: Vec<usize> = stops.iter().map(|stop| stop.index).collect();
	assert_eq!(indexes, [0, 1, 2, 3, 4]);
	let cell = stops[1].x - stops[0].x;
	assert!(cell > 0.0);
	for pair in stops.windows(2) {
		assert!(
			((pair[1].x - pair[0].x) - cell).abs() < 0.01,
			"even cells through the ligature: {stops:?}"
		);
	}
}

#[test]
fn the_caret_moves_by_screen_direction_through_mixed_text() {
	let system = TextSystem::default();
	let shaped = system.shape(MIXED, &body(16.0), None);
	let mut caret = shaped.caret_at(0, Affinity::Downstream);
	let mut last_x = shaped.caret_rect(caret, 1.0).x0;
	let mut steps = 0;
	// Walking right across the whole line never moves the caret left of where it was by more than
	// the width of a bidi boundary jump, and ends at the right edge.
	for _ in 0..40 {
		let next = shaped.caret_right(caret);
		if next == caret {
			break;
		}
		caret = next;
		steps += 1;
		let x = shaped.caret_rect(caret, 1.0).x0;
		assert!(x >= last_x - 0.01, "the caret went left: {last_x} to {x}");
		last_x = x;
	}
	assert!(steps >= MIXED.chars().count(), "{steps} steps");
	assert!((last_x - shaped.width()).abs() < 1.0);
}

#[test]
fn clicking_a_point_finds_the_caret_and_the_selection_covers_a_range() {
	let system = TextSystem::default();
	let shaped = system.shape("Hello world", &body(16.0), None);
	let stops = shaped.caret_stops();
	let target = &stops[5];
	let caret = shaped.caret_at_point(target.x + 0.2, 4.0);
	assert_eq!(caret.index(), 5);

	let rects = shaped.selection_rects(0..5);
	assert_eq!(rects.len(), 1);
	assert!(rects[0].x0.abs() < 0.01);
	assert!((rects[0].x1 - target.x).abs() < 0.01);
	assert!((rects[0].height() - shaped.height()).abs() < 0.01);
}

#[test]
fn an_emoji_has_no_bundled_glyph_and_shows_the_missing_box_without_breaking_the_line() {
	// No emoji font is bundled, and no host font is read by default: the emoji shapes to the
	// primary font's missing-glyph box, the text around it is untouched, and the caret treats
	// the emoji as one character.
	let system = TextSystem::default();
	let text = "ok \u{1F600} ok";
	let shaped = system.shape(text, &body(16.0), None);
	assert_eq!(shaped.missing_glyphs(), 1, "exactly the emoji is missing");
	let missing = shaped
		.glyph_runs()
		.into_iter()
		.find(|run| run.missing_glyphs() > 0)
		.expect("the run holding the emoji");
	assert_eq!(
		missing.glyphs.iter().filter(|glyph| glyph.id == 0).count(),
		1
	);

	let indexes: Vec<usize> = shaped.caret_stops().iter().map(|stop| stop.index).collect();
	assert_eq!(indexes, [0, 1, 2, 3, 7, 8, 9, 10], "four bytes, one stop");
	let plain = system.shape("ok  ok", &body(16.0), None);
	assert!(shaped.width() > plain.width(), "the box takes room");
}

#[cfg(feature = "system-fonts")]
#[test]
fn the_opt_in_system_fallback_can_draw_an_emoji() {
	use lintel_text::FontOptions;
	let system = TextSystem::new(FontOptions::with_system_fallback());
	let shaped = system.shape("ok \u{1F600} ok", &body(16.0), None);
	if shaped.missing_glyphs() > 0 {
		eprintln!("no host font covers the emoji; nothing to check on this machine");
		return;
	}
	let bundled_only = TextSystem::default().shape("ok \u{1F600} ok", &body(16.0), None);
	assert!(
		bundled_only.missing_glyphs() > 0,
		"the default build stays host-independent"
	);
}

#[test]
fn text_wraps_at_the_width_and_every_line_fits() {
	let system = TextSystem::default();
	let text = "The quick brown fox jumps over the lazy dog and keeps running";
	let narrow = system.shape(text, &body(13.0), Some(120.0));
	assert!(narrow.line_count() >= 3, "{} lines", narrow.line_count());
	assert!(narrow.width() <= 120.0 + 0.01);
	let ranges = narrow.line_ranges();
	assert_eq!(ranges.first().map(|r| r.start), Some(0));
	assert_eq!(ranges.last().map(|r| r.end), Some(text.len()));
	let wide = system.shape(text, &body(13.0), None);
	assert_eq!(wide.line_count(), 1);
	assert!(narrow.height() > wide.height() * 2.0);
}

#[test]
fn measure_rounds_up_and_a_label_is_shaped_once_for_any_width() {
	let system = TextSystem::default();
	let style = body(13.0);
	let (width, height) = system.measure("Save", &style, None);
	assert_eq!(width, width.ceil());
	assert!(width > 10.0 && height >= 13.0, "{width} x {height}");

	let before = system.cache_stats();
	for max in [200.0, 300.0, 1000.0] {
		let sized = system.measure("Save", &style, Some(max));
		assert_eq!(sized, (width, height));
	}
	let after = system.cache_stats();
	assert_eq!(
		after.misses, before.misses,
		"no new shaping for wider boxes"
	);

	// Through the trait, as core calls it.
	let measurer = system.measurer(style);
	let dynamic: &dyn TextMeasure = &measurer;
	assert_eq!(dynamic.measure("Save", None), (width, height));

	// A box narrower than the text wraps it.
	let (_, wrapped_height) = system.measure("Save the whole document now", &style, Some(60.0));
	let (_, single_height) = system.measure("Save the whole document now", &style, None);
	assert!(wrapped_height > single_height);

	// Empty text still has a line's height, so an empty field does not collapse.
	let (empty_width, empty_height) = system.measure("", &style, None);
	assert_eq!(empty_width, 0.0);
	assert_eq!(empty_height, height);

	// A bad width is wrapped nowhere, not a panic.
	let _ = system.measure("Save", &style, Some(f32::NAN));
	let _ = system.measure("Save", &style, Some(-5.0));
}

#[test]
fn the_cache_evicts_by_generation_and_keeps_what_is_in_use() {
	let system = TextSystem::with_generation_size(Default::default(), 4);
	let style = body(13.0);
	for index in 0..20 {
		let _ = system.shape(&format!("label {index}"), &style, None);
	}
	assert!(
		system.cache_stats().entries <= 8,
		"{:?}",
		system.cache_stats()
	);
	let before = system.cache_stats().misses;
	let _ = system.shape("label 19", &style, None);
	assert_eq!(
		system.cache_stats().misses,
		before,
		"the newest is still cached"
	);
	system.clear_cache();
	assert_eq!(system.cache_stats().entries, 0);
}

#[test]
fn shaped_text_and_the_system_cross_threads() {
	fn assert_send_sync<T: Send + Sync>() {}
	assert_send_sync::<TextSystem>();
	assert_send_sync::<lintel_text::ShapedText>();
}

#[test]
#[cfg(all(feature = "mono-font", feature = "heading-font"))]
fn every_face_resolves_to_its_bundled_font() {
	let system = TextSystem::default();
	for (face, text) in [
		(Face::Heading, "Lintel"),
		(Face::Mono, "let x = 1;"),
		(Face::Body, "Hello"),
	] {
		let shaped = system.shape(text, &TextStyle::new(face, 20.0), None);
		assert_eq!(shaped.missing_glyphs(), 0, "{face:?}");
	}
	let heading = system.shape("Lintel", &TextStyle::new(Face::Heading, 20.0), None);
	let body_text = system.shape("Lintel", &TextStyle::new(Face::Body, 20.0), None);
	assert_ne!(
		heading.glyph_runs()[0].font.data.as_ref().len(),
		body_text.glyph_runs()[0].font.data.as_ref().len(),
		"the heading is Space Grotesk, not Inter"
	);
}
