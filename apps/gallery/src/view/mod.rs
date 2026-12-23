// The gallery's window: title bar, menu bar, page list, page and status bar.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The gallery's window and what its pages share.

pub(crate) mod canvas;
mod chrome;
mod commands;
mod dialogs;
mod forms;
pub(crate) mod inputs;
pub(crate) mod layout;
mod lists;
mod menus;
mod progress;
mod ribbon_page;
mod tasks;
mod toasts;

use lintel_core::element::Element;
use lintel_core::geometry::Point;
use lintel_core::layout::{Align, Dim, Padding, Space, column, row, stack};
use lintel_i18n::{Msg as Text, UiText, msg, t};
use lintel_widgets::heading::Heading;
use lintel_widgets::label::{Label, LabelTone};
use lintel_widgets::menu_model::{
	AppMark, Menu, MenuEntry, MenuHeader, MenuItem, MenuModel, Menus, MnemonicMode,
};
use lintel_widgets::quick_actions::{QuickAction, QuickActions};
use lintel_widgets::ribbon::RibbonIcon;
use lintel_widgets::scroll::scroll_view;
use lintel_widgets::shortcuts::{NamedKey, Shortcut, Shortcuts};
use lintel_widgets::sidebar::{SidebarItem, sidebar};
use lintel_widgets::status_bar::StatusBar;
use lintel_widgets::title_bar::{TitleAlign, TitleBar};
use lintel_widgets::toast::toast_layer;
use lintel_widgets::window_buttons::ControlsStyle;
use lintel_widgets::window_menu::{WindowMenu, WindowMenuOptions};

use crate::app::{Gallery, Msg};
use crate::pages::Page;
use crate::settings::{CommandsRow, LOCALES, Renderer, SCALES, Settings, theme_label};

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

/// The submenus of settings, one for each switch.
struct SettingsMenus {
	theme: Menu<Msg>,
	language: Menu<Msg>,
	scale: Menu<Msg>,
	renderer: Menu<Msg>,
	controls: Menu<Msg>,
	commands: Menu<Msg>,
	mnemonics: Menu<Msg>,
}

impl SettingsMenus {
	/// Every submenu, in the order the View menu lists them.
	fn all(self) -> Vec<MenuEntry<Msg>> {
		vec![
			self.theme.into(),
			self.language.into(),
			self.scale.into(),
			self.renderer.into(),
			self.controls.into(),
			self.commands.into(),
			self.mnemonics.into(),
		]
	}
}

/// Where Alt+Space opens the window menu: under the start of the title bar, where the window's
/// icon would be.
const KEYBOARD_MENU_AT: Point = Point::new(8.0, 40.0);

/// The index of the File menu among the window's context menus: the one the ribbon's File button
/// drops.
pub(crate) const FILE_MENU: usize = 0;

/// The index of the menus page's own context menu.
pub(crate) const PAGE_CONTEXT_MENU: usize = 1;

/// The master of the Lintel lockup the app menu's header draws: the mark and the name
/// (`assets/wordmark.svg`).
const WORDMARK_MASTER: &str = include_str!("../../../../assets/wordmark.svg");

/// The mark at the head of the app menu: the lockup, Planboard's way. `AppMark::Icon` with the
/// icon master (`assets/icon.svg`) and the name in type is the one-line swap back.
const APP_MARK: AppMark = AppMark::Wordmark(WORDMARK_MASTER);

impl Gallery {
	/// The window's content.
	pub(crate) fn window(&self) -> Element<Msg> {
		let style = self.controls_style();
		let settings = &self.settings;
		let mut menus = Menus::new(self.menu_model(style), &self.menus, Msg::Menu)
			.bar_visible(settings.menu_bar)
			.mnemonics(settings.mnemonics)
			.app_entries(self.app_entries())
			// Alt+Space is the window menu's key everywhere; F10 or a lone Alt open the menus.
			.with_shortcuts(Shortcuts::new().bind(
				Shortcut::named(NamedKey::Space).with_alt(),
				Msg::WindowMenu(KEYBOARD_MENU_AT),
			));
		// The File button's menu is context menu 0; the menus page adds its own after it.
		menus = menus.with_context_menu(self.file_menu());
		if self.page == Page::Menus {
			menus = menus.with_context_menu(self.context_menu());
		}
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
		let mut top: Vec<Element<Msg>> = Vec::new();
		// Where the app menu button goes is the style's own: macOS has none (its app menu is the
		// bold first menu of the bar, unless the bar is hidden); KDE puts it at the end of the
		// bar, as Breeze apps do; everyone else at the start (UIK-201).
		let mac = style == ControlsStyle::MacOs;
		let wants_button = !mac || !settings.menu_bar;
		let app_button = || menus.app_button(t(msg::MENU_APP));
		if settings.title_bar {
			// The centre is the view, the gallery's instance; the app's name is in the app menu
			// and is the window's title only when there is no view.
			let mut title = self
				.system_menu_hooks(
					TitleBar::new()
						.instance_title(Some(t(self.page.title())))
						.quick_actions(self.quick_actions())
						.available_width(self.width),
				)
				.controls_style(style)
				.title_align(if style.is_flush() || style == ControlsStyle::Cinnamon {
					TitleAlign::Start
				} else {
					TitleAlign::Center
				});
			if wants_button {
				title = if style == ControlsStyle::Kde {
					title.end(app_button())
				} else {
					title.start(app_button())
				};
			}
			top.push(title.into());
			if settings.menu_bar {
				top.push(menus.bar());
			}
		} else {
			// No title bar: the menu bar's row takes the window buttons, the app menu button and
			// the bar's gestures, and the title is dropped (UIK-198).
			let mut start: Vec<Element<Msg>> = Vec::new();
			if wants_button {
				start.push(app_button());
			}
			start.push(menus.bar());
			let merged = self
				.system_menu_hooks(TitleBar::new())
				.controls_style(style)
				.start(row(start).align(Align::Center));
			top.push(merged.into());
		}
		if let Some(commands) = self.commands_row() {
			top.push(commands);
		}
		let page = scroll_view(t(self.page.title()), self.page_content(&menus))
			.grow(1.0)
			.min_width(Dim::Px(0.0));
		let body = row([nav, page])
			.grow(1.0)
			.align(Align::Stretch)
			.min_width(Dim::Px(0.0))
			.min_height(Dim::Px(0.0));
		top.push(body);
		top.push(Element::from(status).shrink(0.0));
		// The host is the root, so a key press with nothing focused reaches its shortcuts and F10;
		// the toasts float inside it, under any open menu.
		let mut content = toast_layer(
			column(top).align(Align::Stretch),
			&self.toasts,
			Msg::Dismiss,
		);
		if let Some(at) = self.window_menu {
			// The system menu is an overlay: it places itself inside the window.
			content = stack([content, self.system_menu(at)]);
		}
		menus.host(content)
	}

	/// What the title bar needs to open the window menu and keep the pin in step.
	fn system_menu_hooks(&self, bar: TitleBar<Msg>) -> TitleBar<Msg> {
		bar.always_on_top(self.always_on_top)
			.on_always_on_top(Msg::AlwaysOnTop)
			.on_window_menu(Msg::WindowMenu)
	}

	/// The window's own menu at `at`: Restore, Move, Size, Minimise, Maximise, Always on top, Move
	/// to workspace, More options and Close. The shell cannot size a window or move it to another
	/// workspace yet, so those are dimmed; More options hands over to the desktop's menu where the
	/// shell can (Windows).
	pub(crate) fn system_menu(&self, at: Point) -> Element<Msg> {
		WindowMenu::new(
			WindowMenuOptions {
				always_on_top: self.always_on_top,
				// Windows has its own system menu; GNOME and KDE show theirs for `show_window_menu`.
				can_show_system_menu: !self.scale_switch || self.shell_system_menu,
				// The system menu's Size is `SC_SIZE` on Windows; nothing starts it on Linux.
				can_size: self.shell_sizing,
				..WindowMenuOptions::default()
			},
			at,
			Msg::CloseWindowMenu,
		)
		.on_always_on_top(Msg::AlwaysOnTop)
		.into()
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
			Page::Ribbon => self.ribbon_page(),
			Page::Canvas => self.canvas_page(),
			Page::Inputs => self.inputs_page(),
			Page::Layout => self.layout_page(),
			Page::Tasks => self.tasks_page(),
		});
		column(content)
			.gap(Space::S4)
			.padding(Padding::all(Space::S5))
			.align(Align::Stretch)
	}

	/// The submenus of settings the View menu and the app menu both list.
	fn settings_menus(&self) -> SettingsMenus {
		let settings = &self.settings;
		let change = |edit: &dyn Fn(&mut Settings)| {
			let mut next = settings.clone();
			edit(&mut next);
			Msg::Relaunch(next)
		};
		let radios = |items: Vec<MenuItem<Msg>>| -> Vec<MenuEntry<Msg>> {
			items.into_iter().map(MenuEntry::from).collect()
		};
		let themes = radios(
			lintel_tokens::ThemeId::ALL
				.into_iter()
				.map(|theme| {
					MenuItem::radio(
						t(theme_label(theme)),
						settings.theme == theme,
						change(&|next| next.theme = theme),
					)
				})
				.collect(),
		);
		let locales = radios(
			LOCALES
				.into_iter()
				.map(|(tag, label)| {
					MenuItem::radio(
						t(label),
						settings.locale == tag,
						change(&|next| next.locale = tag.to_string()),
					)
				})
				.collect(),
		);
		let mut scales = vec![MenuItem::radio(
			t(msg::GALLERY_SCALE_SYSTEM),
			settings.scale.is_none(),
			change(&|next| next.scale = None),
		)];
		scales.extend(SCALES.into_iter().map(|percent| {
			MenuItem::radio(
				t(msg::GALLERY_SCALE_PERCENT).arg("percent", percent),
				settings.scale == Some(percent),
				change(&|next| next.scale = Some(percent)),
			)
			.enabled(self.scale_switch)
		}));
		let renderers = radios(
			Renderer::ALL
				.into_iter()
				.map(|renderer| {
					MenuItem::radio(
						t(renderer.label()),
						settings.renderer == renderer,
						change(&|next| next.renderer = renderer),
					)
				})
				.collect(),
		);
		let mut controls = vec![MenuItem::radio(
			t(msg::GALLERY_CONTROLS_SYSTEM),
			settings.controls.is_none(),
			Msg::Controls(None),
		)];
		controls.extend(ControlsStyle::ALL.into_iter().map(|style| {
			MenuItem::radio(
				t(chrome::style_name(style)),
				settings.controls == Some(style),
				Msg::Controls(Some(style)),
			)
		}));
		let commands = radios(
			CommandsRow::ALL
				.into_iter()
				.map(|row| {
					MenuItem::radio(t(row.label()), settings.commands == row, Msg::Commands(row))
				})
				.collect(),
		);
		let mnemonics = radios(
			MnemonicMode::ALL
				.into_iter()
				.map(|mode| {
					MenuItem::radio(
						t(mnemonic_label(mode)),
						settings.mnemonics == mode,
						Msg::Mnemonics(mode),
					)
				})
				.collect(),
		);
		SettingsMenus {
			theme: Menu::new(t(msg::GALLERY_MENU_THEME), themes),
			language: Menu::new(t(msg::GALLERY_MENU_LANGUAGE), locales),
			scale: Menu::new(t(msg::GALLERY_MENU_SCALE), radios(scales)),
			renderer: Menu::new(t(msg::GALLERY_MENU_RENDERER), renderers),
			controls: Menu::new(t(msg::GALLERY_MENU_CONTROLS), radios(controls)),
			commands: Menu::new(t(msg::GALLERY_MENU_COMMANDS), commands),
			mnemonics: Menu::new(t(msg::GALLERY_MENU_MNEMONICS), mnemonics),
		}
	}

	/// The two toggles the app menu leads with, with their keys.
	fn toggle_items(&self) -> Vec<MenuItem<Msg>> {
		vec![
			MenuItem::check(
				t(msg::GALLERY_MENU_SHOW_MENU_BAR),
				self.settings.menu_bar,
				Msg::MenuBar(!self.settings.menu_bar),
			)
			.shortcut(Shortcut::ctrl('m').with_shift()),
			MenuItem::check(
				t(msg::GALLERY_MENU_SHOW_TITLE_BAR),
				self.settings.title_bar,
				Msg::TitleBar(!self.settings.title_bar),
			)
			.shortcut(Shortcut::ctrl('t').with_shift()),
		]
	}

	fn toggles(&self) -> Vec<MenuEntry<Msg>> {
		self.toggle_items().into_iter().map(Into::into).collect()
	}

	/// The title bar's quick actions: the two toggles and Quit, each the menu entry's own label,
	/// key and message, so a button and its menu row cannot differ.
	pub(crate) fn quick_actions(&self) -> QuickActions<Msg> {
		let toggles = self.toggle_items();
		let quit = MenuItem::new(t(msg::MENUS_FILE_QUIT), Msg::Quit).shortcut(Shortcut::ctrl('q'));
		QuickActions::new(
			t(msg::GALLERY_QUICK_ACTIONS),
			vec![
				QuickAction::from_item("menu-bar", &toggles[0], RibbonIcon::MenuBar),
				QuickAction::from_item("title-bar", &toggles[1], RibbonIcon::TitleBar),
				QuickAction::from_item("quit", &quit, RibbonIcon::Quit),
			],
		)
	}

	/// The app menu button's list, laid out as Folio's and Fizz Level Studio's are: flat, with
	/// the app's mark and name at the head, a heading over each group of items, the switches as
	/// ticks, and About and Quit at the foot. A setting with several choices is one submenu row,
	/// as Folio's Open recent and Book tools are. It is the same in every style; macOS' bar is
	/// the bold-named menu holding the same items.
	pub(crate) fn app_entries(&self) -> Vec<MenuEntry<Msg>> {
		let settings = self.settings_menus();
		let underline = MenuItem::check(
			t(msg::GALLERY_MENU_MNEMONICS),
			self.settings.mnemonics == MnemonicMode::Always,
			Msg::Mnemonics(if self.settings.mnemonics == MnemonicMode::Always {
				MnemonicMode::OnAlt
			} else {
				MnemonicMode::Always
			}),
		);
		let mut entries: Vec<MenuEntry<Msg>> = vec![
			MenuEntry::Header(MenuHeader::new(APP_MARK, t(msg::GALLERY_TITLE))),
			MenuEntry::Heading(t(msg::GALLERY_MENU_GROUP_WINDOW)),
		];
		entries.extend(self.toggles());
		entries.push(settings.controls.into());
		entries.push(settings.commands.into());
		entries.push(underline.into());
		entries.push(MenuEntry::Separator);
		entries.push(MenuEntry::Heading(t(msg::GALLERY_MENU_GROUP_APPEARANCE)));
		entries.push(settings.theme.into());
		entries.push(settings.language.into());
		entries.push(MenuEntry::Separator);
		entries.push(MenuEntry::Heading(t(msg::GALLERY_MENU_GROUP_DISPLAY)));
		entries.push(settings.scale.into());
		entries.push(settings.renderer.into());
		entries.push(MenuEntry::Separator);
		entries.push(self.about().into());
		entries.push(
			MenuItem::new(t(msg::MENUS_FILE_QUIT), Msg::Quit)
				.shortcut(Shortcut::ctrl('q'))
				.into(),
		);
		entries
	}

	/// The File menu: the menu bar's, and what the ribbon's File button drops.
	pub(crate) fn file_menu(&self) -> Menu<Msg> {
		Menu::new(
			t(msg::MENUS_FILE),
			[MenuItem::new(t(msg::MENUS_FILE_QUIT), Msg::Quit)
				.shortcut(Shortcut::ctrl('q'))
				.into()],
		)
	}

	fn about(&self) -> MenuItem<Msg> {
		MenuItem::new(
			t(msg::MENUS_HELP_ABOUT),
			Msg::OpenDialog(crate::app::DialogKind::About),
		)
	}

	/// The menu bar's menus. Everywhere but macOS: File, View (the toggles, then the settings)
	/// and Help. macOS: the bold app-name menu first, holding About, the toggles and Quit as the
	/// HIG orders them, then View, since the window draws the bar itself (UIK-201).
	fn menu_model(&self, style: ControlsStyle) -> MenuModel<Msg> {
		let mut view_entries = self.toggles();
		view_entries.push(MenuEntry::Separator);
		view_entries.extend(self.settings_menus().all());
		let view = Menu::new(t(msg::MENUS_VIEW), view_entries);
		if style == ControlsStyle::MacOs {
			let mut entries: Vec<MenuEntry<Msg>> = vec![self.about().into(), MenuEntry::Separator];
			entries.extend(self.toggles());
			entries.push(MenuEntry::Separator);
			entries.push(
				MenuItem::new(t(msg::MENUS_FILE_QUIT), Msg::Quit)
					.shortcut(Shortcut::ctrl('q'))
					.into(),
			);
			let app = Menu::new(t(msg::GALLERY_MENU_APP_NAME), entries).strong(true);
			return MenuModel::new([app, view]);
		}
		let file = self.file_menu();
		let help = Menu::new(t(msg::MENUS_HELP), [self.about().into()]);
		MenuModel::new([file, view, help])
	}
}
