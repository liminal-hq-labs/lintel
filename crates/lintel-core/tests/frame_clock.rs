// Tests of the frame clock: frame requests, the time widgets read and reduced motion.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tests of the frame clock: widgets ask for frames while they animate, the shell passes the time
//! in, an idle window asks for nothing and reduced motion collapses every animation.

mod common;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use common::{Msg, runtime};
use lintel_core::anim::{AnimCx, Tween};
use lintel_core::element::Element;
use lintel_core::event::WidgetEvent;
use lintel_core::geometry::Size;
use lintel_core::layout::column;
use lintel_core::task::Command;
use lintel_core::widget::{Bounds, EventCx, MeasureCx, PaintCx, Widget};

/// Records what it saw each time it paints and keeps asking for frames while it runs.
struct Cycler {
	seen: Rc<RefCell<Vec<f32>>>,
	period_ms: u32,
}

impl Widget<Msg> for Cycler {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(40.0, 10.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let position = cx.cycle(self.period_ms);
		self.seen.borrow_mut().push(position);
	}
}

/// A tween started by a click, read in paint.
struct Fader {
	started: Rc<Cell<Option<Duration>>>,
	seen: Rc<RefCell<Vec<f32>>>,
}

impl Widget<Msg> for Fader {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(40.0, 10.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		if let Some(start) = self.started.get() {
			let progress = cx.animate(Tween::new(start, 100));
			self.seen.borrow_mut().push(progress);
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		if matches!(event, WidgetEvent::PointerDown { .. }) {
			self.started.set(Some(cx.frame_time()));
			cx.request_frame();
			cx.consume();
		}
	}
}

fn ms(value: u64) -> Duration {
	Duration::from_millis(value)
}

#[test]
fn an_animating_widget_keeps_frames_coming_with_the_time_it_is_given() {
	let seen = Rc::new(RefCell::new(Vec::new()));
	let probe = Rc::clone(&seen);
	let mut app = runtime(move |_| {
		column([Element::new(Cycler {
			seen: Rc::clone(&probe),
			period_ms: 1000,
		})])
	});
	app.frame();
	assert!(
		app.wants_frame(),
		"painting an animation asks for the next frame"
	);
	assert!(app.outcome().redraw);
	for time in [250, 500, 1250] {
		assert!(app.advance(ms(time)).redraw);
		app.frame();
	}
	assert_eq!(*seen.borrow(), vec![0.0, 0.25, 0.5, 0.25]);
	assert_eq!(app.frame_time(), ms(1250));
}

#[test]
fn time_never_runs_backwards() {
	let mut app = runtime(|_| column([]));
	app.advance(ms(500));
	app.advance(ms(100));
	assert_eq!(app.frame_time(), ms(500));
}

#[test]
fn an_idle_window_asks_for_no_frames() {
	let mut app = runtime(|_| column([]));
	app.frame();
	assert!(!app.wants_frame());
	assert!(!app.outcome().redraw);
	let paints = app.stats().paints;
	app.advance(ms(16));
	assert!(!app.outcome().redraw);
	app.frame();
	assert_eq!(
		app.stats().paints,
		paints,
		"advancing with nothing asked paints nothing"
	);
}

#[test]
fn a_tween_runs_to_its_end_and_then_the_frames_stop() {
	let started = Rc::new(Cell::new(None));
	let seen = Rc::new(RefCell::new(Vec::new()));
	let (started_probe, seen_probe) = (Rc::clone(&started), Rc::clone(&seen));
	let mut app = runtime(move |_| {
		column([Element::new(Fader {
			started: Rc::clone(&started_probe),
			seen: Rc::clone(&seen_probe),
		})])
	});
	app.frame();
	app.advance(ms(1000));
	let at = common::centre(common::id_rect(&mut app, 1));
	app.handle_event(lintel_core::event::Event::PointerPressed {
		pos: at,
		button: lintel_core::event::PointerButton::Primary,
	});
	assert!(app.wants_frame(), "an event can ask for a frame too");
	assert_eq!(started.get(), Some(ms(1000)));
	for time in [1050, 1100, 1150] {
		app.advance(ms(time));
		app.frame();
	}
	let seen = seen.borrow();
	assert!(seen[0] > 0.0 && seen[0] < 1.0);
	assert_eq!(*seen.last().expect("painted"), 1.0);
	drop(seen);
	assert!(!app.wants_frame(), "a finished tween asks for nothing more");
	assert!(!app.outcome().redraw);
}

#[test]
fn reduced_motion_finishes_every_animation_and_asks_for_no_frames() {
	let cycles = Rc::new(RefCell::new(Vec::new()));
	let probe = Rc::clone(&cycles);
	let mut app = runtime(move |_| {
		column([Element::new(Cycler {
			seen: Rc::clone(&probe),
			period_ms: 1000,
		})])
	});
	app.set_reduced_motion(true);
	app.advance(ms(250));
	app.frame();
	assert_eq!(*cycles.borrow(), vec![lintel_core::anim::CYCLE_REST]);
	assert!(!app.wants_frame());

	let started = Rc::new(Cell::new(Some(ms(0))));
	let seen = Rc::new(RefCell::new(Vec::new()));
	let (started_probe, seen_probe) = (Rc::clone(&started), Rc::clone(&seen));
	let mut app = runtime(move |_| {
		column([Element::new(Fader {
			started: Rc::clone(&started_probe),
			seen: Rc::clone(&seen_probe),
		})])
	});
	app.set_reduced_motion(true);
	app.frame();
	assert_eq!(*seen.borrow(), vec![1.0]);
	assert!(!app.wants_frame());
}

#[test]
fn an_update_can_request_a_frame_with_a_command() {
	use lintel_core::app::App;
	use lintel_core::runtime::Runtime;
	use lintel_core::task::Task;

	struct Pulse;
	impl App for Pulse {
		type Msg = ();
		fn update(&mut self, _: ()) -> Task<()> {
			Task::command(Command::RequestFrame)
		}
		fn view(&self) -> Element<()> {
			column([])
		}
		fn title(&self) -> lintel_i18n::UiText {
			lintel_i18n::t(lintel_i18n::msg::COMMON_OK)
		}
	}
	let theme = lintel_tokens::Theme::load(lintel_tokens::ThemeId::Afterglow).expect("loads");
	let mut app = Runtime::new(Pulse, theme, lintel_core::testing::FakeMeasure);
	app.frame();
	assert!(!app.wants_frame());
	app.dispatch(());
	assert!(app.wants_frame());
	assert!(app.take_commands().is_empty(), "the shell never sees it");
	app.advance(ms(16));
	app.frame();
	assert!(!app.wants_frame());
}
