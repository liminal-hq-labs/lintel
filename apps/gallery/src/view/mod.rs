// The gallery's window: title bar, menu bar, page list, page and status bar.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The gallery's window and what its pages share.

mod chrome;
mod dialogs;
mod forms;
mod lists;
mod menus;
mod progress;
mod toasts;

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Padding, Space, column, row};
use lintel_i18n::{Msg as Text, UiText, msg, t};
use lintel_widgets::heading::Heading;
use lintel_widgets::label::{Label, LabelTone};
use lintel_widgets::menu_model::{Menu, MenuEntry, MenuItem, MenuModel, Menus, MnemonicMode};
use lintel_widgets::scroll::scroll_view;
use lintel_widgets::sidebar::{SidebarItem, sidebar};
use lintel_widgets::status_bar::StatusBar;
use lintel_widgets::title_bar::{TitleAlign, TitleBar};
use lintel_widgets::toast::toast_layer;
use lintel_widgets::window_buttons::ControlsStyle;

use crate::app::{Gallery, Msg};
use crate::pages::Page;
use crate::settings::{LOCALES, Renderer, SCALES, Settings, theme_label};

/// The width long text is given. The layout engine measures a label that has no width of its own
/// on one line, and a line wider than the window widens everything above it, so a label that may
/// run long (and every label can, in the longer pseudo-locale) wraps at this width instead.
pub(crate) const TEXT_WIDTH: f32 = 580.0;

/// `label` wrapped at [`TEXT_WIDTH`].
pub(super) fn wrapped(label: Label) -> Element<Msg> {
	Element::from(label).width(Dim::Px(TEXT_WIDTH))
}

/// Text that says what a group of samples is.
pub(super) fn caption(message: Text) -> Element<Msg> {
	caption_in(message, TEXT_WIDTH)
}

/// A caption that wraps at `width`, for a column narrower than the page.
pub(super) fn caption_in(message: Text, width: f32) -> Element<Msg> {
	Element::from(Label::new(t(message)).style("ui-sm").tone(LabelTone::Muted))
		.width(Dim::Px(width))
}

/// A section: its heading, then its content.
pub(super) fn section(
	title: Text,
	content: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
	let mut children = vec![Heading::section(t(title)).into()];
	children.extend(content);
	column(children).gap(Space::S3)
}

/// The catalogue message that names a mnemonic mode.
const fn mnemonic_label(mode: MnemonicMode) -> Text {
	match mode {
		MnemonicMode::OnAlt => msg::GALLERY_MNEMONICS_ON_ALT,
		MnemonicMode::Always => msg::GALLERY_MNEMONICS_ALWAYS,
	}
}

impl Gallery {
	/// The window's content.
	pub(crate) fn window(&self) -> Element<Msg> {
		let mut menus = Menus::new(self.menu_model(), &self.menus, Msg::Menu)
			.mnemonics(self.settings.mnemonics);
		if self.page == Page::Menus {
			menus = menus.with_context_menu(self.context_menu());
		}
		let style = self.controls_style();
		let title = TitleBar::new()
			.title(t(msg::GALLERY_TITLE))
			.subtitle(t(self.page.title()))
			.controls_style(style)
			.title_align(if style.is_flush() {
				TitleAlign::Start
			} else {
				TitleAlign::Center
			});
		let nav = sidebar(
			t(msg::GALLERY_NAV),
			Page::ALL
				.iter()
				.map(|page| SidebarItem::new(t(page.title()))),
			self.page.index(),
			|index| Msg::Show(Page::ALL[index]),
		);
		let status = StatusBar::new()
			.text(
				t(msg::GALLERY_STATUS).arg("theme", t(theme_label(self.settings.theme)).resolve()),
			)
			.end(
				Label::new(self.settings_line())
					.style("ui-sm")
					.tone(LabelTone::Muted),
			)
			.rounded(style.rounds_corners());
		let mut top: Vec<Element<Msg>> = vec![title.into(), menus.bar()];
		let page = scroll_view(t(self.page.title()), self.page_content(&menus))
			.grow(1.0)
			.min_width(Dim::Px(0.0));
		let body = row([nav, page])
			.grow(1.0)
			.align(Align::Stretch)
			.min_width(Dim::Px(0.0));
		top.push(body);
		top.push(status.into());
		let window = menus.host(column(top).align(Align::Stretch));
		toast_layer(window, &self.toasts, Msg::Dismiss)
	}

	fn settings_line(&self) -> UiText {
		let scale = match self.settings.scale {
			Some(percent) => t(msg::GALLERY_SCALE_PERCENT).arg("percent", percent),
			None => t(msg::GALLERY_SCALE_SYSTEM),
		};
		t(msg::GALLERY_SETTINGS)
			.arg("locale", self.settings.locale.clone())
			.arg("scale", scale.resolve())
			.arg("renderer", t(self.settings.renderer.label()).resolve())
	}

	fn page_content(&self, menus: &Menus<Msg>) -> Element<Msg> {
		let head = [
			Heading::title(t(self.page.title())).into(),
			wrapped(Label::new(t(self.page.intro())).tone(LabelTone::Secondary)),
		];
		let mut content: Vec<Element<Msg>> = head.into();
		content.extend(match self.page {
			Page::Chrome => self.chrome_page(),
			Page::Forms => self.forms_page(),
			Page::Menus => self.menus_page(menus),
			Page::Lists => self.lists_page(),
			Page::Progress => self.progress_page(),
			Page::Toasts => self.toasts_page(),
			Page::Dialogs => self.dialogs_page(),
		});
		column(content)
			.gap(Space::S4)
			.padding(Padding::all(Space::S5))
			.align(Align::Stretch)
	}

	fn menu_model(&self) -> MenuModel<Msg> {
		let settings = &self.settings;
		let change = |edit: &dyn Fn(&mut Settings)| {
			let mut next = settings.clone();
			edit(&mut next);
			Msg::Relaunch(next)
		};
		let themes: Vec<MenuEntry<Msg>> = lintel_tokens::ThemeId::ALL
			.into_iter()
			.map(|theme| {
				MenuItem::radio(
					t(theme_label(theme)),
					settings.theme == theme,
					change(&|next| next.theme = theme),
				)
				.into()
			})
			.collect();
		let locales: Vec<MenuEntry<Msg>> = LOCALES
			.into_iter()
			.map(|(tag, label)| {
				MenuItem::radio(
					t(label),
					settings.locale == tag,
					change(&|next| next.locale = tag.to_string()),
				)
				.into()
			})
			.collect();
		let mut scales: Vec<MenuEntry<Msg>> = vec![
			MenuItem::radio(
				t(msg::GALLERY_SCALE_SYSTEM),
				settings.scale.is_none(),
				change(&|next| next.scale = None),
			)
			.into(),
		];
		scales.extend(SCALES.into_iter().map(|percent| {
			MenuItem::radio(
				t(msg::GALLERY_SCALE_PERCENT).arg("percent", percent),
				settings.scale == Some(percent),
				change(&|next| next.scale = Some(percent)),
			)
			.enabled(self.scale_switch)
			.into()
		}));
		let renderers: Vec<MenuEntry<Msg>> = Renderer::ALL
			.into_iter()
			.map(|renderer| {
				MenuItem::radio(
					t(renderer.label()),
					settings.renderer == renderer,
					change(&|next| next.renderer = renderer),
				)
				.into()
			})
			.collect();
		let mnemonics: Vec<MenuEntry<Msg>> = MnemonicMode::ALL
			.into_iter()
			.map(|mode| {
				MenuItem::radio(
					t(mnemonic_label(mode)),
					settings.mnemonics == mode,
					Msg::Mnemonics(mode),
				)
				.into()
			})
			.collect();
		let mut controls: Vec<MenuEntry<Msg>> = vec![
			MenuItem::radio(
				t(msg::GALLERY_CONTROLS_SYSTEM),
				settings.controls.is_none(),
				Msg::Controls(None),
			)
			.into(),
		];
		controls.extend(ControlsStyle::ALL.into_iter().map(|style| {
			MenuItem::radio(
				t(chrome::style_name(style)),
				settings.controls == Some(style),
				Msg::Controls(Some(style)),
			)
			.into()
		}));
		let file = Menu::new(
			t(msg::MENUS_FILE),
			[MenuItem::new(t(msg::MENUS_FILE_QUIT), Msg::Quit).into()],
		);
		let view = Menu::new(
			t(msg::MENUS_VIEW),
			[
				Menu::new(t(msg::GALLERY_MENU_THEME), themes).into(),
				Menu::new(t(msg::GALLERY_MENU_LANGUAGE), locales).into(),
				Menu::new(t(msg::GALLERY_MENU_SCALE), scales).into(),
				Menu::new(t(msg::GALLERY_MENU_RENDERER), renderers).into(),
				Menu::new(t(msg::GALLERY_MENU_CONTROLS), controls).into(),
				Menu::new(t(msg::GALLERY_MENU_MNEMONICS), mnemonics).into(),
			],
		);
		let help = Menu::new(
			t(msg::MENUS_HELP),
			[MenuItem::new(
				t(msg::MENUS_HELP_ABOUT),
				Msg::OpenDialog(crate::app::DialogKind::About),
			)
			.into()],
		);
		MenuModel::new([file, view, help])
	}
}
