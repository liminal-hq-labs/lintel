// Shared test app and helpers.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A probe app whose view is a closure, and helpers to script events against a runtime.

#![allow(dead_code)]

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Event, Key, KeyEvent, PointerButton};
use lintel_core::geometry::{Point, Rect, Size};
use lintel_core::runtime::Runtime;
use lintel_core::task::Task;
use lintel_core::testing::FakeMeasure;
use lintel_i18n::{UiText, msg, t};
use lintel_tokens::{Theme, ThemeId};

/// What the probe's widgets send.
#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
	Pressed(&'static str),
	Line(String),
}

/// An app that logs every message and builds its view from a closure of that log.
pub struct Probe<F> {
	pub log: Vec<Msg>,
	pub build: F,
}

impl<F: Fn(&[Msg]) -> Element<Msg> + 'static> App for Probe<F> {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		(self.build)(&self.log)
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

pub fn runtime<F: Fn(&[Msg]) -> Element<Msg> + 'static>(build: F) -> Runtime<Probe<F>> {
	let theme = Theme::load(ThemeId::Afterglow).expect("the default theme loads");
	let mut runtime = Runtime::new(
		Probe {
			log: Vec::new(),
			build,
		},
		theme,
		FakeMeasure,
	);
	runtime.set_viewport(Size::new(400.0, 300.0), 1.0);
	runtime
}

pub fn centre(rect: Rect) -> Point {
	Point::new((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0)
}

pub fn click<A: App>(runtime: &mut Runtime<A>, at: Point) {
	runtime.handle_event(Event::PointerPressed {
		pos: at,
		button: PointerButton::Primary,
	});
	runtime.handle_event(Event::PointerReleased {
		pos: at,
		button: PointerButton::Primary,
	});
}

pub fn press<A: App>(runtime: &mut Runtime<A>, key: Key) {
	runtime.handle_event(Event::Key(KeyEvent::press(key)));
}

/// Compares `actual` with `tests/golden/<name>`; `LINTEL_UPDATE_GOLDEN=1` rewrites the file.
pub fn assert_golden(name: &str, actual: &str) {
	let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("tests/golden")
		.join(name);
	if std::env::var_os("LINTEL_UPDATE_GOLDEN").is_some() {
		std::fs::write(&path, actual).expect("the golden is writable");
		return;
	}
	let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| {
		panic!(
			"{} is missing; run with LINTEL_UPDATE_GOLDEN=1",
			path.display()
		)
	});
	assert_eq!(
		actual, expected,
		"{name} differs; LINTEL_UPDATE_GOLDEN=1 rewrites it"
	);
}

/// The box of the `n`th focusable widget (the last one when `n` is past the end).
pub fn focus_rect<A: App>(runtime: &mut Runtime<A>, n: usize) -> Rect {
	let order = runtime.focus_order();
	let id = order[n.min(order.len() - 1)];
	runtime.rect_of(id).expect("the widget has a box")
}

/// The box of the `n`th widget in tree order.
pub fn id_rect<A: App>(runtime: &mut Runtime<A>, n: usize) -> Rect {
	let id = runtime.ids()[n];
	runtime.rect_of(id).expect("the widget has a box")
}
