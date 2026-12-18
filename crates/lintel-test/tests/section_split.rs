// Goldens, keyboard, pointer and speed tests of the collapsible section and the split pane.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The collapsible section and the split pane: what toggles a section (a click on the heading row
//! but not on its trailing element, Enter and Space), the focus order, the expanded state and the
//! body's group in the accessibility tree, a summary only while closed, titles that wrap; the
//! divider's drag, limits, double click, keys in both reading directions, cursor, splitter node and
//! collapsed form; and the goldens in `tests/golden/widgets/`. A last test times a divider drag
//! frame; run it in release with `make section-split-budget`.

use std::time::Instant;

use accesskit::{Node, Orientation, Role};
use lintel_core::app::App;
use lintel_core::cursor::CursorShape;
use lintel_core::element::Element;
use lintel_core::event::{Key, Modifiers};
use lintel_core::geometry::{Point, Rect};
use lintel_core::layout::{Align, Dim, Padding, Space, column};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_render::cpu::CpuBackend;
use lintel_render::{Backend, Target};
use lintel_test::Harness;
use lintel_widgets::button::Button;
use lintel_widgets::label::Label;
use lintel_widgets::section::section;
use lintel_widgets::split::split;
use lintel_widgets::switch::Switch;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Toggle(usize, bool),
	Switch(bool),
	Body,
	Resize(f32),
	Collapse(bool),
}

/// Names are data in these tests: they stand for an app's own words.
fn text(words: &str) -> UiText {
	UiText::data(words.to_string())
}

// --- The section's lab ---------------------------------------------------------------------

/// Three sections in a column: "Scan area" with a body button, "Resolution" with a summary and a
/// trailing switch, and "Adjustments" with a long title.
struct SectionLab {
	open: [bool; 3],
	switch: bool,
	/// Titles and summaries come from the catalogue, so a pseudo-locale changes them.
	catalogue: bool,
	chip: bool,
	width: f32,
	log: Vec<Msg>,
}

impl SectionLab {
	fn new() -> SectionLab {
		SectionLab {
			open: [true, false, false],
			switch: true,
			catalogue: false,
			chip: false,
			width: 280.0,
			log: Vec::new(),
		}
	}

	fn toggles(&self) -> Vec<(usize, bool)> {
		self.log
			.iter()
			.filter_map(|message| match message {
				Msg::Toggle(index, open) => Some((*index, *open)),
				_ => None,
			})
			.collect()
	}
}

impl App for SectionLab {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match &message {
			Msg::Toggle(index, open) => self.open[*index] = *open,
			Msg::Switch(on) => self.switch = *on,
			_ => {}
		}
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let toggle = |index: usize| move |open| Msg::Toggle(index, open);
		let (scan, resolution, resolution_summary, adjustments, adjustments_summary) =
			if self.catalogue {
				(
					t(msg::GALLERY_LAYOUT_SECTION_SPLIT_MODE),
					t(msg::GALLERY_LAYOUT_SECTION_SPLIT_RESOLUTION),
					t(msg::GALLERY_LAYOUT_SECTION_SPLIT_RESOLUTION_SUMMARY),
					t(msg::GALLERY_LAYOUT_SECTION_SPLIT_ADJUSTMENTS),
					t(msg::GALLERY_LAYOUT_SECTION_SPLIT_ADJUSTMENTS_SUMMARY),
				)
			} else {
				(
					text("Scan area"),
					text("Resolution"),
					text("300 dpi"),
					text("Exposure, contrast and colour balance adjustments"),
					text("Automatic exposure, contrast plus ten"),
				)
			};
		let mut first = section(
			scan,
			self.open[0],
			toggle(0),
			Button::new(text("Rotate")).on_press(Msg::Body).into(),
		);
		if self.chip {
			first = first.leading(Element::from(Label::new(text("A")).style("ui-sm")));
		}
		let second = section(
			resolution,
			self.open[1],
			toggle(1),
			Button::new(text("Reset")).on_press(Msg::Body).into(),
		)
		.summary(resolution_summary)
		.trailing(
			Switch::new(text("Preview"), self.switch)
				.on_change(Msg::Switch)
				.into(),
		);
		let third = section(
			adjustments,
			self.open[2],
			toggle(2),
			Button::new(text("Auto")).on_press(Msg::Body).into(),
		)
		.summary(adjustments_summary);
		column([first.into(), second.into(), third.into()])
			.width(Dim::Px(self.width))
			.padding(Padding::all(Space::S2))
			.gap(Space::S1)
			.align(Align::Stretch)
	}

	fn title(&self) -> UiText {
		text("Sections")
	}
}

fn sections() -> Harness<SectionLab> {
	Harness::builder()
		.size(300.0, 250.0)
		.build(SectionLab::new())
}

fn node_named(ui: &mut Harness<impl App>, role: Role, name: &str) -> Option<Node> {
	let update = ui.runtime().accessibility();
	update
		.nodes
		.into_iter()
		.find(|(_, node)| node.role() == role && node.label() == Some(name))
		.map(|(_, node)| node)
}

fn bounds_of(node: &Node) -> Rect {
	let b = node.bounds().expect("a node with bounds");
	Rect::new(b.x0, b.y0, b.x1, b.y1)
}

// --- Section goldens -----------------------------------------------------------------------

fn golden<A: App>(ui: &mut Harness<A>, name: &str) {
	ui.assert_png(&format!("widgets/{name}"), 1.0)
		.assert_png(&format!("widgets/{name}"), 2.0)
		.assert_a11y(&format!("widgets/{name}"));
}

#[test]
fn a_section_open_closed_with_a_summary_and_a_trailing_switch() {
	let mut ui = sections();
	golden(&mut ui, "section-rest");
	let mut open = Harness::builder()
		.size(300.0, 330.0)
		.build(SectionLab::new());
	open.dispatch(Msg::Toggle(1, true));
	open.dispatch(Msg::Toggle(2, true));
	golden(&mut open, "section-open");
	let mut switch_off = sections();
	switch_off.dispatch(Msg::Switch(false));
	switch_off.assert_png("widgets/section-switch-off", 1.0);
}

#[test]
fn a_section_with_a_leading_chip() {
	let mut lab = SectionLab::new();
	lab.chip = true;
	let mut ui = Harness::builder().size(300.0, 250.0).build(lab);
	golden(&mut ui, "section-leading");
}

#[test]
fn a_focused_and_a_hovered_heading() {
	let mut ui = sections();
	ui.tab();
	golden(&mut ui, "section-focus");
	let mut hover = sections();
	hover.hover_named("Resolution");
	hover.assert_png("widgets/section-hover", 1.0);
}

#[test]
fn the_section_in_the_pseudo_locales_wraps_long_titles() {
	for (locale, name) in [("en-XA", "section-en-xa"), ("ar-XB", "section-ar-xb")] {
		let mut lab = SectionLab::new();
		lab.catalogue = true;
		lab.open = [true, false, false];
		lab.width = 200.0;
		let mut ui = Harness::builder()
			.size(220.0, 300.0)
			.locale(locale)
			.build(lab);
		ui.tab();
		golden(&mut ui, name);
	}
}

// --- Section behaviour ---------------------------------------------------------------------

#[test]
fn a_click_on_the_heading_row_toggles_and_the_body_follows_at_once() {
	let mut ui = sections();
	assert!(node_named(&mut ui, Role::Group, "Resolution").is_none());
	ui.click_named("Resolution");
	assert_eq!(ui.app().toggles(), [(1, true)]);
	assert!(
		node_named(&mut ui, Role::Group, "Resolution").is_some(),
		"the body is there on the next frame, with no animation between"
	);
	ui.click_named("Scan area");
	assert_eq!(ui.app().toggles(), [(1, true), (0, false)]);
	assert!(node_named(&mut ui, Role::Group, "Scan area").is_none());
}

#[test]
fn a_click_far_along_the_heading_row_toggles_but_one_on_the_trailing_switch_does_not() {
	let mut ui = sections();
	let heading = ui.rect_named("Resolution");
	ui.click(heading.x1 - 4.0, (heading.y0 + heading.y1) / 2.0);
	assert_eq!(ui.app().toggles(), [(1, true)]);
	ui.click_named("Preview");
	assert_eq!(
		ui.app().toggles(),
		[(1, true)],
		"the switch took its own click"
	);
	assert!(!ui.app().switch);
}

#[test]
fn enter_and_space_toggle_the_focused_heading_and_a_held_key_does_not_repeat() {
	let mut ui = sections();
	ui.tab();
	ui.press(Key::Enter);
	assert_eq!(ui.app().toggles(), [(0, false)]);
	ui.press(Key::Space);
	assert_eq!(ui.app().toggles(), [(0, false), (0, true)]);
	ui.press(Key::Character("x".into()));
	assert_eq!(ui.app().toggles().len(), 2, "other keys do nothing");
}

#[test]
fn the_trailing_element_is_its_own_tab_stop_after_the_heading_and_a_closed_body_is_skipped() {
	let mut ui = sections();
	ui.tab();
	let focused = |ui: &mut Harness<SectionLab>| {
		let update = ui.runtime().accessibility();
		update
			.nodes
			.iter()
			.find(|(id, _)| *id == update.focus)
			.map(|(_, node)| (node.role(), node.label().unwrap_or("").to_string()))
			.expect("a focused node")
	};
	assert_eq!(focused(&mut ui), (Role::Button, "Scan area".to_string()));
	ui.tab();
	assert_eq!(
		focused(&mut ui),
		(Role::Button, "Rotate".to_string()),
		"the open body's button follows its heading"
	);
	ui.tab();
	assert_eq!(focused(&mut ui), (Role::Button, "Resolution".to_string()));
	ui.tab();
	assert_eq!(
		focused(&mut ui),
		(Role::Switch, "Preview".to_string()),
		"the switch is next, and the closed body's Reset button is not there"
	);
	ui.tab();
	assert_eq!(
		focused(&mut ui),
		(
			Role::Button,
			"Exposure, contrast and colour balance adjustments".to_string()
		)
	);
}

#[test]
fn the_heading_says_whether_it_is_expanded_and_the_body_is_a_group_named_by_the_title() {
	let mut ui = sections();
	let open = node_named(&mut ui, Role::Button, "Scan area").expect("the heading");
	assert_eq!(open.is_expanded(), Some(true));
	let closed = node_named(&mut ui, Role::Button, "Resolution").expect("the heading");
	assert_eq!(closed.is_expanded(), Some(false));
	let body = node_named(&mut ui, Role::Group, "Scan area").expect("the body");
	let heading_box = bounds_of(&open);
	assert!(
		bounds_of(&body).y0 >= heading_box.y1,
		"the body is under the heading"
	);
	ui.click_named("Resolution");
	let now = node_named(&mut ui, Role::Button, "Resolution").expect("the heading");
	assert_eq!(now.is_expanded(), Some(true));
}

#[test]
fn the_summary_shows_only_while_the_section_is_closed() {
	let mut ui = sections();
	let shows = |ui: &mut Harness<SectionLab>| {
		ui.runtime()
			.accessibility()
			.nodes
			.iter()
			.any(|(_, node)| node.value() == Some("300 dpi"))
	};
	assert!(shows(&mut ui));
	ui.click_named("Resolution");
	assert!(!shows(&mut ui));
}

#[test]
fn a_heading_is_at_least_32_px_and_a_summary_makes_it_taller() {
	let mut ui = sections();
	let scan = ui.rect_named("Scan area");
	assert!(scan.height() >= 32.0, "{scan:?}");
	assert!((scan.height() - 32.0).abs() < 1.0, "{scan:?}");
	let resolution = ui.rect_named("Resolution");
	assert!(resolution.height() > scan.height(), "{resolution:?}");
}

#[test]
fn a_long_title_wraps_inside_the_column_and_the_column_does_not_widen() {
	let mut ui = Harness::builder()
		.size(180.0, 300.0)
		.build(SectionLab::new());
	let heading = ui.rect_named("Exposure, contrast and colour balance adjustments");
	assert!(
		heading.x1 <= 180.0 - 8.0 + 0.5,
		"inside the padding: {heading:?}"
	);
	assert!(heading.height() > 40.0, "it grew down: {heading:?}");
}

#[test]
fn a_disabled_section_cannot_be_toggled() {
	struct Disabled(SectionLab);
	impl App for Disabled {
		type Msg = Msg;
		fn update(&mut self, message: Msg) -> Task<Msg> {
			self.0.update(message)
		}
		fn view(&self) -> Element<Msg> {
			column([self.0.view().disabled(true)])
		}
		fn title(&self) -> UiText {
			text("Disabled")
		}
	}
	let mut ui = Harness::builder()
		.size(300.0, 250.0)
		.build(Disabled(SectionLab::new()));
	ui.click_named("Scan area");
	assert!(ui.app().0.toggles().is_empty());
}

// --- The split's lab -----------------------------------------------------------------------

struct SplitLab {
	position: f32,
	hidden: bool,
	limits: (f32, f32, f32),
	default: Option<f32>,
	log: Vec<Msg>,
}

impl SplitLab {
	fn new() -> SplitLab {
		SplitLab {
			position: 300.0,
			hidden: false,
			limits: (200.0, 400.0, 250.0),
			default: Some(300.0),
			log: Vec::new(),
		}
	}

	fn sizes(&self) -> Vec<f32> {
		self.log
			.iter()
			.filter_map(|message| match message {
				Msg::Resize(width) => Some(*width),
				_ => None,
			})
			.collect()
	}
}

impl App for SplitLab {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match &message {
			Msg::Resize(width) => self.position = *width,
			Msg::Collapse(hidden) => self.hidden = *hidden,
			_ => {}
		}
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let mut pane = split(
			text("Settings width"),
			Button::new(text("First")).on_press(Msg::Body).into(),
			Button::new(text("Second")).on_press(Msg::Body).into(),
			self.position,
			Msg::Resize,
		)
		.limits(self.limits.0, self.limits.1, self.limits.2)
		.collapsed(self.hidden)
		.on_collapse(Msg::Collapse);
		if let Some(default) = self.default {
			pane = pane.default_position(default);
		}
		column([Element::from(pane).grow(1.0)])
	}

	fn title(&self) -> UiText {
		text("Split")
	}
}

fn pane() -> Harness<SplitLab> {
	Harness::builder().size(800.0, 200.0).build(SplitLab::new())
}

fn divider(ui: &mut Harness<SplitLab>) -> Rect {
	ui.rect_named("Settings width")
}

fn middle(rect: Rect) -> Point {
	Point::new((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0)
}

// --- Split goldens -------------------------------------------------------------------------

#[test]
fn the_split_at_rest_with_the_divider_focused_collapsed_and_moved() {
	golden(&mut pane(), "split-rest");
	let mut focused = pane();
	focused.tab().tab();
	golden(&mut focused, "split-focus");
	let mut collapsed = pane();
	collapsed.dispatch(Msg::Collapse(true));
	golden(&mut collapsed, "split-collapsed");
	for (position, name) in [(200.0, "split-narrow"), (400.0, "split-wide")] {
		let mut moved = pane();
		moved.dispatch(Msg::Resize(position));
		moved.assert_png(&format!("widgets/{name}"), 1.0);
	}
	let mut hover = pane();
	let at = middle(divider(&mut hover));
	hover.hover(at.x, at.y);
	hover.assert_png("widgets/split-hover", 1.0);
	let mut dragging = pane();
	let at = middle(divider(&mut dragging));
	dragging.press_pointer(at.x, at.y);
	dragging.hover(at.x + 40.0, at.y);
	dragging.assert_png("widgets/split-drag", 1.0);
}

#[test]
fn the_split_in_the_pseudo_locales() {
	for (locale, name) in [("en-XA", "split-en-xa"), ("ar-XB", "split-ar-xb")] {
		let mut ui = Harness::builder()
			.size(800.0, 200.0)
			.locale(locale)
			.build(SplitLab::new());
		ui.tab().tab();
		golden(&mut ui, name);
	}
}

// --- Split behaviour -----------------------------------------------------------------------

#[test]
fn the_first_pane_is_as_wide_as_the_position_and_the_second_takes_the_rest() {
	let mut ui = pane();
	let first = ui.rect_named("First");
	let second = ui.rect_named("Second");
	assert!(first.x0 < 1.0, "{first:?}");
	assert!((first.x1 - 300.0).abs() < 1.5, "{first:?}");
	assert!((second.x1 - 800.0).abs() < 1.5, "{second:?}");
	assert!(
		(second.x0 - 306.0).abs() < 1.5,
		"6 px of divider between: {second:?}"
	);
}

#[test]
fn a_drag_sends_the_width_under_the_pointer_clamped_to_the_limits() {
	let mut ui = pane();
	let at = middle(divider(&mut ui));
	ui.press_pointer(at.x, at.y);
	ui.hover(at.x + 30.0, at.y);
	ui.hover(at.x + 60.0, at.y);
	assert_eq!(ui.app().sizes(), [330.0, 360.0]);
	ui.hover(at.x + 500.0, at.y);
	assert_eq!(ui.app().sizes().last(), Some(&400.0), "the maximum");
	ui.hover(at.x + 900.0, at.y);
	assert_eq!(
		ui.app().sizes().len(),
		3,
		"nothing is sent when nothing changed"
	);
	ui.hover(at.x - 900.0, at.y);
	assert_eq!(ui.app().sizes().last(), Some(&200.0), "the minimum");
	ui.release_pointer(at.x - 900.0, at.y);
	ui.hover(5.0, 5.0);
	assert_eq!(
		ui.app().sizes().len(),
		4,
		"a released divider sends nothing more"
	);
	let moved = ui.rect_named("First");
	assert!((moved.x1 - 200.0).abs() < 1.5, "{moved:?}");
}

#[test]
fn a_drag_works_after_a_rebuild_between_moves_and_in_whole_steps() {
	let mut ui = pane();
	let at = middle(divider(&mut ui));
	ui.drag(at, Point::new(at.x + 20.0, at.y), 4);
	assert_eq!(ui.app().position, 320.0);
	assert_eq!(ui.app().sizes(), [305.0, 310.0, 315.0, 320.0]);
}

#[test]
fn a_double_click_restores_the_default_and_without_one_does_nothing() {
	let mut ui = pane();
	ui.dispatch(Msg::Resize(380.0));
	let at = middle(divider(&mut ui));
	ui.double_click(at.x, at.y);
	assert_eq!(ui.app().position, 300.0);
	let mut none = Harness::builder().size(800.0, 200.0).build(SplitLab {
		default: None,
		..SplitLab::new()
	});
	let at = middle(divider(&mut none));
	none.double_click(at.x, at.y);
	assert!(none.app().sizes().is_empty());
}

#[test]
fn arrows_move_the_divider_by_the_step_and_shift_by_64() {
	let mut ui = pane();
	ui.tab().tab();
	ui.press(Key::ArrowRight);
	assert_eq!(ui.app().position, 316.0);
	ui.press(Key::ArrowLeft);
	ui.press(Key::ArrowLeft);
	assert_eq!(ui.app().position, 284.0);
	ui.press_with(Key::ArrowRight, Modifiers::SHIFT);
	assert_eq!(ui.app().position, 348.0);
	ui.press_with(Key::ArrowRight, Modifiers::SHIFT);
	ui.press_with(Key::ArrowRight, Modifiers::SHIFT);
	assert_eq!(ui.app().position, 400.0, "stops at the limit");
	let before = ui.app().sizes().len();
	ui.press(Key::ArrowRight);
	assert_eq!(
		ui.app().sizes().len(),
		before,
		"at the limit nothing is sent"
	);
	ui.press(Key::Home);
	assert_eq!(ui.app().position, 200.0);
	ui.press(Key::End);
	assert_eq!(ui.app().position, 400.0);
}

#[test]
fn the_arrows_swap_in_a_right_to_left_locale_and_the_first_pane_is_on_the_right() {
	let mut ui = Harness::builder()
		.size(800.0, 200.0)
		.locale("ar-XB")
		.build(SplitLab::new());
	let first = ui.rect_named("First");
	assert!((first.x1 - 800.0).abs() < 1.5, "{first:?}");
	ui.tab().tab();
	ui.press(Key::ArrowRight);
	assert_eq!(
		ui.app().position,
		284.0,
		"right moves the divider right, away from the first pane"
	);
	ui.press(Key::ArrowLeft);
	ui.press(Key::ArrowLeft);
	assert_eq!(ui.app().position, 316.0);
	let at = middle(divider(&mut ui));
	ui.drag(at, Point::new(at.x - 24.0, at.y), 1);
	assert_eq!(
		ui.app().position,
		340.0,
		"dragging left widens the first pane"
	);
}

#[test]
fn enter_asks_the_app_to_collapse_and_to_restore() {
	let mut ui = pane();
	ui.tab().tab();
	ui.press(Key::Enter);
	assert_eq!(ui.app().log.last(), Some(&Msg::Collapse(true)));
	assert!(
		node_named(&mut ui, Role::Button, "First").is_none(),
		"the first pane is gone while collapsed, so its controls are not reachable"
	);
	let divider = ui.rect_named("Settings width");
	assert!(
		divider.x0 < 1.0,
		"the divider sits at the start edge: {divider:?}"
	);
	ui.press(Key::Enter);
	assert_eq!(ui.app().log.last(), Some(&Msg::Collapse(false)));
	assert!(node_named(&mut ui, Role::Button, "First").is_some());
	ui.press(Key::ArrowRight);
	assert!(ui.app().sizes().is_empty() || ui.app().position >= 300.0);
}

#[test]
fn a_collapsed_divider_ignores_arrows_and_a_double_click_restores_it() {
	let mut ui = pane();
	ui.dispatch(Msg::Collapse(true));
	ui.tab();
	ui.press(Key::ArrowRight);
	assert!(ui.app().sizes().is_empty());
	let at = middle(divider(&mut ui));
	ui.double_click(at.x, at.y);
	assert_eq!(ui.app().log.last(), Some(&Msg::Resize(300.0)));
	assert!(ui.app().log.contains(&Msg::Collapse(false)));
}

#[test]
fn the_divider_shows_the_resize_cursor_and_keeps_it_through_a_drag() {
	let mut ui = pane();
	let at = middle(divider(&mut ui));
	ui.hover(at.x, at.y);
	assert_eq!(ui.cursor(), CursorShape::ResizeColumn);
	// Over the pane's own button the pointer is a hand.
	ui.hover(100.0, 100.0);
	assert_eq!(ui.cursor(), CursorShape::Pointer);
	ui.hover(at.x, at.y);
	ui.press_pointer(at.x, at.y);
	ui.hover(at.x + 200.0, 190.0);
	assert_eq!(
		ui.cursor(),
		CursorShape::ResizeColumn,
		"held by the divider while the pointer is elsewhere"
	);
	ui.release_pointer(at.x + 200.0, 190.0);
}

#[test]
fn the_divider_is_a_tab_stop_and_a_splitter_with_a_value_between_its_limits() {
	let mut ui = pane();
	ui.tab();
	let update = ui.runtime().accessibility();
	let focus = update.focus;
	let (_, node) = update
		.nodes
		.iter()
		.find(|(id, _)| *id == focus)
		.expect("a focused node");
	assert_eq!(
		node.label(),
		Some("First"),
		"the first pane's button comes first"
	);
	ui.tab();
	let node = node_named(&mut ui, Role::Splitter, "Settings width").expect("the divider");
	assert_eq!(node.numeric_value(), Some(300.0));
	assert_eq!(node.min_numeric_value(), Some(200.0));
	assert_eq!(node.max_numeric_value(), Some(400.0));
	assert_eq!(node.orientation(), Some(Orientation::Vertical));
	ui.press(Key::ArrowRight);
	let node = node_named(&mut ui, Role::Splitter, "Settings width").expect("the divider");
	assert_eq!(node.numeric_value(), Some(316.0));
	ui.dispatch(Msg::Collapse(true));
	let node = node_named(&mut ui, Role::Splitter, "Settings width").expect("the divider");
	assert_eq!(
		node.numeric_value(),
		Some(0.0),
		"nothing of the first pane shows"
	);
}

#[test]
fn the_first_pane_gives_way_in_a_window_too_narrow_for_both() {
	let mut ui = Harness::builder().size(500.0, 200.0).build(SplitLab::new());
	let first = ui.rect_named("First");
	let second = ui.rect_named("Second");
	assert!(second.width() >= 250.0 - 1.0, "{second:?}");
	assert!(first.x1 <= second.x0, "{first:?} {second:?}");
	assert!(first.width() >= 200.0 - 1.0, "{first:?}");
}

// --- Speed ---------------------------------------------------------------------------------

/// A divider drag with the section column inside the first pane, 1280 by 800 at 1x, drawn on the
/// CPU backend in its fast mode: the event, `update`, the view, layout, painting and the raster.
#[test]
fn a_divider_drag_frame_takes_8_ms_or_less() {
	const WIDTH: f64 = 1280.0;
	const HEIGHT: f64 = 800.0;
	struct Full {
		lab: SectionLab,
		position: f32,
		resizes: usize,
	}
	impl App for Full {
		type Msg = Msg;
		fn update(&mut self, message: Msg) -> Task<Msg> {
			if let Msg::Resize(width) = message {
				self.position = width;
				self.resizes += 1;
				return Task::none();
			}
			self.lab.update(message)
		}
		fn view(&self) -> Element<Msg> {
			let first = self.lab.view().width(Dim::Auto);
			column([Element::from(
				split(
					text("Settings width"),
					first,
					Button::new(text("Preview")).on_press(Msg::Body).into(),
					self.position,
					Msg::Resize,
				)
				.limits(300.0, 460.0, 360.0),
			)
			.grow(1.0)])
		}
		fn title(&self) -> UiText {
			text("Budget")
		}
	}
	let mut ui = Harness::builder().size(WIDTH, HEIGHT).build(Full {
		lab: {
			let mut lab = SectionLab::new();
			lab.open = [true, true, true];
			lab
		},
		position: 340.0,
		resizes: 0,
	});
	let mut backend = CpuBackend::fast();
	let mut draw = |ui: &mut Harness<Full>| {
		let list = ui.runtime().frame();
		backend
			.render(list, Target::from_logical(WIDTH, HEIGHT, 1.0))
			.expect("the CPU draws");
	};
	ui.describe();
	draw(&mut ui);
	let at = middle(ui.rect_named("Settings width"));
	ui.press_pointer(at.x, at.y);
	let frames = if cfg!(debug_assertions) { 6 } else { 300 };
	let mut times: Vec<f64> = (0..frames)
		.map(|step| {
			let x =
				at.x + 60.0 + if step % 2 == 0 { 40.0 } else { -40.0 } * (step % 7) as f64 / 7.0;
			let start = Instant::now();
			ui.hover(x, at.y);
			draw(&mut ui);
			start.elapsed().as_secs_f64() * 1000.0
		})
		.collect();
	assert!(
		ui.app().resizes * 2 >= frames,
		"most frames moved the divider: {} resizes in {frames} frames",
		ui.app().resizes
	);
	times.sort_by(f64::total_cmp);
	let median = times[times.len() / 2];
	let p95 = times[times.len() * 95 / 100];
	let max = times[times.len() - 1];
	eprintln!(
		"divider drag: median {median:.3} ms, p95 {p95:.3} ms, max {max:.3} ms (budget p95 8 ms)"
	);
	if !cfg!(debug_assertions) {
		assert!(p95 <= 8.0, "p95 {p95:.3} ms is over the 8 ms budget");
	}
}
