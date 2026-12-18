// The tasks page: a keyed blocking job with a Cancel button.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The tasks page: a progress bar a background job moves, a Start button that starts it or replaces
//! it, and a Cancel button that stops it. The job is a keyed blocking task (see
//! [`jobs`](crate::jobs)).

use lintel_core::element::Element;
use lintel_core::layout::{Dim, row};
use lintel_i18n::{msg, t, tn};
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::label::{Label, LabelTone};
use lintel_widgets::progress::ProgressBar;

use super::{caption_in, section};
use crate::app::{Gallery, Msg};
use crate::jobs::Phase;

impl Gallery {
	pub(super) fn tasks_page(&self) -> Vec<Element<Msg>> {
		let job = &self.job;
		let status = match job.phase {
			Phase::Idle => t(msg::GALLERY_TASKS_STATUS_IDLE),
			Phase::Running => t(msg::GALLERY_TASKS_STATUS_RUNNING)
				.arg("percent", (job.fraction * 100.0).round() as u32),
			Phase::Done => t(msg::GALLERY_TASKS_STATUS_DONE),
			Phase::Cancelled => t(msg::GALLERY_TASKS_STATUS_CANCELLED),
		};
		let cancel = Button::new(t(msg::GALLERY_TASKS_CANCEL));
		let cancel = if job.phase == Phase::Running {
			cancel.on_press(Msg::CancelJob)
		} else {
			cancel
		};
		vec![section(
			msg::GALLERY_TASKS_JOB,
			[
				caption_in(msg::GALLERY_TASKS_CAPTION, 480.0),
				Element::from(ProgressBar::determinate(
					t(msg::GALLERY_TASKS_BAR),
					job.fraction,
				))
				.width(Dim::Px(340.0)),
				Label::new(status).into(),
				row([
					Button::new(t(msg::GALLERY_TASKS_START))
						.variant(ButtonVariant::Primary)
						.on_press(Msg::StartJob)
						.into(),
					cancel.into(),
				])
				.gap(lintel_core::layout::Space::S2),
				Label::new(tn(msg::GALLERY_TASKS_RUNS, job.runs))
					.tone(LabelTone::Muted)
					.into(),
			],
		)]
	}
}
