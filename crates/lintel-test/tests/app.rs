// Goldens of an app driven through the harness: rest, hover, keyboard focus, themes and locales.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! An app built from core's reference widgets, driven by scripted input, drawn on the CPU backend
//! and compared with the goldens in `tests/golden/app/`.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Padding, Space, column, row};
use lintel_core::reference::{Button, ButtonKind, Label};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t, tn};
use lintel_test::Harness;
use lintel_tokens::ThemeId;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Ok,
	Cancel,
}

#[derive(Default)]
struct Demo {
	log: Vec<Msg>,
}

impl App for Demo {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([
			Label::heading(t(msg::GREETING).arg("name", "Lintel")).into(),
			Label::new(tn(msg::FILES_COUNT, 3)).into(),
			Label::new(UiText::data(self.log.len().to_string())).into(),
			row([
				Button::new(t(msg::COMMON_OK))
					.kind(ButtonKind::Primary)
					.on_press(Msg::Ok)
					.into(),
				Button::new(t(msg::COMMON_CANCEL))
					.on_press(Msg::Cancel)
					.into(),
			])
			.gap(Space::S2),
		])
		.padding(Padding::all(Space::S4))
		.gap(Space::S3)
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

fn harness() -> Harness<Demo> {
	Harness::builder().size(320.0, 160.0).build(Demo::default())
}

#[test]
fn the_app_at_rest() {
	let mut ui = harness();
	ui.assert_png("app/rest", 1.0)
		.assert_png("app/rest", 2.0)
		.assert_a11y("app/rest");
}

#[test]
fn hovering_a_button_changes_the_frame() {
	let mut ui = harness();
	let rest = ui.frame(1.0);
	ui.hover_named("OK");
	let hover = ui.frame(1.0);
	assert!(rest != hover, "hover must show");
	ui.assert_png("app/hover-ok", 1.0)
		.assert_png("app/hover-ok", 2.0);
}

#[test]
fn clicking_by_name_sends_the_message() {
	let mut ui = harness();
	ui.click_named("Cancel");
	assert_eq!(ui.app().log, [Msg::Cancel]);
	ui.click_named("OK");
	assert_eq!(ui.app().log, [Msg::Cancel, Msg::Ok]);
}

#[test]
fn tab_shows_the_focus_ring_and_enter_presses() {
	let mut ui = harness();
	ui.tab();
	let focused = ui.frame(1.0);
	ui.assert_png("app/tab-focus", 1.0)
		.assert_png("app/tab-focus", 2.0)
		.assert_a11y("app/tab-focus");
	ui.press(lintel_core::event::Key::Enter);
	assert_eq!(ui.app().log, [Msg::Ok]);
	ui.shift_tab();
	assert!(focused != ui.frame(1.0), "focus moved");
}

#[test]
fn the_light_theme_draws_differently() {
	let mut dark = harness();
	let mut light = Harness::builder()
		.size(320.0, 160.0)
		.theme(ThemeId::AfterglowLight)
		.build(Demo::default());
	assert!(dark.frame(1.0) != light.frame(1.0));
	light
		.assert_png("app/light", 1.0)
		.assert_png("app/light", 2.0);
}

#[test]
fn a_right_to_left_locale_mirrors_the_layout() {
	let mut ui = Harness::builder()
		.size(320.0, 160.0)
		.locale("ar")
		.build(Demo::default());
	ui.assert_png("app/arabic", 1.0)
		.assert_png("app/arabic", 2.0)
		.assert_a11y("app/arabic");
}

#[test]
fn a_frame_is_the_same_every_time() {
	let first = harness().frame(2.0);
	let second = harness().frame(2.0);
	assert!(first == second);
	let mut ui = harness();
	assert!(ui.frame(2.0) == ui.frame(2.0));
}

#[test]
fn drawing_at_another_scale_does_not_change_input_coordinates() {
	let mut ui = harness();
	let _ = ui.frame(2.0);
	ui.click_named("OK");
	assert_eq!(ui.app().log, [Msg::Ok]);
}

#[test]
#[should_panic(expected = "no node is named \"Missing\"")]
fn asking_for_a_name_that_is_not_there_lists_the_names() {
	harness().rect_named("Missing");
}
