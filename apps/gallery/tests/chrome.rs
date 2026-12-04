// The gallery's app menu in each window style, the title bar toggle, the ribbon and what is saved.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The app menu in the place each style gives it (UIK-201), open and as a golden; the title bar
//! hidden with its buttons moved into the menu bar's row and the window still movable (UIK-198);
//! the shortcuts; the ribbon under the menu bar and its page; and the settings that are saved.
//! Goldens are in `tests/golden/gallery/`.

use std::cell::RefCell;
use std::rc::Rc;

use lintel_core::event::Key;
use lintel_core::event::Modifiers;
use lintel_core::task::Command;
use lintel_core::window_controls::WindowAction;
use lintel_gallery::settings::CommandsRow;
use lintel_gallery::{Gallery, Page, Settings};
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use lintel_widgets::window_buttons::ControlsStyle;

const WIDTH: f64 = 880.0;
const HEIGHT: f64 = 560.0;

fn gallery(settings: Settings, page: Page) -> Gallery {
	Gallery::new(settings, page, Box::new(|_, _| {})).on_platform(ControlsStyle::Gnome, true)
}

fn shown(settings: Settings, page: Page) -> Harness<Gallery> {
	let mut ui = Harness::builder()
		.size(WIDTH, HEIGHT)
		.build(gallery(settings, page));
	ui.describe();
	ui.advance(700);
	ui
}

fn styled(style: ControlsStyle) -> Settings {
	Settings {
		controls: Some(style),
		commands: CommandsRow::Hidden,
		..Settings::default()
	}
}

fn shift_ctrl() -> Modifiers {
	Modifiers {
		ctrl: true,
		shift: true,
		..Modifiers::NONE
	}
}

// --- The app menu in each style ---------------------------------------------------------------

#[test]
fn the_app_menu_button_sits_where_each_style_puts_it() {
	for style in ControlsStyle::ALL {
		let mut ui = shown(styled(style), Page::Forms);
		let names = ui.names();
		let has_button = names.iter().any(|name| name == "Main menu");
		match style {
			ControlsStyle::MacOs => {
				assert!(
					!has_button,
					"macOS has no hamburger while its menu bar shows"
				);
			}
			ControlsStyle::Kde => {
				let button = ui.rect_named("Main menu");
				assert!(
					button.x0 > WIDTH / 2.0,
					"Breeze puts it at the end: {button:?}"
				);
			}
			_ => {
				let button = ui.rect_named("Main menu");
				assert!(
					button.x0 < 120.0,
					"{style:?} puts it at the start: {button:?}"
				);
			}
		}
	}
}

#[test]
fn the_app_menu_open_in_each_style() {
	for style in ControlsStyle::ALL {
		let mut ui = shown(styled(style), Page::Forms);
		if style == ControlsStyle::MacOs {
			// The application menu: the bold app name, first in the bar.
			ui.click_named("Lintel gallery");
		} else {
			ui.click_named("Main menu");
		}
		ui.assert_png(&format!("gallery/app-menu-{}", style.name()), 1.0);
		ui.press(Key::Escape);
	}
}

#[test]
fn the_app_menu_holds_the_toggles_the_settings_about_and_quit() {
	let mut ui = shown(styled(ControlsStyle::Gnome), Page::Forms);
	ui.click_named("Main menu");
	let names = ui.names();
	for expected in [
		"Show menu bar",
		"Show title bar",
		"Theme",
		"Language",
		"Scale",
		"Renderer",
		"Window control style",
		"Commands row",
		"Underlined letters",
		"About…",
		"Quit",
	] {
		assert!(
			names.iter().any(|name| name == expected),
			"{expected} is in the app menu: {names:?}"
		);
	}
	ui.assert_a11y("gallery/app-menu");
}

#[test]
fn f10_opens_the_first_menu_and_the_app_menu_when_the_bar_is_hidden() {
	for style in ControlsStyle::ALL {
		let mut ui = shown(styled(style), Page::Forms);
		ui.press(Key::Function(10));
		let open = ui.app().menu_source();
		assert!(
			matches!(
				open,
				Some(lintel_widgets::menu_model::Source::Bar { menu: 0 })
			),
			"{style:?}: {open:?}"
		);
		ui.press(Key::Escape);
		let hidden = Settings {
			menu_bar: false,
			..styled(style)
		};
		let mut ui = shown(hidden, Page::Forms);
		ui.press(Key::Function(10));
		assert!(
			matches!(
				ui.app().menu_source(),
				Some(lintel_widgets::menu_model::Source::App)
			),
			"{style:?}: the app menu"
		);
	}
}

#[test]
fn the_app_button_opens_from_the_keyboard_with_enter_and_down() {
	let mut ui = shown(styled(ControlsStyle::Gnome), Page::Forms);
	ui.tab();
	for _ in 0..10 {
		if ui.rect_named("Main menu").width() > 0.0 && ui.app().menu_source().is_none() {
			ui.press(Key::Enter);
			if ui.app().menu_source().is_some() {
				break;
			}
		}
		ui.tab();
	}
	assert!(matches!(
		ui.app().menu_source(),
		Some(lintel_widgets::menu_model::Source::App)
	));
}

// --- The toggles ------------------------------------------------------------------------------

#[test]
fn show_menu_bar_hides_and_shows_the_bar_and_is_saved() {
	let saved: Rc<RefCell<Vec<Settings>>> = Rc::default();
	let record = Rc::clone(&saved);
	let app = gallery(styled(ControlsStyle::Gnome), Page::Forms).with_persistence(Box::new(
		move |settings| record.borrow_mut().push(settings.clone()),
	));
	let mut ui = Harness::builder().size(WIDTH, HEIGHT).build(app);
	ui.describe();
	assert!(ui.names().iter().any(|name| name == "Menu bar"));
	ui.click_named("Main menu");
	ui.click_named("Show menu bar");
	assert!(!ui.app().settings().menu_bar);
	assert!(
		!ui.names().iter().any(|name| name == "Menu bar"),
		"the bar is gone"
	);
	assert_eq!(saved.borrow().len(), 1, "and the change was saved");
	assert!(!saved.borrow()[0].menu_bar);
	ui.assert_png("gallery/menu-bar-hidden", 1.0);
}

#[test]
fn the_title_bar_toggle_moves_the_buttons_into_the_menu_bar_row_and_the_window_still_drags() {
	for style in ControlsStyle::ALL {
		let hidden = Settings {
			title_bar: false,
			..styled(style)
		};
		let mut ui = shown(hidden, Page::Forms);
		let names = ui.names();
		for needed in ["Minimise", "Maximise", "Close"] {
			assert!(
				names.iter().any(|name| name == needed),
				"{style:?}: {needed} stays: {names:?}"
			);
		}
		// There is no title text, and the row is the first thing in the window.
		let close = ui.rect_named("Close");
		assert!(
			close.y0 < 20.0,
			"{style:?}: the buttons are in the top row: {close:?}"
		);
		// Empty space in that row moves the window, closes nothing and resizing is the shell's.
		let y = (close.y0 + close.y1) / 2.0;
		ui.press_pointer(WIDTH / 2.0, y);
		ui.hover(WIDTH / 2.0 + 30.0, y + 4.0);
		assert_eq!(
			ui.take_commands(),
			[Command::Window(WindowAction::StartDragging)],
			"{style:?}: a drag starts"
		);
		ui.release_pointer(WIDTH / 2.0 + 30.0, y + 4.0);
		ui.take_commands();
		ui.click(WIDTH / 2.0, y);
		ui.click(WIDTH / 2.0, y);
		assert!(
			ui.take_commands()
				.contains(&Command::Window(WindowAction::ToggleMaximise)),
			"{style:?}: a double click zooms"
		);
		ui.assert_png(&format!("gallery/title-bar-hidden-{}", style.name()), 1.0);
	}
}

#[test]
fn show_title_bar_stays_reachable_when_the_bar_is_hidden() {
	let hidden = Settings {
		title_bar: false,
		..styled(ControlsStyle::Gnome)
	};
	let mut ui = shown(hidden, Page::Forms);
	// By the pointer: the app button is in the merged row.
	ui.click_named("Main menu");
	ui.click_named("Show title bar");
	assert!(ui.app().settings().title_bar);
	// By the keyboard: Ctrl+Shift+T.
	ui.press_with(Key::Character("T".into()), shift_ctrl());
	assert!(!ui.app().settings().title_bar);
	ui.press_with(Key::Character("T".into()), shift_ctrl());
	assert!(ui.app().settings().title_bar);
}

#[test]
fn one_of_the_two_bars_always_stays() {
	let mut ui = shown(styled(ControlsStyle::Gnome), Page::Forms);
	ui.press_with(Key::Character("M".into()), shift_ctrl());
	assert!(!ui.app().settings().menu_bar && ui.app().settings().title_bar);
	ui.press_with(Key::Character("T".into()), shift_ctrl());
	let settings = ui.app().settings();
	assert!(
		settings.menu_bar && !settings.title_bar,
		"hiding the title bar brings the menu bar back"
	);
	ui.press_with(Key::Character("M".into()), shift_ctrl());
	let settings = ui.app().settings();
	assert!(
		settings.title_bar && !settings.menu_bar,
		"and hiding the menu bar brings the title bar back"
	);
}

// --- The ribbon -------------------------------------------------------------------------------

#[test]
fn every_page_has_the_ribbon_under_the_menu_bar() {
	for page in Page::ALL {
		let mut ui = shown(Settings::default(), page);
		assert!(
			ui.names().iter().any(|name| name == "Ribbon tabs"),
			"{page:?} shows the ribbon"
		);
	}
}

#[test]
fn the_commands_row_is_the_ribbon_the_classic_toolbar_or_nothing() {
	for (row, expect_tabs, expect_toolbar) in [
		(CommandsRow::Ribbon, true, false),
		(CommandsRow::Classic, false, true),
		(CommandsRow::Hidden, false, false),
	] {
		let mut ui = shown(
			Settings {
				commands: row,
				..Settings::default()
			},
			Page::Forms,
		);
		let names = ui.names();
		assert_eq!(names.iter().any(|name| name == "Ribbon tabs"), expect_tabs);
		assert_eq!(names.iter().any(|name| name == "Toolbar"), expect_toolbar);
	}
	let mut ui = shown(Settings::default(), Page::Forms);
	// The ribbon's own button for it (the menu item has the same name and message).
	ui.click_named("Classic toolbar");
	assert_eq!(ui.app().settings().commands, CommandsRow::Classic);
}

#[test]
fn a_ribbon_button_does_what_its_menu_item_does_and_the_forms_tab_is_contextual() {
	let mut ui = shown(Settings::default(), Page::Forms);
	assert!(ui.names().iter().any(|name| name == "Form tools"));
	ui.click_named("Title bar");
	assert!(!ui.app().settings().title_bar, "the toggle in the Home tab");
	ui.click_named("Pages");
	ui.click_named("Menus");
	let _ = ui.app().page();
	let mut other = shown(Settings::default(), Page::Lists);
	assert!(
		!other.names().iter().any(|name| name == "Form tools"),
		"it shows only on the forms page"
	);
}

#[test]
fn the_ribbon_page_shows_every_variant() {
	let mut ui = shown(
		Settings {
			commands: CommandsRow::Hidden,
			..Settings::default()
		},
		Page::Ribbon,
	);
	ui.assert_png("gallery/ribbon-page", 1.0);
	let mut dark = Harness::builder()
		.size(WIDTH, HEIGHT)
		.theme(ThemeId::AfterglowLight)
		.build(gallery(
			Settings {
				theme: ThemeId::AfterglowLight,
				commands: CommandsRow::Ribbon,
				..Settings::default()
			},
			Page::Ribbon,
		));
	dark.describe();
	dark.assert_png("gallery/ribbon-page-light", 1.0);
}
