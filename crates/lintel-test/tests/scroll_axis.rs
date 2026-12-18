// Two-axis scrolling: the wheel, keys, thumbs, keeping the focus in view, start side and goldens.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The scroll view along each axis: a strip of tiles in a horizontal view, a grid of them in a
//! two-way view, and the plain vertical view beside them. Covers the wheel with and without Shift
//! and a sideways delta, the keys, dragging each thumb, keeping a focused child in view on both
//! axes, the start side in right to left, the scroll values in the accessibility tree and the
//! goldens in `tests/golden/widgets/`. A last test times a wheel step over a strip of 200 tiles;
//! run it in release with `make scroll-axis-budget`.

use std::time::Instant;

use accesskit::{Node, Role};
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Event, Key, Modifiers};
use lintel_core::geometry::{Point, Rect};
use lintel_core::layout::{Align, Dim, Padding, Space, column, row};
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_test::Harness;
use lintel_widgets::button::Button;
use lintel_widgets::label::Label;
use lintel_widgets::scroll::{ScrollAxis, scroll_view, scroll_view_axis};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Pick(usize),
}

fn text(words: &str) -> UiText {
	UiText::data(words.to_string())
}

const TILE: f32 = 100.0;
const VIEW_W: f32 = 320.0;
const VIEW_H: f32 = 120.0;

/// A view of tiles: one row of `columns`, or `rows` of them when the view scrolls both ways.
struct Lab {
	axis: ScrollAxis,
	columns: usize,
	rows: usize,
	/// The view sits in a page that scrolls up and down.
	page: bool,
	picked: Vec<usize>,
}

impl Lab {
	fn new(axis: ScrollAxis) -> Lab {
		Lab {
			axis,
			columns: 10,
			rows: if axis == ScrollAxis::Both { 6 } else { 1 },
			page: false,
			picked: Vec::new(),
		}
	}

	fn tile(&self, row: usize, column: usize) -> Element<Msg> {
		let name = if self.rows > 1 {
			format!("Tile {row}-{column}")
		} else {
			format!("Tile {column}")
		};
		Button::new(text(&name))
			.on_press(Msg::Pick(row * 100 + column))
			.into()
	}
}

impl App for Lab {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		let Msg::Pick(at) = message;
		self.picked.push(at);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let strips = (1..=self.rows).map(|r| {
			row((1..=self.columns).map(|c| self.tile(r, c).width(Dim::Px(TILE)))).gap(Space::S2)
		});
		let content = column(strips).gap(Space::S2);
		let view = scroll_view_axis(text("Strip"), self.axis, content).width(Dim::Px(VIEW_W));
		let view = match self.axis {
			ScrollAxis::Horizontal => view.height(Dim::Px(64.0)),
			_ => view.height(Dim::Px(VIEW_H)),
		};
		let body = column([
			Element::from(Label::new(text("Above"))),
			view,
			Element::from(Label::new(text("Below"))),
		])
		.padding(Padding::all(Space::S2))
		.gap(Space::S2)
		.align(Align::Start);
		if self.page {
			// Tall enough that the page scrolls whatever the view is.
			scroll_view(
				text("Page"),
				column([
					body,
					Element::from(Label::new(text("Footer"))).height(Dim::Px(400.0)),
				]),
			)
		} else {
			body
		}
	}

	fn title(&self) -> UiText {
		text("Scrolling")
	}
}

fn lab_with(lab: Lab, locale: &str) -> Harness<Lab> {
	Harness::builder()
		.size(360.0, 240.0)
		.locale(locale)
		.build(lab)
}

fn lab_in(axis: ScrollAxis, locale: &str) -> Harness<Lab> {
	lab_with(Lab::new(axis), locale)
}

fn lab(axis: ScrollAxis) -> Harness<Lab> {
	lab_in(axis, "en-CA")
}

fn view(ui: &mut Harness<Lab>) -> Rect {
	ui.rect_named("Strip")
}

fn tile(ui: &mut Harness<Lab>, name: &str) -> Rect {
	ui.rect_named(name)
}

/// The wheel with Shift held.
fn shift_wheel(ui: &mut Harness<Lab>, x: f64, y: f64, dx: f64, dy: f64) {
	ui.event(Event::ModifiersChanged(Modifiers::SHIFT));
	ui.wheel(x, y, dx, dy);
	ui.event(Event::ModifiersChanged(Modifiers::NONE));
}

fn near(a: f64, b: f64) -> bool {
	(a - b).abs() < 0.01
}

fn node_named(ui: &mut Harness<Lab>, name: &str) -> Node {
	ui.runtime()
		.accessibility()
		.nodes
		.into_iter()
		.find(|(_, node)| node.role() == Role::ScrollView && node.label() == Some(name))
		.map(|(_, node)| node)
		.expect("the scroll view's node")
}

// --- The wheel ------------------------------------------------------------------------------

#[test]
fn a_horizontal_view_starts_at_the_start_edge_and_a_sideways_delta_scrolls_it() {
	let mut ui = lab(ScrollAxis::Horizontal);
	let at = view(&mut ui);
	assert!(
		near(tile(&mut ui, "Tile 1").x0, at.x0),
		"starts at the left"
	);
	ui.wheel(at.x0 + 50.0, at.y0 + 20.0, 60.0, 0.0);
	assert!(
		near(tile(&mut ui, "Tile 1").x0, at.x0 - 60.0),
		"moved by 60"
	);
	ui.wheel(at.x0 + 50.0, at.y0 + 20.0, -25.0, 0.0);
	assert!(near(tile(&mut ui, "Tile 1").x0, at.x0 - 35.0), "and back");
}

#[test]
fn shift_with_the_wheel_scrolls_sideways_and_a_plain_wheel_is_left_alone() {
	let mut ui = lab(ScrollAxis::Horizontal);
	let at = view(&mut ui);
	let (x, y) = (at.x0 + 50.0, at.y0 + 20.0);
	ui.wheel(x, y, 0.0, 40.0);
	assert!(
		near(tile(&mut ui, "Tile 1").x0, at.x0),
		"a plain turn does not scroll it"
	);
	shift_wheel(&mut ui, x, y, 0.0, 40.0);
	assert!(
		near(tile(&mut ui, "Tile 1").x0, at.x0 - 40.0),
		"Shift sends it sideways"
	);
	// A touchpad that reports both deltas adds them under Shift, as the image viewer does.
	shift_wheel(&mut ui, x, y, 10.0, 20.0);
	assert!(near(tile(&mut ui, "Tile 1").x0, at.x0 - 70.0));
}

#[test]
fn a_turn_the_view_cannot_use_goes_on_to_the_page_around_it() {
	let mut ui = lab_with(
		Lab {
			page: true,
			..Lab::new(ScrollAxis::Horizontal)
		},
		"en-CA",
	);
	let at = view(&mut ui);
	let (x, y) = (at.x0 + 50.0, at.y0 + 20.0);
	ui.wheel(x, y, 0.0, 40.0);
	assert!(
		near(view(&mut ui).y0, at.y0 - 40.0),
		"a plain turn over a sideways-only view scrolls the page"
	);
	// At the start, a turn toward it has nothing to move, so it is not taken either.
	ui.wheel(x, y, -30.0, -10.0);
	assert!(near(tile(&mut ui, "Tile 1").x0, at.x0));
	assert!(
		near(view(&mut ui).y0, at.y0 - 30.0),
		"the vertical part went to the page"
	);
}

#[test]
fn the_offset_stops_at_both_ends() {
	let mut ui = lab(ScrollAxis::Horizontal);
	let at = view(&mut ui);
	ui.wheel(at.x0 + 50.0, at.y0 + 20.0, 100_000.0, 0.0);
	let last = tile(&mut ui, "Tile 10");
	assert!(
		near(last.x1, at.x1),
		"the last tile ends at the view's edge: {last:?} {at:?}"
	);
	ui.wheel(at.x0 + 50.0, at.y0 + 20.0, -100_000.0, 0.0);
	assert!(near(tile(&mut ui, "Tile 1").x0, at.x0));
}

#[test]
fn a_two_way_view_scrolls_each_way_on_its_own() {
	let mut ui = lab(ScrollAxis::Both);
	let at = view(&mut ui);
	let (x, y) = (at.x0 + 50.0, at.y0 + 20.0);
	let first = tile(&mut ui, "Tile 1-1");
	ui.wheel(x, y, 0.0, 30.0);
	let after = tile(&mut ui, "Tile 1-1");
	assert!(
		near(after.y0, first.y0 - 30.0) && near(after.x0, first.x0),
		"the wheel is vertical"
	);
	shift_wheel(&mut ui, x, y, 0.0, 20.0);
	let after = tile(&mut ui, "Tile 1-1");
	assert!(
		near(after.x0, first.x0 - 20.0) && near(after.y0, first.y0 - 30.0),
		"Shift is sideways"
	);
	ui.wheel(x, y, 15.0, 10.0);
	let after = tile(&mut ui, "Tile 1-1");
	assert!(
		near(after.x0, first.x0 - 35.0) && near(after.y0, first.y0 - 40.0),
		"a touchpad moves both"
	);
}

#[test]
fn the_vertical_view_still_ignores_the_sideways_delta_and_shift() {
	struct Plain;
	impl App for Plain {
		type Msg = Msg;
		fn title(&self) -> UiText {
			text("Plain")
		}
		fn update(&mut self, _: Msg) -> Task<Msg> {
			Task::none()
		}
		fn view(&self) -> Element<Msg> {
			scroll_view(
				text("Notes"),
				column((1..=20).map(|n| {
					Button::new(text(&format!("Line {n}")))
						.on_press(Msg::Pick(n))
						.into()
				})),
			)
			.height(Dim::Px(100.0))
		}
	}
	let mut ui = Harness::builder().size(300.0, 200.0).build(Plain);
	let first = ui.rect_named("Line 1");
	ui.wheel(100.0, 50.0, 40.0, 0.0);
	assert!(
		near(ui.rect_named("Line 1").y0, first.y0),
		"a sideways delta does nothing"
	);
	ui.event(Event::ModifiersChanged(Modifiers::SHIFT));
	ui.wheel(100.0, 50.0, 0.0, 30.0);
	assert!(
		near(ui.rect_named("Line 1").y0, first.y0 - 30.0),
		"Shift does not change a vertical view"
	);
}

#[test]
fn a_vertical_axis_view_is_the_plain_scroll_view() {
	let build = |axis: Option<ScrollAxis>| {
		struct One(Option<ScrollAxis>);
		impl App for One {
			type Msg = Msg;
			fn title(&self) -> UiText {
				text("One")
			}
			fn update(&mut self, _: Msg) -> Task<Msg> {
				Task::none()
			}
			fn view(&self) -> Element<Msg> {
				let content =
					column((1..=20).map(|n| Element::from(Label::new(text(&format!("Line {n}"))))));
				match self.0 {
					None => scroll_view(text("Notes"), content),
					Some(axis) => scroll_view_axis(text("Notes"), axis, content),
				}
				.height(Dim::Px(100.0))
			}
		}
		Harness::builder().size(300.0, 200.0).build(One(axis))
	};
	let mut plain = build(None);
	let mut axis = build(Some(ScrollAxis::Vertical));
	assert_eq!(plain.describe(), axis.describe());
	assert_eq!(plain.a11y_text(), axis.a11y_text());
	plain.wheel(100.0, 50.0, 0.0, 80.0);
	axis.wheel(100.0, 50.0, 0.0, 80.0);
	assert_eq!(plain.describe(), axis.describe());
}

// --- The keys -------------------------------------------------------------------------------

#[test]
fn left_and_right_scroll_a_line_when_the_view_has_the_focus() {
	let mut ui = lab(ScrollAxis::Horizontal);
	let at = view(&mut ui);
	// The tiles are focusable, so the view itself takes the keys only once it holds them.
	ui.click(at.x0 + 10.0, at.y0 + 10.0);
	let start = tile(&mut ui, "Tile 1").x0;
	ui.press(Key::ArrowRight);
	let one = tile(&mut ui, "Tile 1").x0;
	assert!(one < start, "Right shows what is to the right");
	ui.press(Key::ArrowLeft);
	assert!(near(tile(&mut ui, "Tile 1").x0, start));
	ui.press(Key::ArrowLeft);
	assert!(
		near(tile(&mut ui, "Tile 1").x0, start),
		"stops at the start"
	);
}

#[test]
fn page_home_and_end_go_along_a_horizontal_view() {
	let mut ui = lab(ScrollAxis::Horizontal);
	let at = view(&mut ui);
	ui.click(at.x0 + 10.0, at.y0 + 10.0);
	ui.press(Key::PageDown);
	let paged = tile(&mut ui, "Tile 1").x0;
	assert!(paged < at.x0 - 100.0, "a page is most of the view's width");
	assert!(paged > at.x0 - f64::from(VIEW_W), "and less than all of it");
	ui.press(Key::PageUp);
	assert!(near(tile(&mut ui, "Tile 1").x0, at.x0));
	ui.press(Key::End);
	assert!(near(tile(&mut ui, "Tile 10").x1, at.x1));
	ui.press(Key::Home);
	assert!(near(tile(&mut ui, "Tile 1").x0, at.x0));
}

#[test]
fn up_and_down_leave_a_horizontal_view_for_the_page() {
	let mut ui = lab_with(
		Lab {
			page: true,
			..Lab::new(ScrollAxis::Horizontal)
		},
		"en-CA",
	);
	let at = view(&mut ui);
	ui.click(at.x0 + 10.0, at.y0 + 10.0);
	ui.press(Key::ArrowDown);
	assert!(view(&mut ui).y0 < at.y0, "Down reached the page");
	assert!(near(tile(&mut ui, "Tile 1").x0, at.x0), "and not the strip");
}

#[test]
fn a_two_way_view_keeps_page_keys_vertical_and_shift_makes_them_sideways() {
	let mut ui = lab(ScrollAxis::Both);
	let at = view(&mut ui);
	ui.click(at.x0 + 10.0, at.y0 + 10.0);
	let first = tile(&mut ui, "Tile 1-1");
	ui.press(Key::PageDown);
	let after = tile(&mut ui, "Tile 1-1");
	assert!(
		after.y0 < first.y0 && near(after.x0, first.x0),
		"Page Down is vertical"
	);
	ui.press_with(Key::PageDown, Modifiers::SHIFT);
	let after = tile(&mut ui, "Tile 1-1");
	assert!(after.x0 < first.x0, "Shift+Page Down is sideways");
	ui.press_with(Key::End, Modifiers::SHIFT);
	let corner = tile(&mut ui, "Tile 6-10");
	assert!(
		near(corner.x1, at.x1 - 16.0),
		"the end gutter keeps the last tile clear of the bar: {corner:?} {at:?}"
	);
	ui.press(Key::End);
	let corner = tile(&mut ui, "Tile 6-10");
	assert!(near(corner.y1, at.y1 - 16.0), "and the bottom one");
	ui.press_with(Key::Home, Modifiers::SHIFT);
	ui.press(Key::Home);
	assert!(near(tile(&mut ui, "Tile 1-1").x0, first.x0));
	assert!(near(tile(&mut ui, "Tile 1-1").y0, first.y0));
	ui.press(Key::ArrowRight);
	ui.press(Key::ArrowDown);
	let step = tile(&mut ui, "Tile 1-1");
	assert!(
		step.x0 < first.x0 && step.y0 < first.y0,
		"the arrows move a line each way"
	);
}

#[test]
fn a_key_with_no_focus_inside_reaches_a_view_with_room_to_scroll() {
	// With nothing focused, Right scrolls the view under the pointer, like Down does a vertical one.
	let mut ui = lab(ScrollAxis::Horizontal);
	let at = view(&mut ui);
	ui.hover(at.x0 + 30.0, at.y0 + 10.0);
	let start = tile(&mut ui, "Tile 1").x0;
	ui.press(Key::ArrowRight);
	assert!(tile(&mut ui, "Tile 1").x0 < start);
}

// --- Keeping the focus in view --------------------------------------------------------------

#[test]
fn tab_to_a_tile_out_of_view_scrolls_it_in_on_the_sideways_axis() {
	let mut ui = lab(ScrollAxis::Horizontal);
	let at = view(&mut ui);
	for _ in 0..4 {
		ui.tab();
	}
	let fourth = tile(&mut ui, "Tile 4");
	assert!(
		fourth.x1 <= at.x1 + 0.01 && fourth.x0 >= at.x0 - 0.01,
		"{fourth:?} in {at:?}"
	);
	assert!(near(fourth.x1, at.x1), "brought in at the near edge");
	ui.shift_tab();
	ui.shift_tab();
	ui.shift_tab();
	ui.shift_tab();
}

#[test]
fn tab_in_a_two_way_view_scrolls_both_ways() {
	let mut ui = lab(ScrollAxis::Both);
	let at = view(&mut ui);
	// Walk to the last tile of the first row, then the first of the next: the view comes back.
	for _ in 0..10 {
		ui.tab();
	}
	let tenth = tile(&mut ui, "Tile 1-10");
	assert!(tenth.x1 <= at.x1 + 0.01);
	for _ in 0..35 {
		ui.tab();
	}
	let tile = tile(&mut ui, "Tile 5-5");
	assert!(
		tile.x0 >= at.x0 - 0.01 && tile.x1 <= at.x1 + 0.01,
		"{tile:?} in {at:?}"
	);
	assert!(
		tile.y0 >= at.y0 - 0.01 && tile.y1 <= at.y1 + 0.01,
		"{tile:?} in {at:?}"
	);
}

// --- The thumbs -----------------------------------------------------------------------------

/// Where the view's thumbs are in the frame: the filled rounded boxes 4 px thick with a 2 px radius,
/// which nothing else in these views draws.
fn thumb_rects(ui: &mut Harness<Lab>) -> Vec<Rect> {
	ui.describe()
		.lines()
		.filter_map(|line| {
			let rest = line.trim_start().strip_prefix("fill rrect (")?;
			let (position, rest) = rest.split_once(' ')?;
			let (size, rest) = rest.split_once(')')?;
			if !rest.trim_start().starts_with("r=2 ") {
				return None;
			}
			let (x, y) = position.split_once(',')?;
			let (w, h) = size.split_once('x')?;
			let (x, y, w, h): (f64, f64, f64, f64) = (
				x.parse().ok()?,
				y.parse().ok()?,
				w.parse().ok()?,
				h.parse().ok()?,
			);
			((w - 4.0).abs() < 0.01 || (h - 4.0).abs() < 0.01)
				.then(|| Rect::new(x, y, x + w, y + h))
		})
		.collect()
}

#[test]
fn the_sideways_thumb_is_along_the_bottom_edge_and_drags_the_content() {
	let mut ui = lab(ScrollAxis::Horizontal);
	let at = view(&mut ui);
	let thumbs = thumb_rects(&mut ui);
	assert_eq!(thumbs.len(), 1, "one thumb: {thumbs:?}");
	let thumb = thumbs[0];
	assert!(
		near(thumb.y1, at.y1 - 10.0),
		"10 px up from the bottom edge"
	);
	assert!(near(thumb.x0, at.x0), "starts at the start");
	let (x, y) = ((thumb.x0 + thumb.x1) / 2.0, (thumb.y0 + thumb.y1) / 2.0);
	let before = tile(&mut ui, "Tile 1").x0;
	ui.drag(Point::new(x, y), Point::new(x + 40.0, y), 4);
	let after = tile(&mut ui, "Tile 1").x0;
	assert!(
		after < before - 40.0,
		"the content moves faster than the thumb: {before} to {after}"
	);
	// Past the end of the track, the content stops at its end.
	ui.drag(Point::new(x + 40.0, y), Point::new(x + 2000.0, y), 4);
	assert!(near(tile(&mut ui, "Tile 10").x1, at.x1));
	// A press on the track beside the thumb takes it there.
	ui.click(at.x0 + 4.0, at.y1 - 12.0);
	assert!(
		tile(&mut ui, "Tile 1").x0 > at.x0 - 400.0,
		"the thumb jumped to the start"
	);
}

#[test]
fn a_two_way_view_draws_both_thumbs_and_each_stops_short_of_the_corner() {
	let mut ui = lab(ScrollAxis::Both);
	let at = view(&mut ui);
	let thumbs = thumb_rects(&mut ui);
	assert_eq!(thumbs.len(), 2, "{thumbs:?}");
	let (vertical, horizontal) = if thumbs[0].height() > thumbs[0].width() {
		(thumbs[0], thumbs[1])
	} else {
		(thumbs[1], thumbs[0])
	};
	assert!(near(vertical.x1, at.x1 - 10.0));
	assert!(near(horizontal.y1, at.y1 - 10.0));
	ui.press(Key::End);
	ui.press_with(Key::End, Modifiers::SHIFT);
	let thumbs = thumb_rects(&mut ui);
	for thumb in &thumbs {
		assert!(thumb.x1 <= at.x1 - 10.0 + 0.01 && thumb.y1 <= at.y1 - 10.0 + 0.01);
	}
	let vertical = thumbs
		.iter()
		.find(|t| t.height() > t.width())
		.copied()
		.expect("vertical");
	let horizontal = thumbs
		.iter()
		.find(|t| t.width() > t.height())
		.copied()
		.expect("horizontal");
	assert!(
		vertical.y1 <= at.y1 - 16.0 + 0.01,
		"the vertical track ends above the corner"
	);
	assert!(
		horizontal.x1 <= at.x1 - 16.0 + 0.01,
		"the sideways track ends before the corner"
	);
}

#[test]
fn a_bar_shows_only_when_its_axis_overflows() {
	let mut ui = lab_with(
		Lab {
			rows: 1,
			..Lab::new(ScrollAxis::Both)
		},
		"en-CA",
	);
	let at = view(&mut ui);
	let thumbs = thumb_rects(&mut ui);
	assert_eq!(thumbs.len(), 1, "only the sideways bar: {thumbs:?}");
	assert!(thumbs[0].width() > thumbs[0].height());
	assert!(near(thumbs[0].y1, at.y1 - 10.0));
}

#[test]
fn the_thumbs_do_nothing_when_the_view_fits() {
	let mut ui = lab_with(
		Lab {
			columns: 2,
			..Lab::new(ScrollAxis::Horizontal)
		},
		"en-CA",
	);
	assert!(thumb_rects(&mut ui).is_empty());
}

// --- Right to left --------------------------------------------------------------------------

#[test]
fn right_to_left_starts_at_the_right_edge() {
	let mut ui = lab_in(ScrollAxis::Horizontal, "ar-XB");
	let at = view(&mut ui);
	assert!(
		near(tile(&mut ui, "Tile 1").x1, at.x1),
		"the first tile is at the right edge"
	);
	// The wheel and the arrows are physical: a positive turn reveals what is to the right, which
	// at the start is nothing, and a negative one reveals what is to the left.
	ui.wheel(at.x0 + 50.0, at.y0 + 20.0, 60.0, 0.0);
	assert!(
		near(tile(&mut ui, "Tile 1").x1, at.x1),
		"already at the start"
	);
	ui.wheel(at.x0 + 50.0, at.y0 + 20.0, -60.0, 0.0);
	assert!(
		near(tile(&mut ui, "Tile 1").x1, at.x1 + 60.0),
		"the content moved right"
	);
	ui.wheel(at.x0 + 50.0, at.y0 + 20.0, 20.0, 0.0);
	assert!(
		near(tile(&mut ui, "Tile 1").x1, at.x1 + 40.0),
		"and back a little"
	);
}

#[test]
fn right_to_left_keys_end_and_the_thumb_run_from_the_right() {
	let mut ui = lab_in(ScrollAxis::Horizontal, "ar-XB");
	let at = view(&mut ui);
	ui.click(at.x0 + 10.0, at.y0 + 10.0);
	let thumbs = thumb_rects(&mut ui);
	assert_eq!(thumbs.len(), 1);
	assert!(near(thumbs[0].x1, at.x1), "the thumb starts at the right");
	ui.press(Key::ArrowLeft);
	let moved = tile(&mut ui, "Tile 1").x1;
	assert!(moved > at.x1, "Left reveals what is to the left");
	ui.press(Key::ArrowRight);
	assert!(near(tile(&mut ui, "Tile 1").x1, at.x1));
	ui.press(Key::End);
	assert!(
		near(tile(&mut ui, "Tile 10").x0, at.x0),
		"End goes to the far end, on the left"
	);
	let thumbs = thumb_rects(&mut ui);
	assert!(near(thumbs[0].x0, at.x0), "the thumb is at the left");
	ui.press(Key::Home);
	assert!(near(tile(&mut ui, "Tile 1").x1, at.x1));
}

#[test]
fn right_to_left_thumb_drag_and_a_two_way_view_mirror_the_bars() {
	let mut ui = lab_in(ScrollAxis::Horizontal, "ar-XB");
	let at = view(&mut ui);
	let thumb = thumb_rects(&mut ui)[0];
	let (x, y) = ((thumb.x0 + thumb.x1) / 2.0, (thumb.y0 + thumb.y1) / 2.0);
	ui.drag(Point::new(x, y), Point::new(x - 40.0, y), 4);
	assert!(
		tile(&mut ui, "Tile 1").x1 > at.x1 + 40.0,
		"dragging left reveals more"
	);
	let mut both = lab_in(ScrollAxis::Both, "ar-XB");
	let at = view(&mut both);
	let thumbs = thumb_rects(&mut both);
	let vertical = thumbs
		.iter()
		.find(|t| t.height() > t.width())
		.copied()
		.expect("vertical");
	let horizontal = thumbs
		.iter()
		.find(|t| t.width() > t.height())
		.copied()
		.expect("sideways");
	assert!(
		near(vertical.x0, at.x0 + 10.0),
		"the vertical bar is at the left"
	);
	assert!(
		near(horizontal.x1, at.x1),
		"the sideways one starts at the right"
	);
	assert!(
		horizontal.x0 >= at.x0 + 16.0 - 0.01 || horizontal.x1 <= at.x1,
		"and stops short of the left corner"
	);
}

#[test]
fn tab_scrolls_a_right_to_left_strip_toward_the_left() {
	let mut ui = lab_in(ScrollAxis::Horizontal, "ar-XB");
	let at = view(&mut ui);
	for _ in 0..4 {
		ui.tab();
	}
	let fourth = tile(&mut ui, "Tile 4");
	assert!(near(fourth.x0, at.x0), "{fourth:?} in {at:?}");
}

// --- Accessibility --------------------------------------------------------------------------

#[test]
fn the_node_reports_where_the_view_is_scrolled() {
	let mut ui = lab(ScrollAxis::Horizontal);
	let at = view(&mut ui);
	let node = node_named(&mut ui, "Strip");
	assert_eq!(node.scroll_x(), Some(0.0));
	assert_eq!(node.scroll_x_min(), Some(0.0));
	assert!(node.scroll_x_max().is_some_and(|max| max > 700.0));
	assert_eq!(
		node.scroll_y(),
		None,
		"a sideways-only view says nothing about up and down"
	);
	ui.wheel(at.x0 + 50.0, at.y0 + 20.0, 120.0, 0.0);
	assert_eq!(node_named(&mut ui, "Strip").scroll_x(), Some(120.0));
	let mut both = lab(ScrollAxis::Both);
	let node = node_named(&mut both, "Strip");
	assert_eq!(node.scroll_x(), Some(0.0));
	assert_eq!(node.scroll_y(), Some(0.0));
	assert!(node.scroll_y_max().is_some_and(|max| max > 0.0));
	// A plain vertical view keeps the node it always had.
	let mut plain = lab(ScrollAxis::Vertical);
	let node = node_named(&mut plain, "Strip");
	assert_eq!((node.scroll_x(), node.scroll_y()), (None, None));
}

// --- Goldens --------------------------------------------------------------------------------

#[test]
fn the_horizontal_view_in_goldens() {
	let mut ui = lab(ScrollAxis::Horizontal);
	ui.assert_png("widgets/scroll-horizontal-start", 1.0)
		.assert_png("widgets/scroll-horizontal-start", 2.0)
		.assert_a11y("widgets/scroll-horizontal-start");
	let at = view(&mut ui);
	ui.wheel(at.x0 + 50.0, at.y0 + 20.0, 300.0, 0.0);
	ui.assert_png("widgets/scroll-horizontal-scrolled", 1.0)
		.assert_a11y("widgets/scroll-horizontal-scrolled");
	let mut hover = lab(ScrollAxis::Horizontal);
	hover.hover(at.x0 + 50.0, at.y0 + 20.0);
	hover.assert_png("widgets/scroll-horizontal-hover", 1.0);
	let mut focus = lab(ScrollAxis::Horizontal);
	focus.tab().tab().tab().tab().tab();
	focus.assert_png("widgets/scroll-horizontal-focus", 1.0);
}

#[test]
fn the_horizontal_view_in_right_to_left_in_goldens() {
	let mut ui = lab_in(ScrollAxis::Horizontal, "ar-XB");
	ui.assert_png("widgets/scroll-horizontal-ar-xb-start", 1.0)
		.assert_a11y("widgets/scroll-horizontal-ar-xb-start");
	let at = view(&mut ui);
	ui.wheel(at.x0 + 50.0, at.y0 + 20.0, -300.0, 0.0);
	ui.assert_png("widgets/scroll-horizontal-ar-xb-scrolled", 1.0);
}

#[test]
fn the_two_way_view_in_goldens() {
	let mut ui = lab(ScrollAxis::Both);
	ui.assert_png("widgets/scroll-both-start", 1.0)
		.assert_png("widgets/scroll-both-start", 2.0)
		.assert_a11y("widgets/scroll-both-start");
	ui.press_with(Key::End, Modifiers::SHIFT);
	ui.press(Key::End);
	ui.assert_png("widgets/scroll-both-end", 1.0);
	let mut middle = lab(ScrollAxis::Both);
	let at = view(&mut middle);
	middle.wheel(at.x0 + 50.0, at.y0 + 20.0, 250.0, 70.0);
	middle.assert_png("widgets/scroll-both-middle", 1.0);
}

#[test]
fn the_two_way_view_in_right_to_left_in_goldens() {
	let mut ui = lab_in(ScrollAxis::Both, "ar-XB");
	ui.assert_png("widgets/scroll-both-ar-xb-start", 1.0)
		.assert_a11y("widgets/scroll-both-ar-xb-start");
	let at = view(&mut ui);
	ui.wheel(at.x0 + 50.0, at.y0 + 20.0, -250.0, 70.0);
	ui.assert_png("widgets/scroll-both-ar-xb-middle", 1.0);
}

// --- Speed ----------------------------------------------------------------------------------

/// A wheel step over a strip of 200 tiles, from the event to the frame's description and the
/// accessibility tree it made stale. Only a release build holds the figure; a debug build runs a
/// few steps so the path stays exercised.
#[test]
fn a_wheel_step_over_a_strip_of_200_tiles_takes_8_ms_or_less() {
	let mut ui = Harness::builder().size(1280.0, 400.0).build(Lab {
		columns: 200,
		..Lab::new(ScrollAxis::Horizontal)
	});
	let at = view(&mut ui);
	ui.runtime().frame();
	let steps = if cfg!(debug_assertions) { 6 } else { 600 };
	let mut times: Vec<f64> = (0..steps)
		.map(|step| {
			let direction = if (step / 100) % 2 == 0 { 1.0 } else { -1.0 };
			let start = Instant::now();
			ui.wheel(at.x0 + 50.0, at.y0 + 20.0, 120.0 * direction, 0.0);
			ui.runtime().frame();
			ui.runtime().accessibility();
			start.elapsed().as_secs_f64() * 1000.0
		})
		.collect();
	times.sort_by(f64::total_cmp);
	let (median, p95) = (times[times.len() / 2], times[times.len() * 95 / 100]);
	eprintln!("200 tiles: wheel step median {median:.3} ms, p95 {p95:.3} ms");
	if !cfg!(debug_assertions) {
		assert!(
			p95 <= 8.0,
			"a wheel step's p95 {p95:.3} ms is over the 8 ms budget"
		);
	}
}
