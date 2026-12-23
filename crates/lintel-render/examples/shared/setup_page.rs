// The setup page the `headless_png` and `setup_window` examples draw.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

use lintel_core::app::App;
use lintel_core::appearance::Appearance;
use lintel_core::element::Element;
use lintel_core::layout::{Padding, Space, column, row};
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_widgets::button::Button;
use lintel_widgets::checkbox::Checkbox;
use lintel_widgets::heading::Heading;
use lintel_widgets::radio::{RadioGroup, RadioOption};
use lintel_widgets::title_bar::TitleBar;
use lintel_widgets::window_buttons::ControlsStyle;

/// The page's own words stand in for a project's, so they are data.
pub fn words(text: &str) -> UiText {
	UiText::data(text.to_string()) // i18n-exempt: an example's sample data
}

#[derive(Clone)]
pub enum Msg {
	Nothing,
}

#[derive(Default)]
pub struct Page {
	/// Whether the system says a high contrast theme is on, which the heading then says.
	high_contrast: bool,
}

impl App for Page {
	type Msg = Msg;

	fn update(&mut self, _message: Msg) -> Task<Msg> {
		Task::none()
	}

	fn appearance_changed(&mut self, appearance: &Appearance) -> Task<Msg> {
		self.high_contrast = appearance.high_contrast;
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let body = column([
			Heading::new(
				1,
				words(if self.high_contrast {
					"Licence agreement (high contrast)"
				} else {
					"Licence agreement"
				}),
			)
			.into(),
			RadioGroup::new(
				words("Licence"),
				[
					RadioOption::new(words("I accept the agreement"))
						.mnemonic('a')
						.automation_id("accept"),
					RadioOption::new(words("I do not accept the agreement")).mnemonic('d'),
				],
			)
			.selected(Some(0))
			.on_select(|_| Msg::Nothing)
			.into(),
			Checkbox::new(words("Launch when setup closes"), true)
				.mnemonic('l')
				.on_change(|_| Msg::Nothing)
				.into(),
		])
		.gap(Space::S4)
		.padding(Padding::all(Space::S6))
		.grow(1.0);
		let buttons = row([
			Element::from(
				Button::new(words("Back"))
					.mnemonic('b')
					.on_press(Msg::Nothing),
			)
			.automation_id("back"),
			Element::from(
				Button::new(words("Next"))
					.mnemonic('n')
					.default_button(true)
					.on_press(Msg::Nothing),
			)
			.automation_id("next"),
			Element::from(Button::new(words("Cancel")).on_press(Msg::Nothing))
				.automation_id("cancel"),
		])
		.gap(Space::S2)
		.padding(Padding::all(Space::S4))
		.justify(lintel_core::layout::Justify::End);
		column([
			TitleBar::new()
				.title(words("Setup"))
				.controls_style(ControlsStyle::Win11)
				.into(),
			body.initial_focus("licence"),
			buttons,
		])
	}

	fn title(&self) -> UiText {
		words("Setup")
	}
}
