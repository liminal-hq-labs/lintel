// Tests of focus, layout, accessibility, state, events and tasks through a headless runtime.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tests of focus, layout, accessibility, state, events and tasks through a headless runtime.

mod common;

use accesskit::{Action, Role};
use common::{Msg, assert_golden, centre, click, press, runtime};
use lintel_core::a11y;
use lintel_core::element::Element;
use lintel_core::event::{Event, ImeEvent, Key, KeyEvent, Modifiers, PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Size, Vec2};
use lintel_core::layout::{
	Align, Dim, Padding, Space, Track, column, grid, row, scroll, spacer, stack,
};
use lintel_core::reference::{Button, ButtonKind, Label};
use lintel_core::state::ScrollState;
use lintel_core::task::{Command, Task};
use lintel_core::widget::{Access, AccessCx, Bounds, EventCx, MeasureCx, Widget};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::{Direction, UiText, msg, t};

fn ok() -> Element<Msg> {
	Button::new(t(msg::COMMON_OK))
		.on_press(Msg::Pressed("ok"))
		.into()
}

fn cancel() -> Element<Msg> {
	Button::new(t(msg::COMMON_CANCEL))
		.on_press(Msg::Pressed("cancel"))
		.into()
}

fn close() -> Element<Msg> {
	Button::new(t(msg::COMMON_CLOSE))
		.on_press(Msg::Pressed("close"))
		.into()
}

fn three_buttons() -> Element<Msg> {
	column([row([ok(), cancel(), close()])])
}

// --- Focus ---------------------------------------------------------------------------------

#[test]
fn tab_walks_the_focusable_widgets_in_tree_order_and_wraps() {
	let mut app = runtime(|_| three_buttons());
	let order = app.focus_order();
	assert_eq!(order.len(), 3);
	assert_eq!(app.focused(), None);
	for expected in order.iter().chain(order.first()) {
		press(&mut app, Key::Tab);
		assert_eq!(app.focused(), Some(*expected));
	}
}

#[test]
fn shift_tab_walks_backwards_and_wraps() {
	let mut app = runtime(|_| three_buttons());
	let order = app.focus_order();
	let back = KeyEvent::press(Key::Tab).with(Modifiers::SHIFT);
	app.handle_event(Event::Key(back.clone()));
	assert_eq!(app.focused(), Some(order[2]));
	app.handle_event(Event::Key(back.clone()));
	assert_eq!(app.focused(), Some(order[1]));
	app.handle_event(Event::Key(back.clone()));
	app.handle_event(Event::Key(back));
	assert_eq!(app.focused(), Some(order[2]));
}

#[test]
fn disabled_widgets_and_what_is_inside_them_are_skipped() {
	let mut app = runtime(|_| column([ok(), column([cancel()]).disabled(true), close()]));
	assert_eq!(app.focus_order().len(), 2);
	press(&mut app, Key::Tab);
	press(&mut app, Key::Tab);
	press(&mut app, Key::Tab);
	assert_eq!(app.focused(), Some(app.focus_order()[0]));
}

#[test]
fn the_ring_shows_after_the_keyboard_and_not_after_a_click() {
	let mut app = runtime(|_| three_buttons());
	let ring = |dump: &str| {
		dump.lines()
			.filter(|line| line.contains("stroke") && line.contains("w=2 "))
			.count()
	};
	assert_eq!(ring(&app.frame().describe()), 0);

	press(&mut app, Key::Tab);
	assert!(app.focus_visible());
	let with_ring = app.frame().describe();
	assert_eq!(ring(&with_ring), 1);
	let accent = app.theme().chrome.focus_ring.to_hex();
	assert!(
		with_ring.contains(&accent),
		"the ring is the focus-ring role: {with_ring}"
	);

	let target = common::focus_rect(&mut app, 1);
	click(&mut app, centre(target));
	assert_eq!(app.focused(), Some(app.focus_order()[1]));
	assert!(!app.focus_visible(), "a click focuses without the ring");
	assert_eq!(ring(&app.frame().describe()), 0);
}

#[test]
fn a_click_on_empty_space_clears_focus() {
	let mut app = runtime(|_| three_buttons());
	press(&mut app, Key::Tab);
	click(&mut app, Point::new(390.0, 290.0));
	assert_eq!(app.focused(), None);
}

#[test]
fn focus_survives_a_rebuild_and_goes_when_its_widget_does() {
	let mut app = runtime(|log| {
		if log.contains(&Msg::Line(String::new())) {
			column([ok()])
		} else {
			three_buttons()
		}
	});
	press(&mut app, Key::Tab);
	press(&mut app, Key::Tab);
	let focused = app.focused();
	app.dispatch(Msg::Pressed("x"));
	assert_eq!(app.focused(), focused);
	app.dispatch(Msg::Line(String::new()));
	assert_eq!(app.focused(), None, "the second button is gone");
}

// --- Right to left --------------------------------------------------------------------------

#[test]
fn a_row_runs_left_to_right_and_mirrors_to_right_to_left() {
	let mut app = runtime(|_| three_buttons());
	app.set_direction(Direction::LeftToRight);
	let ids: Vec<_> = app.focus_order();
	let ltr: Vec<_> = ids
		.iter()
		.map(|id| app.rect_of(*id).expect("rect"))
		.collect();
	assert_eq!(ltr[0].x0, 0.0);
	assert!(
		ltr[0].x1 <= ltr[1].x0 && ltr[1].x1 <= ltr[2].x0,
		"left to right: {ltr:?}"
	);

	app.set_direction(Direction::RightToLeft);
	let rtl: Vec<_> = ids
		.iter()
		.map(|id| app.rect_of(*id).expect("rect"))
		.collect();
	assert_eq!(rtl[0].x1, 400.0, "the first button sits at the right edge");
	assert!(
		rtl[2].x1 <= rtl[1].x0 && rtl[1].x1 <= rtl[0].x0,
		"right to left: {rtl:?}"
	);
	for (left, right) in ltr.iter().zip(&rtl) {
		assert_eq!(left.width(), right.width(), "mirroring keeps sizes");
		assert_eq!(left.y0, right.y0);
		assert_eq!(left.x0 + right.x1, 400.0, "each box is the mirror image");
	}
	// Tab order is reading order, not screen order.
	assert_eq!(app.focus_order(), ids);
}

#[test]
fn start_padding_and_alignment_follow_the_reading_direction() {
	let build = |_: &[Msg]| {
		column([ok().width(Dim::Px(60.0)).align_self(Align::Start)])
			.padding(Padding {
				start: Space::S4,
				end: Space::None,
				top: Space::S2,
				bottom: Space::None,
			})
			.align(Align::Start)
	};
	let mut app = runtime(build);
	app.set_direction(Direction::LeftToRight);
	let id = app.focus_order()[0];
	let ltr = app.rect_of(id).expect("rect");
	assert_eq!((ltr.x0, ltr.y0), (16.0, 8.0));
	app.set_direction(Direction::RightToLeft);
	let rtl = app.rect_of(id).expect("rect");
	assert_eq!((rtl.x1, rtl.y0), (384.0, 8.0));
}

#[test]
fn a_grid_reverses_its_columns_and_a_stack_aligns_to_the_start() {
	let build = |_: &[Msg]| {
		column([
			grid(
				[Track::Px(100.0), Track::Fr(1.0)],
				[ok(), cancel(), close()],
			),
			stack([ok().width(Dim::Px(50.0)).justify_self(Align::Start)]),
		])
	};
	let mut app = runtime(build);
	app.set_direction(Direction::LeftToRight);
	let ids = app.focus_order();
	assert_eq!(app.rect_of(ids[0]).expect("rect").x0, 0.0);
	assert_eq!(app.rect_of(ids[3]).expect("rect").x0, 0.0);
	app.set_direction(Direction::RightToLeft);
	assert_eq!(app.rect_of(ids[0]).expect("rect").x1, 400.0);
	assert_eq!(
		app.rect_of(ids[1]).expect("rect").x0,
		0.0,
		"the free column is now on the left"
	);
	assert_eq!(app.rect_of(ids[3]).expect("rect").x1, 400.0);
}

#[test]
fn a_spacer_pushes_the_rest_to_the_far_edge() {
	let mut app = runtime(|_| column([row([ok(), spacer(), cancel()])]));
	let ids = app.focus_order();
	assert_eq!(app.rect_of(ids[1]).expect("rect").x1, 400.0);
	app.set_direction(Direction::RightToLeft);
	assert_eq!(app.rect_of(ids[1]).expect("rect").x0, 0.0);
}

#[test]
fn text_in_a_right_to_left_label_starts_at_the_right() {
	let mut app = runtime(|_| column([Label::new(t(msg::COMMON_OK)).into()]));
	app.set_direction(Direction::RightToLeft);
	let dump = app.frame().describe();
	// FakeMeasure: two characters at 13 px are 13 wide, so a start-aligned run begins at 387.
	assert!(dump.contains("glyphs 2 size=13 at (387,"), "{dump}");
	app.set_direction(Direction::LeftToRight);
	assert!(app.frame().describe().contains("glyphs 2 size=13 at (0,"));
}

// --- Accessibility --------------------------------------------------------------------------

fn reference_page(_: &[Msg]) -> Element<Msg> {
	column([
		Label::heading(t(msg::COMMON_OK)).into(),
		Label::new(t(msg::GREETING).arg("name", "Ada")).into(),
		row([
			Button::new(t(msg::COMMON_OK))
				.kind(ButtonKind::Primary)
				.on_press(Msg::Pressed("ok"))
				.into(),
			cancel(),
			Button::<Msg>::new(t(msg::COMMON_CLOSE)).into(),
		])
		.gap(Space::S2),
	])
	.padding(Padding::all(Space::S4))
	.gap(Space::S2)
}

#[test]
fn the_reference_widgets_make_this_accessibility_tree() {
	let mut app = runtime(reference_page);
	press(&mut app, Key::Tab);
	let update = app.accessibility();
	assert!(update.tree.is_some(), "the first update describes the tree");
	let dump = a11y::dump(&update);
	assert_golden("reference-widgets.a11y.txt", &dump);
	assert!(a11y::unnamed_focusable(&update).is_empty());
	assert!(app.accessibility().tree.is_none(), "later updates do not");
}

#[test]
fn a_disabled_button_is_reported_disabled_and_cannot_be_focused_by_assistive_technology() {
	let mut app = runtime(|_| column([ok().disabled(true)]));
	let update = app.accessibility();
	let button = update
		.nodes
		.iter()
		.find(|(_, node)| node.role() == Role::Button)
		.expect("a button");
	assert!(button.1.is_disabled());
	assert!(!button.1.supports_action(Action::Focus));
}

#[test]
fn assistive_technology_can_focus_and_click() {
	let mut app = runtime(|_| three_buttons());
	let update = app.accessibility();
	let second = update
		.nodes
		.iter()
		.filter(|(_, node)| node.role() == Role::Button)
		.map(|(id, _)| *id)
		.find(|id| *id == a11y::node_id(app.focus_order()[1]))
		.expect("the second button has a node");
	app.access_action(second, Action::Focus, None);
	assert_eq!(app.focused(), Some(app.focus_order()[1]));
	assert_eq!(app.accessibility().focus, second);
	app.access_action(second, Action::Click, None);
	assert_eq!(app.app().log, vec![Msg::Pressed("cancel")]);
}

#[test]
fn the_window_node_is_the_focus_when_nothing_is() {
	let mut app = runtime(|_| three_buttons());
	assert_eq!(app.accessibility().focus, a11y::WINDOW_NODE);
}

/// A widget that is focusable and has no name, which the check must catch.
struct Nameless;

impl Widget<Msg> for Nameless {
	fn measure(&self, _: &MeasureCx<'_>, _: Bounds) -> Size {
		Size::new(10.0, 10.0)
	}

	fn focusable(&self) -> bool {
		true
	}

	fn access(&self, _: &AccessCx<'_>) -> Option<Access> {
		Some(Access::new(accesskit::Node::new(Role::Button)))
	}
}

#[test]
fn the_name_check_finds_a_focusable_node_without_one() {
	let mut app = runtime(|_| column([Element::new(Nameless)]));
	let problems = a11y::unnamed_focusable(&app.accessibility());
	assert_eq!(problems.len(), 1, "{problems:?}");
}

// --- State ----------------------------------------------------------------------------------

#[derive(Default)]
struct Taps(u32);

/// A widget with state of its own: counts its clicks in the state map.
struct Tally;

impl Widget<Msg> for Tally {
	fn measure(&self, _: &MeasureCx<'_>, _: Bounds) -> Size {
		Size::new(40.0, 20.0)
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown { .. } => cx.consume(),
			WidgetEvent::Click { .. } => {
				cx.state_mut::<Taps>().0 += 1;
				cx.consume();
			}
			_ => {}
		}
	}
}

fn taps<A: lintel_core::app::App>(
	app: &lintel_core::runtime::Runtime<A>,
	id: lintel_core::id::WidgetId,
) -> u32 {
	app.state().get::<Taps>(id).map_or(0, |taps| taps.0)
}

#[test]
fn state_survives_a_view_rebuild() {
	let mut app = runtime(|_| column([Element::new(Tally), ok()]));
	let tally = app.ids()[1];
	click(&mut app, Point::new(10.0, 10.0));
	click(&mut app, Point::new(10.0, 10.0));
	assert_eq!(taps(&app, tally), 2);
	let rebuilds = app.stats().rebuilds;
	for _ in 0..3 {
		app.dispatch(Msg::Pressed("again"));
		app.rebuild();
	}
	assert!(
		app.stats().rebuilds >= rebuilds + 3,
		"the view really was rebuilt"
	);
	assert_eq!(
		taps(&app, tally),
		2,
		"the tally kept its count through every rebuild"
	);
	click(&mut app, Point::new(10.0, 10.0));
	assert_eq!(taps(&app, tally), 3);
}

#[test]
fn keyed_state_follows_its_widget_when_siblings_change() {
	let build = |log: &[Msg]| {
		let mut rows = vec![Element::new(Tally).key("mine")];
		if !log.is_empty() {
			rows.insert(0, ok());
		}
		column(rows)
	};
	let mut app = runtime(build);
	let mine = app.ids()[1];
	click(&mut app, Point::new(10.0, 10.0));
	assert_eq!(taps(&app, mine), 1);
	app.dispatch(Msg::Pressed("insert a sibling above"));
	assert_eq!(app.ids().len(), 3);
	assert_eq!(
		app.ids()[2],
		mine,
		"the keyed id does not move with its position"
	);
	assert_eq!(taps(&app, mine), 1);
}

#[test]
fn state_of_a_widget_that_leaves_the_tree_is_dropped() {
	let mut app = runtime(|log| {
		if log.is_empty() {
			column([Element::new(Tally)])
		} else {
			column([])
		}
	});
	let tally = app.ids()[1];
	click(&mut app, Point::new(10.0, 10.0));
	assert_eq!(app.state().len(), 1);
	app.dispatch(Msg::Pressed("go"));
	assert!(!app.state().contains(tally));
	assert_eq!(app.state().len(), 0);
}

#[test]
fn scroll_offset_survives_a_rebuild() {
	let lines: Vec<Element<Msg>> = (0..40).map(|_| ok()).collect();
	let mut app = runtime(move |_| {
		column([scroll(column(lines.iter().map(|_| ok()))).height(Dim::Px(100.0))])
	});
	app.handle_event(Event::Wheel {
		pos: Point::new(10.0, 10.0),
		delta: Vec2::new(0.0, 120.0),
	});
	let first = app.ids()[3];
	let before = app.rect_of(first).expect("rect").y0;
	assert_eq!(before, -120.0 + 0.0, "scrolled up by the wheel");
	app.dispatch(Msg::Pressed("rebuild"));
	assert_eq!(app.rect_of(first).expect("rect").y0, before);
}

// --- Events ---------------------------------------------------------------------------------

#[test]
fn a_click_sends_the_message_and_the_app_sees_it() {
	let mut app = runtime(|_| three_buttons());
	let target = common::focus_rect(&mut app, 2);
	click(&mut app, centre(target));
	assert_eq!(app.app().log, vec![Msg::Pressed("close")]);
}

#[test]
fn a_press_released_elsewhere_is_not_a_click() {
	let mut app = runtime(|_| three_buttons());
	let ids = app.focus_order();
	let first = centre(app.rect_of(ids[0]).expect("rect"));
	let second = centre(app.rect_of(ids[1]).expect("rect"));
	app.handle_event(Event::PointerPressed {
		pos: first,
		button: PointerButton::Primary,
	});
	app.handle_event(Event::PointerReleased {
		pos: second,
		button: PointerButton::Primary,
	});
	assert!(app.app().log.is_empty());
}

#[test]
fn space_and_enter_press_the_focused_button_but_a_repeat_does_not() {
	let mut app = runtime(|_| three_buttons());
	press(&mut app, Key::Tab);
	press(&mut app, Key::Space);
	press(&mut app, Key::Enter);
	let mut repeat = KeyEvent::press(Key::Enter);
	repeat.repeat = true;
	app.handle_event(Event::Key(repeat));
	assert_eq!(app.app().log, vec![Msg::Pressed("ok"), Msg::Pressed("ok")]);
}

#[test]
fn a_disabled_button_does_nothing() {
	let mut app = runtime(|_| column([ok().disabled(true)]));
	let target = common::id_rect(&mut app, 1);
	click(&mut app, centre(target));
	assert!(app.app().log.is_empty());
	assert_eq!(app.focused(), None);
}

#[test]
fn hover_repaints_without_rebuilding_and_an_idle_event_does_nothing() {
	let mut app = runtime(|_| three_buttons());
	app.frame();
	let before = app.stats();
	let target = centre(common::focus_rect(&mut app, 0));
	let outcome = app.handle_event(Event::PointerMoved { pos: target });
	assert!(outcome.redraw);
	app.frame();
	let after = app.stats();
	assert_eq!(after.rebuilds, before.rebuilds);
	assert_eq!(after.layouts, before.layouts);
	assert_eq!(after.paints, before.paints + 1);

	// Moving within the same widget changes nothing: an idle window draws no frames.
	let outcome = app.handle_event(Event::PointerMoved {
		pos: Point::new(target.x + 1.0, target.y),
	});
	assert!(!outcome.redraw);
	assert_eq!(app.stats(), after);
	let outcome = app.handle_event(Event::Key(KeyEvent::typed("x")));
	assert!(!outcome.redraw);
}

#[test]
fn hovering_a_primary_button_lightens_it() {
	let mut app = runtime(|_| {
		column([Button::new(t(msg::COMMON_OK))
			.kind(ButtonKind::Primary)
			.on_press(Msg::Pressed("ok"))
			.into()])
	});
	let rest = app.frame().describe();
	let accent = app.theme().chrome.accent;
	assert!(rest.contains(&accent.to_hex()), "{rest}");
	let target = centre(common::focus_rect(&mut app, 0));
	app.handle_event(Event::PointerMoved { pos: target });
	let hover = app.frame().describe();
	assert!(!hover.contains(&accent.to_hex()), "{hover}");
}

#[test]
fn a_wheel_scrolls_the_container_under_the_pointer_and_stops_at_the_ends() {
	let mut app =
		runtime(|_| column([scroll(column((0..40).map(|_| ok()))).height(Dim::Px(100.0))]));
	app.frame();
	let first = app.ids()[3];
	let wheel = |app: &mut _, dy| {
		let runtime: &mut lintel_core::runtime::Runtime<_> = app;
		runtime.handle_event(Event::Wheel {
			pos: Point::new(10.0, 10.0),
			delta: Vec2::new(0.0, dy),
		})
	};
	assert!(!wheel(&mut app, -50.0).redraw, "already at the top");
	assert!(wheel(&mut app, 50.0).redraw);
	assert_eq!(app.rect_of(first).expect("rect").y0, -50.0);
	wheel(&mut app, 1.0e6);
	let at_end = app.rect_of(first).expect("rect").y0;
	assert!(at_end < -1000.0, "scrolled to the end: {at_end}");
	let scroll_id = app.ids()[1];
	let max = app
		.state()
		.get::<ScrollState>(scroll_id)
		.expect("scroll state")
		.offset;
	assert!((f64::from(max) + at_end).abs() < 0.01);
}

#[test]
fn tabbing_into_the_scrolled_part_scrolls_the_widget_into_view() {
	let mut app =
		runtime(|_| column([scroll(column((0..40).map(|_| ok()))).height(Dim::Px(100.0))]));
	for _ in 0..10 {
		press(&mut app, Key::Tab);
	}
	let focused = app.focused().expect("focus");
	let rect = app.rect_of(focused).expect("rect");

	assert!(rect.y0 >= 0.0 && rect.y1 <= 100.0, "in view: {rect:?}");
}

#[test]
fn pointer_hits_respect_the_scroll_viewport() {
	let mut app = runtime(|_| {
		column([
			scroll(column((0..40).map(|_| ok()))).height(Dim::Px(100.0)),
			cancel(),
		])
	});
	// The content runs on far below the viewport; it must not catch a click that lands on the
	// empty window under the next widget.
	click(&mut app, Point::new(10.0, 150.0));
	assert!(app.app().log.is_empty());
	assert_eq!(app.focused(), None);
	click(&mut app, Point::new(10.0, 110.0));
	assert_eq!(app.app().log, vec![Msg::Pressed("cancel")]);
}

/// A widget that logs what reaches it, to see where IME and keys go.
struct Sink;

impl Widget<Msg> for Sink {
	fn measure(&self, _: &MeasureCx<'_>, _: Bounds) -> Size {
		Size::new(80.0, 20.0)
	}

	fn focusable(&self) -> bool {
		true
	}

	fn wants_ime(&self) -> bool {
		true
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::Ime(ImeEvent::Commit(text)) => {
				cx.emit(Msg::Line(format!("commit {text}")))
			}
			WidgetEvent::Ime(ImeEvent::Preedit { text, .. }) => {
				cx.emit(Msg::Line(format!("preedit {text}")))
			}
			WidgetEvent::Key(key) if key.text.is_some() => {
				cx.emit(Msg::Line(format!(
					"typed {}",
					key.text.as_deref().unwrap_or("")
				)));
				cx.consume();
			}
			WidgetEvent::Paste(text) => cx.emit(Msg::Line(format!("paste {text}"))),
			WidgetEvent::FocusGained { visible } => cx.emit(Msg::Line(format!("gained {visible}"))),
			WidgetEvent::FocusLost => cx.emit(Msg::Line("lost".to_string())),
			_ => {}
		}
	}

	fn access(&self, _: &AccessCx<'_>) -> Option<Access> {
		let mut node = accesskit::Node::new(Role::TextInput);
		node.set_label(t(msg::COMMON_OK).resolve());
		Some(Access::new(node))
	}
}

#[test]
fn ime_keys_and_paste_go_to_the_focused_widget_only() {
	let mut app = runtime(|_| column([Element::new(Sink), ok()]));
	assert!(
		app.ime_area().is_none(),
		"nothing focused wants the input method"
	);
	app.handle_event(Event::Ime(ImeEvent::Commit("lost".into())));
	assert!(app.app().log.is_empty());

	press(&mut app, Key::Tab);
	assert!(app.ime_area().is_some());
	app.handle_event(Event::Ime(ImeEvent::Preedit {
		text: "か".into(),
		cursor: Some((0, 3)),
	}));
	app.handle_event(Event::Ime(ImeEvent::Commit("漢".into())));
	app.handle_event(Event::Key(KeyEvent::typed("a")));
	app.handle_event(Event::Paste("p".into()));
	press(&mut app, Key::Tab);
	let log: Vec<String> = app
		.app()
		.log
		.iter()
		.map(|message| match message {
			Msg::Line(line) => line.clone(),
			other => format!("{other:?}"),
		})
		.collect();
	assert_eq!(
		log,
		[
			"gained true",
			"preedit か",
			"commit 漢",
			"typed a",
			"paste p",
			"lost"
		]
	);
}

// --- Tasks and the proxy ---------------------------------------------------------------------

#[test]
fn a_background_task_posts_through_the_proxy() {
	use std::sync::Arc;
	use std::sync::atomic::{AtomicUsize, Ordering};

	let wakes = Arc::new(AtomicUsize::new(0));
	let counter = Arc::clone(&wakes);
	let theme = lintel_tokens::Theme::load(lintel_tokens::ThemeId::Afterglow).expect("theme");
	let mut app = lintel_core::runtime::Runtime::with_waker(
		common::Probe {
			log: Vec::new(),
			build: |_: &[Msg]| column([ok()]),
		},
		theme,
		lintel_core::testing::FakeMeasure,
		move || {
			counter.fetch_add(1, Ordering::SeqCst);
		},
	);
	let proxy = app.proxy();
	let thread = std::thread::spawn(move || {
		for line in ["one", "two", "three"] {
			assert!(proxy.send(Msg::Line(line.to_string())));
		}
	});
	thread.join().expect("the poster finishes");
	assert_eq!(wakes.load(Ordering::SeqCst), 3);
	let outcome = app.pump();
	assert!(outcome.redraw);
	assert_eq!(app.app().log.len(), 3);
	assert_eq!(app.app().log[2], Msg::Line("three".to_string()));
}

#[test]
fn a_task_can_chain_messages_and_ask_the_shell_for_things() {
	struct Chain {
		seen: Vec<u8>,
	}
	impl lintel_core::app::App for Chain {
		type Msg = u8;

		fn update(&mut self, message: u8) -> Task<u8> {
			self.seen.push(message);
			match message {
				1 => Task::done(2).and(Task::command(Command::Window(WindowAction::Minimise))),
				2 => Task::command(Command::SetClipboard("copied".to_string())),
				_ => Task::none(),
			}
		}

		fn view(&self) -> Element<u8> {
			column([])
		}

		fn title(&self) -> UiText {
			t(msg::COMMON_OK)
		}
	}
	let theme = lintel_tokens::Theme::load(lintel_tokens::ThemeId::Afterglow).expect("theme");
	let mut app = lintel_core::runtime::Runtime::new(
		Chain { seen: Vec::new() },
		theme,
		lintel_core::testing::FakeMeasure,
	);
	app.dispatch(1);
	assert_eq!(app.app().seen, vec![1, 2]);
	assert_eq!(
		app.take_commands(),
		vec![
			Command::Window(WindowAction::Minimise),
			Command::SetClipboard("copied".to_string())
		]
	);
	assert!(app.take_commands().is_empty());
}

// --- Roving focus --------------------------------------------------------------------------

/// A group whose controls share one Tab stop and which moves among them with the right arrow.
struct Roving;

impl Widget<Msg> for Roving {
	fn roving_focus(&self) -> bool {
		true
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let WidgetEvent::Key(key) = event else {
			return;
		};
		if !key.pressed || key.key != Key::ArrowRight {
			return;
		}
		let stops = cx.stops().to_vec();
		let at = stops.iter().position(|id| Some(*id) == cx.focused());
		if let Some(next) = at.and_then(|at| stops.get(at + 1)) {
			cx.request_focus(lintel_core::widget::FocusRequest::Widget(*next));
		}
		cx.consume();
	}
}

fn roving_group() -> Element<Msg> {
	column([
		ok(),
		Element::new(Roving).child(row([ok(), cancel(), close()])),
		close(),
	])
}

#[test]
fn a_roving_group_is_one_tab_stop_that_remembers_where_it_was() {
	let mut app = runtime(|_| roving_group());
	let all = app.focus_order();
	assert_eq!(all.len(), 5, "the full order still lists every control");
	press(&mut app, Key::Tab);
	assert_eq!(app.focused(), Some(all[0]));
	press(&mut app, Key::Tab);
	assert_eq!(
		app.focused(),
		Some(all[1]),
		"Tab lands on the group's first control"
	);
	press(&mut app, Key::Tab);
	assert_eq!(app.focused(), Some(all[4]), "the next Tab leaves the group");
	press(&mut app, Key::Tab);
	press(&mut app, Key::Tab);
	assert_eq!(app.focused(), Some(all[1]));
	press(&mut app, Key::ArrowRight);
	assert_eq!(
		app.focused(),
		Some(all[2]),
		"the group moves the focus itself"
	);
	press(&mut app, Key::ArrowRight);
	press(&mut app, Key::Tab);
	assert_eq!(app.focused(), Some(all[4]));
	app.handle_event(Event::Key(KeyEvent::press(Key::Tab).with(Modifiers {
		shift: true,
		..Modifiers::NONE
	})));
	assert_eq!(
		app.focused(),
		Some(all[3]),
		"Shift+Tab comes back to the control the group last held"
	);
}
