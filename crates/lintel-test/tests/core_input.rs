// Core input through the harness: click counts, the pointer, cursors and label wrapping.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The four core additions driven through the harness: `EventCx::click_count` and `pointer`,
//! `Widget::cursor` read back with `Harness::cursor`, and `Label::wrap` with `Bounds::min_content`.
//! The wrapped label's goldens are `tests/golden/widgets/label-wrap-*`.

use lintel_core::app::App;
use lintel_core::cursor::{CursorCx, CursorShape};
use lintel_core::element::Element;
use lintel_core::event::{Event, Modifiers, PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Size};
use lintel_core::layout::{Align, Dim, Padding, Space, column, row};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::task::Task;
use lintel_core::widget::{Bounds, EventCx, MeasureCx, Widget};
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_widgets::title_bar::TitleBar;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Count(u8),
	Wheel(Option<(i32, i32)>),
}

/// A 100 by 40 box that reports the click count of each press and where the wheel turned, asks
/// for a cross hair while Shift is held and a grabbing hand while pressed.
#[derive(Clone)]
struct Zone;

impl Widget<Msg> for Zone {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(100.0, 40.0)
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown { .. } => {
				cx.consume();
				cx.emit(Msg::Count(cx.click_count()));
			}
			WidgetEvent::Wheel { .. } => {
				let at = cx.pointer().map(|p| (p.x as i32, p.y as i32));
				cx.emit(Msg::Wheel(at));
			}
			_ => {}
		}
	}

	fn cursor(&self, cx: &CursorCx<'_>, _pos: Point) -> Option<CursorShape> {
		if cx.interaction().pressed {
			Some(CursorShape::Grabbing)
		} else if cx.modifiers().shift {
			Some(CursorShape::Crosshair)
		} else {
			Some(CursorShape::Grab)
		}
	}
}

#[derive(Default)]
struct Pad {
	log: Vec<Msg>,
}

impl App for Pad {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([Element::new(Zone).key("zone")]).align(Align::Start)
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

#[test]
fn a_double_click_reaches_the_widget_as_a_count_of_two() {
	let mut ui = Harness::new(Pad::default());
	ui.double_click(50.0, 20.0);
	assert_eq!(ui.app().log, [Msg::Count(1), Msg::Count(2)]);
}

#[test]
fn time_between_clicks_ends_the_run() {
	let mut ui = Harness::new(Pad::default());
	ui.click(50.0, 20.0).advance(600);
	ui.click(50.0, 20.0);
	assert_eq!(ui.app().log, [Msg::Count(1), Msg::Count(1)]);
}

#[test]
fn a_middle_click_counts_apart_from_the_primary_button() {
	let mut ui = Harness::new(Pad::default());
	ui.click(50.0, 20.0);
	ui.press_button(50.0, 20.0, PointerButton::Middle);
	assert_eq!(ui.app().log, [Msg::Count(1), Msg::Count(1)]);
}

#[test]
fn the_wheel_knows_where_the_pointer_is() {
	let mut ui = Harness::new(Pad::default());
	ui.wheel(30.0, 12.0, 0.0, 10.0);
	assert_eq!(ui.app().log, [Msg::Wheel(Some((30, 12)))]);
}

#[test]
fn the_cursor_follows_the_pointer_the_modifiers_and_a_drag() {
	let mut ui = Harness::new(Pad::default());
	assert_eq!(ui.cursor(), CursorShape::Default);
	ui.hover(50.0, 20.0);
	assert_eq!(ui.cursor(), CursorShape::Grab);
	ui.event(Event::ModifiersChanged(Modifiers::SHIFT));
	ui.hover(51.0, 20.0);
	assert_eq!(ui.cursor(), CursorShape::Crosshair);
	ui.event(Event::ModifiersChanged(Modifiers::NONE));
	ui.hover(52.0, 20.0);
	assert_eq!(ui.cursor(), CursorShape::Grab);
	ui.press_pointer(52.0, 20.0);
	assert_eq!(ui.cursor(), CursorShape::Grabbing);
	ui.hover(300.0, 200.0);
	assert_eq!(
		ui.cursor(),
		CursorShape::Grabbing,
		"a held press keeps its cursor outside the widget"
	);
	ui.release_pointer(300.0, 200.0);
	assert_eq!(ui.cursor(), CursorShape::Default);
	ui.hover(50.0, 20.0).leave();
	assert_eq!(ui.cursor(), CursorShape::Default);
}

#[test]
fn a_drag_runs_the_press_the_moves_and_the_release() {
	let mut ui = Harness::new(Pad::default());
	ui.drag(Point::new(10.0, 10.0), Point::new(90.0, 30.0), 4);
	assert_eq!(ui.app().log, [Msg::Count(1)]);
	assert_eq!(
		ui.cursor(),
		CursorShape::Grab,
		"the pointer ends over the zone"
	);
}

// --- Label wrapping ---------------------------------------------------------------------------

/// A column of a wrapping label above a button-sized spacer, as Platen's settings column has.
struct Wrapped {
	wrap: bool,
	long: bool,
}

impl App for Wrapped {
	type Msg = Msg;

	fn update(&mut self, _message: Msg) -> Task<Msg> {
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let text = if self.long {
			t(msg::GALLERY_ABOUT_SUMMARY)
		} else {
			t(msg::COMMON_OK)
		};
		column([Label::new(text).wrap(self.wrap).into()])
			.padding(Padding::all(Space::S3))
			.align(Align::Stretch)
			.width(Dim::Percent(100.0))
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

/// The box of the label, the first widget inside the root column.
fn label_rect(ui: &mut Harness<Wrapped>) -> lintel_core::geometry::Rect {
	let id = ui.runtime().ids()[1];
	ui.runtime().rect_of(id).expect("the label has a box")
}

fn wrapped(locale: &str) -> Harness<Wrapped> {
	Harness::builder()
		.size(240.0, 240.0)
		.locale(locale)
		.build(Wrapped {
			wrap: true,
			long: true,
		})
}

#[test]
fn a_wrapped_label_fills_the_column_and_grows_downward() {
	let mut ui = wrapped("en-CA");
	let rect = label_rect(&mut ui);
	assert!(
		rect.x1 <= 240.0,
		"the label reaches {} in a 240 px column",
		rect.x1
	);
	assert!(
		rect.height() > 3.0 * 18.0,
		"it wraps onto several lines: {}",
		rect.height()
	);
}

#[test]
fn a_wrapped_label_in_the_pseudo_locales_stays_in_the_column() {
	for locale in ["en-XA", "ar-XB"] {
		let mut ui = wrapped(locale);
		let rect = label_rect(&mut ui);
		assert!(rect.x1 <= 240.0, "{locale}: the label reaches {}", rect.x1);
		assert!(rect.x0 >= 0.0, "{locale}: the label starts at {}", rect.x0);
	}
}

#[test]
fn the_wrapped_label_goldens() {
	for (locale, name) in [
		("en-CA", "widgets/label-wrap-en-ca"),
		("en-XA", "widgets/label-wrap-en-xa"),
		("ar-XB", "widgets/label-wrap-ar-xb"),
	] {
		let mut ui = wrapped(locale);
		ui.assert_png(name, 1.0).assert_png(name, 2.0);
	}
}

/// A title bar above a settings body whose label wraps, in a window narrower than the label.
struct Settings {
	wrap: bool,
}

impl App for Settings {
	type Msg = Msg;

	fn update(&mut self, _message: Msg) -> Task<Msg> {
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([
			TitleBar::new().title(t(msg::COMMON_OK)).into(),
			row([
				Label::new(t(msg::GALLERY_ABOUT_SUMMARY))
					.wrap(self.wrap)
					.tone(LabelTone::Muted)
					.into(),
				Element::new(Zone),
			])
			.gap(Space::S3)
			.padding(Padding::all(Space::S4))
			.grow(1.0),
		])
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

#[test]
fn a_wrapped_label_keeps_the_title_bar_and_its_neighbour_inside_a_narrow_window() {
	let mut ui = Harness::builder()
		.size(240.0, 300.0)
		.build(Settings { wrap: true });
	let close = ui.rect_named("Close");
	assert!(
		close.x1 <= 240.0,
		"the close button reaches {} in a 240 px window",
		close.x1
	);
	// The widget beside the label is pushed past the window's edge when the label cannot shrink.
	let ids = ui.runtime().ids();
	let beside = ui
		.runtime()
		.rect_of(*ids.last().expect("a last widget"))
		.expect("a box");
	assert!(
		beside.x1 <= 240.0,
		"the widget beside the label reaches {} in a 240 px window",
		beside.x1
	);
}

#[test]
fn a_label_that_does_not_wrap_still_pushes_its_neighbour_out() {
	let mut ui = Harness::builder()
		.size(240.0, 300.0)
		.build(Settings { wrap: false });
	let ids = ui.runtime().ids();
	let beside = ui
		.runtime()
		.rect_of(*ids.last().expect("a last widget"))
		.expect("a box");
	assert!(
		beside.x1 > 240.0,
		"without `wrap` a label's least width is its one-line width ({})",
		beside.x1
	);
}
