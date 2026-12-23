// Held input: the releases core delivers when the window loses the focus.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A key held across the window losing the focus reaches the focused widget and its ancestors as a
//! release, a pressed pointer gets a `PointerUp` at the last position with its button and no
//! `Click`, nothing is sent when nothing is held, and `Event::InputInterrupted` does the same
//! without a focus change.

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use common::{Msg, centre, id_rect, runtime};
use lintel_core::element::Element;
use lintel_core::event::{Event, Key, KeyEvent, Modifiers, PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Size};
use lintel_core::widget::{Bounds, EventCx, MeasureCx, Widget};

type Log = Rc<RefCell<Vec<String>>>;

/// Records the key, pointer-up and click events it sees. `take_press` makes it hold the press.
#[derive(Clone)]
struct Spy {
	name: &'static str,
	log: Log,
	take_press: bool,
}

impl Widget<Msg> for Spy {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(60.0, 30.0)
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let line = match event {
			WidgetEvent::PointerDown { .. } if self.take_press => {
				cx.consume();
				None
			}
			WidgetEvent::PointerUp { pos, button } => Some(format!(
				"{} up {button:?} at {:.0},{:.0}",
				self.name, pos.x, pos.y
			)),
			WidgetEvent::Click { .. } => Some(format!("{} click", self.name)),
			WidgetEvent::Key(KeyEvent {
				key,
				pressed,
				repeat,
				modifiers,
				..
			}) => Some(format!(
				"{} key {key:?} pressed={pressed} repeat={repeat} mods={}",
				self.name,
				*modifiers != Modifiers::NONE
			)),
			_ => None,
		};
		if let Some(line) = line {
			self.log.borrow_mut().push(line);
		}
	}

	fn focusable(&self) -> bool {
		self.take_press
	}
}

fn lines(log: &Log) -> Vec<String> {
	std::mem::take(&mut *log.borrow_mut())
}

/// An outer spy around one inner spy that takes the focus and the press.
fn app(log: &Log) -> lintel_core::runtime::Runtime<impl lintel_core::app::App<Msg = Msg>> {
	let log = Rc::clone(log);
	runtime(move |_| {
		Element::new(Spy {
			name: "outer",
			log: Rc::clone(&log),
			take_press: false,
		})
		.child(
			Element::new(Spy {
				name: "inner",
				log: Rc::clone(&log),
				take_press: true,
			})
			.key("inner"),
		)
	})
}

fn press_key<A: lintel_core::app::App>(app: &mut lintel_core::runtime::Runtime<A>, key: Key) {
	app.handle_event(Event::Key(KeyEvent::press(key)));
}

#[test]
fn a_held_key_is_released_to_the_focused_widget_and_its_ancestors() {
	let log = Log::default();
	let mut app = app(&log);
	let at = centre(id_rect(&mut app, 1));
	// Focus the inner widget with a press and release, then hold Space.
	app.handle_event(Event::PointerPressed {
		pos: at,
		button: PointerButton::Primary,
	});
	app.handle_event(Event::PointerReleased {
		pos: at,
		button: PointerButton::Primary,
	});
	lines(&log);
	press_key(&mut app, Key::Space);
	lines(&log);
	app.handle_event(Event::WindowFocused(false));
	let seen = lines(&log);
	assert_eq!(
		seen,
		[
			"inner key Space pressed=false repeat=false mods=false",
			"outer key Space pressed=false repeat=false mods=false"
		]
	);
}

#[test]
fn each_held_key_is_released_once_and_the_set_empties() {
	let log = Log::default();
	let mut app = app(&log);
	let at = centre(id_rect(&mut app, 1));
	app.handle_event(Event::PointerPressed {
		pos: at,
		button: PointerButton::Primary,
	});
	app.handle_event(Event::PointerReleased {
		pos: at,
		button: PointerButton::Primary,
	});
	press_key(&mut app, Key::Space);
	press_key(&mut app, Key::Space); // a second press of the same key is still one hold
	press_key(&mut app, Key::Enter);
	app.handle_event(Event::Key(KeyEvent {
		pressed: false,
		..KeyEvent::press(Key::Enter)
	}));
	lines(&log);
	app.handle_event(Event::WindowFocused(false));
	let released: Vec<_> = lines(&log)
		.into_iter()
		.filter(|line| line.starts_with("inner"))
		.collect();
	assert_eq!(
		released,
		["inner key Space pressed=false repeat=false mods=false"]
	);
	// Nothing is left: a second loss, and an interruption, send nothing.
	app.handle_event(Event::WindowFocused(true));
	app.handle_event(Event::WindowFocused(false));
	app.handle_event(Event::InputInterrupted);
	assert!(lines(&log).is_empty());
}

#[test]
fn a_pressed_pointer_gets_a_pointer_up_and_no_click() {
	let log = Log::default();
	let mut app = app(&log);
	let at = centre(id_rect(&mut app, 1));
	app.handle_event(Event::PointerPressed {
		pos: at,
		button: PointerButton::Primary,
	});
	let moved = Point::new(at.x + 3.0, at.y + 2.0);
	app.handle_event(Event::PointerMoved { pos: moved });
	lines(&log);
	app.handle_event(Event::WindowFocused(false));
	assert_eq!(
		lines(&log),
		[format!("inner up Primary at {:.0},{:.0}", moved.x, moved.y)]
	);
	// The release that never comes does not click either.
	app.handle_event(Event::PointerReleased {
		pos: at,
		button: PointerButton::Primary,
	});
	assert!(lines(&log).is_empty());
}

#[test]
fn the_held_button_is_the_one_delivered() {
	let log = Log::default();
	let mut app = app(&log);
	let at = centre(id_rect(&mut app, 1));
	app.handle_event(Event::PointerPressed {
		pos: at,
		button: PointerButton::Secondary,
	});
	lines(&log);
	app.handle_event(Event::InputInterrupted);
	let seen = lines(&log);
	assert_eq!(seen.len(), 1);
	assert!(seen[0].starts_with("inner up Secondary"), "{seen:?}");
}

#[test]
fn nothing_is_sent_when_nothing_is_held() {
	let log = Log::default();
	let mut app = app(&log);
	app.handle_event(Event::WindowFocused(false));
	app.handle_event(Event::InputInterrupted);
	assert!(lines(&log).is_empty());
}

#[test]
fn a_released_press_is_not_released_again() {
	let log = Log::default();
	let mut app = app(&log);
	let at = centre(id_rect(&mut app, 1));
	app.handle_event(Event::PointerPressed {
		pos: at,
		button: PointerButton::Primary,
	});
	app.handle_event(Event::PointerReleased {
		pos: at,
		button: PointerButton::Primary,
	});
	press_key(&mut app, Key::Space);
	app.handle_event(Event::Key(KeyEvent {
		pressed: false,
		..KeyEvent::press(Key::Space)
	}));
	lines(&log);
	app.handle_event(Event::WindowFocused(false));
	assert!(lines(&log).is_empty());
}

#[test]
fn an_interruption_releases_like_a_focus_loss() {
	let log = Log::default();
	let mut app = app(&log);
	let at = centre(id_rect(&mut app, 1));
	app.handle_event(Event::PointerPressed {
		pos: at,
		button: PointerButton::Primary,
	});
	press_key(&mut app, Key::Space);
	lines(&log);
	app.handle_event(Event::InputInterrupted);
	let seen = lines(&log);
	assert!(
		seen.iter()
			.any(|line| line.contains("key Space pressed=false"))
	);
	assert!(seen.iter().any(|line| line.starts_with("inner up")));
	assert!(!seen.iter().any(|line| line.contains("click")));
}

#[test]
fn shift_on_its_own_is_a_key_that_leaves_the_focus_ring_and_the_modifiers_alone() {
	let log = Log::default();
	let mut app = app(&log);
	let at = centre(id_rect(&mut app, 1));
	app.handle_event(Event::PointerPressed {
		pos: at,
		button: PointerButton::Primary,
	});
	app.handle_event(Event::PointerReleased {
		pos: at,
		button: PointerButton::Primary,
	});
	lines(&log);
	assert!(!app.focus_visible());
	press_key(&mut app, Key::Shift);
	assert!(!app.focus_visible(), "Shift-click shows no focus ring");
	assert_eq!(
		lines(&log),
		[
			"inner key Shift pressed=true repeat=false mods=false",
			"outer key Shift pressed=true repeat=false mods=false",
		]
	);
	// The window going away releases it, as it does any held key.
	app.handle_event(Event::WindowFocused(false));
	assert_eq!(
		lines(&log),
		[
			"inner key Shift pressed=false repeat=false mods=false",
			"outer key Shift pressed=false repeat=false mods=false",
		]
	);
}
