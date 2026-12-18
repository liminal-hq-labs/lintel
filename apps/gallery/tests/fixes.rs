// Scrolling, the window's title, the app menu's layout and the window menu of the gallery.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The gallery as the binary opens it (880 wide, short enough that every page scrolls): the wheel,
//! the keys and the scrollbar scroll the page, the title bar shows the view and the window
//! manager's title the view and the app, the app menu is a flat list under headings, and a right
//! click or Alt+Space opens the window menu. Goldens are in `tests/golden/gallery/`.

use lintel_core::app::App;
use lintel_core::event::{Event, Key, Modifiers, PointerButton};
use lintel_core::geometry::Point;
use lintel_gallery::settings::CommandsRow;
use lintel_gallery::{Gallery, Page, Settings};
use lintel_test::Harness;
use lintel_widgets::window_buttons::ControlsStyle;

const WIDTH: f64 = 880.0;
const SHORT: f64 = 240.0;

/// The title bar and the page, with nothing else above the page: the menu bar and the commands
/// row are off, so the page's box is known (220 to the right edge, 40 to 28 above the bottom).
fn plain() -> Settings {
	Settings {
		menu_bar: false,
		commands: CommandsRow::Hidden,
		..Settings::default()
	}
}

fn shown(settings: Settings, page: Page, height: f64) -> Harness<Gallery> {
	let app =
		Gallery::new(settings, page, Box::new(|_, _| {})).on_platform(ControlsStyle::Gnome, true);
	let mut ui = Harness::builder().size(WIDTH, height).build(app);
	ui.describe();
	ui.advance(700);
	ui
}

fn right_click(ui: &mut Harness<Gallery>, x: f64, y: f64) {
	let pos = Point::new(x, y);
	ui.event(Event::PointerPressed {
		pos,
		button: PointerButton::Secondary,
	});
	ui.event(Event::PointerReleased {
		pos,
		button: PointerButton::Secondary,
	});
}

// --- Scrolling --------------------------------------------------------------------------------

#[test]
fn every_page_scrolls_with_the_wheel_and_the_keys() {
	for which in Page::ALL {
		let mut ui = shown(plain(), which, SHORT);
		let top = ui.frame(1.0);
		ui.wheel(500.0, 100.0, 0.0, 120.0);
		let wheeled = ui.frame(1.0);
		assert!(wheeled != top, "{which:?}: the wheel scrolls the page");
		// Nothing has the focus: the keys still scroll the page.
		ui.press(Key::Home);
		assert!(ui.frame(1.0) == top, "{which:?}: Home returns to the top");
		ui.press(Key::PageDown);
		let paged = ui.frame(1.0);
		assert!(paged != top, "{which:?}: Page Down scrolls");
		ui.press(Key::PageUp);
		assert!(ui.frame(1.0) == top, "{which:?}: Page Up returns");
		ui.press(Key::End);
		let end = ui.frame(1.0);
		assert!(end != top, "{which:?}: End goes to the end");
		ui.press(Key::ArrowUp);
		assert!(ui.frame(1.0) != end, "{which:?}: the arrows scroll a line");
		ui.press(Key::Home);
		assert!(ui.frame(1.0) == top, "{which:?}: and Home is the top again");
	}
}

#[test]
fn the_status_bar_stays_in_the_window_and_the_window_chrome_page_reaches_its_end() {
	let mut ui = shown(plain(), Page::Chrome, 600.0);
	ui.assert_png("gallery/scroll-chrome-top", 1.0);
	ui.press(Key::End);
	ui.assert_png("gallery/scroll-chrome-end", 1.0)
		.assert_png("gallery/scroll-chrome-end", 2.0);
}

#[test]
fn the_scrollbar_thumb_drags_and_a_press_on_the_track_jumps() {
	let mut ui = shown(plain(), Page::Forms, 600.0);
	let top = ui.frame(1.0);
	// The thumb is in the 16 px gutter at the page's right edge, from the page's top.
	let x = WIDTH - 12.0;
	ui.press_pointer(x, 60.0);
	ui.hover(x, 200.0);
	let dragged = ui.frame(1.0);
	assert!(dragged != top, "dragging the thumb scrolls");
	ui.hover(x, 5000.0);
	ui.release_pointer(x, 5000.0);
	let end = ui.frame(1.0);
	let at_end = |ui: &mut Harness<Gallery>| -> String {
		ui.describe()
			.lines()
			.filter(|line| !line.contains("w=2 #ffaa40ff"))
			.collect::<Vec<_>>()
			.join("\n")
	};
	let dragged_to_end = at_end(&mut ui);
	assert!(end != dragged, "dragging past the end goes to the end");
	ui.press(Key::End);
	assert!(
		at_end(&mut ui) == dragged_to_end,
		"the thumb's last place is what End shows"
	);
	// A press on the empty track puts the thumb there and scrolls.
	let mut ui = shown(plain(), Page::Forms, 600.0);
	ui.press_pointer(x, 400.0);
	ui.release_pointer(x, 400.0);
	assert!(ui.frame(1.0) != top, "the track jumps");
	ui.assert_png("gallery/scroll-forms-track", 1.0);
}

// --- The title --------------------------------------------------------------------------------

#[test]
fn the_title_bar_and_the_window_manager_show_the_view_and_the_app_menu_the_app() {
	let mut ui = shown(Settings::default(), Page::Forms, 600.0);
	assert_eq!(
		ui.app().window_title().resolve(),
		"Form controls",
		"the window manager's title is the view, the instance"
	);
	let update = ui.runtime().accessibility();
	let values: Vec<String> = update
		.nodes
		.iter()
		.filter_map(|(_, node)| node.value().map(str::to_string))
		.collect();
	assert!(
		values.iter().any(|value| value == "Form controls"),
		"the bar's title is the view: {values:?}"
	);
	assert!(
		!values.iter().any(|value| value.contains("Lintel gallery")),
		"the app's name is not in the bar: {values:?}"
	);
	ui.click_named("Window chrome");
	assert_eq!(
		ui.app().window_title().resolve(),
		"Window chrome",
		"it follows the page"
	);
}

// --- The app menu -----------------------------------------------------------------------------

#[test]
fn the_app_menu_is_a_flat_list_with_the_app_at_its_head_and_headings_over_its_groups() {
	let mut ui = shown(Settings::default(), Page::Forms, 700.0);
	ui.click_named("Main menu");
	let names = ui.names();
	let start = names
		.iter()
		.position(|name| name == "Lintel gallery")
		.expect("the header names the app");
	let order = [
		"Lintel gallery",
		"Window",
		"Show menu bar",
		"Show title bar",
		"Window control style",
		"Commands row",
		"Underlined letters",
		"Appearance",
		"Theme",
		"Language",
		"Display",
		"Scale",
		"Renderer",
		"About…",
		"Quit",
	];
	let mut at = start;
	for expected in order {
		let found = names[at..]
			.iter()
			.position(|name| name == expected)
			.unwrap_or_else(|| panic!("{expected} follows in order: {names:?}"));
		at += found + 1;
	}
	// Nothing nests: a submenu's choices are not listed until it is opened.
	assert!(!names.iter().any(|name| name == "GNOME"), "{names:?}");
	ui.assert_png("gallery/app-menu-flat", 1.0)
		.assert_png("gallery/app-menu-flat", 2.0);
}

#[test]
fn the_underlined_letters_item_is_a_switch() {
	let mut ui = shown(Settings::default(), Page::Forms, 700.0);
	ui.click_named("Main menu");
	ui.click_named("Underlined letters");
	assert_eq!(
		ui.app().settings().mnemonics,
		lintel_widgets::menu_model::MnemonicMode::Always
	);
}

// --- The window menu --------------------------------------------------------------------------

const ITEMS: [&str; 9] = [
	"Restore",
	"Move",
	"Size",
	"Minimise",
	"Maximise",
	"Always on top",
	"Move to workspace",
	"More options…",
	"Close",
];

fn assert_window_menu(ui: &mut Harness<Gallery>, context: &str) {
	let names = ui.names();
	for expected in ITEMS {
		assert!(
			names.iter().any(|name| name == expected),
			"{context}: {expected} is in the window menu: {names:?}"
		);
	}
}

#[test]
fn a_right_click_on_the_title_bar_in_every_control_style_opens_the_window_menu() {
	for style in ControlsStyle::ALL {
		let settings = Settings {
			controls: Some(style),
			..Settings::default()
		};
		let mut ui = shown(settings, Page::Forms, 600.0);
		// Empty space in the bar: past the title, short of the buttons.
		let at = if style == ControlsStyle::MacOs {
			(700.0, 14.0)
		} else {
			(240.0, 18.0)
		};
		right_click(&mut ui, at.0, at.1);
		assert_window_menu(&mut ui, style.name());
		ui.press(Key::Escape);
		assert!(!ui.names().iter().any(|name| name == "Move to workspace"));
	}
}

#[test]
fn a_right_click_on_the_merged_menu_bar_row_opens_it_too() {
	let settings = Settings {
		title_bar: false,
		..Settings::default()
	};
	let mut ui = shown(settings, Page::Forms, 600.0);
	right_click(&mut ui, 640.0, 18.0);
	assert_window_menu(&mut ui, "merged row");
}

#[test]
fn the_window_menu_dims_what_the_shell_cannot_do_and_chooses_what_it_can() {
	let mut ui = shown(Settings::default(), Page::Forms, 600.0);
	right_click(&mut ui, 240.0, 18.0);
	ui.assert_png("gallery/window-menu", 1.0)
		.assert_png("gallery/window-menu", 2.0)
		.assert_a11y("gallery/window-menu");
	// A dimmed item takes the press and does nothing, and the menu stays.
	ui.click_named("Move to workspace");
	assert!(ui.take_commands().is_empty());
	assert!(ui.names().iter().any(|name| name == "Move to workspace"));
	ui.click_named("Always on top");
	assert_eq!(
		ui.take_commands(),
		[lintel_core::task::Command::Window(
			lintel_core::window_controls::WindowAction::SetAlwaysOnTop(true)
		)]
	);
	assert!(!ui.names().iter().any(|name| name == "Move to workspace"));
}

#[test]
fn alt_space_opens_the_window_menu_from_anywhere() {
	let mut ui = shown(Settings::default(), Page::Forms, 600.0);
	ui.press_with(
		Key::Space,
		Modifiers {
			alt: true,
			..Modifiers::NONE
		},
	);
	assert_window_menu(&mut ui, "Alt+Space");
}

#[test]
fn f10_and_alt_space_are_the_keyboard_ways_to_the_menus() {
	let hidden = Settings {
		menu_bar: false,
		..Settings::default()
	};
	let mut ui = shown(hidden, Page::Forms, 600.0);
	ui.press(Key::Function(10));
	assert!(
		matches!(
			ui.app().menu_source(),
			Some(lintel_widgets::menu_model::Source::App)
		),
		"F10 opens the app menu when the bar is off"
	);
}

#[test]
fn the_menus_page_shows_the_window_menu() {
	let mut ui = shown(Settings::default(), Page::Menus, 900.0);
	ui.click_named("Open the window menu");
	assert_window_menu(&mut ui, "the page's button");
	ui.assert_png("gallery/menus-window-menu", 1.0);
}
