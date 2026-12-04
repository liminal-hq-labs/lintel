// The menus page: the app menu button and a context menu.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The menus page. The window's own menu bar is the bar demonstration (File, View with its
//! radio items and submenus, Help); the page adds the app menu's flat list and a context menu
//! with a tick, a separator, shortcut text and a disabled item.

use lintel_core::element::Element;
use lintel_core::geometry::Point;
use lintel_core::layout::{Dim, Padding, Space, column};
use lintel_i18n::{UiText, msg, t};
use lintel_widgets::button::Button;
use lintel_widgets::card::card;
use lintel_widgets::heading::Heading;
use lintel_widgets::label::{Label, LabelTone};
use lintel_widgets::menu_model::{Menu, MenuEntry, MenuItem, Menus};
use lintel_widgets::shortcuts::Shortcut;

use super::{caption, section, wrapped};
use crate::app::{Gallery, Msg, Picked};

impl Picked {
	fn label(self) -> UiText {
		t(match self {
			Picked::Cut => msg::MENUS_EDIT_CUT,
			Picked::Copy => msg::MENUS_EDIT_COPY,
			Picked::Paste => msg::MENUS_EDIT_PASTE,
			Picked::Sidebar => msg::MENUS_VIEW_SIDEBAR,
			Picked::About => msg::MENUS_HELP_ABOUT,
		})
	}
}

impl Gallery {
	/// The menu a right click on the page's card opens.
	pub(super) fn context_menu(&self) -> Menu<Msg> {
		Menu::new(
			t(msg::MENUS_EDIT),
			[
				MenuItem::new(t(msg::MENUS_EDIT_CUT), Msg::Picked(Picked::Cut))
					.shortcut(Shortcut::ctrl('x'))
					.into(),
				MenuItem::new(t(msg::MENUS_EDIT_COPY), Msg::Picked(Picked::Copy))
					.shortcut(Shortcut::ctrl('c'))
					.into(),
				MenuItem::new(t(msg::MENUS_EDIT_PASTE), Msg::Picked(Picked::Paste))
					.shortcut(Shortcut::ctrl('v'))
					.enabled(false)
					.into(),
				MenuEntry::Separator,
				MenuItem::check(
					t(msg::MENUS_VIEW_SIDEBAR),
					self.sidebar,
					Msg::Picked(Picked::Sidebar),
				)
				.into(),
				MenuItem::new(t(msg::MENUS_HELP_ABOUT), Msg::Picked(Picked::About))
					.shortcut(Shortcut::function(1))
					.into(),
			],
		)
	}

	pub(super) fn menus_page(&self, menus: &Menus<Msg>) -> Vec<Element<Msg>> {
		let last = match self.picked {
			Some(picked) => t(msg::GALLERY_MENUS_LAST).arg("item", picked.label().resolve()),
			None => t(msg::GALLERY_MENUS_NONE),
		};
		let app_menu = section(
			msg::GALLERY_MENUS_APP,
			[
				caption(msg::GALLERY_MENUS_APP_NOTE),
				menus.app_button(t(msg::MENU_APP)),
			],
		);
		let system = section(
			msg::GALLERY_MENUS_SYSTEM,
			[
				caption(msg::GALLERY_MENUS_SYSTEM_NOTE),
				Button::new(t(msg::GALLERY_MENUS_SYSTEM_OPEN))
					.on_press(Msg::WindowMenu(Point::new(260.0, 300.0)))
					.into(),
			],
		);
		let body = card([
			Heading::card_title(t(msg::FORMS_CARD_TITLE)).into(),
			wrapped(Label::new(t(msg::GALLERY_MENUS_CONTEXT_NOTE))),
			wrapped(Label::new(last).tone(LabelTone::Muted)),
		]);
		let context = section(
			msg::GALLERY_MENUS_CONTEXT,
			[menus
				.context(super::PAGE_CONTEXT_MENU, body)
				.width(Dim::Px(420.0))
				.height(Dim::Px(150.0))],
		);
		vec![
			section(
				msg::GALLERY_MENUS_BAR,
				[wrapped(Label::new(t(msg::GALLERY_MENUS_BAR_NOTE)))],
			),
			column([app_menu, system, context])
				.gap(Space::S4)
				.padding(Padding::all(Space::None)),
		]
	}
}
