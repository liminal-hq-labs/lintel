// The dialogs page: message dialogs in their own windows, a preview of one, and the file picker.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The dialogs page: a button for each message dialog (each opens a real modal window), a preview
//! of the confirmation drawn in the page, the last answer, and the file picker field.

use lintel_core::element::Element;
use lintel_core::layout::{Dim, Space, row};
use lintel_i18n::{msg, t};
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::dialog::{ACTION, CANCEL, Dialog, DialogAnswer, OK};
use lintel_widgets::file_picker::FilePicker;
use lintel_widgets::label::{Label, LabelTone};

use super::{caption, section, wrapped};
use crate::app::{DialogKind, Gallery, Msg};

fn preview_answer(answer: DialogAnswer) -> Msg {
	Msg::Answered(DialogKind::Confirm, answer)
}

impl Gallery {
	pub(super) fn dialogs_page(&self) -> Vec<Element<Msg>> {
		let buttons = row(DialogKind::ALL.map(|kind| -> Element<Msg> {
			Button::new(t(kind.label()))
				.variant(if kind == DialogKind::Danger {
					ButtonVariant::Danger
				} else {
					ButtonVariant::Secondary
				})
				.on_press(Msg::OpenDialog(kind))
				.into()
		}))
		.gap(Space::S2);
		let answer = wrapped(
			Label::new(match self.answer {
				None => t(msg::GALLERY_DIALOGS_NONE),
				Some(DialogAnswer::Dismissed) => t(msg::GALLERY_DIALOGS_DISMISSED),
				Some(DialogAnswer::Button(OK)) => t(msg::GALLERY_DIALOGS_OK),
				Some(DialogAnswer::Button(CANCEL)) => t(msg::GALLERY_DIALOGS_CANCELLED),
				Some(DialogAnswer::Button(ACTION)) => t(msg::GALLERY_DIALOGS_CONFIRMED),
				Some(DialogAnswer::Button(_)) => t(msg::GALLERY_DIALOGS_OK),
			})
			.tone(LabelTone::Muted),
		);
		let (width, height) = DialogKind::Confirm.spec().window_size();
		vec![
			section(
				msg::GALLERY_DIALOGS_MESSAGES,
				[caption(msg::GALLERY_DIALOGS_NOTE), buttons, answer],
			),
			section(
				msg::GALLERY_DIALOGS_PREVIEW,
				[
					Element::from(Dialog::new(DialogKind::Confirm.spec(), preview_answer))
						.width(Dim::Px(width as f32))
						.height(Dim::Px(height as f32)),
				],
			),
			section(
				msg::GALLERY_DIALOGS_PICKER,
				[
					caption(msg::GALLERY_DIALOGS_PICKER_NOTE),
					Element::from(
						FilePicker::new(t(msg::DIALOGS_FORM_FOLDER), self.path.clone())
							.on_change(Msg::Path)
							.on_browse(Msg::Browse),
					)
					.width(Dim::Px(420.0)),
				],
			),
		]
	}
}
