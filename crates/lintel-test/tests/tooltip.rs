// The tooltip wrapper: any element can have one.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `tooltip(child, content)` on a plain button: the wrapper is as large as the button, passes the
//! pointer on, shows after the delay, flips above a control at the foot of the window, and goes
//! when the pointer leaves. Goldens are in `tests/golden/widgets/`.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Align, column};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_widgets::button::Button;
use lintel_widgets::tooltip::{TooltipContent, tooltip};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Pressed,
}

struct Demo {
	pressed: usize,
	low: bool,
}

fn data(text: &'static str) -> UiText {
	UiText::data(text) // check-i18n: allow
}

impl App for Demo {
	type Msg = Msg;

	fn update(&mut self, _message: Msg) -> Task<Msg> {
		self.pressed += 1;
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let button = tooltip(
			Button::new(t(msg::COMMON_OK)).on_press(Msg::Pressed).into(),
			TooltipContent::new(data("Confirm")) // check-i18n: allow
				.shortcut(data("Enter")) // check-i18n: allow
				.description(data("Accept the changes and close the window.")), // check-i18n: allow
		)
		.align_self(Align::Start);
		let filler: Element<Msg> = column([]).grow(1.0);
		if self.low {
			column([filler, button]).align(Align::Stretch)
		} else {
			column([button, filler]).align(Align::Stretch)
		}
	}

	fn title(&self) -> UiText {
		t(msg::FORMS_TITLE)
	}
}

fn shown(low: bool) -> Harness<Demo> {
	let mut ui = Harness::builder()
		.size(300.0, 160.0)
		.build(Demo { pressed: 0, low });
	ui.describe();
	ui
}

#[test]
fn the_wrapper_is_the_size_of_the_button_and_the_button_still_works() {
	let mut ui = shown(false);
	let rect = ui.rect_named("OK");
	assert!(rect.width() < 100.0 && rect.height() < 40.0, "{rect:?}");
	ui.click_named("OK");
	assert_eq!(ui.app().pressed, 1);
}

#[test]
fn the_tooltip_shows_after_the_delay_and_goes_with_the_pointer() {
	let mut ui = shown(false);
	ui.hover_named("OK");
	let waiting = ui.describe().len();
	ui.advance(449);
	assert_eq!(ui.describe().len(), waiting);
	ui.advance(2);
	assert!(ui.describe().len() > waiting);
	ui.assert_png("widgets/tooltip-below", 1.0);
	ui.leave();
	ui.advance(10);
	assert!(ui.describe().len() < waiting + 200, "gone with the pointer");
}

#[test]
fn a_tooltip_at_the_foot_of_the_window_flips_above_its_control() {
	let mut ui = shown(true);
	ui.hover_named("OK");
	ui.advance(500);
	ui.assert_png("widgets/tooltip-above", 1.0);
}
