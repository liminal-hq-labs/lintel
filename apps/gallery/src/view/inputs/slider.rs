// The slider section of the inputs page.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The slider section of the inputs page: brightness from -100 to 100 in the one-row form (the
//! label before the track, a number field, a centre detent, a reference mark and a reset button),
//! gamma with labelled ticks, and quality with its label above.
//!
//! The section owns its numbers. Every slider is controlled, so a value it sends, while dragging
//! or on release, is stored here and the next view shows it.

use lintel_core::element::Element;
use lintel_core::layout::{Dim, Space, column};
use lintel_core::task::Task;
use lintel_i18n::{msg, t};
use lintel_widgets::button::Button;
use lintel_widgets::label::Label;
use lintel_widgets::number_field::NumberField;
use lintel_widgets::ribbon::RibbonIcon;
use lintel_widgets::slider::{Slider, slider_with_field};

use crate::app::{Gallery, Msg};
use crate::view::{caption, section};

/// The sliders' column width in logical pixels.
const COLUMN: f32 = 420.0;

/// What this section remembers.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
	brightness: f64,
	gamma: f64,
	quality: f64,
	shadows: f64,
}

impl Default for State {
	fn default() -> Self {
		State {
			brightness: 20.0,
			gamma: 1.0,
			quality: 80.0,
			shadows: 0.0,
		}
	}
}

/// What happens in this section.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
	/// The brightness changed.
	Brightness(f64),
	/// The gamma changed.
	Gamma(f64),
	/// The quality changed.
	Quality(f64),
	/// The shadow detail changed.
	Shadows(f64),
}

impl State {
	/// Applies `event` to the section's state.
	pub fn update(&mut self, event: Event) -> Task<Msg> {
		match event {
			Event::Brightness(value) => self.brightness = value,
			Event::Gamma(value) => self.gamma = value,
			Event::Quality(value) => self.quality = value,
			Event::Shadows(value) => self.shadows = value,
		}
		Task::none()
	}
}

fn brightness(value: f64) -> Msg {
	Msg::Slider(Event::Brightness(value))
}

impl Gallery {
	pub(in crate::view) fn slider_section(&self) -> Element<Msg> {
		let state = &self.slider;
		let tone = Slider::new(
			t(msg::GALLERY_INPUTS_SLIDER_BRIGHTNESS),
			state.brightness,
			-100.0,
			100.0,
		)
		.step(1.0)
		.detent(0.0)
		.reset_to(0.0)
		.marker(12.0, t(msg::GALLERY_INPUTS_SLIDER_AUTO))
		.label_inline(96.0)
		.on_change(brightness)
		.on_commit(brightness);
		let field = NumberField::new(
			t(msg::GALLERY_INPUTS_SLIDER_BRIGHTNESS_VALUE),
			state.brightness,
		)
		.range(-100.0, 100.0)
		.step(1.0)
		.on_commit(brightness);
		let reset = Button::new(t(msg::GALLERY_INPUTS_SLIDER_RESET))
			.icon_only(RibbonIcon::Reset)
			.on_press(brightness(0.0));
		let brightness_row = slider_with_field(tone, field, Some(reset.into()));

		let gamma = Slider::new(t(msg::GALLERY_INPUTS_SLIDER_GAMMA), state.gamma, 0.5, 3.0)
			.step(0.1)
			.big_step(0.5)
			.reset_to(1.0)
			.ticks(vec![
				(
					0.5,
					Some(t(msg::GALLERY_INPUTS_SLIDER_TICK).arg("value", "0.5")),
				),
				(
					1.0,
					Some(t(msg::GALLERY_INPUTS_SLIDER_TICK).arg("value", "1.0")),
				),
				(
					2.0,
					Some(t(msg::GALLERY_INPUTS_SLIDER_TICK).arg("value", "2.0")),
				),
				(
					3.0,
					Some(t(msg::GALLERY_INPUTS_SLIDER_TICK).arg("value", "3.0")),
				),
			])
			.label_inline(96.0)
			.on_change(|value| Msg::Slider(Event::Gamma(value)))
			.on_commit(|value| Msg::Slider(Event::Gamma(value)));

		let shadows = Slider::new(
			t(msg::GALLERY_INPUTS_SLIDER_SHADOWS),
			state.shadows,
			0.0,
			100.0,
		)
		.reset_to(0.0)
		.label_inline(96.0)
		.on_change(|value| Msg::Slider(Event::Shadows(value)))
		.on_commit(|value| Msg::Slider(Event::Shadows(value)));

		let quality = column([
			Element::from(Label::new(t(msg::GALLERY_INPUTS_SLIDER_QUALITY))),
			Slider::new(
				t(msg::GALLERY_INPUTS_SLIDER_QUALITY),
				state.quality,
				1.0,
				100.0,
			)
			.step(1.0)
			.big_step(10.0)
			.on_change(|value| Msg::Slider(Event::Quality(value)))
			.on_commit(|value| Msg::Slider(Event::Quality(value)))
			.into(),
		]);

		let sliders = column([
			brightness_row.width(Dim::Px(COLUMN)),
			Element::from(gamma).width(Dim::Px(COLUMN)),
			Element::from(shadows).width(Dim::Px(COLUMN)),
			quality.width(Dim::Px(COLUMN)),
		])
		.gap(Space::S4);
		section(
			msg::GALLERY_INPUTS_SLIDER,
			[caption(msg::GALLERY_INPUTS_SLIDER_CAPTION), sliders],
		)
	}
}
