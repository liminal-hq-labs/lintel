// The appearance event through real widgets: the chrome follows the desktop's button layout.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The appearance event through real widgets: an app keeps what `App::appearance_changed` tells it
//! and builds the title bar from it, so the window buttons move to the side the desktop says; the
//! system's title bar actions and reduced motion reach the bar too.

use lintel_core::app::App;
use lintel_core::appearance::{Appearance, ButtonLayoutSetting, TitlebarActionSetting};
use lintel_core::element::Element;
use lintel_core::event::Event;
use lintel_core::layout::column;
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_widgets::title_bar::TitleBar;
use lintel_widgets::window_buttons::{ButtonLayout, TitlebarAction, TitlebarActions};

#[derive(Default)]
struct Window {
	appearance: Appearance,
}

impl App for Window {
	type Msg = ();

	fn update(&mut self, _: ()) -> Task<()> {
		Task::none()
	}

	fn view(&self) -> Element<()> {
		column([TitleBar::new()
			.title(t(msg::COMMON_OK))
			.appearance(&self.appearance)
			.into()])
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}

	fn appearance_changed(&mut self, appearance: &Appearance) -> Task<()> {
		self.appearance = appearance.clone();
		Task::none()
	}
}

fn ui() -> Harness<Window> {
	Harness::builder()
		.size(480.0, 80.0)
		.build(Window::default())
}

#[test]
fn the_window_buttons_move_to_the_side_the_desktop_says() {
	let mut ui = ui();
	let at_end = ui.rect_named("Close");
	assert!(at_end.x0 > 240.0, "the default layout closes at the end");
	ui.event(Event::Appearance(Appearance {
		button_layout: Some(ButtonLayoutSetting::Gnome("close:".to_string())),
		..Appearance::default()
	}));
	let at_start = ui.rect_named("Close");
	assert!(
		at_start.x1 < 240.0,
		"the desktop put it at the start: {at_start:?}"
	);
	assert!(
		ui.names().iter().all(|name| name != "Minimise"),
		"only what it lists"
	);
}

#[test]
fn the_kde_letters_are_read_too() {
	let layout = ButtonLayoutSetting::Kde {
		left: "M".to_string(),
		right: "IAX".to_string(),
	};
	assert_eq!(
		ButtonLayout::from_setting(&layout),
		ButtonLayout::from_kde("M", "IAX")
	);
}

#[test]
fn the_desktops_title_bar_actions_are_read_and_unknown_names_keep_the_default() {
	let setting = TitlebarActionSetting {
		double_click: "minimize".to_string(),
		middle_click: "sparkle".to_string(),
		right_click: "none".to_string(),
	};
	let actions = TitlebarActions::from_setting(&setting);
	assert_eq!(actions.double_click, TitlebarAction::Minimise);
	assert_eq!(
		actions.middle_click,
		TitlebarActions::default().middle_click
	);
	assert_eq!(actions.right_click, TitlebarAction::None);
}
