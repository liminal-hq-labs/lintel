// Tests of the runtime's settle seam: whether it has anything left to do.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `Runtime::is_settled` and `pending_len` are what the drive interface waits on after an input:
//! a click with no task settles at once, a message posted through a proxy (or an animation that
//! wants a frame) does not, and each message costs one rebuild.

mod common;

use std::time::Duration;

use common::{Msg, centre, click, runtime};
use lintel_core::anim::AnimCx;
use lintel_core::element::Element;
use lintel_core::geometry::Size;
use lintel_core::layout::column;
use lintel_core::reference::Button;
use lintel_core::widget::{Bounds, MeasureCx, PaintCx, Widget};
use lintel_i18n::{msg, t};

fn pressable() -> lintel_core::runtime::Runtime<impl lintel_core::app::App<Msg = Msg>> {
	runtime(|_| {
		column([Button::new(t(msg::COMMON_OK))
			.on_press(Msg::Pressed("go"))
			.into()])
	})
}

#[test]
fn a_click_with_no_task_leaves_the_runtime_settled() {
	let mut app = pressable();
	let button = app.focus_order()[0];
	let at = centre(app.rect_of(button).expect("a box"));
	click(&mut app, at);
	assert!(app.is_settled());
	assert_eq!(app.pending_len(), 0);
}

#[test]
fn a_message_from_a_proxy_is_pending_until_it_is_pumped() {
	let mut app = pressable();
	assert!(app.is_settled());
	assert!(app.proxy().send(Msg::Line("from a task".into())));
	assert!(!app.is_settled());
	assert_eq!(app.pending_len(), 1);
	app.pump();
	assert!(app.is_settled());
	assert_eq!(app.stats().updates, 1, "the message ran");
}

#[test]
fn each_message_costs_one_rebuild() {
	let mut app = pressable();
	app.frame();
	let before = app.stats();
	app.dispatch(Msg::Line("one".into()));
	app.frame();
	let after = app.stats();
	assert_eq!(after.updates, before.updates + 1);
	assert_eq!(after.rebuilds, before.rebuilds + 1);
}

/// Asks for frames while it paints, as a running animation does.
struct Spinner;

impl Widget<Msg> for Spinner {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(20.0, 20.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		cx.cycle(1000);
	}
}

#[test]
fn an_animation_that_wants_a_frame_is_not_settled() {
	let mut app = runtime(|_| column([Element::new(Spinner)]));
	app.frame();
	assert!(!app.is_settled(), "the spinner asked for another frame");
	app.advance(Duration::from_millis(16));
	app.frame();
	assert!(!app.is_settled());
}
