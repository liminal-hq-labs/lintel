// The forms page: buttons, fields, choices and badges, each in its states.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The forms page: every form control at rest, disabled and invalid, with the first of each live.

use lintel_core::element::Element;
use lintel_core::layout::{Dim, Space, column, row};
use lintel_i18n::{msg, t};
use lintel_widgets::badge::{Badge, BadgeTone};
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::card::card;
use lintel_widgets::checkbox::{CheckState, Checkbox};
use lintel_widgets::dropdown::{Dropdown, DropdownOption};
use lintel_widgets::heading::Heading;
use lintel_widgets::label::Label;
use lintel_widgets::radio::{RadioGroup, RadioOption};
use lintel_widgets::separator::Separator;
use lintel_widgets::switch::Switch;
use lintel_widgets::text_field::TextField;

use super::{caption_in, section};
use crate::app::{Gallery, Msg};

const FIELD: f32 = 260.0;

/// The width of each of the two columns.
const COLUMN: f32 = 290.0;

/// A caption for one of the two columns.
fn caption(message: lintel_i18n::Msg) -> Element<Msg> {
	caption_in(message, 280.0)
}

impl Gallery {
	fn button(variant: ButtonVariant, invalid: bool) -> Element<Msg> {
		Button::new(match variant {
			ButtonVariant::Primary => t(msg::FORMS_CONTINUE),
			ButtonVariant::Secondary => t(msg::FORMS_SAVE),
			ButtonVariant::Danger => t(msg::FORMS_DELETE),
			ButtonVariant::Ghost => t(msg::FORMS_SKIP),
		})
		.variant(variant)
		.invalid(invalid)
		.on_press(Msg::Noop)
		.into()
	}

	fn button_row(disabled: bool) -> Element<Msg> {
		// Two by two, so the longer pseudo-locale's labels still fit the column.
		column([
			row([
				Gallery::button(ButtonVariant::Primary, false),
				Gallery::button(ButtonVariant::Secondary, false),
			])
			.gap(Space::S2),
			row([
				Gallery::button(ButtonVariant::Danger, false),
				Gallery::button(ButtonVariant::Ghost, false),
			])
			.gap(Space::S2),
		])
		.gap(Space::S2)
		.disabled(disabled)
	}

	fn dropdown(&self, live: bool, invalid: bool) -> Element<Msg> {
		let options = [
			DropdownOption::new(t(msg::FORMS_COUNTRY_CANADA)),
			DropdownOption::new(t(msg::FORMS_COUNTRY_IRELAND)),
			DropdownOption::new(t(msg::FORMS_COUNTRY_JAPAN)),
			DropdownOption::new(t(msg::FORMS_COUNTRY_NORWAY)).disabled(true),
		];
		let mut dropdown = Dropdown::new(t(msg::FORMS_COUNTRY), options)
			.placeholder(t(msg::FORMS_COUNTRY_PLACEHOLDER))
			.invalid(invalid);
		if live {
			dropdown = dropdown
				.selected(self.dropdown_pick)
				.open(self.dropdown_open)
				.on_open_change(Msg::DropdownOpen)
				.on_select(Msg::DropdownPick);
		}
		Element::from(dropdown).width(Dim::Px(FIELD))
	}

	fn field(label: lintel_i18n::UiText, value: &str, invalid: bool) -> Element<Msg> {
		let mut field = TextField::new(label, value.to_string())
			.placeholder(t(msg::FORMS_NAME_PLACEHOLDER))
			.invalid(invalid)
			.on_change(Msg::Name);
		if invalid {
			field = field.description(t(msg::FORMS_EMAIL_HINT));
		}
		Element::from(field).width(Dim::Px(FIELD))
	}

	pub(super) fn forms_page(&self) -> Vec<Element<Msg>> {
		let buttons = section(
			msg::GALLERY_FORMS_BUTTONS,
			[
				caption(msg::GALLERY_STATE_REST),
				Gallery::button_row(false),
				caption(msg::GALLERY_STATE_DISABLED),
				Gallery::button_row(true),
				caption(msg::GALLERY_STATE_INVALID),
				row([Gallery::button(ButtonVariant::Secondary, true)]),
			],
		);
		let fields = section(
			msg::GALLERY_FORMS_FIELDS,
			[
				caption(msg::GALLERY_STATE_REST),
				Gallery::field(t(msg::FORMS_NAME), &self.name, false),
				caption(msg::GALLERY_STATE_FILLED),
				Gallery::field(t(msg::FORMS_NAME), "Ada Lovelace", false),
				caption(msg::GALLERY_STATE_INVALID),
				Gallery::field(t(msg::FORMS_EMAIL), "ada@", true),
				caption(msg::GALLERY_STATE_DISABLED),
				Gallery::field(t(msg::FORMS_NAME), "Ada Lovelace", false).disabled(true),
			],
		);
		let choices = section(
			msg::GALLERY_FORMS_CHOICES,
			[
				caption(msg::GALLERY_STATE_REST),
				Checkbox::new(t(msg::FORMS_UPDATES), self.checked)
					.on_change(Msg::Check)
					.into(),
				Checkbox::new(t(msg::FORMS_UPDATES), CheckState::Unchecked)
					.on_change(|_| Msg::Noop)
					.into(),
				Checkbox::new(t(msg::FORMS_UPDATES), CheckState::Mixed)
					.on_change(|_| Msg::Noop)
					.into(),
				caption(msg::GALLERY_STATE_INVALID),
				Checkbox::new(t(msg::FORMS_UPDATES), CheckState::Unchecked)
					.invalid(true)
					.on_change(|_| Msg::Noop)
					.into(),
				caption(msg::GALLERY_STATE_DISABLED),
				Element::from(
					Checkbox::new(t(msg::FORMS_UPDATES), CheckState::Checked)
						.on_change(|_| Msg::Noop),
				)
				.disabled(true),
				Switch::new(t(msg::FORMS_DARK), self.on)
					.on_change(Msg::Switch)
					.into(),
				Switch::new(t(msg::FORMS_DARK), false)
					.on_change(|_| Msg::Noop)
					.into(),
				Element::from(Switch::new(t(msg::FORMS_DARK), true).on_change(|_| Msg::Noop))
					.disabled(true),
				RadioGroup::new(
					t(msg::FORMS_SIZE),
					[
						RadioOption::new(t(msg::FORMS_SIZE_SMALL)),
						RadioOption::new(t(msg::FORMS_SIZE_MEDIUM)),
						RadioOption::new(t(msg::FORMS_SIZE_LARGE)).disabled(true),
					],
				)
				.selected(self.radio)
				.on_select(Msg::Radio)
				.into(),
			],
		);
		let dropdowns = section(
			msg::GALLERY_FORMS_DROPDOWNS,
			[
				caption(msg::GALLERY_STATE_REST),
				self.dropdown(true, false),
				caption(msg::GALLERY_STATE_INVALID),
				self.dropdown(false, true),
				caption(msg::GALLERY_STATE_DISABLED),
				self.dropdown(false, false).disabled(true),
			],
		);
		let badges = row([
			Badge::new(t(msg::FORMS_BADGE_NEW)).into(),
			Badge::new(t(msg::FORMS_BADGE_READY))
				.tone(BadgeTone::Success)
				.into(),
			Badge::new(t(msg::FORMS_BADGE_CHECK))
				.tone(BadgeTone::Warning)
				.into(),
			Badge::new(t(msg::FORMS_BADGE_FAILED))
				.tone(BadgeTone::Error)
				.into(),
			Badge::new(t(msg::FORMS_BADGE_NOTE))
				.tone(BadgeTone::Info)
				.into(),
		])
		.gap(Space::S2);
		let cards = section(
			msg::GALLERY_FORMS_CARDS,
			[
				badges,
				card([
					Heading::card_title(t(msg::FORMS_CARD_TITLE)).into(),
					Element::from(Label::new(t(msg::FORMS_CARD_BODY))).width(Dim::Px(520.0)),
					Separator::horizontal().into(),
					Heading::subsection(t(msg::FORMS_SUBSECTION)).into(),
				]),
			],
		);
		vec![
			row([
				column([buttons, fields])
					.gap(Space::S4)
					.width(Dim::Px(COLUMN)),
				column([choices, dropdowns])
					.gap(Space::S4)
					.width(Dim::Px(COLUMN)),
			])
			.gap(Space::S5),
			cards,
		]
	}
}
