// Core input: click counts, the pointer accessor and the cursor chain.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Click counts (single, double, triple, too slow, too far, another button, another widget), the
//! pointer accessor on a wheel and after the pointer leaves, and the cursor chain (a held press
//! wins, the innermost widget wins, `None` falls through, a held key changes the answer).

mod common;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use common::{Msg, centre, id_rect, runtime};
use lintel_core::cursor::{CursorCx, CursorShape};
use lintel_core::element::Element;
use lintel_core::event::{Event, Key, KeyEvent, PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Size, Vec2};
use lintel_core::layout::{Dim, column};
use lintel_core::widget::{Bounds, EventCx, MeasureCx, Widget};

type Log = Rc<RefCell<Vec<String>>>;

/// Remembers whether Space is down, for the cursor to read.
#[derive(Default)]
struct SpaceHeld(bool);

/// A 60 by 30 widget that takes presses and records what it sees.
#[derive(Clone)]
struct Pad {
	log: Log,
	shape: Option<CursorShape>,
	pressed: Option<CursorShape>,
	space: Option<CursorShape>,
}

impl Pad {
	fn new(log: &Log) -> Pad {
		Pad {
			log: Rc::clone(log),
			shape: None,
			pressed: None,
			space: None,
		}
	}

	fn shape(mut self, shape: CursorShape) -> Pad {
		self.shape = Some(shape);
		self
	}
}

impl Widget<Msg> for Pad {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(60.0, 30.0)
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let line = match event {
			WidgetEvent::PointerDown { .. } => {
				cx.consume();
				Some(format!("down {}", cx.click_count()))
			}
			WidgetEvent::PointerUp { .. } => Some(format!("up {}", cx.click_count())),
			WidgetEvent::Click { .. } => Some(format!("click {}", cx.click_count())),
			WidgetEvent::Wheel { .. } => Some(format!("wheel {:?}", cx.pointer())),
			WidgetEvent::PointerLeave => Some(format!(
				"leave {:?} count {}",
				cx.pointer(),
				cx.click_count()
			)),
			WidgetEvent::Key(KeyEvent {
				key: Key::Space,
				pressed,
				..
			}) => {
				cx.state_mut::<SpaceHeld>().0 = *pressed;
				cx.consume();
				None
			}
			_ => None,
		};
		if let Some(line) = line {
			self.log.borrow_mut().push(line);
		}
	}

	fn cursor(&self, cx: &CursorCx<'_>, _pos: Point) -> Option<CursorShape> {
		if cx.interaction().pressed && self.pressed.is_some() {
			return self.pressed;
		}
		if cx.state::<SpaceHeld>().is_some_and(|held| held.0) && self.space.is_some() {
			return self.space;
		}
		self.shape
	}

	fn focusable(&self) -> bool {
		true
	}
}

fn ms(n: u64) -> Duration {
	Duration::from_millis(n)
}

fn press(app: &mut impl Pointer, at: Point, button: PointerButton) {
	app.send(Event::PointerPressed { pos: at, button });
}

fn release(app: &mut impl Pointer, at: Point, button: PointerButton) {
	app.send(Event::PointerReleased { pos: at, button });
}

/// What the tests need of a runtime, without naming the probe's closure type.
trait Pointer {
	fn send(&mut self, event: Event);
}

impl<A: lintel_core::app::App> Pointer for lintel_core::runtime::Runtime<A> {
	fn send(&mut self, event: Event) {
		self.handle_event(event);
	}
}

fn two_pads(
	_log: &Log,
	a: Pad,
	b: Pad,
) -> lintel_core::runtime::Runtime<impl lintel_core::app::App<Msg = Msg>> {
	runtime(move |_| {
		column([
			Element::new(a.clone()).key("a"),
			Element::new(b.clone()).key("b"),
		])
	})
}

fn lines(log: &Log) -> Vec<String> {
	std::mem::take(&mut *log.borrow_mut())
}

#[test]
fn successive_presses_count_one_two_three() {
	let log = Log::default();
	let mut app = two_pads(&log, Pad::new(&log), Pad::new(&log));
	let at = centre(id_rect(&mut app, 1));
	for _ in 0..3 {
		press(&mut app, at, PointerButton::Primary);
		release(&mut app, at, PointerButton::Primary);
		app.advance(app.frame_time() + ms(100));
	}
	assert_eq!(
		lines(&log)
			.into_iter()
			.filter(|l| l.starts_with("down"))
			.collect::<Vec<_>>(),
		["down 1", "down 2", "down 3"]
	);
}

#[test]
fn the_count_is_valid_through_down_up_and_click_and_zero_after() {
	let log = Log::default();
	let mut app = two_pads(&log, Pad::new(&log), Pad::new(&log));
	let at = centre(id_rect(&mut app, 1));
	press(&mut app, at, PointerButton::Primary);
	release(&mut app, at, PointerButton::Primary);
	press(&mut app, at, PointerButton::Primary);
	release(&mut app, at, PointerButton::Primary);
	app.send(Event::PointerLeft);
	assert_eq!(
		lines(&log),
		[
			"down 1",
			"up 1",
			"click 1",
			"down 2",
			"up 2",
			"click 2",
			"leave None count 0"
		]
	);
}

#[test]
fn a_slow_second_press_starts_again() {
	let log = Log::default();
	let mut app = two_pads(&log, Pad::new(&log), Pad::new(&log));
	let at = centre(id_rect(&mut app, 1));
	press(&mut app, at, PointerButton::Primary);
	release(&mut app, at, PointerButton::Primary);
	app.advance(ms(501));
	press(&mut app, at, PointerButton::Primary);
	release(&mut app, at, PointerButton::Primary);
	let downs: Vec<_> = lines(&log)
		.into_iter()
		.filter(|l| l.starts_with("down"))
		.collect();
	assert_eq!(downs, ["down 1", "down 1"]);
}

#[test]
fn a_press_at_the_edge_of_the_time_still_counts() {
	let log = Log::default();
	let mut app = two_pads(&log, Pad::new(&log), Pad::new(&log));
	let at = centre(id_rect(&mut app, 1));
	press(&mut app, at, PointerButton::Primary);
	release(&mut app, at, PointerButton::Primary);
	app.advance(ms(500));
	press(&mut app, at, PointerButton::Primary);
	let downs: Vec<_> = lines(&log)
		.into_iter()
		.filter(|l| l.starts_with("down"))
		.collect();
	assert_eq!(downs, ["down 1", "down 2"]);
}

#[test]
fn a_second_press_too_far_away_starts_again() {
	let log = Log::default();
	let mut app = two_pads(&log, Pad::new(&log), Pad::new(&log));
	let at = centre(id_rect(&mut app, 1));
	press(&mut app, at, PointerButton::Primary);
	release(&mut app, at, PointerButton::Primary);
	let near = Point::new(at.x + 6.0, at.y);
	press(&mut app, near, PointerButton::Primary);
	release(&mut app, near, PointerButton::Primary);
	let far = Point::new(near.x + 7.0, at.y);
	press(&mut app, far, PointerButton::Primary);
	let downs: Vec<_> = lines(&log)
		.into_iter()
		.filter(|l| l.starts_with("down"))
		.collect();
	assert_eq!(downs, ["down 1", "down 2", "down 1"]);
}

#[test]
fn another_button_does_not_continue_the_count() {
	let log = Log::default();
	let mut app = two_pads(&log, Pad::new(&log), Pad::new(&log));
	let at = centre(id_rect(&mut app, 1));
	press(&mut app, at, PointerButton::Primary);
	release(&mut app, at, PointerButton::Primary);
	press(&mut app, at, PointerButton::Middle);
	release(&mut app, at, PointerButton::Middle);
	press(&mut app, at, PointerButton::Middle);
	let downs: Vec<_> = lines(&log)
		.into_iter()
		.filter(|l| l.starts_with("down"))
		.collect();
	assert_eq!(downs, ["down 1", "down 1", "down 2"]);
}

#[test]
fn another_widget_does_not_continue_the_count() {
	let log = Log::default();
	let mut app = two_pads(&log, Pad::new(&log), Pad::new(&log));
	let first = centre(id_rect(&mut app, 1));
	let second = centre(id_rect(&mut app, 2));
	press(&mut app, first, PointerButton::Primary);
	release(&mut app, first, PointerButton::Primary);
	press(&mut app, second, PointerButton::Primary);
	release(&mut app, second, PointerButton::Primary);
	let downs: Vec<_> = lines(&log)
		.into_iter()
		.filter(|l| l.starts_with("down"))
		.collect();
	assert_eq!(downs, ["down 1", "down 1"]);
}

#[test]
fn a_wheel_event_knows_where_the_pointer_is() {
	let log = Log::default();
	let mut app = two_pads(&log, Pad::new(&log), Pad::new(&log));
	let at = Point::new(20.0, 10.0);
	app.send(Event::Wheel {
		pos: at,
		delta: Vec2::new(0.0, 12.0),
	});
	assert_eq!(lines(&log), ["wheel Some((20.0, 10.0))"]);
}

#[test]
fn the_pointer_is_none_once_it_has_left() {
	let log = Log::default();
	let mut app = two_pads(&log, Pad::new(&log), Pad::new(&log));
	let at = centre(id_rect(&mut app, 1));
	app.send(Event::PointerMoved { pos: at });
	lines(&log);
	app.send(Event::PointerLeft);
	assert_eq!(lines(&log), ["leave None count 0"]);
}

fn shape_at(app: &mut impl Pointer, at: Point) {
	app.send(Event::PointerMoved { pos: at });
}

#[test]
fn the_cursor_is_the_arrow_until_a_widget_asks() {
	let log = Log::default();
	let mut app = two_pads(&log, Pad::new(&log), Pad::new(&log));
	let at = centre(id_rect(&mut app, 1));
	shape_at(&mut app, at);
	assert_eq!(app.cursor(), CursorShape::Default);
}

#[test]
fn the_widget_under_the_pointer_chooses_and_leaving_resets() {
	let log = Log::default();
	let mut app = two_pads(
		&log,
		Pad::new(&log).shape(CursorShape::Pointer),
		Pad::new(&log).shape(CursorShape::Text),
	);
	let first = centre(id_rect(&mut app, 1));
	let second = centre(id_rect(&mut app, 2));
	shape_at(&mut app, first);
	assert_eq!(app.cursor(), CursorShape::Pointer);
	shape_at(&mut app, second);
	assert_eq!(app.cursor(), CursorShape::Text);
	app.send(Event::PointerLeft);
	assert_eq!(app.cursor(), CursorShape::Default);
}

#[test]
fn the_innermost_widget_wins_and_none_falls_through_to_the_parent() {
	let log = Log::default();
	let outer = Pad::new(&log).shape(CursorShape::Move);
	let loud = Pad::new(&log).shape(CursorShape::Crosshair);
	let quiet = Pad::new(&log);
	let mut app = runtime(move |_| {
		column([
			Element::new(outer.clone())
				.key("outer")
				.child(Element::new(loud.clone()).key("loud")),
			Element::new(outer.clone())
				.key("outer2")
				.child(Element::new(quiet.clone()).key("quiet")),
		])
	});
	let ids = app.ids();
	let loud_at = centre(id_rect(&mut app, 2));
	shape_at(&mut app, loud_at);
	assert_eq!(app.cursor(), CursorShape::Crosshair);
	assert_eq!(ids.len(), 5);
	let quiet_at = centre(id_rect(&mut app, 4));
	shape_at(&mut app, quiet_at);
	assert_eq!(
		app.cursor(),
		CursorShape::Move,
		"the parent answers for a silent child"
	);
}

#[test]
fn a_held_press_keeps_its_cursor_wherever_the_pointer_goes() {
	let log = Log::default();
	let mut grabbing = Pad::new(&log).shape(CursorShape::Grab);
	grabbing.pressed = Some(CursorShape::Grabbing);
	let mut app = two_pads(&log, grabbing, Pad::new(&log).shape(CursorShape::Text));
	let first = centre(id_rect(&mut app, 1));
	let second = centre(id_rect(&mut app, 2));
	shape_at(&mut app, first);
	assert_eq!(app.cursor(), CursorShape::Grab);
	press(&mut app, first, PointerButton::Primary);
	assert_eq!(app.cursor(), CursorShape::Grabbing);
	shape_at(&mut app, second);
	assert_eq!(
		app.cursor(),
		CursorShape::Grabbing,
		"the widget holding the press wins over the one under the pointer"
	);
	release(&mut app, second, PointerButton::Primary);
	assert_eq!(app.cursor(), CursorShape::Text);
}

#[test]
fn a_held_key_changes_the_cursor() {
	let log = Log::default();
	let mut pad = Pad::new(&log).shape(CursorShape::Crosshair);
	pad.space = Some(CursorShape::Grab);
	let mut app = two_pads(&log, pad, Pad::new(&log));
	let at = centre(id_rect(&mut app, 1));
	press(&mut app, at, PointerButton::Primary);
	release(&mut app, at, PointerButton::Primary);
	assert_eq!(app.cursor(), CursorShape::Crosshair);
	app.send(Event::Key(KeyEvent::press(Key::Space)));
	assert_eq!(app.cursor(), CursorShape::Grab);
	app.send(Event::Key(KeyEvent {
		pressed: false,
		..KeyEvent::press(Key::Space)
	}));
	assert_eq!(app.cursor(), CursorShape::Crosshair);
}

#[test]
fn a_disabled_widget_does_not_choose_a_cursor() {
	let log = Log::default();
	let pad = Pad::new(&log).shape(CursorShape::Pointer);
	let mut app = runtime(move |_| {
		column([Element::new(pad.clone()).key("p").disabled(true)]).width(Dim::Auto)
	});
	let at = centre(id_rect(&mut app, 1));
	shape_at(&mut app, at);
	assert_eq!(app.cursor(), CursorShape::Default);
}
