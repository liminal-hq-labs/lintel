// The scrolling in two directions section of the layout page.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The scrolling in two directions section of the layout page: a strip of cards in a view that
//! scrolls sideways, then the same cards on a board that scrolls both ways. Each card has a button,
//! so Tab walks into the part that is out of view and the view follows it.
//!
//! The scroll offsets live in core, and a button has nothing for the section to remember, so the
//! state is empty.

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, column, row};
use lintel_core::task::Task;
use lintel_i18n::{msg, t};
use lintel_widgets::button::Button;
use lintel_widgets::card::card;
use lintel_widgets::label::{Label, LabelTone};
use lintel_widgets::scroll::{ScrollAxis, scroll_view_axis};

use crate::app::{Gallery, Msg};
use crate::view::{TEXT_WIDTH, caption, section};

/// Cards in a row of the strip and the board.
const CARDS: usize = 8;

/// Rows of cards on the board.
const BOARD_ROWS: usize = 3;

/// A card's width.
const CARD_WIDTH: f32 = 168.0;

/// The strip's height: a card and the 16 px the sideways bar keeps under it.
const STRIP_HEIGHT: f32 = 172.0;

/// The board's height: a card and a half, so the bar and the next row both show.
const BOARD_HEIGHT: f32 = 232.0;

/// What this section remembers: nothing, as the offsets are core's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State;

/// What happens in this section.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
	/// A card's button was pressed. The gallery has no scan to open, so nothing changes.
	Open(usize),
}

impl State {
	/// Applies `event` to the section's state.
	pub fn update(&mut self, event: Event) -> Task<Msg> {
		match event {
			Event::Open(_) => {}
		}
		Task::none()
	}
}

/// The card for scan `number`.
fn scan(number: usize) -> Element<Msg> {
	card([
		Element::from(
			Label::new(t(msg::GALLERY_LAYOUT_SCROLL_CARD).arg("number", number)).style("ui-sm"),
		),
		Element::from(
			Label::new(t(msg::GALLERY_LAYOUT_SCROLL_CARD_HINT))
				.style("ui-sm")
				.tone(LabelTone::Muted),
		),
		Button::new(t(msg::GALLERY_LAYOUT_SCROLL_OPEN))
			.on_press(Msg::Scroll(Event::Open(number)))
			.into(),
	])
	.width(Dim::Px(CARD_WIDTH))
}

impl Gallery {
	pub(in crate::view) fn scroll_section(&self) -> Element<Msg> {
		let strip = scroll_view_axis(
			t(msg::GALLERY_LAYOUT_SCROLL_STRIP),
			ScrollAxis::Horizontal,
			row((1..=CARDS).map(scan)).gap(Space::S3),
		)
		.width(Dim::Px(TEXT_WIDTH))
		.height(Dim::Px(STRIP_HEIGHT));
		let board = scroll_view_axis(
			t(msg::GALLERY_LAYOUT_SCROLL_BOARD),
			ScrollAxis::Both,
			column((0..BOARD_ROWS).map(|line| {
				row((1..=CARDS).map(|number| scan(line * CARDS + number)))
					.gap(Space::S3)
					.align(Align::Start)
			}))
			.gap(Space::S3),
		)
		.width(Dim::Px(TEXT_WIDTH))
		.height(Dim::Px(BOARD_HEIGHT));
		let content = [
			caption(msg::GALLERY_LAYOUT_SCROLL_CAPTION),
			strip,
			caption(msg::GALLERY_LAYOUT_SCROLL_BOARD_CAPTION),
			board,
		];
		section(msg::GALLERY_LAYOUT_SCROLL, content)
	}
}
