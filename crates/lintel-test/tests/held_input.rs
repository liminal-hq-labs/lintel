// Held input across window focus loss: holds, shortcuts and drags end, and nothing sticks.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `Button::on_hold` held by Space and by the pointer, and a `bind_hold` shortcut, each ended by the
//! window losing the focus (`Harness::window_focus(false)`) or by `Event::InputInterrupted`; a
//! slider drag that settles with one commit; a marquee drawn with the pointer that settles as one
//! rectangle; a scroll thumb that stops following the pointer; and
//! the cases that must not end anything (a window that was never focused, a focus gain, a hold
//! that already ended). None of these shows a golden.

use std::rc::Rc;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Event, Key, KeyEvent, Modifiers};
use lintel_core::geometry::{Rect, Size};
use lintel_core::layout::{Align, Dim, Padding, Space, column, row};
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_scene::image::Image;
use lintel_test::Harness;
use lintel_widgets::button::Button;
use lintel_widgets::image_view::{ImageView, MarqueeEvent};
use lintel_widgets::scroll::scroll_view;
use lintel_widgets::shortcuts::{Shortcut, ShortcutHost, ShortcutKey, Shortcuts};
use lintel_widgets::slider::Slider;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Start,
	End,
	Press(&'static str),
	Change(f64),
	Commit(f64),
	Marquee(MarqueeEvent),
}

fn text(words: &str) -> UiText {
	UiText::data(words.to_string())
}

fn key_down(ui: &mut Harness<impl App>, key: Key) {
	ui.event(Event::Key(KeyEvent::press(key)));
}

fn key_up(ui: &mut Harness<impl App>, key: Key) {
	ui.event(Event::Key(KeyEvent {
		pressed: false,
		..KeyEvent::press(key)
	}));
}

fn middle(ui: &mut Harness<impl App>, name: &str) -> (f64, f64) {
	let rect = ui.rect_named(name);
	((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0)
}

// --- A held button -----------------------------------------------------------------------------

struct Hold {
	log: Vec<Msg>,
}

impl App for Hold {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		row([
			Button::new(text("Before"))
				.on_hold(Msg::Start, Msg::End)
				.on_press(Msg::Press("click"))
				.into(),
			Button::new(text("Other"))
				.on_press(Msg::Press("other"))
				.into(),
		])
		.gap(Space::S2)
		.padding(Padding::all(Space::S2))
	}

	fn title(&self) -> UiText {
		text("Hold")
	}
}

fn hold() -> Harness<Hold> {
	Harness::builder()
		.size(240.0, 48.0)
		.build(Hold { log: Vec::new() })
}

#[test]
fn a_hold_by_space_ends_when_the_window_loses_the_focus() {
	let mut ui = hold();
	ui.tab();
	key_down(&mut ui, Key::Space);
	assert_eq!(ui.app().log, [Msg::Start]);
	ui.window_focus(false);
	assert_eq!(ui.app().log, [Msg::Start, Msg::End]);
	// The release that was lost never arrives; if it did, there is nothing left to end.
	key_up(&mut ui, Key::Space);
	assert_eq!(ui.app().log, [Msg::Start, Msg::End]);
}

#[test]
fn a_hold_by_the_pointer_ends_when_the_window_loses_the_focus_and_does_not_click() {
	let mut ui = hold();
	let (x, y) = middle(&mut ui, "Before");
	ui.press_pointer(x, y);
	assert_eq!(ui.app().log, [Msg::Start]);
	ui.window_focus(false);
	assert_eq!(
		ui.app().log,
		[Msg::Start, Msg::End],
		"the hold ends and no click follows"
	);
	ui.window_focus(true);
	ui.release_pointer(x, y);
	assert_eq!(
		ui.app().log,
		[Msg::Start, Msg::End],
		"a release after the focus came back does not click either"
	);
}

#[test]
fn an_interruption_ends_a_hold_like_a_focus_loss() {
	let mut ui = hold();
	let (x, y) = middle(&mut ui, "Before");
	ui.press_pointer(x, y);
	ui.event(Event::InputInterrupted);
	assert_eq!(ui.app().log, [Msg::Start, Msg::End]);
	ui.event(Event::InputInterrupted);
	assert_eq!(ui.app().log.len(), 2, "a second interruption ends nothing");
}

#[test]
fn a_focus_gain_and_a_loss_with_nothing_held_start_and_end_nothing() {
	let mut ui = hold();
	ui.window_focus(false);
	ui.window_focus(true);
	ui.tab();
	ui.window_focus(false);
	assert!(ui.app().log.is_empty(), "{:?}", ui.app().log);
}

#[test]
fn a_hold_that_already_ended_is_not_ended_again() {
	let mut ui = hold();
	let (x, y) = middle(&mut ui, "Before");
	ui.press_pointer(x, y);
	ui.release_pointer(x, y);
	assert_eq!(ui.app().log, [Msg::Start, Msg::End, Msg::Press("click")]);
	ui.window_focus(false);
	assert_eq!(ui.app().log.len(), 3);
}

// --- A held shortcut ---------------------------------------------------------------------------

struct Keys {
	log: Vec<Msg>,
}

impl App for Keys {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let table = Rc::new(Shortcuts::new().bind_hold(
			Shortcut::plain(ShortcutKey::Char('\\')),
			Msg::Start,
			Msg::End,
		));
		ShortcutHost::new(table, None).wrap(
			column([Button::new(text("Other"))
				.on_press(Msg::Press("other"))
				.into()])
			.padding(Padding::all(Space::S2))
			.align(Align::Start),
		)
	}

	fn title(&self) -> UiText {
		text("Keys")
	}
}

fn backslash(pressed: bool, repeat: bool) -> Event {
	Event::Key(KeyEvent {
		key: Key::Character("\\".to_string()),
		pressed,
		repeat,
		modifiers: Modifiers::NONE,
		text: pressed.then(|| "\\".to_string()),
	})
}

#[test]
fn a_held_shortcut_ends_when_the_window_loses_the_focus() {
	let mut ui = Harness::builder()
		.size(160.0, 48.0)
		.build(Keys { log: Vec::new() });
	ui.event(backslash(true, false));
	ui.event(backslash(true, true));
	assert_eq!(ui.app().log, [Msg::Start]);
	ui.window_focus(false);
	assert_eq!(ui.app().log, [Msg::Start, Msg::End]);
	ui.event(backslash(false, false));
	assert_eq!(
		ui.app().log,
		[Msg::Start, Msg::End],
		"the lost release finds nothing held"
	);
	// The shortcut works again afterwards.
	ui.window_focus(true);
	ui.event(backslash(true, false));
	ui.event(backslash(false, false));
	assert_eq!(ui.app().log, [Msg::Start, Msg::End, Msg::Start, Msg::End]);
}

// --- A slider drag -----------------------------------------------------------------------------

struct Level {
	value: f64,
	log: Vec<Msg>,
}

impl App for Level {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		if let Msg::Change(value) | Msg::Commit(value) = &message {
			self.value = *value;
		}
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([Element::from(
			Slider::new(text("Level"), self.value, 0.0, 100.0)
				.on_change(Msg::Change)
				.on_commit(Msg::Commit),
		)
		.width(Dim::Px(300.0))])
		.padding(Padding::all(Space::S2))
		.align(Align::Start)
	}

	fn title(&self) -> UiText {
		text("Level")
	}
}

#[test]
fn a_slider_drag_settles_with_one_commit_when_the_window_loses_the_focus() {
	let mut ui = Harness::builder().size(332.0, 52.0).build(Level {
		value: 20.0,
		log: Vec::new(),
	});
	let rect = ui.rect_named("Level");
	let y = (rect.y0 + rect.y1) / 2.0;
	let at = |fraction: f64| rect.x0 + (rect.x1 - rect.x0) * fraction;
	ui.press_pointer(at(0.6), y);
	ui.advance(16);
	ui.hover(at(0.7), y);
	let before = ui.app().log.clone();
	assert!(
		!before.iter().any(|m| matches!(m, Msg::Commit(_))),
		"a commit waits for the release: {before:?}"
	);
	ui.window_focus(false);
	let commits: Vec<_> = ui
		.app()
		.log
		.iter()
		.filter(|m| matches!(m, Msg::Commit(_)))
		.collect();
	assert_eq!(commits.len(), 1, "one commit settles the drag");
	let settled = ui.app().log.len();
	// The drag is over: the pointer moving on, and the release, change nothing.
	ui.advance(16);
	ui.hover(at(0.9), y);
	ui.release_pointer(at(0.9), y);
	assert_eq!(ui.app().log.len(), settled, "{:?}", ui.app().log);
}

// --- A scroll thumb ----------------------------------------------------------------------------

struct Page;

impl App for Page {
	type Msg = Msg;

	fn update(&mut self, _message: Msg) -> Task<Msg> {
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let rows = (1..=30)
			.map(|n| Element::from(Button::new(text(&format!("Row {n}")))).width(Dim::Px(100.0)));
		column([scroll_view(text("Rows"), column(rows).gap(Space::S1))
			.width(Dim::Px(160.0))
			.height(Dim::Px(160.0))])
		.padding(Padding::all(Space::S2))
		.align(Align::Start)
	}

	fn title(&self) -> UiText {
		text("Page")
	}
}

/// The scrollbar thumb: the filled rounded box 4 px wide with a 2 px radius.
fn thumb(ui: &mut Harness<Page>) -> Rect {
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
			((w - 4.0).abs() < 0.01).then(|| Rect::new(x, y, x + w, y + h))
		})
		.next()
		.expect("the thumb is drawn")
}

#[test]
fn a_scroll_thumb_stops_following_the_pointer_when_the_window_loses_the_focus() {
	let mut ui = Harness::builder().size(200.0, 180.0).build(Page);
	let grip = thumb(&mut ui);
	let (x, y) = ((grip.x0 + grip.x1) / 2.0, grip.y0 + 4.0);
	let row_top = |ui: &mut Harness<Page>| ui.rect_named("Row 1").y0;
	let start = row_top(&mut ui);
	ui.press_pointer(x, y);
	ui.hover(x, y + 20.0);
	let dragged = row_top(&mut ui);
	assert!(
		dragged < start - 10.0,
		"the drag scrolled: {start} to {dragged}"
	);
	ui.window_focus(false);
	ui.hover(x, y + 60.0);
	assert_eq!(
		row_top(&mut ui),
		dragged,
		"the drag ended with the focus loss"
	);
	ui.release_pointer(x, y + 60.0);
	assert_eq!(row_top(&mut ui), dragged);
}

// --- A marquee ---------------------------------------------------------------------------------

struct Viewer {
	log: Vec<Msg>,
}

impl App for Viewer {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let grey = Image::from_rgba8(4, 3, &[0x80; 4 * 3 * 4]).expect("a 4 by 3 picture");
		let viewer = ImageView::new(text("Preview"), Size::new(200.0, 150.0))
			.picture(grey, Rect::new(0.0, 0.0, 200.0, 150.0))
			.on_marquee(Msg::Marquee);
		column([Element::from(viewer)
			.width(Dim::Px(360.0))
			.height(Dim::Px(240.0))])
		.padding(Padding::all(Space::S4))
	}

	fn title(&self) -> UiText {
		text("Viewer")
	}
}

fn created(ui: &Harness<Viewer>) -> usize {
	ui.app()
		.log
		.iter()
		.filter(|m| matches!(m, Msg::Marquee(MarqueeEvent::Create(_))))
		.count()
}

#[test]
fn a_marquee_being_drawn_settles_as_one_rectangle_when_the_window_loses_the_focus() {
	let mut ui = Harness::builder()
		.size(392.0, 272.0)
		.build(Viewer { log: Vec::new() });
	let rect = ui.rect_named("Preview");
	let from = (rect.x0 + 80.0, rect.y0 + 60.0);
	ui.press_pointer(from.0, from.1);
	ui.hover(from.0 + 40.0, from.1 + 30.0);
	ui.hover(from.0 + 60.0, from.1 + 45.0);
	assert_eq!(created(&ui), 0, "nothing is created before the release");
	ui.window_focus(false);
	assert_eq!(created(&ui), 1, "the rectangle drawn so far is kept");
	let settled = ui.app().log.len();
	ui.hover(from.0 + 120.0, from.1 + 90.0);
	ui.release_pointer(from.0 + 120.0, from.1 + 90.0);
	assert_eq!(ui.app().log.len(), settled, "the drag is over");
}
