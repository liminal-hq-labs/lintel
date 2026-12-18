// A window with the Liminal title bar, window menu and status bar, for looking at the chrome.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The window chrome on a real window: the title bar in one of the four controls styles, the
//! window menu (a right click on the bar), the always on top pin and the status bar.
//!
//! The style is `gnome` on Linux and `win11` on Windows. `LINTEL_CHROME_STYLE` (`gnome`, `kde`,
//! `cinnamon` or `win11`) picks another, `LINTEL_CHROME_THEME` (`afterglow`, `light`, `classic`)
//! picks the theme, and `LINTEL_CHROME_PIN=1` shows the always on top pin.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::geometry::{Point, Size};
use lintel_core::layout::{Padding, Space, column, row, stack};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_shell::app::ShellOptions;
use lintel_shell::window::WindowConfig;
use lintel_test::SharedText;
use lintel_tokens::{Theme, ThemeId};
use lintel_widgets::status_bar::StatusBar;
use lintel_widgets::title_bar::{TitleAlign, TitleBar};
use lintel_widgets::window_buttons::ControlsStyle;
use lintel_widgets::window_menu::{WindowMenu, WindowMenuOptions};

const SIZE: (f64, f64) = (720.0, 420.0);

#[derive(Clone, Debug)]
enum Msg {
	AlwaysOnTop(bool),
	OpenMenu(Point),
	CloseMenu,
}

struct Chrome {
	style: ControlsStyle,
	pin: bool,
	always_on_top: bool,
	menu: Option<Point>,
}

impl App for Chrome {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::AlwaysOnTop(on_top) => self.always_on_top = on_top,
			Msg::OpenMenu(at) => self.menu = Some(at),
			Msg::CloseMenu => self.menu = None,
		}
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let bar = TitleBar::new()
			.title(UiText::data("Lintel chrome")) // check-i18n: allow
			.subtitle(UiText::data(self.style.name()))
			.controls_style(self.style)
			.title_align(if self.style == ControlsStyle::Win11 {
				TitleAlign::Start
			} else {
				TitleAlign::Center
			})
			.show_always_on_top(self.pin)
			.always_on_top(self.always_on_top)
			.on_always_on_top(Msg::AlwaysOnTop)
			.on_window_menu(Msg::OpenMenu);
		let body = row([Label::new(UiText::data(
			// check-i18n: allow
			"Drag the bar, double-click it, or right-click it for the window menu.",
		))
		.tone(LabelTone::Muted)
		.into()])
		.padding(Padding::all(Space::S4))
		.grow(1.0);
		let status = StatusBar::new()
			.text(UiText::data("Ready")) // check-i18n: allow
			.end(Label::new(UiText::data(self.style.name())).style("ui-sm"))
			.rounded(self.style.rounds_corners());
		let content = column([bar.into(), body, status.into()]);
		match self.menu {
			Some(at) => stack([
				content,
				WindowMenu::new(
					WindowMenuOptions {
						always_on_top: self.always_on_top,
						can_show_system_menu: self.style == ControlsStyle::Win11,
						..WindowMenuOptions::default()
					},
					at,
					Msg::CloseMenu,
				)
				.within(Size::new(SIZE.0, SIZE.1))
				.on_always_on_top(Msg::AlwaysOnTop)
				.into(),
			]),
			None => content,
		}
	}

	fn title(&self) -> UiText {
		UiText::data("Lintel chrome") // check-i18n: allow
	}
}

fn main() {
	#[cfg(windows)]
	lintel_shell::windows::console::attach_parent_console();
	let style = std::env::var("LINTEL_CHROME_STYLE")
		.ok()
		.and_then(|name| ControlsStyle::from_name(&name))
		.unwrap_or(if cfg!(windows) {
			ControlsStyle::Win11
		} else {
			ControlsStyle::Gnome
		});
	let theme = match std::env::var("LINTEL_CHROME_THEME").as_deref() {
		Ok("light") => ThemeId::AfterglowLight,
		Ok("classic") => ThemeId::AfterglowClassic,
		_ => ThemeId::Afterglow,
	};
	let app = Chrome {
		style,
		pin: std::env::var_os("LINTEL_CHROME_PIN").is_some(),
		always_on_top: false,
		menu: None,
	};
	let options = ShellOptions {
		window: WindowConfig {
			title: "Lintel chrome".to_string(),
			app_id: "lintel-chrome".to_string(),
			size: SIZE,
			..WindowConfig::default()
		},
		theme: Theme::load(theme).expect("a shipped theme loads"),
		follow_system_theme: false,
		theme_override: None,
		#[cfg(feature = "drive")]
		drive: None,
		on_ready: None,
	};
	if let Err(error) = lintel_shell::run(app, SharedText::new(), options) {
		eprintln!("{error}");
		std::process::exit(1);
	}
}
