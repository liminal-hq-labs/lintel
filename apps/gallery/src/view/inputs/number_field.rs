// The number field section of the inputs page.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The number field section of the inputs page: a resolution in dots per inch, a width in
//! millimetres with one decimal and a hint, a height that is in error until it reaches its
//! minimum, and a disabled field.
//!
//! The section owns its numbers. The field is controlled, so every number it commits is stored
//! here and the next view shows it.

use lintel_core::element::Element;
use lintel_core::layout::{Dim, Space, column};
use lintel_core::task::Task;
use lintel_i18n::{msg, t};
use lintel_widgets::number_field::NumberField;

use crate::app::{Gallery, Msg};
use crate::view::{caption, section};

/// The fields' width in logical pixels.
const FIELD: f32 = 240.0;

/// The shortest height the page allows, in millimetres.
const MIN_HEIGHT: f64 = 10.0;

/// What this section remembers.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
	dpi: f64,
	width: f64,
	height: f64,
}

impl Default for State {
	fn default() -> Self {
		State {
			dpi: 300.0,
			width: 210.0,
			height: 5.0,
		}
	}
}

/// What happens in this section.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
	/// The resolution was committed.
	Resolution(f64),
	/// The width was committed.
	Width(f64),
	/// The height was committed.
	Height(f64),
}

impl State {
	/// Applies `event` to the section's state.
	pub fn update(&mut self, event: Event) -> Task<Msg> {
		match event {
			Event::Resolution(value) => self.dpi = value,
			Event::Width(value) => self.width = value,
			Event::Height(value) => self.height = value,
		}
		Task::none()
	}
}

impl Gallery {
	pub(in crate::view) fn number_field_section(&self) -> Element<Msg> {
		let state = &self.number_field;
		let resolution =
			NumberField::new(t(msg::GALLERY_INPUTS_NUMBER_FIELD_RESOLUTION), state.dpi)
				.range(50.0, 1200.0)
				.step(50.0)
				.unit(t(msg::GALLERY_INPUTS_NUMBER_FIELD_DPI))
				.on_commit(|value| Msg::NumberField(Event::Resolution(value)));
		let width = NumberField::new(t(msg::GALLERY_INPUTS_NUMBER_FIELD_WIDTH), state.width)
			.range(1.0, 297.0)
			.step(0.5)
			.decimals(1)
			.unit(t(msg::GALLERY_INPUTS_NUMBER_FIELD_MM))
			.hint(t(msg::GALLERY_INPUTS_NUMBER_FIELD_WIDTH_HINT))
			.on_commit(|value| Msg::NumberField(Event::Width(value)));
		let mut height = NumberField::new(t(msg::GALLERY_INPUTS_NUMBER_FIELD_HEIGHT), state.height)
			.range(0.0, 420.0)
			.step(0.5)
			.decimals(1)
			.unit(t(msg::GALLERY_INPUTS_NUMBER_FIELD_MM))
			.on_commit(|value| Msg::NumberField(Event::Height(value)));
		if state.height < MIN_HEIGHT {
			height = height.error(t(msg::GALLERY_INPUTS_NUMBER_FIELD_HEIGHT_ERROR));
		}
		let depth = NumberField::new(t(msg::GALLERY_INPUTS_NUMBER_FIELD_DEPTH), 24.0)
			.unit(t(msg::GALLERY_INPUTS_NUMBER_FIELD_BIT));
		let fields = column([
			Element::from(resolution).width(Dim::Px(FIELD)),
			Element::from(width).width(Dim::Px(FIELD)),
			Element::from(height).width(Dim::Px(FIELD)),
			Element::from(depth).width(Dim::Px(FIELD)).disabled(true),
		])
		.gap(Space::S3);
		section(
			msg::GALLERY_INPUTS_NUMBER_FIELD,
			[caption(msg::GALLERY_INPUTS_NUMBER_FIELD_CAPTION), fields],
		)
	}
}
