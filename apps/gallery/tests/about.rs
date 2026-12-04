// The gallery's About window: its panes, its chip, its links, its art and its keys.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The About window the gallery opens (UIK-229), in the harness at its window size: each pane at
//! 1x and 2x with its accessibility tree, the version chip copying and saying so for 1.6 s, the
//! links, Escape, the segmented switch with the keyboard, the art swaying, resting under reduced
//! motion and turning when dragged, and the window in the pseudo-locales. Goldens are in
//! `tests/golden/about/`.

use std::sync::{Arc, Mutex};

use lintel_core::event::Key;
use lintel_core::task::Command;
use lintel_core::window_controls::WindowAction;
use lintel_gallery::Settings;
use lintel_test::Harness;
use lintel_test::golden::encode_png;
use lintel_tokens::ThemeId;
use lintel_widgets::about::{ABOUT_WINDOW, AboutDialog};
use lintel_widgets::window_buttons::ControlsStyle;

type Opened = Arc<Mutex<Vec<String>>>;

fn shown_in(theme: ThemeId, locale: &str) -> (Harness<AboutDialog>, Opened) {
	let opened: Opened = Arc::default();
	let record = Arc::clone(&opened);
	let app = AboutDialog::new(
		lintel_gallery::about::model(&Settings::default()),
		ControlsStyle::Gnome,
		Arc::new(move |url| record.lock().unwrap().push(url.to_string())),
	);
	let mut ui = Harness::builder()
		.size(ABOUT_WINDOW.0, ABOUT_WINDOW.1)
		.theme(theme)
		.locale(locale)
		.build(app);
	ui.describe();
	ui.advance(700);
	(ui, opened)
}

fn shown() -> (Harness<AboutDialog>, Opened) {
	shown_in(ThemeId::Afterglow, "en-CA")
}

/// The window's pixels at 1x, for comparing two moments.
fn pixels(ui: &mut Harness<AboutDialog>) -> Vec<u8> {
	encode_png(&ui.frame(1.0))
}

#[test]
fn each_pane_draws_at_both_scales_with_its_tree() {
	let (mut ui, _) = shown();
	ui.assert_png("about/about", 1.0)
		.assert_png("about/about", 2.0)
		.assert_a11y("about/about");
	ui.click_named("Credits");
	ui.assert_png("about/credits", 1.0)
		.assert_a11y("about/credits");
	ui.click_named("Licence");
	ui.assert_png("about/licence", 1.0)
		.assert_a11y("about/licence");
}

#[test]
fn the_window_draws_in_the_pseudo_locales_and_the_themes() {
	for (locale, name) in [("en-XA", "en-xa"), ("ar-XB", "ar-xb")] {
		let (mut ui, _) = shown_in(ThemeId::Afterglow, locale);
		ui.assert_png(&format!("about/about-{name}"), 1.0);
	}
	for (theme, name) in [
		(ThemeId::AfterglowLight, "light"),
		(ThemeId::AfterglowClassic, "classic"),
	] {
		let (mut ui, _) = shown_in(theme, "en-CA");
		ui.assert_png(&format!("about/about-{name}"), 1.0);
	}
}

#[test]
fn the_chip_copies_the_build_details_and_says_so_for_a_moment() {
	let (mut ui, _) = shown();
	let resting = pixels(&mut ui);
	ui.click_named("Copy version details");
	let commands = ui.take_commands();
	let copied = commands.iter().find_map(|command| match command {
		Command::SetClipboard(text) => Some(text.clone()),
		_ => None,
	});
	let copied = copied.expect("the click copies");
	assert!(copied.starts_with("Lintel "), "{copied}");
	assert!(copied.contains(env!("CARGO_PKG_VERSION")), "{copied}");
	ui.advance(100);
	let chip = pixels(&mut ui);
	assert_ne!(chip, resting, "the chip says Copied");
	ui.assert_png("about/copied", 1.0);
	ui.advance(1700);
	let later = pixels(&mut ui);
	assert_ne!(later, chip, "after 1.6 s the chip is back to its version");
}

#[test]
fn enter_on_the_chip_copies_too() {
	let (mut ui, _) = shown();
	ui.tab(); // the title bar's Close
	ui.tab(); // the chip
	ui.press(Key::Enter);
	let commands = ui.take_commands();
	assert!(
		commands
			.iter()
			.any(|command| matches!(command, Command::SetClipboard(_))),
		"{commands:?}"
	);
}

#[test]
fn escape_closes_the_window() {
	let (mut ui, _) = shown();
	ui.press(Key::Escape);
	assert!(
		ui.take_commands()
			.iter()
			.any(|command| matches!(command, Command::Window(WindowAction::Close)))
	);
}

#[test]
fn a_link_hands_its_address_to_the_app() {
	let (mut ui, opened) = shown();
	ui.click_named("Source");
	ui.click_named("Liminal HQ");
	assert_eq!(
		*opened.lock().unwrap(),
		[
			"https://github.com/liminal-hq-labs/lintel",
			"https://github.com/liminal-hq"
		]
	);
}

#[test]
fn the_switch_is_one_tab_stop_that_the_arrows_move() {
	let (mut ui, _) = shown();
	ui.tab(); // the title bar's Close
	ui.tab(); // the chip
	ui.tab(); // the switch's track
	ui.press(Key::ArrowRight);
	assert_eq!(ui.app().pane(), 1);
	ui.press(Key::End);
	assert_eq!(ui.app().pane(), 2);
	ui.press(Key::ArrowRight);
	assert_eq!(ui.app().pane(), 2, "it does not wrap");
	ui.press(Key::Home);
	assert_eq!(ui.app().pane(), 0);
}

#[test]
fn the_art_sways_and_rests_under_reduced_motion() {
	let (mut ui, _) = shown();
	let first = pixels(&mut ui);
	ui.advance(300);
	let later = pixels(&mut ui);
	assert_ne!(first, later, "the art moves with the frame clock");
	let (mut still, _) = shown();
	still.runtime().set_reduced_motion(true);
	let first = pixels(&mut still);
	still.advance(300);
	assert_eq!(
		first,
		pixels(&mut still),
		"and it does not under reduced motion"
	);
	assert!(!still.runtime().wants_frame(), "nothing asks for frames");
}

#[test]
fn dragging_the_art_turns_it_and_it_coasts_to_a_stop() {
	let (mut ui, _) = shown();
	ui.runtime().set_reduced_motion(true);
	let before = pixels(&mut ui);
	ui.press_pointer(280.0, 135.0);
	ui.hover(330.0, 135.0);
	ui.release_pointer(330.0, 135.0);
	let turned = pixels(&mut ui);
	assert_ne!(before, turned, "the drag turned the art");
	ui.assert_png("about/turned", 1.0);
}
