// Goldens and keyboard tests of the menus: bar, app menu, context menu and shortcuts.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The menu bar, the app menu's flat list and the context menu: each open on a window with content
//! underneath, at 1x and 2x, with ticks, dots, separators, disabled items, mnemonics, shortcut
//! text and a submenu; a light and a dark sample; an Arabic mirrored sample; the accessibility
//! tree of each; and the keyboard and pointer operation of every menu. Goldens are in
//! `tests/golden/menus/`.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Event, Key, KeyEvent, Modifiers, PointerButton};
use lintel_core::geometry::Point;
use lintel_core::layout::{Align, Padding, Space, column, row};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use lintel_widgets::card::card;
use lintel_widgets::checkbox::{CheckState, Checkbox};
use lintel_widgets::heading::Heading;
use lintel_widgets::label::Label;
use lintel_widgets::menu_model::{
	Menu, MenuEntry, MenuEvent, MenuItem, MenuModel, MenuState, Menus, MnemonicMode, Source,
};
use lintel_widgets::ribbon::RibbonIcon;
use lintel_widgets::shortcuts::{NamedKey, Shortcut};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Menu(MenuEvent),
	New,
	Open,
	Recent(usize),
	ClearRecent,
	Save,
	SaveAs,
	Quit,
	Undo,
	Redo,
	Cut,
	Copy,
	Paste,
	ToggleBar,
	ToggleSidebar,
	Theme(u8),
	About,
	Ticked(bool),
}

struct Demo {
	menus: MenuState,
	bar: bool,
	sidebar: bool,
	theme: u8,
	app_button: bool,
	branded: bool,
	icons: bool,
	context: bool,
	mnemonics: MnemonicMode,
	log: Vec<Msg>,
}

impl Demo {
	fn new() -> Demo {
		Demo {
			menus: MenuState::new(),
			bar: true,
			sidebar: false,
			theme: 1,
			app_button: false,
			branded: false,
			icons: false,
			context: false,
			mnemonics: MnemonicMode::default(),
			log: Vec::new(),
		}
	}

	fn app_menu() -> Demo {
		Demo {
			bar: false,
			app_button: true,
			..Demo::new()
		}
	}

	fn app_menu_branded() -> Demo {
		Demo {
			branded: true,
			..Demo::app_menu()
		}
	}

	fn with_icons() -> Demo {
		Demo {
			icons: true,
			..Demo::new()
		}
	}

	fn model(&self) -> MenuModel<Msg> {
		let icons = self.icons;
		let item = move |label: UiText, message: Msg| {
			// Icons by what each message does; Cut, Copy and Paste have none, to show that rows without a
			// glyph keep the labels in line.
			let icon = match &message {
				// Icons by what each message does; Cut, Copy and Paste have none, to show that rows without a
				// glyph keep the labels in line.
				Msg::Open => Some(RibbonIcon::Open),
				Msg::Save => Some(RibbonIcon::Save),
				Msg::Undo => Some(RibbonIcon::Undo),
				Msg::Redo => Some(RibbonIcon::Redo),
				Msg::Quit => Some(RibbonIcon::Quit),
				Msg::About => Some(RibbonIcon::About),
				Msg::New => Some(RibbonIcon::Page),
				_ => None,
			};
			let item = MenuItem::new(label, message);
			match icon {
				Some(icon) if icons => item.icon(icon),
				_ => item,
			}
		};
		let file = Menu::new(
			t(msg::MENUS_FILE),
			[
				item(t(msg::MENUS_FILE_NEW), Msg::New)
					.shortcut(Shortcut::ctrl('n'))
					.into(),
				item(t(msg::MENUS_FILE_OPEN), Msg::Open)
					.shortcut(Shortcut::ctrl('o'))
					.into(),
				Menu::new(
					t(msg::MENUS_FILE_RECENT),
					[
						item(t(msg::MENUS_FILE_RECENT_FIRST), Msg::Recent(0)).into(),
						item(t(msg::MENUS_FILE_RECENT_SECOND), Msg::Recent(1)).into(),
						MenuEntry::Separator,
						item(t(msg::MENUS_FILE_RECENT_CLEAR), Msg::ClearRecent)
							.enabled(false)
							.into(),
					],
				)
				.into(),
				MenuEntry::Separator,
				item(t(msg::MENUS_FILE_SAVE), Msg::Save)
					.shortcut(Shortcut::ctrl('s'))
					.into(),
				item(t(msg::MENUS_FILE_SAVEAS), Msg::SaveAs)
					.shortcut(Shortcut::ctrl('s').with_shift())
					.enabled(false)
					.into(),
				MenuEntry::Separator,
				item(t(msg::MENUS_FILE_QUIT), Msg::Quit)
					.shortcut(Shortcut::ctrl('q'))
					.into(),
			],
		);
		let edit = Menu::new(
			t(msg::MENUS_EDIT),
			[
				item(t(msg::MENUS_EDIT_UNDO), Msg::Undo)
					.shortcut(Shortcut::ctrl('z'))
					.into(),
				item(t(msg::MENUS_EDIT_REDO), Msg::Redo)
					.shortcut(Shortcut::ctrl('z').with_shift())
					.enabled(false)
					.into(),
				MenuEntry::Separator,
				item(t(msg::MENUS_EDIT_CUT), Msg::Cut)
					.shortcut(Shortcut::ctrl('x'))
					.into(),
				item(t(msg::MENUS_EDIT_COPY), Msg::Copy)
					.shortcut(Shortcut::ctrl('c'))
					.into(),
				item(t(msg::MENUS_EDIT_PASTE), Msg::Paste)
					.shortcut(Shortcut::ctrl('v'))
					.into(),
			],
		);
		let radio = |label: UiText, index: u8| {
			MenuItem::radio(label, self.theme == index, Msg::Theme(index)).into()
		};
		let view = Menu::new(
			t(msg::MENUS_VIEW),
			[
				MenuItem::check(t(msg::MENUS_VIEW_MENUBAR), self.bar, Msg::ToggleBar).into(),
				MenuItem::check(t(msg::MENUS_VIEW_SIDEBAR), self.sidebar, Msg::ToggleSidebar)
					.into(),
				MenuEntry::Separator,
				radio(t(msg::MENUS_VIEW_LIGHT), 0),
				radio(t(msg::MENUS_VIEW_DARK), 1),
				radio(t(msg::MENUS_VIEW_SYSTEM), 2),
			],
		);
		let help = Menu::new(
			t(msg::MENUS_HELP),
			[item(t(msg::MENUS_HELP_ABOUT), Msg::About)
				.shortcut(Shortcut::function(1))
				.into()],
		);
		MenuModel::new([file, edit, view, help])
	}

	fn context_menu(&self) -> Menu<Msg> {
		Menu::new(
			t(msg::MENUS_EDIT),
			[
				MenuItem::new(t(msg::MENUS_EDIT_CUT), Msg::Cut)
					.shortcut(Shortcut::ctrl('x'))
					.into(),
				MenuItem::new(t(msg::MENUS_EDIT_COPY), Msg::Copy)
					.shortcut(Shortcut::ctrl('c'))
					.into(),
				MenuItem::new(t(msg::MENUS_EDIT_PASTE), Msg::Paste)
					.shortcut(Shortcut::ctrl('v'))
					.into(),
				MenuEntry::Separator,
				MenuItem::check(t(msg::MENUS_VIEW_SIDEBAR), self.sidebar, Msg::ToggleSidebar)
					.into(),
				MenuItem::new(t(msg::MENUS_HELP_ABOUT), Msg::About)
					.shortcut(Shortcut::named(NamedKey::Delete))
					.into(),
			],
		)
	}
}

impl App for Demo {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match &message {
			Msg::Menu(event) => {
				self.menus.apply(event.clone());
				return Task::none();
			}
			Msg::ToggleBar => self.bar = !self.bar,
			Msg::ToggleSidebar => self.sidebar = !self.sidebar,
			Msg::Theme(index) => self.theme = *index,
			_ => {}
		}
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let mut menus = Menus::new(self.model(), &self.menus, Msg::Menu)
			.bar_visible(self.bar)
			.mnemonics(self.mnemonics);
		if self.context {
			menus = menus.with_context_menu(self.context_menu());
		}
		let body = card([
			Heading::card_title(t(msg::FORMS_CARD_TITLE)).into(),
			Label::new(t(msg::FORMS_CARD_BODY)).into(),
			Checkbox::new(t(msg::FORMS_UPDATES), CheckState::Checked)
				.on_change(Msg::Ticked)
				.into(),
		]);
		let body = if self.context {
			menus.context(0, body).grow(1.0)
		} else {
			body
		};
		let mut top = Vec::new();
		if self.app_button {
			if self.branded {
				top.push(menus.app_button_branded(
					t(msg::MENU_APP),
					lintel_widgets::app_menu::AppButtonMark::Icon(MARK),
					t(msg::FORMS_TITLE),
				));
			} else {
				top.push(menus.app_button(t(msg::MENU_APP)));
			}
		}
		if self.bar {
			top.push(menus.bar());
		}
		let page = column([row(top).gap(Space::S2), body])
			.padding(Padding::all(Space::S2))
			.gap(Space::S2)
			.align(Align::Stretch);
		menus.host(page)
	}

	fn title(&self) -> UiText {
		t(msg::FORMS_TITLE)
	}
}

const SIZE: (f64, f64) = (460.0, 330.0);

/// A ring and a hub on a 32 px grid, standing in for an app's mark.
const MARK: &str = r#"<svg viewBox="0 0 32 32"><path d="M3 16A13 13 0 1 0 29 16A13 13 0 1 0 3 16ZM6 16A10 10 0 1 1 26 16A10 10 0 1 1 6 16ZM11 16A5 5 0 1 0 21 16A5 5 0 1 0 11 16Z"/></svg>"#;

fn shown(app: Demo) -> Harness<Demo> {
	let mut ui = Harness::builder().size(SIZE.0, SIZE.1).build(app);
	// The first frame registers where the widgets are, as the shell's first paint does.
	ui.describe();
	ui
}

fn shown_tall(app: Demo) -> Harness<Demo> {
	let mut ui = Harness::builder().size(SIZE.0, 560.0).build(app);
	ui.describe();
	ui
}

fn shown_in(app: Demo, theme: ThemeId, locale: &str) -> Harness<Demo> {
	let mut ui = Harness::builder()
		.size(SIZE.0, SIZE.1)
		.theme(theme)
		.locale(locale)
		.build(app);
	ui.describe();
	ui
}

fn both_scales(ui: &mut Harness<Demo>, name: &str) {
	ui.assert_png(&format!("menus/{name}"), 1.0)
		.assert_png(&format!("menus/{name}"), 2.0);
}

fn open(ui: &mut Harness<Demo>) -> Option<(Source, Vec<Option<usize>>)> {
	ui.app()
		.menus
		.session()
		.map(|session| (session.source, session.highlight.clone()))
}

fn log(ui: &Harness<Demo>) -> Vec<Msg> {
	ui.app().log.clone()
}

fn alt() -> Modifiers {
	Modifiers {
		alt: true,
		..Modifiers::NONE
	}
}

fn secondary_click(ui: &mut Harness<Demo>, x: f64, y: f64) {
	let pos = Point::new(x, y);
	ui.hover(x, y);
	ui.event(Event::PointerPressed {
		pos,
		button: PointerButton::Secondary,
	});
	ui.event(Event::PointerReleased {
		pos,
		button: PointerButton::Secondary,
	});
}

// --- Goldens ----------------------------------------------------------------------------

#[test]
fn the_bar_at_rest() {
	let mut ui = shown(Demo::new());
	both_scales(&mut ui, "bar-rest");
	ui.assert_a11y("menus/bar-rest");
}

#[test]
fn the_file_menu_with_its_submenu_open() {
	let mut ui = shown(Demo::new());
	ui.click_named("File");
	both_scales(&mut ui, "file-open");
	ui.assert_a11y("menus/file-open");
	ui.hover_named("Open recent");
	both_scales(&mut ui, "file-submenu");
	ui.assert_a11y("menus/file-submenu");
}

#[test]
fn the_edit_menu_shows_shortcuts_and_disabled_items() {
	let mut ui = shown(Demo::new());
	ui.click_named("Edit");
	ui.hover_named("Copy");
	both_scales(&mut ui, "edit-open");
	ui.assert_a11y("menus/edit-open");
}

#[test]
fn the_view_menu_shows_ticks_and_dots() {
	let mut ui = shown(Demo::new());
	ui.click_named("View");
	ui.hover_named("Show sidebar");
	both_scales(&mut ui, "view-open");
	ui.assert_a11y("menus/view-open");
}

#[test]
fn the_app_menu_is_one_flat_list() {
	let mut ui = shown_tall(Demo::app_menu());
	ui.click_named("Main menu");
	both_scales(&mut ui, "app-open");
	ui.assert_a11y("menus/app-open");
	ui.hover_named("Open recent");
	both_scales(&mut ui, "app-submenu");
}

#[test]
fn the_app_menu_button_can_show_the_apps_mark_and_name() {
	let mut ui = shown(Demo::app_menu_branded());
	both_scales(&mut ui, "app-branded");
	ui.assert_a11y("menus/app-branded");
	ui.click_named("Main menu");
	assert_eq!(open(&mut ui), Some((Source::App, vec![None])));
	ui.press(Key::Escape);
	ui.press(Key::Function(10));
	assert_eq!(open(&mut ui), Some((Source::App, vec![Some(0)])));
}

#[test]
fn the_context_menu_opens_at_the_pointer() {
	let mut app = Demo::new();
	app.context = true;
	app.sidebar = true;
	let mut ui = shown(app);
	secondary_click(&mut ui, 90.0, 120.0);
	ui.hover_named("Paste");
	both_scales(&mut ui, "context-open");
	ui.assert_a11y("menus/context-open");
}

#[test]
fn light_and_dark_samples() {
	for (suffix, theme) in [
		("light", ThemeId::AfterglowLight),
		("dark", ThemeId::AfterglowDark),
	] {
		let mut ui = shown_in(Demo::new(), theme, "en-CA");
		ui.click_named("View");
		ui.hover_named("Dark");
		both_scales(&mut ui, &format!("view-{suffix}"));
	}
}

#[test]
fn items_can_carry_an_icon_and_rows_without_one_keep_in_line() {
	let mut ui = shown(Demo::with_icons());
	ui.click_named("File");
	ui.hover_named("Save");
	both_scales(&mut ui, "file-open-icons");
	ui.press(Key::Escape);
	ui.click_named("Edit");
	ui.hover_named("Copy");
	both_scales(&mut ui, "edit-open-icons");
}

#[test]
fn an_icon_sits_beside_a_tick() {
	let mut app = Demo::with_icons();
	app.sidebar = true;
	let mut ui = shown(app);
	ui.click_named("View");
	both_scales(&mut ui, "view-open-icons");
}

#[test]
fn the_icons_follow_the_text_in_each_theme() {
	for (suffix, theme) in [
		("light", ThemeId::AfterglowLight),
		("dark", ThemeId::AfterglowDark),
		("classic", ThemeId::AfterglowClassic),
	] {
		let mut ui = shown_in(Demo::with_icons(), theme, "en-CA");
		ui.click_named("Edit");
		ui.hover_named("Cut");
		both_scales(&mut ui, &format!("edit-icons-{suffix}"));
	}
}

#[test]
fn the_app_menu_shows_icons() {
	let mut app = Demo::app_menu();
	app.icons = true;
	let mut ui = shown_tall(app);
	ui.click_named("Main menu");
	both_scales(&mut ui, "app-open-icons");
}

#[test]
fn icons_do_not_change_an_items_accessible_name_or_role() {
	let mut plain = shown(Demo::new());
	let mut iconic = shown(Demo::with_icons());
	for ui in [&mut plain, &mut iconic] {
		ui.click_named("Edit");
	}
	assert_eq!(plain.names(), iconic.names());
}

#[test]
fn an_arabic_menu_mirrors_its_icons() {
	let mut ui = shown_in(Demo::with_icons(), ThemeId::Afterglow, "ar");
	ui.click_named("تحرير (E)");
	both_scales(&mut ui, "edit-open-icons-ar");
}

#[test]
fn an_arabic_menu_mirrors() {
	let mut ui = shown_in(Demo::new(), ThemeId::Afterglow, "ar");
	ui.click_named("ملف (F)");
	ui.hover_named("المفتوحة مؤخرًا (R)");
	both_scales(&mut ui, "file-submenu-ar");
	ui.assert_a11y("menus/file-submenu-ar");
}

#[test]
fn a_menu_keeps_inside_the_window() {
	let mut app = Demo::new();
	app.context = true;
	let mut ui = shown(app);
	secondary_click(&mut ui, 440.0, 310.0);
	let session = ui.app().menus.session().expect("open").clone();
	assert!(matches!(session.source, Source::Context { .. }));
	both_scales(&mut ui, "context-clamped");
}

// --- Mnemonics (UIK-196) ------------------------------------------------------------------

fn alt_down() -> Event {
	Event::Key(lintel_core::event::KeyEvent::press(Key::Alt))
}

fn alt_up() -> Event {
	Event::Key(lintel_core::event::KeyEvent {
		pressed: false,
		..lintel_core::event::KeyEvent::press(Key::Alt)
	})
}

#[test]
fn a_menu_opened_from_the_keyboard_underlines_its_letters() {
	let mut ui = shown(Demo::new());
	ui.press(Key::Function(10));
	assert!(ui.app().menus.session().expect("open").by_keyboard);
	both_scales(&mut ui, "file-open-keyboard");
	ui.assert_a11y("menus/file-open-keyboard");
}

#[test]
fn holding_alt_underlines_the_bar_and_the_next_key_or_press_hides_it() {
	let mut ui = shown(Demo::new());
	ui.event(alt_down());
	assert!(ui.app().menus.alt_hint());
	both_scales(&mut ui, "bar-alt-held");
	// Alt with another key is not a lone Alt, and releasing it hides the letters again.
	ui.press_with(Key::Character("x".to_string()), alt());
	ui.event(alt_up());
	assert!(!ui.app().menus.alt_hint());
	// A press and release of Alt alone opens the menu; closing it hides the letters.
	ui.press(Key::Alt);
	assert!(ui.app().menus.session().is_some());
	ui.press(Key::Escape);
	assert!(!ui.app().menus.alt_hint() && ui.app().menus.session().is_none());
	// With a menu bar that has nothing to open, the letters stay until the next pointer press.
	let mut ui = shown(Demo::new());
	ui.event(alt_down());
	assert!(ui.app().menus.alt_hint());
	ui.press_pointer(300.0, 200.0);
	assert!(!ui.app().menus.alt_hint());
}

#[test]
fn a_menu_opened_by_the_pointer_has_no_underlines_until_the_menu_is_closed_and_reopened_by_key() {
	let mut ui = shown(Demo::new());
	ui.click_named("File");
	assert!(!ui.app().menus.session().expect("open").by_keyboard);
	ui.press(Key::Escape);
	ui.press(Key::Function(10));
	assert!(ui.app().menus.session().expect("open").by_keyboard);
	// Moving to the next menu with the arrows keeps the letters.
	ui.press(Key::ArrowRight);
	assert!(ui.app().menus.session().expect("open").by_keyboard);
}

#[test]
fn the_always_setting_underlines_every_label_all_the_time() {
	let mut app = Demo::new();
	app.mnemonics = MnemonicMode::Always;
	let mut ui = shown(app);
	both_scales(&mut ui, "bar-always");
	ui.click_named("File");
	both_scales(&mut ui, "file-open-always");
}

#[test]
fn the_mnemonic_modes_have_names() {
	for mode in MnemonicMode::ALL {
		assert_eq!(MnemonicMode::from_name(mode.name()), Some(mode));
	}
	assert_eq!(MnemonicMode::default(), MnemonicMode::OnAlt);
	assert_eq!(MnemonicMode::from_name("never"), None);
}

// --- The keyboard -----------------------------------------------------------------------

#[test]
fn f10_opens_the_first_menu_with_its_first_item_highlighted() {
	let mut ui = shown(Demo::new());
	ui.press(Key::Function(10));
	assert_eq!(
		open(&mut ui),
		Some((Source::Bar { menu: 0 }, vec![Some(0)]))
	);
	ui.press(Key::Escape);
	assert_eq!(open(&mut ui), None);
}

#[test]
fn a_lone_alt_opens_the_first_menu_and_another_closes_it() {
	let mut ui = shown(Demo::new());
	ui.press(Key::Alt);
	assert_eq!(
		open(&mut ui),
		Some((Source::Bar { menu: 0 }, vec![Some(0)]))
	);
	ui.press(Key::Alt);
	assert_eq!(open(&mut ui), None);
}

#[test]
fn alt_with_another_key_is_not_a_lone_alt() {
	let mut ui = shown(Demo::new());
	let mut down = lintel_core::event::KeyEvent::press(Key::Alt);
	down.pressed = true;
	ui.event(Event::Key(down.clone()));
	ui.press_with(Key::Character("x".to_string()), alt());
	ui.event(Event::Key(lintel_core::event::KeyEvent {
		pressed: false,
		..down
	}));
	assert_eq!(open(&mut ui), None);
}

#[test]
fn the_arrows_home_and_end_skip_separators_and_disabled_items_and_wrap() {
	let mut ui = shown(Demo::new());
	ui.press(Key::Function(10));
	// File: New, Open, Open recent, -, Save, Save as (off), -, Quit.
	let mut visited = vec![0];
	for _ in 0..6 {
		ui.press(Key::ArrowDown);
		visited.push(open(&mut ui).unwrap().1[0].unwrap());
	}
	assert_eq!(visited, [0, 1, 2, 4, 7, 0, 1]);
	ui.press(Key::End);
	assert_eq!(open(&mut ui).unwrap().1, vec![Some(7)]);
	ui.press(Key::Home);
	assert_eq!(open(&mut ui).unwrap().1, vec![Some(0)]);
	ui.press(Key::ArrowUp);
	assert_eq!(open(&mut ui).unwrap().1, vec![Some(7)]);
}

#[test]
fn right_opens_a_submenu_left_and_escape_close_it() {
	let mut ui = shown(Demo::new());
	ui.press(Key::Function(10));
	ui.press(Key::ArrowDown).press(Key::ArrowDown);
	ui.press(Key::ArrowRight);
	assert_eq!(
		open(&mut ui).unwrap().1,
		vec![Some(2), Some(0)],
		"the submenu's first item is highlighted"
	);
	ui.press(Key::ArrowDown).press(Key::ArrowDown);
	// Quarterly, Garden, -, Clear list (off): down from Garden wraps to Quarterly.
	assert_eq!(open(&mut ui).unwrap().1, vec![Some(2), Some(0)]);
	ui.press(Key::ArrowLeft);
	assert_eq!(open(&mut ui).unwrap().1, vec![Some(2)]);
	ui.press(Key::ArrowRight);
	ui.press(Key::Escape);
	assert_eq!(
		open(&mut ui).unwrap().1,
		vec![Some(2)],
		"Escape closes the submenu first"
	);
	ui.press(Key::Escape);
	assert_eq!(open(&mut ui), None);
}

#[test]
fn left_and_right_move_between_menus_and_wrap() {
	let mut ui = shown(Demo::new());
	ui.press(Key::Function(10));
	for expected in [1, 2, 3, 0] {
		ui.press(Key::ArrowRight);
		assert_eq!(
			open(&mut ui),
			Some((Source::Bar { menu: expected }, vec![Some(0)]))
		);
	}
	ui.press(Key::ArrowLeft);
	assert_eq!(
		open(&mut ui),
		Some((Source::Bar { menu: 3 }, vec![Some(0)]))
	);
}

#[test]
fn every_menu_can_be_walked_through_with_the_keyboard() {
	let mut ui = shown(Demo::new());
	ui.press(Key::Function(10));
	let mut seen = Vec::new();
	for menu in 0..4 {
		let (source, _) = open(&mut ui).unwrap();
		assert_eq!(source, Source::Bar { menu });
		let selectable = [5, 4, 5, 1][menu];
		let mut count = 1;
		let start = open(&mut ui).unwrap().1[0];
		loop {
			ui.press(Key::ArrowDown);
			if open(&mut ui).unwrap().1[0] == start {
				break;
			}
			count += 1;
		}
		seen.push(count);
		assert_eq!(count, selectable, "menu {menu}");
		ui.press(Key::ArrowRight);
	}
	assert_eq!(seen, [5, 4, 5, 1]);
}

#[test]
fn enter_chooses_the_item_and_closes_the_menu() {
	let mut ui = shown(Demo::new());
	ui.press(Key::Function(10));
	for _ in 0..3 {
		ui.press(Key::ArrowDown);
	}
	ui.press(Key::Enter);
	assert_eq!(log(&ui), [Msg::Save]);
	assert_eq!(open(&mut ui), None);
}

#[test]
fn enter_on_a_submenu_opens_it_and_enter_there_chooses() {
	let mut ui = shown(Demo::new());
	ui.press(Key::Function(10));
	ui.press(Key::ArrowDown).press(Key::ArrowDown);
	ui.press(Key::Enter);
	assert_eq!(open(&mut ui).unwrap().1.len(), 2);
	ui.press(Key::ArrowDown);
	ui.press(Key::Enter);
	assert_eq!(log(&ui), [Msg::Recent(1)]);
	assert_eq!(open(&mut ui), None);
}

#[test]
fn ticks_and_dots_toggle_through_their_messages() {
	let mut ui = shown(Demo::new());
	ui.press_with(Key::Character("v".to_string()), alt());
	assert_eq!(
		open(&mut ui),
		Some((Source::Bar { menu: 2 }, vec![Some(0)]))
	);
	ui.press(Key::ArrowDown).press(Key::Enter);
	assert_eq!(log(&ui), [Msg::ToggleSidebar]);
	assert!(ui.app().sidebar);
	ui.press(Key::Function(10))
		.press(Key::ArrowRight)
		.press(Key::ArrowRight);
	ui.type_text("l");
	assert_eq!(log(&ui), [Msg::ToggleSidebar, Msg::Theme(0)]);
	assert_eq!(ui.app().theme, 0);
}

#[test]
fn a_mnemonic_letter_chooses_its_item() {
	let mut ui = shown(Demo::new());
	ui.press_with(Key::Character("f".to_string()), alt());
	assert_eq!(
		open(&mut ui),
		Some((Source::Bar { menu: 0 }, vec![Some(0)]))
	);
	ui.type_text("s");
	assert_eq!(log(&ui), [Msg::Save]);
	assert_eq!(open(&mut ui), None);
}

#[test]
fn a_mnemonic_that_opens_a_submenu_opens_it() {
	let mut ui = shown(Demo::new());
	ui.press_with(Key::Character("f".to_string()), alt());
	ui.type_text("r");
	assert_eq!(open(&mut ui).unwrap().1, vec![Some(2), Some(0)]);
}

#[test]
fn a_disabled_item_cannot_be_chosen_by_its_mnemonic() {
	let mut ui = shown(Demo::new());
	ui.press_with(Key::Character("f".to_string()), alt());
	ui.type_text("a");
	assert_eq!(log(&ui), []);
	assert!(open(&mut ui).is_some());
}

#[test]
fn typing_a_name_finds_an_item_with_no_mnemonic() {
	let mut ui = shown(Demo::new());
	ui.press(Key::Function(10));
	ui.press(Key::ArrowDown)
		.press(Key::ArrowDown)
		.press(Key::ArrowRight);
	ui.type_text("g");
	assert_eq!(open(&mut ui).unwrap().1, vec![Some(2), Some(1)]);
	ui.type_text("a");
	assert_eq!(open(&mut ui).unwrap().1, vec![Some(2), Some(1)]);
	assert_eq!(log(&ui), []);
}

#[test]
fn the_focus_goes_back_to_the_bar_when_the_menu_closes() {
	let mut ui = shown(Demo::new());
	ui.tab();
	ui.press(Key::ArrowRight);
	ui.press(Key::ArrowDown);
	assert_eq!(
		open(&mut ui),
		Some((Source::Bar { menu: 1 }, vec![Some(0)]))
	);
	ui.press(Key::Escape);
	assert_eq!(open(&mut ui), None);
	ui.press(Key::ArrowRight);
	ui.press(Key::Enter);
	assert_eq!(
		open(&mut ui),
		Some((Source::Bar { menu: 2 }, vec![Some(0)])),
		"the bar had the focus again and moved on from Edit"
	);
}

#[test]
fn a_menu_opened_from_f10_or_a_lone_alt_gives_the_focus_back_to_what_had_it() {
	for open_with in ["f10", "alt"] {
		let mut ui = shown(Demo::new());
		// The first Tab stop has the focus, and the menu opens over it.
		ui.tab();
		let before = ui.runtime().focused();
		assert!(before.is_some());
		if open_with == "f10" {
			ui.press(Key::Function(10));
		} else {
			ui.event(Event::Key(KeyEvent::press(Key::Alt)));
			ui.event(Event::Key(KeyEvent {
				pressed: false,
				..KeyEvent::press(Key::Alt)
			}));
		}
		assert!(open(&mut ui).is_some(), "{open_with} opened a menu");
		assert_ne!(ui.runtime().focused(), before, "the layer has the keys");
		ui.press(Key::Escape);
		assert_eq!(open(&mut ui), None);
		assert_eq!(
			ui.runtime().focused(),
			before,
			"{open_with}: focus restored"
		);
		assert!(ui.runtime().focus_visible());
	}
}

#[test]
fn a_menu_opened_with_nothing_focused_leaves_nothing_focused() {
	let mut ui = shown(Demo::new());
	assert_eq!(ui.runtime().focused(), None);
	ui.press(Key::Function(10));
	assert!(open(&mut ui).is_some());
	ui.press(Key::Escape);
	assert_eq!(open(&mut ui), None);
	assert_eq!(ui.runtime().focused(), None);
}

#[test]
fn the_bar_with_the_focus_opens_a_menu_from_its_letter_or_with_up() {
	let mut ui = shown(Demo::new());
	ui.tab();
	ui.type_text("h");
	assert_eq!(
		open(&mut ui),
		Some((Source::Bar { menu: 3 }, vec![Some(0)]))
	);
	ui.press(Key::Escape);
	ui.press(Key::ArrowLeft).press(Key::ArrowUp);
	assert_eq!(
		open(&mut ui),
		Some((Source::Bar { menu: 2 }, vec![Some(5)]))
	);
}

#[test]
fn tab_closes_an_open_menu() {
	let mut ui = shown(Demo::new());
	ui.press(Key::Function(10));
	ui.tab();
	assert_eq!(open(&mut ui), None);
}

#[test]
fn the_menu_keys_work_mirrored_in_a_right_to_left_locale() {
	let mut ui = shown_in(Demo::new(), ThemeId::Afterglow, "ar");
	ui.press(Key::Function(10));
	ui.press(Key::ArrowDown).press(Key::ArrowDown);
	ui.press(Key::ArrowLeft);
	assert_eq!(
		open(&mut ui).unwrap().1,
		vec![Some(2), Some(0)],
		"left opens a submenu in Arabic"
	);
	ui.press(Key::ArrowRight);
	assert_eq!(open(&mut ui).unwrap().1, vec![Some(2)]);
	ui.press(Key::ArrowLeft).press(Key::Escape);
	assert_eq!(open(&mut ui).unwrap().1, vec![Some(2)]);
	ui.press(Key::Escape);
	assert_eq!(open(&mut ui), None);
}

// --- Shortcuts ----------------------------------------------------------------------------

#[test]
fn a_shortcut_runs_its_item_with_no_menu_open() {
	let mut ui = shown(Demo::new());
	ui.press_with(Key::Character("s".to_string()), Modifiers::CTRL);
	ui.press_with(Key::Character("z".to_string()), Modifiers::CTRL);
	ui.press(Key::Function(1));
	assert_eq!(log(&ui), [Msg::Save, Msg::Undo, Msg::About]);
	assert_eq!(open(&mut ui), None);
}

#[test]
fn a_disabled_item_has_no_working_shortcut() {
	let mut ui = shown(Demo::new());
	ui.press_with(
		Key::Character("s".to_string()),
		Modifiers {
			ctrl: true,
			shift: true,
			..Modifiers::NONE
		},
	);
	assert_eq!(log(&ui), []);
}

#[test]
fn the_table_has_no_duplicates() {
	let app = Demo::new();
	let menus = Menus::new(app.model(), &app.menus, Msg::Menu);
	assert!(menus.shortcut_table().duplicates().is_empty());
	assert_eq!(menus.shortcut_table().len(), 11);
}

#[test]
fn shortcut_text_follows_the_locale() {
	let ctrl_s = Shortcut::ctrl('s');
	let _ui = shown(Demo::new());
	assert_eq!(ctrl_s.label(), "Ctrl+S");
	assert_eq!(Shortcut::ctrl('s').with_shift().label(), "Ctrl+Shift+S");
	assert_eq!(Shortcut::function(1).label(), "F1");
	assert_eq!(Shortcut::named(NamedKey::Delete).label(), "Del");
}

// --- The pointer --------------------------------------------------------------------------

#[test]
fn a_click_opens_a_menu_and_a_click_on_an_item_chooses_it() {
	let mut ui = shown(Demo::new());
	ui.click_named("Edit");
	assert_eq!(open(&mut ui), Some((Source::Bar { menu: 1 }, vec![None])));
	ui.click_named("Copy");
	assert_eq!(log(&ui), [Msg::Copy]);
	assert_eq!(open(&mut ui), None);
}

#[test]
fn moving_over_another_title_switches_menus() {
	let mut ui = shown(Demo::new());
	ui.click_named("File");
	let (x, y) = {
		let rect = ui.rect_named("Edit");
		((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0)
	};
	ui.hover(x, y);
	assert_eq!(open(&mut ui), Some((Source::Bar { menu: 1 }, vec![None])));
}

#[test]
fn hovering_a_submenu_opens_it_and_a_click_outside_closes_everything() {
	let mut ui = shown(Demo::new());
	ui.click_named("File");
	ui.hover_named("Open recent");
	assert_eq!(open(&mut ui).unwrap().1, vec![Some(2), None]);
	ui.click(440.0, 300.0);
	assert_eq!(open(&mut ui), None);
	assert_eq!(log(&ui), []);
}

#[test]
fn clicking_a_disabled_item_or_a_separator_keeps_the_menu_open() {
	let mut ui = shown(Demo::new());
	ui.click_named("File");
	ui.click_named("Save as…");
	assert!(open(&mut ui).is_some());
	assert_eq!(log(&ui), []);
}

#[test]
fn the_app_menu_opens_by_click_and_keyboard_and_shows_every_menu() {
	let mut ui = shown(Demo::app_menu());
	ui.click_named("Main menu");
	assert_eq!(open(&mut ui), Some((Source::App, vec![None])));
	let names = ui.names();
	for expected in ["New", "Undo", "Show sidebar", "About…"] {
		assert!(names.iter().any(|name| name == expected), "{expected}");
	}
	ui.press(Key::Escape);
	assert_eq!(open(&mut ui), None);
	ui.press(Key::Enter);
	assert_eq!(open(&mut ui), Some((Source::App, vec![Some(0)])));
	ui.press(Key::End).press(Key::Enter);
	assert_eq!(log(&ui), [Msg::About]);
}

#[test]
fn f10_opens_the_app_menu_when_the_bar_is_hidden() {
	let mut ui = shown(Demo::app_menu());
	ui.press(Key::Function(10));
	assert_eq!(open(&mut ui), Some((Source::App, vec![Some(0)])));
}

#[test]
fn the_context_menu_opens_by_secondary_click_and_shift_f10() {
	let mut app = Demo::new();
	app.context = true;
	let mut ui = shown(app);
	secondary_click(&mut ui, 90.0, 120.0);
	assert!(matches!(
		open(&mut ui),
		Some((Source::Context { id: 0, .. }, _))
	));
	ui.press(Key::ArrowDown).press(Key::Enter);
	assert_eq!(log(&ui), [Msg::Cut]);
	ui.click_named("Send me updates");
	ui.press_with(Key::Function(10), Modifiers::SHIFT);
	assert_eq!(open(&mut ui).unwrap().1, vec![Some(0)]);
	ui.press(Key::Escape);
	assert_eq!(open(&mut ui), None);
}

#[test]
fn a_menu_leaves_the_content_alone() {
	let mut ui = shown(Demo::new());
	let before = ui.rect_named("Account");
	ui.click_named("File");
	let after = ui.rect_named("Account");
	assert_eq!(before, after, "an open menu floats; nothing moves down");
}

#[test]
fn alt_taken_by_the_window_switcher_opens_nothing() {
	// The desktop takes Tab for its switcher, so the app sees Alt go down and then the focus go.
	let mut ui = shown(Demo::new());
	ui.event(alt_down());
	ui.window_focus(false);
	assert_eq!(open(&mut ui), None);
	assert!(!ui.app().menus.alt_hint(), "the marked letters hide");
	// Back in the window, the release of that same Alt opens nothing either.
	ui.window_focus(true);
	ui.event(alt_up());
	assert_eq!(open(&mut ui), None);
	// A lone Alt still opens the first menu.
	ui.press(Key::Alt);
	assert!(open(&mut ui).is_some());
}

#[test]
fn alt_held_when_something_else_takes_the_input_opens_nothing() {
	let mut ui = shown(Demo::new());
	ui.event(alt_down());
	ui.event(Event::InputInterrupted);
	assert_eq!(open(&mut ui), None);
	assert!(!ui.app().menus.alt_hint());
}

#[test]
fn alt_with_shift_is_not_a_lone_alt() {
	// Alt+Shift changes the keyboard layout on many desktops.
	let mut ui = shown(Demo::new());
	ui.event(alt_down());
	ui.press_with(Key::Shift, alt());
	ui.event(alt_up());
	assert_eq!(open(&mut ui), None);
}
