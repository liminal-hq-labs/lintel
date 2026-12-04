// The toasts page: a button for each tone.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The toasts page: a button for each tone that pushes a toast. Information, success and warning
//! go by themselves; an error stays until dismissed. The toasts float over the whole window.

use lintel_core::element::Element;
use lintel_core::layout::{Space, row};
use lintel_i18n::{Msg as Text, msg, t};
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::toast::ToastTone;

use super::{caption, section};
use crate::app::{Gallery, Msg};

impl Gallery {
	pub(super) fn toasts_page(&self) -> Vec<Element<Msg>> {
		let button = |label: Text, variant: ButtonVariant, tone: ToastTone| -> Element<Msg> {
			Button::new(t(label))
				.variant(variant)
				.on_press(Msg::Notify(tone))
				.into()
		};
		vec![section(
			msg::GALLERY_TOASTS_TONES,
			[
				caption(msg::GALLERY_TOASTS_NOTE),
				row([
					button(
						msg::GALLERY_TOASTS_INFO,
						ButtonVariant::Secondary,
						ToastTone::Info,
					),
					button(
						msg::GALLERY_TOASTS_SUCCESS,
						ButtonVariant::Secondary,
						ToastTone::Success,
					),
					button(
						msg::GALLERY_TOASTS_WARNING,
						ButtonVariant::Secondary,
						ToastTone::Warning,
					),
					button(
						msg::GALLERY_TOASTS_ERROR,
						ButtonVariant::Danger,
						ToastTone::Error,
					),
				])
				.gap(Space::S2),
			],
		)]
	}
}
