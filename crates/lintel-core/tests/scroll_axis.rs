// Tests of the second scroll offset, its clamping, the start side and keeping the focus in view.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A container that scrolls sideways, or both ways, through a headless runtime: the two offsets,
//! their clamping, the start side in right to left, what `ScrollInfo` reports for an axis the
//! container does not scroll along, and a focused child kept in view on both axes.

mod common;

use common::{Msg, centre, id_rect, press, runtime};
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Event, Key, WidgetEvent};
use lintel_core::geometry::{Point, Vec2};
use lintel_core::layout::{Align, Dim, column, row};
use lintel_core::reference::Button;
use lintel_core::runtime::Runtime;
use lintel_core::state::ScrollState;
use lintel_core::widget::{EventCx, ScrollAxis, ScrollInfo, Widget};
use lintel_i18n::{Direction, msg, t};

/// A scroll container along `axis` that scrolls with the wheel.
struct Pane(ScrollAxis);

impl Widget<Msg> for Pane {
	fn scrolls(&self) -> bool {
		true
	}

	fn scroll_axis(&self) -> ScrollAxis {
		self.0
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		if let WidgetEvent::Wheel { delta } = event {
			let mut moved = cx.scroll_by(delta.y as f32);
			moved |= cx.scroll_by_x(delta.x as f32);
			if moved {
				cx.consume();
			}
		}
	}
}

fn tile() -> Element<Msg> {
	Button::new(t(msg::COMMON_OK))
		.on_press(Msg::Pressed("ok"))
		.into()
}

/// A pane 100 by 60 holding `rows` rows of ten tiles each 80 wide, in a window of its own.
fn pane(axis: ScrollAxis, rows: usize) -> Element<Msg> {
	let grid = column((0..rows).map(|_| row((0..10).map(|_| tile().width(Dim::Px(80.0))))));
	let element = Element::new(Pane(axis))
		.align(Align::Start)
		.width(Dim::Px(100.0))
		.height(Dim::Px(60.0))
		.min_height(Dim::Px(0.0))
		.child(grid.grow(1.0).shrink(0.0));
	column([element]).align(Align::Start)
}

/// Turns the wheel over the middle of the pane.
fn wheel<A: App>(app: &mut Runtime<A>, dx: f64, dy: f64) {
	let pos = centre(id_rect(app, 1));
	app.handle_event(Event::Wheel {
		pos,
		delta: Vec2::new(dx, dy),
	});
}

fn offsets<A: App>(app: &mut Runtime<A>) -> (f32, f32) {
	let id = app.ids()[1];
	app.state()
		.get::<ScrollState>(id)
		.map_or((0.0, 0.0), |state| (state.offset, state.offset_x))
}

#[test]
fn scroll_info_has_a_farthest_offset_on_each_axis() {
	let info = ScrollInfo {
		viewport: 60.0,
		content: 200.0,
		viewport_width: 100.0,
		content_width: 90.0,
	};
	assert_eq!(info.max_offset(), 140.0);
	assert_eq!(
		info.max_offset_x(),
		0.0,
		"content narrower than the view has no room"
	);
	assert_eq!(ScrollInfo::default().max_offset_x(), 0.0);
	assert!(ScrollAxis::Both.has_vertical() && ScrollAxis::Both.has_horizontal());
	assert!(ScrollAxis::Vertical.has_vertical() && !ScrollAxis::Vertical.has_horizontal());
	assert!(!ScrollAxis::Horizontal.has_vertical() && ScrollAxis::Horizontal.has_horizontal());
	assert_eq!(ScrollAxis::default(), ScrollAxis::Vertical);
}

#[test]
fn the_two_offsets_move_apart_and_clamp_to_the_content() {
	let mut app = runtime(|_| pane(ScrollAxis::Both, 6));
	app.frame();
	let first = app.ids()[3];
	let at = app.rect_of(first).expect("a box");
	wheel(&mut app, 30.0, 45.0);
	let moved = app.rect_of(first).expect("a box");
	assert_eq!((moved.x0 - at.x0, moved.y0 - at.y0), (-30.0, -45.0));
	wheel(&mut app, 1.0e6, 0.0);
	let (up, along) = offsets(&mut app);
	assert_eq!(up, 45.0, "the vertical offset is untouched");
	// Ten tiles of 80 in a pane of 100.
	assert!(
		(along - (800.0 - 100.0)).abs() < 1.0,
		"clamped to the content: {along}"
	);
	wheel(&mut app, -1.0e6, 1.0e6);
	let (up, along) = offsets(&mut app);
	assert_eq!(along, 0.0);
	assert!(up > 100.0, "clamped to the content, not to the view: {up}");
}

#[test]
fn an_axis_the_container_does_not_scroll_along_has_no_room() {
	let mut app = runtime(|_| pane(ScrollAxis::Horizontal, 6));
	app.frame();
	wheel(&mut app, 50.0, 50.0);
	assert_eq!(offsets(&mut app), (0.0, 50.0), "only sideways");
	let mut app = runtime(|_| pane(ScrollAxis::Vertical, 6));
	app.frame();
	wheel(&mut app, 50.0, 50.0);
	assert_eq!(offsets(&mut app), (50.0, 0.0), "only up and down");
}

#[test]
fn right_to_left_starts_at_the_right_edge_and_the_offset_moves_the_content_right() {
	let mut app = runtime(|_| pane(ScrollAxis::Horizontal, 1));
	app.set_direction(Direction::RightToLeft);
	app.frame();
	let first = app.ids()[3];
	let view = id_rect(&mut app, 1);
	let at = app.rect_of(first).expect("a box");
	assert_eq!(at.x1, view.x1, "the first tile is at the right edge");
	wheel(&mut app, 30.0, 0.0);
	let moved = app.rect_of(first).expect("a box");
	assert_eq!(
		moved.x1 - at.x1,
		30.0,
		"toward the end is to the left, so the content moves right"
	);
}

#[test]
fn focus_brings_a_child_into_view_on_both_axes() {
	let mut app = runtime(|_| pane(ScrollAxis::Both, 6));
	// Tile after tile along the first row, then down to the next rows.
	for _ in 0..3 {
		press(&mut app, Key::Tab);
	}
	let focused = app.focused().expect("a focus");
	let rect = app.rect_of(focused).expect("a box");
	let view = id_rect(&mut app, 1);
	assert!(
		rect.x0 >= view.x0 - 0.01 && rect.x1 <= view.x1 + 0.01,
		"{rect:?} in {view:?}"
	);
	assert!(offsets(&mut app).1 > 0.0, "scrolled sideways");
	for _ in 0..40 {
		press(&mut app, Key::Tab);
	}
	let focused = app.focused().expect("a focus");
	let rect = app.rect_of(focused).expect("a box");
	assert!(
		rect.y0 >= view.y0 - 0.01 && rect.y1 <= view.y1 + 0.01,
		"{rect:?} in {view:?}"
	);
	assert!(
		rect.x0 >= view.x0 - 0.01 && rect.x1 <= view.x1 + 0.01,
		"{rect:?} in {view:?}"
	);
}

#[test]
fn focus_in_right_to_left_scrolls_toward_the_left() {
	let mut app = runtime(|_| pane(ScrollAxis::Horizontal, 1));
	app.set_direction(Direction::RightToLeft);
	for _ in 0..3 {
		press(&mut app, Key::Tab);
	}
	let focused = app.focused().expect("a focus");
	let rect = app.rect_of(focused).expect("a box");
	let view = id_rect(&mut app, 1);
	assert!(
		rect.x0 >= view.x0 - 0.01 && rect.x1 <= view.x1 + 0.01,
		"{rect:?} in {view:?}"
	);
	assert!(offsets(&mut app).1 > 0.0);
}

#[test]
fn pointer_hits_respect_the_sideways_viewport() {
	let mut app = runtime(|_| pane(ScrollAxis::Horizontal, 1));
	app.frame();
	// The tile past the view's right edge must not catch a click there.
	common::click(&mut app, Point::new(250.0, 20.0));
	assert!(app.app().log.is_empty());
}
