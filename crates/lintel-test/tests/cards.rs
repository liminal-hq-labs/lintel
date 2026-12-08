// Goldens and layout checks of a wrapping grid of cards with footers.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Six cards with descriptions of one, two and three lines in a wrapping grid: every card in a row is
//! as tall as the tallest, the footer buttons line up along the bottom of each row, and the column
//! count follows the width. Goldens are in `tests/golden/widgets/`.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::geometry::Rect;
use lintel_core::id::WidgetId;
use lintel_core::layout::{Padding, Space, column, row, wrap_grid};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::card::card_footer;
use lintel_widgets::heading::Heading;
use lintel_widgets::label::Label;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Open(usize),
}

/// Descriptions of one, two and three lines at the card width.
const NOTES: [&str; 6] = [
	"A short note.",
	"A longer description that takes a second line in a card.",
	"A long description of what this card opens, which goes on and on until it takes three lines in a card this wide.",
	"One line.",
	"A description that wraps once or twice, depending on the width of the column.",
	"Brief.",
];

/// The card's padding, `space-4`.
const CARD_PADDING: f64 = 16.0;

struct Cards {
	opened: Vec<usize>,
}

impl App for Cards {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		let Msg::Open(n) = message;
		self.opened.push(n);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let cards = NOTES.iter().enumerate().map(|(n, note)| {
			card_footer(
				[
					Heading::card_title(t(msg::FORMS_CARD_TITLE)).into(),
					Label::new(UiText::data((*note).to_string())).into(),
				],
				row([Button::new(t(msg::COMMON_OK))
					.variant(ButtonVariant::Primary)
					.on_press(Msg::Open(n))
					.into()]),
			)
		});
		column([wrap_grid(205.0, cards).gap(Space::S4)]).padding(Padding::all(Space::S4))
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

fn lab(width: f64) -> Harness<Cards> {
	Harness::builder()
		.size(width, 640.0)
		.build(Cards { opened: Vec::new() })
}

fn card_rects(ui: &mut Harness<Cards>) -> Vec<Rect> {
	let grid = WidgetId::ROOT.child(0);
	(0..NOTES.len())
		.map(|n| {
			ui.runtime()
				.rect_of(grid.child(n))
				.expect("a card has a box")
		})
		.collect()
}

fn button_rects(ui: &mut Harness<Cards>) -> Vec<Rect> {
	let order = ui.runtime().focus_order();
	order
		.into_iter()
		.map(|id| ui.runtime().rect_of(id).expect("a button has a box"))
		.collect()
}

/// Asserts equal card heights and footer lines in each row, and returns the column count.
fn assert_level(ui: &mut Harness<Cards>) -> usize {
	let cards = card_rects(ui);
	let buttons = button_rects(ui);
	let columns = cards
		.iter()
		.take_while(|rect| (rect.y0 - cards[0].y0).abs() < 0.5)
		.count();
	for (n, rect) in cards.iter().enumerate() {
		let first = n - n % columns;
		assert!(
			(rect.height() - cards[first].height()).abs() < 0.5,
			"card {n} is as tall as card {first}: {cards:?}"
		);
		assert!(
			(buttons[n].y1 - buttons[first].y1).abs() < 0.5,
			"button {n} lines up with button {first}: {buttons:?}"
		);
		assert!(
			(rect.y1 - CARD_PADDING - buttons[n].y1).abs() < 0.5,
			"the footer is at the bottom of card {n}"
		);
	}
	columns
}

#[test]
fn cards_wrap_into_level_rows_with_footers_on_one_line() {
	let mut ui = lab(900.0);
	assert_eq!(assert_level(&mut ui), 4);
	ui.assert_png("widgets/card-grid", 1.0)
		.assert_png("widgets/card-grid", 2.0)
		.assert_a11y("widgets/card-grid");
	let mut narrow = lab(500.0);
	assert_eq!(assert_level(&mut narrow), 2);
	narrow.assert_png("widgets/card-grid-narrow", 1.0);
}

#[test]
fn a_footer_button_still_works() {
	let mut ui = lab(900.0);
	let order = ui.runtime().focus_order();
	assert_eq!(order.len(), NOTES.len());
	let rect = ui.runtime().rect_of(order[2]).expect("a box");
	ui.click((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0);
	assert_eq!(ui.app().opened, vec![2]);
}
