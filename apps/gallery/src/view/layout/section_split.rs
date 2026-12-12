// The sections and split panes section of the layout page.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The sections and split panes section of the layout page: a settings-like column of three
//! collapsible sections (one closed with a summary and a trailing switch) beside a placeholder
//! pane, with a draggable divider between them and a hint that wraps inside the column.
//!
//! The section owns what the widgets leave to the app: which sections are open, the column's
//! width, whether it is hidden, and the switch.

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Padding, Space, column};
use lintel_core::task::Task;
use lintel_i18n::{msg, t};
use lintel_widgets::card::card;
use lintel_widgets::label::{Label, LabelTone};
use lintel_widgets::section::section;
use lintel_widgets::split::split;
use lintel_widgets::switch::Switch;

use crate::app::{Gallery, Msg};
use crate::view::{TEXT_WIDTH, caption, section as page_section};

/// The split's height in logical pixels.
const HEIGHT: f32 = 300.0;

/// The settings column's width when the page opens, and what a double click on the divider
/// restores.
const DEFAULT_WIDTH: f32 = 240.0;

/// How the column's width is held: never narrower than this, never wider than that, and the
/// preview keeps at least `MIN_PREVIEW`.
const LIMITS: (f32, f32, f32) = (180.0, 360.0, 160.0);

/// What this section remembers.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
	/// Whether each of the three sections is open.
	open: [bool; 3],
	/// The settings column's width.
	width: f32,
	/// Whether the settings column is hidden.
	hidden: bool,
	/// The "Show in preview" switch.
	preview: bool,
}

impl Default for State {
	fn default() -> Self {
		State {
			open: [true, false, false],
			width: DEFAULT_WIDTH,
			hidden: false,
			preview: true,
		}
	}
}

/// What happens in this section.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
	/// A section was asked to open or close.
	Toggle(usize, bool),
	/// The divider was moved to a width.
	Resize(f32),
	/// The settings column was asked to hide or return.
	Hide(bool),
	/// The "Show in preview" switch changed.
	Preview(bool),
}

impl State {
	/// Applies `event` to the section's state.
	pub fn update(&mut self, event: Event) -> Task<Msg> {
		match event {
			Event::Toggle(index, open) => self.open[index] = open,
			Event::Resize(width) => self.width = width,
			Event::Hide(hidden) => self.hidden = hidden,
			Event::Preview(on) => self.preview = on,
		}
		Task::none()
	}
}

fn hint(text: lintel_i18n::Msg) -> Element<Msg> {
	Element::from(
		Label::new(t(text))
			.style("ui-sm")
			.tone(LabelTone::Muted)
			.wrap(true),
	)
}

impl Gallery {
	pub(in crate::view) fn section_split_section(&self) -> Element<Msg> {
		let state = &self.section_split;
		let toggle = |index: usize| move |open| Msg::SectionSplit(Event::Toggle(index, open));
		let mode = section(
			t(msg::GALLERY_LAYOUT_SECTION_SPLIT_MODE),
			state.open[0],
			toggle(0),
			hint(msg::GALLERY_LAYOUT_SECTION_SPLIT_MODE_HINT),
		);
		let resolution = section(
			t(msg::GALLERY_LAYOUT_SECTION_SPLIT_RESOLUTION),
			state.open[1],
			toggle(1),
			hint(msg::GALLERY_LAYOUT_SECTION_SPLIT_RESOLUTION_HINT),
		)
		.summary(t(msg::GALLERY_LAYOUT_SECTION_SPLIT_RESOLUTION_SUMMARY))
		.trailing(
			Switch::new(
				t(msg::GALLERY_LAYOUT_SECTION_SPLIT_PREVIEW_SWITCH),
				state.preview,
			)
			.on_change(|on| Msg::SectionSplit(Event::Preview(on)))
			.into(),
		);
		let adjustments = section(
			t(msg::GALLERY_LAYOUT_SECTION_SPLIT_ADJUSTMENTS),
			state.open[2],
			toggle(2),
			hint(msg::GALLERY_LAYOUT_SECTION_SPLIT_ADJUSTMENTS_HINT),
		)
		.summary(t(msg::GALLERY_LAYOUT_SECTION_SPLIT_ADJUSTMENTS_SUMMARY));
		let settings = column([mode.into(), resolution.into(), adjustments.into()])
			.gap(Space::S1)
			.padding(Padding {
				end: Space::S1,
				..Padding::default()
			});
		let preview = card([
			Element::from(Label::new(t(msg::GALLERY_LAYOUT_SECTION_SPLIT_PREVIEW)).style("ui-sm")),
			hint(msg::GALLERY_LAYOUT_SECTION_SPLIT_COLLAPSE_HINT),
		])
		.align_self(Align::Stretch);
		let divided = split(
			t(msg::GALLERY_LAYOUT_SECTION_SPLIT_DIVIDER),
			settings,
			preview,
			state.width,
			|width| Msg::SectionSplit(Event::Resize(width)),
		)
		.limits(LIMITS.0, LIMITS.1, LIMITS.2)
		.default_position(DEFAULT_WIDTH)
		.collapsed(state.hidden)
		.on_collapse(|hidden| Msg::SectionSplit(Event::Hide(hidden)));
		page_section(
			msg::GALLERY_LAYOUT_SECTION_SPLIT,
			[
				caption(msg::GALLERY_LAYOUT_SECTION_SPLIT_CAPTION),
				Element::from(divided)
					.width(Dim::Px(TEXT_WIDTH))
					.height(Dim::Px(HEIGHT)),
			],
		)
	}
}
