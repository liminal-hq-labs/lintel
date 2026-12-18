// The gallery's commands: the ribbon's model, the classic toolbar and what each button does.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The ribbon and the classic toolbar the gallery shows under its menu bar (UIK-200). Both are
//! built from one list of items, whose ids [`Gallery::command_message`] maps to the same
//! messages the menus send, so a label or a state cannot differ between them.

use lintel_core::element::Element;
use lintel_i18n::{UiText, msg, t};
use lintel_tokens::ThemeId;
use lintel_widgets::menu_model::MnemonicMode;
use lintel_widgets::ribbon::{
	Ribbon, RibbonGroup, RibbonIcon, RibbonItem, RibbonModel, RibbonState, RibbonTab,
	classic_toolbar,
};
use lintel_widgets::shortcuts::Shortcut;
use lintel_widgets::window_buttons::ControlsStyle;

use super::chrome::style_name;
use crate::app::{DialogKind, Gallery, Msg};
use crate::pages::Page;
use crate::settings::{CommandsRow, Renderer, theme_label};

/// A shortcut as the tooltip's chip spells it.
fn shortcut_text(shortcut: &Shortcut) -> UiText {
	UiText::data(shortcut.label())
}

/// The id of the button that shows `page`.
const fn page_id(page: Page) -> &'static str {
	match page {
		Page::Chrome => "page-chrome",
		Page::Forms => "page-forms",
		Page::Menus => "page-menus",
		Page::Lists => "page-lists",
		Page::Progress => "page-progress",
		Page::Toasts => "page-toasts",
		Page::Dialogs => "page-dialogs",
		Page::Ribbon => "page-ribbon",
		Page::Canvas => "page-canvas",
		Page::Inputs => "page-inputs",
		Page::Layout => "page-layout",
		Page::Tasks => "page-tasks",
	}
}

const fn theme_id(theme: ThemeId) -> &'static str {
	match theme {
		ThemeId::Afterglow => "theme-afterglow",
		ThemeId::AfterglowDark => "theme-afterglow-dark",
		ThemeId::AfterglowCharcoal => "theme-afterglow-charcoal",
		ThemeId::AfterglowLight => "theme-afterglow-light",
		ThemeId::AfterglowClassic => "theme-afterglow-classic",
	}
}

const fn controls_id(style: ControlsStyle) -> &'static str {
	match style {
		ControlsStyle::Gnome => "controls-gnome",
		ControlsStyle::Kde => "controls-kde",
		ControlsStyle::Cinnamon => "controls-cinnamon",
		ControlsStyle::Win11 => "controls-win11",
		ControlsStyle::Win10 => "controls-win10",
		ControlsStyle::MacOs => "controls-macos",
	}
}

const fn renderer_id(renderer: Renderer) -> &'static str {
	match renderer {
		Renderer::Auto => "renderer-auto",
		Renderer::Cpu => "renderer-cpu",
		Renderer::Gpu => "renderer-gpu",
	}
}

const fn row_id(row: CommandsRow) -> &'static str {
	match row {
		CommandsRow::Ribbon => "row-ribbon",
		CommandsRow::Classic => "row-classic",
		CommandsRow::Hidden => "row-hidden",
	}
}

impl Gallery {
	/// What a ribbon or toolbar button with `id` does: the message its menu item sends.
	pub(crate) fn command_message(&self, id: &str) -> Option<Msg> {
		let settings = &self.settings;
		let relaunch = |edit: &dyn Fn(&mut crate::settings::Settings)| {
			let mut next = settings.clone();
			edit(&mut next);
			Msg::Relaunch(next)
		};
		match id {
			"menu-bar" => return Some(Msg::MenuBar(!settings.menu_bar)),
			"title-bar" => return Some(Msg::TitleBar(!settings.title_bar)),
			"letters" => {
				return Some(Msg::Mnemonics(match settings.mnemonics {
					MnemonicMode::OnAlt => MnemonicMode::Always,
					MnemonicMode::Always => MnemonicMode::OnAlt,
				}));
			}
			"controls-system" => return Some(Msg::Controls(None)),
			"about" => return Some(Msg::OpenDialog(DialogKind::About)),
			"quit" => return Some(Msg::Quit),
			"reset" => return Some(Msg::Noop),
			_ => {}
		}
		for page in Page::ALL {
			if id == page_id(page) {
				return Some(Msg::Show(page));
			}
		}
		for theme in ThemeId::ALL {
			if id == theme_id(theme) {
				return Some(relaunch(&|next| next.theme = theme));
			}
		}
		for style in ControlsStyle::ALL {
			if id == controls_id(style) {
				return Some(Msg::Controls(Some(style)));
			}
		}
		for renderer in Renderer::ALL {
			if id == renderer_id(renderer) {
				return Some(relaunch(&|next| next.renderer = renderer));
			}
		}
		for row in CommandsRow::ALL {
			if id == row_id(row) {
				return Some(Msg::Commands(row));
			}
		}
		None
	}

	/// The window group: what shows and what the underlines do.
	fn window_items(&self) -> Vec<RibbonItem> {
		vec![
			RibbonItem::new(
				"menu-bar",
				t(msg::GALLERY_RIBBON_MENU_BAR),
				RibbonIcon::MenuBar,
			)
			.toggle(self.settings.menu_bar)
			.describe(t(msg::GALLERY_RIBBON_TIP_MENU_BAR))
			.shortcut(shortcut_text(&Shortcut::ctrl('m').with_shift())),
			RibbonItem::new(
				"title-bar",
				t(msg::GALLERY_RIBBON_TITLE_BAR),
				RibbonIcon::TitleBar,
			)
			.toggle(self.settings.title_bar)
			.describe(t(msg::GALLERY_RIBBON_TIP_TITLE_BAR))
			.shortcut(shortcut_text(&Shortcut::ctrl('t').with_shift())),
			RibbonItem::new(
				"letters",
				t(msg::GALLERY_RIBBON_LETTERS),
				RibbonIcon::Letter,
			)
			.toggle(self.settings.mnemonics == MnemonicMode::Always)
			.describe(t(msg::GALLERY_RIBBON_TIP_LETTERS)),
		]
	}

	fn row_items(&self) -> Vec<RibbonItem> {
		let icon = |row: CommandsRow| match row {
			CommandsRow::Ribbon => RibbonIcon::Ribbon,
			CommandsRow::Classic => RibbonIcon::Toolbar,
			CommandsRow::Hidden => RibbonIcon::Window,
		};
		CommandsRow::ALL
			.into_iter()
			.map(|row| {
				RibbonItem::new(row_id(row), t(row.label()), icon(row))
					.small()
					.toggle(self.settings.commands == row)
					.describe(t(msg::GALLERY_RIBBON_TIP_COMMANDS))
			})
			.collect()
	}

	/// The ribbon's content: Home, Pages, Look and Help, and Form tools while the forms page shows.
	pub(crate) fn ribbon_model(&self) -> RibbonModel {
		let home = RibbonTab::new(
			"home",
			t(msg::GALLERY_RIBBON_TAB_HOME),
			[
				RibbonGroup::new(t(msg::GALLERY_RIBBON_GROUP_WINDOW), self.window_items()),
				RibbonGroup::new(t(msg::GALLERY_RIBBON_GROUP_COMMANDS), self.row_items()),
			],
		);
		let pages = RibbonTab::new(
			"pages",
			t(msg::GALLERY_RIBBON_TAB_PAGES),
			[RibbonGroup::new(
				t(msg::GALLERY_RIBBON_GROUP_PAGES),
				Page::ALL.into_iter().map(|page| {
					RibbonItem::new(page_id(page), t(page.title()), RibbonIcon::Page)
						.small()
						.toggle(self.page == page)
						.describe(
							t(msg::GALLERY_RIBBON_TIP_PAGE).arg("page", t(page.title()).resolve()),
						)
				}),
			)],
		);
		let themes = RibbonGroup::new(
			t(msg::GALLERY_RIBBON_GROUP_THEME),
			ThemeId::ALL.into_iter().map(|theme| {
				RibbonItem::new(theme_id(theme), t(theme_label(theme)), RibbonIcon::Theme)
					.small()
					.toggle(self.settings.theme == theme)
					.describe(
						t(msg::GALLERY_RIBBON_TIP_THEME)
							.arg("theme", t(theme_label(theme)).resolve()),
					)
			}),
		);
		let mut styles = vec![
			RibbonItem::new(
				"controls-system",
				t(msg::GALLERY_RIBBON_SYSTEM),
				RibbonIcon::Window,
			)
			.small()
			.toggle(self.settings.controls.is_none())
			.describe(
				t(msg::GALLERY_RIBBON_TIP_CONTROLS)
					.arg("style", t(msg::GALLERY_RIBBON_SYSTEM).resolve()),
			),
		];
		styles.extend(ControlsStyle::ALL.into_iter().map(|style| {
			RibbonItem::new(controls_id(style), t(style_name(style)), RibbonIcon::Window)
				.small()
				.toggle(self.settings.controls == Some(style))
				.describe(
					t(msg::GALLERY_RIBBON_TIP_CONTROLS)
						.arg("style", t(style_name(style)).resolve()),
				)
		}));
		let renderers = RibbonGroup::new(
			t(msg::GALLERY_RIBBON_GROUP_RENDERER),
			Renderer::ALL.into_iter().map(|renderer| {
				RibbonItem::new(
					renderer_id(renderer),
					t(renderer.label()),
					RibbonIcon::Renderer,
				)
				.small()
				.toggle(self.settings.renderer == renderer)
				.describe(
					t(msg::GALLERY_RIBBON_TIP_RENDERER)
						.arg("renderer", t(renderer.label()).resolve()),
				)
			}),
		)
		.expert();
		let look = RibbonTab::new(
			"look",
			t(msg::GALLERY_RIBBON_TAB_LOOK),
			[
				themes,
				RibbonGroup::new(t(msg::GALLERY_RIBBON_GROUP_CONTROLS), styles),
				renderers,
			],
		);
		let help = RibbonTab::new(
			"help",
			t(msg::GALLERY_RIBBON_TAB_HELP),
			[RibbonGroup::new(
				t(msg::GALLERY_RIBBON_GROUP_ABOUT),
				[
					RibbonItem::new("about", t(msg::GALLERY_RIBBON_ABOUT), RibbonIcon::Help)
						.describe(t(msg::GALLERY_RIBBON_TIP_ABOUT)),
					RibbonItem::new("quit", t(msg::GALLERY_RIBBON_QUIT), RibbonIcon::Quit)
						.describe(t(msg::GALLERY_RIBBON_TIP_QUIT))
						.shortcut(shortcut_text(&Shortcut::ctrl('q'))),
				],
			)],
		);
		let forms = RibbonTab::new(
			"forms",
			t(msg::GALLERY_RIBBON_TAB_FORMS),
			[RibbonGroup::new(
				t(msg::GALLERY_RIBBON_GROUP_FORMS),
				[
					RibbonItem::new("reset", t(msg::GALLERY_RIBBON_RESET), RibbonIcon::Undo)
						.describe(t(msg::GALLERY_RIBBON_TIP_RESET))
						.enabled(!self.name.is_empty())
						.reason(t(msg::GALLERY_RIBBON_TIP_RESET_REASON)),
				],
			)],
		)
		.contextual();
		RibbonModel {
			tabs: vec![home, pages, look, help, forms],
		}
	}

	/// The ribbon's state with the contextual tab listed while the forms page shows.
	pub(crate) fn ribbon_state(&self) -> RibbonState {
		let mut state = self.ribbon.clone();
		state.width = (self.width > 0.0).then_some(self.width);
		if self.page == Page::Forms {
			state.contextual = vec!["forms"];
		}
		state
	}

	/// The row under the menu bar, if the setting shows one.
	pub(crate) fn commands_row(&self) -> Option<Element<Msg>> {
		match self.settings.commands {
			CommandsRow::Ribbon => {
				Some(Ribbon::new(self.ribbon_model(), &self.ribbon_state(), Msg::Ribbon).into())
			}
			CommandsRow::Classic => {
				let groups = vec![
					self.window_items(),
					vec![
						RibbonItem::new("about", t(msg::GALLERY_RIBBON_ABOUT), RibbonIcon::Help),
						RibbonItem::new("quit", t(msg::GALLERY_RIBBON_QUIT), RibbonIcon::Quit),
					],
				];
				Some(classic_toolbar(&groups, Msg::Ribbon))
			}
			CommandsRow::Hidden => None,
		}
	}
}
