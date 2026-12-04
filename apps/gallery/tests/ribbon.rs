// The gallery's ribbon, File menu and app menu header, as the window shows them.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The live ribbon under the menu bar fits itself to the window's width, its File button drops the
//! File menu from its own corner, its buttons carry tooltips with a shortcut and a reason, and the
//! app menu leads with the Lintel lockup under the app's name (UIK-220 to UIK-228).

use lintel_core::event::Key;
use lintel_gallery::settings::CommandsRow;
use lintel_gallery::{Gallery, Page, Settings};
use lintel_test::Harness;
use lintel_widgets::window_buttons::ControlsStyle;

fn shown(settings: Settings, width: f64, height: f64) -> Harness<Gallery> {
	let app = Gallery::new(settings, Page::Chrome, Box::new(|_, _| {}))
		.on_platform(ControlsStyle::Gnome, true);
	let mut ui = Harness::builder().size(width, height).build(app);
	ui.describe();
	ui.advance(700);
	ui
}

/// No menu bar, so the ribbon's own names are the only ones.
fn ribbon_only() -> Settings {
	Settings {
		menu_bar: false,
		..Settings::default()
	}
}

#[test]
fn the_ribbon_fits_the_window_as_it_narrows_and_widens() {
	let mut wide = shown(ribbon_only(), 880.0, 300.0);
	let roomy = wide.rect_named("Classic toolbar").width();
	assert!(roomy > 80.0, "a labelled button: {roomy}");
	let mut narrow = shown(ribbon_only(), 330.0, 300.0);
	let tight = narrow.rect_named("Classic toolbar").width();
	assert!(tight < 40.0, "an icon button: {tight}");
	narrow.assert_png("gallery/ribbon-narrow", 1.0);
	narrow.resize(880.0, 300.0);
	assert_eq!(narrow.rect_named("Classic toolbar").width(), roomy);
}

#[test]
fn the_file_button_drops_the_file_menu_from_its_corner() {
	let mut ui = shown(ribbon_only(), 880.0, 300.0);
	let file = ui.rect_named("File");
	ui.click_named("File");
	let quit = ui.rect_named("Quit");
	assert!(quit.y0 >= file.y1, "the menu hangs under the button");
	assert!((quit.x0 - file.x0).abs() < 12.0, "from its start edge");
	ui.assert_png("gallery/ribbon-file-menu", 1.0);
	ui.press(Key::Escape);
	assert!(!ui.names().iter().any(|name| name == "Quit"));
}

#[test]
fn a_ribbon_button_shows_its_shortcut_and_a_disabled_one_its_reason() {
	let mut ui = shown(ribbon_only(), 880.0, 300.0);
	ui.hover_named("Title bar");
	ui.advance(600);
	ui.assert_png("gallery/ribbon-tooltip", 1.0);
}

#[test]
fn the_app_menu_leads_with_the_lockup() {
	let mut ui = shown(
		Settings {
			commands: CommandsRow::Hidden,
			..Settings::default()
		},
		880.0,
		500.0,
	);
	ui.click_named("Main menu");
	assert!(
		ui.names().iter().any(|name| name == "Lintel gallery"),
		"the header keeps the app's name for assistive technology: {:?}",
		ui.names()
	);
	ui.assert_png("gallery/app-menu-wordmark", 1.0);
}
