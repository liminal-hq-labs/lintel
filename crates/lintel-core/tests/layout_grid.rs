// Tests of the wrapping grid: column count by width, and level rows of cards with pinned footers.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A `wrap_grid` of cards with descriptions of different lengths: as many columns as fit, each row as
//! tall as its tallest card, and a footer button on the same line in every card of a row.

mod common;

use common::{Msg, runtime};
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::geometry::{Rect, Size};
use lintel_core::id::WidgetId;
use lintel_core::layout::{Align, Dim, Padding, Space, column, stack, wrap_grid};
use lintel_core::reference::Button;
use lintel_core::runtime::Runtime;
use lintel_core::widget::Widget;
use lintel_i18n::{msg, t};

/// A box of a size: the text of a description.
struct Text;
impl Widget<Msg> for Text {}

/// A card the way `lintel-widgets` builds one: a surface under a column of a growing body and a
/// footer, so the footer sits at the bottom whatever the body's height.
fn card(lines: u32) -> Element<Msg> {
	let body = column([Element::new(Text)
		.height(Dim::Px(18.0 * lines as f32))
		.width(Dim::Px(40.0))])
	.grow(1.0);
	let footer = Button::new(t(msg::COMMON_OK)).on_press(Msg::Pressed("go"));
	stack([
		Element::new(Text),
		column([body, footer.into()])
			.padding(Padding::all(Space::S4))
			.gap(Space::S3),
	])
}

fn cards() -> Runtime<impl App<Msg = Msg>> {
	runtime(|_| {
		column([wrap_grid(205.0, [1, 3, 2, 1, 3, 1].map(card)).gap(Space::S4)])
			.padding(Padding::all(Space::S4))
			.align(Align::Stretch)
	})
}

fn card_rects(app: &mut Runtime<impl App<Msg = Msg>>) -> Vec<Rect> {
	// The root column's only child is the grid, whose children are the cards.
	let grid = WidgetId::ROOT.child(0);
	(0..6)
		.map(|n| app.rect_of(grid.child(n)).expect("a card has a box"))
		.collect()
}

fn button_rects(app: &mut Runtime<impl App<Msg = Msg>>) -> Vec<Rect> {
	app.focus_order()
		.into_iter()
		.map(|id| app.rect_of(id).expect("a button has a box"))
		.collect()
}

/// The cards grouped by row (the same top edge).
fn rows(rects: &[Rect]) -> Vec<Vec<usize>> {
	let mut rows: Vec<Vec<usize>> = Vec::new();
	for (n, rect) in rects.iter().enumerate() {
		match rows.last_mut() {
			Some(row) if (rects[row[0]].y0 - rect.y0).abs() < 0.5 => row.push(n),
			_ => rows.push(vec![n]),
		}
	}
	rows
}

fn assert_level(app: &mut Runtime<impl App<Msg = Msg>>, width: f64, columns: usize) {
	let cards = card_rects(app);
	let buttons = button_rects(app);
	let rows = rows(&cards);
	assert_eq!(rows[0].len(), columns, "columns: {cards:?}");
	assert_eq!(rows.len(), 6_usize.div_ceil(columns));
	for row in &rows {
		for n in row {
			assert!(
				(cards[*n].height() - cards[row[0]].height()).abs() < 0.5,
				"card {n} is as tall as the first of its row: {cards:?}"
			);
			assert!(
				(buttons[*n].y1 - buttons[row[0]].y1).abs() < 0.5,
				"button {n} is on the first button's line: {buttons:?}"
			);
			let pad = 16.0;
			assert!(
				(cards[*n].y1 - pad - buttons[*n].y1).abs() < 0.5,
				"the button sits at the bottom of card {n}"
			);
		}
	}
	// The cards fill the width between the padding, whatever the column count.
	let right = cards.iter().map(|rect| rect.x1).fold(0.0, f64::max);
	assert!((right - (width - 16.0)).abs() < 0.5, "{right}");
}

fn at_width(width: f64) -> Runtime<impl App<Msg = Msg>> {
	let mut app = cards();
	app.set_viewport(Size::new(width, 700.0), 1.0);
	app
}

#[test]
fn a_wide_container_wraps_to_four_columns_with_level_rows() {
	let mut app = at_width(900.0);
	assert_level(&mut app, 900.0, 4);
}

#[test]
fn a_narrow_container_wraps_to_two_columns_with_level_rows() {
	let mut app = at_width(500.0);
	assert_level(&mut app, 500.0, 2);
}

#[test]
fn the_column_count_follows_the_width() {
	let mut app = at_width(900.0);
	assert_eq!(rows(&card_rects(&mut app))[0].len(), 4);
	app.set_viewport(Size::new(500.0, 700.0), 1.0);
	assert_eq!(rows(&card_rects(&mut app))[0].len(), 2);
	app.set_viewport(Size::new(900.0, 700.0), 1.0);
	assert_eq!(rows(&card_rects(&mut app))[0].len(), 4);
}

#[test]
fn a_row_that_starts_its_items_leaves_the_cards_uneven() {
	let mut app = runtime(|_| {
		column([wrap_grid(205.0, [1, 3].map(card))
			.align(Align::Start)
			.gap(Space::S4)])
	});
	app.set_viewport(Size::new(500.0, 700.0), 1.0);
	let grid = WidgetId::ROOT.child(0);
	let (a, b) = (
		app.rect_of(grid.child(0)).expect("a box"),
		app.rect_of(grid.child(1)).expect("a box"),
	);
	assert!(b.height() - a.height() > 20.0, "{a:?} {b:?}");
}
