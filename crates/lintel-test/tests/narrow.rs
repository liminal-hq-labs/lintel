// A radio group's labels wrap in a narrow window, and a button can be named for assistive technology by more than its label.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A radio group in a column narrower than its longest label keeps every option inside the column (the label wraps), and
//! `Button::accessible_name` names a button for the accessibility tree without changing what it draws.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, column};
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_test::Harness;
use lintel_widgets::button::Button;
use lintel_widgets::radio::{RadioGroup, RadioOption};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Pick(usize),
	Press,
}

struct Lab;

/// Fixed words for a test with no catalogue.
fn words(text: &str) -> UiText {
	UiText::data(text)
}

const LONG: &str =
	"Compact — no games, extra fonts, DirectX helpers, extra wallpapers or unused styles";

impl App for Lab {
	type Msg = Msg;

	fn update(&mut self, _message: Msg) -> Task<Msg> {
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([
			RadioGroup::new(
				words("Profile"),
				[
					RadioOption::new(words("Full")),
					RadioOption::new(words(LONG)),
				],
			)
			.on_select(Msg::Pick)
			.into(),
			Button::new(words("Remove"))
				.accessible_name(words("Remove Notepad"))
				.on_press(Msg::Press)
				.into(),
		])
		.gap(Space::S3)
		.align(Align::Stretch)
		.width(Dim::Percent(100.0))
	}

	fn title(&self) -> UiText {
		words("Lab")
	}
}

#[test]
fn a_radio_option_wraps_inside_a_narrow_column() {
	let mut ui = Harness::builder().size(320.0, 400.0).build(Lab);
	let long = ui.rect_named(LONG);
	assert!(
		long.x1 <= 320.0 + 0.5,
		"the option reaches {} in a 320 px window",
		long.x1
	);
	assert!(
		long.height() > 30.0,
		"the long label wraps onto more than one line"
	);
	let full = ui.rect_named("Full");
	assert!(full.x1 <= 320.0, "a short option stays inside");
}

#[test]
fn a_button_is_named_by_its_accessible_name() {
	let mut ui = Harness::builder().size(320.0, 400.0).build(Lab);
	let names = ui.names();
	assert!(
		names.iter().any(|name| name == "Remove Notepad"),
		"{names:?}"
	);
	assert!(!names.iter().any(|name| name == "Remove"), "{names:?}");
}
