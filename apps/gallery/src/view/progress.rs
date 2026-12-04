// The progress page: progress bars, the phase list and the log view.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The progress page: a determinate bar the pretend build moves, an indeterminate one on core's
//! frame clock, the bar in each tone, the phase list and the log view that the build streams into.

use lintel_core::element::Element;
use lintel_core::layout::{Dim, Space, column, row};
use lintel_i18n::{msg, t};
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::log_view::LogView;
use lintel_widgets::progress::{Phase, ProgressBar, ProgressTone, Step, StepState, Steps};

use super::{TEXT_WIDTH, caption_in, section};
use crate::app::{Gallery, Msg};

impl Gallery {
	pub(super) fn progress_page(&self) -> Vec<Element<Msg>> {
		let bars = section(
			msg::GALLERY_PROGRESS_BARS,
			[
				caption_in(msg::GALLERY_PROGRESS_DETERMINATE, 340.0),
				ProgressBar::determinate(t(msg::PROGRESS_SAMPLE_BUILD), self.built).into(),
				caption_in(msg::GALLERY_PROGRESS_INDETERMINATE, 340.0),
				ProgressBar::indeterminate(t(msg::PROGRESS_SAMPLE_BUILD))
					.phase(Phase::new(0.5))
					.clocked()
					.into(),
				caption_in(msg::GALLERY_PROGRESS_TONES, 340.0),
				ProgressBar::determinate(t(msg::PROGRESS_SAMPLE_BUILD), 1.0)
					.tone(ProgressTone::Success)
					.into(),
				ProgressBar::determinate(t(msg::PROGRESS_SAMPLE_BUILD), 0.3)
					.tone(ProgressTone::Error)
					.into(),
			],
		);
		let steps = section(
			msg::GALLERY_PROGRESS_STEPS,
			[Steps::new(
				t(msg::PROGRESS_SAMPLE_STEPS),
				[
					Step::new(t(msg::PROGRESS_SAMPLE_FETCH)).state(StepState::Done),
					Step::new(t(msg::PROGRESS_SAMPLE_COMPILE)).state(StepState::Current),
					Step::new(t(msg::PROGRESS_SAMPLE_PACKAGE)),
					Step::new(t(msg::PROGRESS_SAMPLE_VERIFY)).state(StepState::Failed),
				],
			)
			.into()],
		);
		let log = section(
			msg::GALLERY_PROGRESS_LOG,
			[
				row([Button::new(t(msg::GALLERY_PROGRESS_START))
					.variant(ButtonVariant::Primary)
					.on_press(Msg::StartBuild)
					.into()]),
				Element::from(
					LogView::new(t(msg::LOG_SAMPLE_NAME), &self.buffer)
						.on_follow_change(Msg::Follow),
				)
				.height(Dim::Px(240.0))
				.width(Dim::Px(TEXT_WIDTH)),
			],
		);
		vec![
			row([bars.width(Dim::Px(340.0)), steps.width(Dim::Px(230.0))]).gap(Space::S5),
			column([log]).gap(Space::S3),
		]
	}
}
