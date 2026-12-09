// A text field reports losing the focus, and an app can hold a close request back.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `TextField::on_blur` sends its message when Tab or a click moves the focus away, and
//! `App::close_requested` lets an app keep the window open and run a message of its own instead.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::column;
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_test::Harness;
use lintel_widgets::button::Button;
use lintel_widgets::text_field::TextField;

fn words(text: &str) -> UiText {
	UiText::data(text.to_string())
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Text(String),
	Blur,
	Other,
	Ask,
}

#[derive(Default)]
struct Lab {
	text: String,
	blurs: usize,
	asked: usize,
	hold: bool,
}

impl App for Lab {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::Text(text) => self.text = text,
			Msg::Blur => self.blurs += 1,
			Msg::Ask => self.asked += 1,
			Msg::Other => {}
		}
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([
			TextField::new(words("Name"), self.text.clone())
				.on_change(Msg::Text)
				.on_blur(Msg::Blur)
				.into(),
			Button::new(words("Other")).on_press(Msg::Other).into(),
		])
	}

	fn title(&self) -> UiText {
		words("Lab")
	}

	fn close_requested(&mut self) -> Option<Msg> {
		self.hold.then_some(Msg::Ask)
	}
}

#[test]
fn leaving_the_field_with_tab_sends_the_blur_message() {
	let mut harness = Harness::new(Lab::default());
	harness.tab();
	harness.type_text("Sam");
	assert_eq!(harness.app().blurs, 0);
	harness.tab();
	assert_eq!(harness.app().text, "Sam");
	assert_eq!(harness.app().blurs, 1);
}

#[test]
fn clicking_elsewhere_sends_the_blur_message() {
	let mut harness = Harness::new(Lab::default());
	harness.tab();
	harness.type_text("Sam");
	harness.click_named("Other");
	assert_eq!(harness.app().blurs, 1);
}

#[test]
fn a_held_close_request_runs_the_apps_message_and_stays_open() {
	let mut harness = Harness::new(Lab {
		hold: true,
		..Lab::default()
	});
	assert!(!harness.runtime().close_allowed());
	assert_eq!(harness.app().asked, 1);
}

#[test]
fn a_close_request_with_nothing_held_lets_the_window_close() {
	let mut harness = Harness::new(Lab::default());
	assert!(harness.runtime().close_allowed());
	assert_eq!(harness.app().asked, 0);
}
