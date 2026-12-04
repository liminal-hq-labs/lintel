// Menus as popup surfaces: what a menu asks the shell for, and how it takes the answers (UIK-210).
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! With popups off, which is the default and what every golden runs on, a menu is drawn inside the
//! window and asks the shell for nothing. With them on, each open panel is a popup: a spec (anchor,
//! hook, gravity, adjustment) and its own display list, the window's list holds no panel, the shell's
//! answer (where the compositor really put it) moves the panel, and input and dismissal come back
//! as events.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Event, Key};
use lintel_core::geometry::{Point, Rect};
use lintel_core::layout::{Align, Padding, Space, column};
use lintel_core::popup::{Hook, PopupKey, PopupPointer};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_widgets::card::card;
use lintel_widgets::heading::Heading;
use lintel_widgets::menu_model::{
	Menu, MenuEntry, MenuEvent, MenuItem, MenuModel, MenuState, Menus,
};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Menu(MenuEvent),
	Open,
	Recent,
}

struct Demo {
	menus: MenuState,
	log: Vec<Msg>,
}

impl App for Demo {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match &message {
			Msg::Menu(event) => {
				self.menus.apply(event.clone());
				return Task::none();
			}
			_ => self.log.push(message),
		}
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let file = Menu::new(
			t(msg::MENUS_FILE),
			[
				MenuItem::new(t(msg::MENUS_FILE_OPEN), Msg::Open).into(),
				Menu::new(
					t(msg::MENUS_FILE_RECENT),
					[MenuItem::new(t(msg::MENUS_FILE_RECENT_FIRST), Msg::Recent).into()],
				)
				.into(),
				MenuEntry::Separator,
				MenuItem::new(t(msg::MENUS_FILE_QUIT), Msg::Open).into(),
			],
		);
		let menus = Menus::new(MenuModel::new([file]), &self.menus, Msg::Menu);
		let body = card([Heading::card_title(t(msg::FORMS_CARD_TITLE)).into()]);
		let page = column([menus.bar(), body])
			.padding(Padding::all(Space::S2))
			.align(Align::Stretch);
		menus.host(page)
	}

	fn title(&self) -> UiText {
		t(msg::FORMS_TITLE)
	}
}

fn shown(popups: bool) -> Harness<Demo> {
	let mut ui = Harness::builder().size(460.0, 330.0).build(Demo {
		menus: MenuState::new(),
		log: Vec::new(),
	});
	ui.runtime().set_popups(popups);
	ui.describe();
	ui
}

fn key(slot: u32, ui: &mut Harness<Demo>) -> PopupKey {
	ui.runtime()
		.popup_frames()
		.iter()
		.find(|frame| frame.spec.key.slot == slot)
		.expect("the popup is there")
		.spec
		.key
}

#[test]
fn with_popups_off_a_menu_is_drawn_in_the_window_and_asks_for_nothing() {
	let mut ui = shown(false);
	ui.click_named("File");
	assert!(ui.runtime().popup_frames().is_empty());
	assert!(!ui.display_list().is_empty());
}

#[test]
fn with_popups_on_an_open_menu_is_one_popup_and_not_drawn_in_the_window() {
	let mut drawn = shown(false);
	drawn.click_named("File");
	let inside = drawn.display_list().len();
	let mut ui = shown(true);
	ui.click_named("File");
	let frames = ui.runtime().popup_frames();
	assert_eq!(frames.len(), 1);
	let frame = &frames[0];
	assert_eq!(frame.spec.hook, Hook::BottomLeft);
	assert_eq!(frame.spec.gravity, Hook::BottomRight);
	assert!(frame.spec.parent.is_none());
	assert!(frame.spec.size.width > 100.0 && frame.spec.size.height > 50.0);
	assert!(!frame.list.is_empty());
	// The window's own list has lost the panel's shapes and text.
	assert!(ui.display_list().len() < inside);
	// The anchor is the menu bar's title, so the popup opens under it.
	assert_eq!(frame.content, frame.spec.preferred());
}

#[test]
fn a_submenu_is_a_second_popup_chained_to_the_first() {
	let mut ui = shown(true);
	ui.click_named("File");
	let first = key(0, &mut ui);
	// Hover the submenu's row, where the first popup has it.
	let frames = ui.runtime().popup_frames();
	let panel = frames[0].content;
	ui.event(Event::PopupPointer {
		key: first,
		what: PopupPointer::Moved,
		pos: Point::new(panel.x0 + 20.0, panel.y0 + 8.0 + 26.0 + 10.0),
	});
	let frames = ui.runtime().popup_frames();
	assert_eq!(frames.len(), 2);
	assert_eq!(frames[1].spec.parent, Some(first));
	assert_eq!(frames[1].spec.hook, Hook::TopRight);
	assert!(frames[1].spec.anchor.x0 >= panel.x0 && frames[1].spec.anchor.x1 <= panel.x1);
}

#[test]
fn where_the_compositor_put_a_popup_is_where_the_menu_takes_its_clicks() {
	let mut ui = shown(true);
	ui.click_named("File");
	let first = key(0, &mut ui);
	let asked = ui.runtime().popup_frames()[0].content;
	// The compositor slid it 300 px to the right and 40 px up, outside the window.
	let landed = Rect::new(
		asked.x0 + 300.0,
		asked.y0 - 40.0,
		asked.x1 + 300.0,
		asked.y1 - 40.0,
	);
	ui.event(Event::PopupPlaced {
		key: first,
		rect: landed,
	});
	assert_eq!(ui.runtime().popup_frames()[0].content, landed);
	// A click on its first row, at its new place, chooses Open and closes the menu.
	let at = Point::new(landed.x0 + 30.0, landed.y0 + 8.0 + 13.0);
	for what in [
		PopupPointer::Moved,
		PopupPointer::Pressed(lintel_core::event::PointerButton::Primary),
		PopupPointer::Released(lintel_core::event::PointerButton::Primary),
	] {
		ui.event(Event::PopupPointer {
			key: first,
			what,
			pos: at,
		});
	}
	assert_eq!(ui.app().log, vec![Msg::Open]);
	assert!(ui.runtime().popup_frames().is_empty());
}

#[test]
fn a_dismissed_popup_closes_the_menu() {
	for event in [|key| Event::PopupClosed { key }, |_| Event::WindowDisturbed] {
		let mut ui = shown(true);
		ui.click_named("File");
		let first = key(0, &mut ui);
		ui.event(event(first));
		assert!(ui.runtime().popup_frames().is_empty());
		assert!(ui.app().menus.session().is_none());
	}
}

#[test]
fn escape_still_closes_the_menu_through_the_keyboard_the_window_kept() {
	let mut ui = shown(true);
	ui.click_named("File");
	ui.press(Key::Escape);
	assert!(ui.runtime().popup_frames().is_empty());
}

#[test]
fn a_menu_that_closes_forgets_where_its_popup_was() {
	let mut ui = shown(true);
	ui.click_named("File");
	let first = key(0, &mut ui);
	let asked = ui.runtime().popup_frames()[0].content;
	ui.event(Event::PopupPlaced {
		key: first,
		rect: asked + lintel_core::geometry::Vec2::new(200.0, 0.0),
	});
	ui.press(Key::Escape);
	ui.event(Event::PopupRetired { key: first });
	ui.click_named("File");
	assert_eq!(ui.runtime().popup_frames()[0].content, asked);
}
