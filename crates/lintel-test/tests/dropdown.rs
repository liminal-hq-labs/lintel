// Tests of the floating dropdown list: it leaves the layout alone, flips, scrolls, escapes clips and closes.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The open dropdown's list floats over the page on core's overlay layer: nothing below the field
//! moves, it flips above near the bottom of the window, a long list is twelve rows tall and
//! scrolls with the highlight kept in view, it is not clipped by a scroll view around the field,
//! the wheel over it turns it and not the page, and scrolling the page or deactivating the window
//! closes it. Goldens are in `tests/golden/widgets/`; the keyboard tests of the field itself are in
//! `forms.rs`.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::Key;
use lintel_core::geometry::Rect;
use lintel_core::layout::{Dim, Padding, Space, column, spacer};
use lintel_core::state::ScrollState;
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_widgets::button::Button;
use lintel_widgets::dropdown::{Dropdown, DropdownOption};
use lintel_widgets::scroll::scroll_view;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Open(bool),
	Pick(usize),
	Next,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Layout {
	/// The field, then a button below it.
	Plain,
	/// The field at the bottom of the window.
	Bottom,
	/// The field in a scroll view that is shorter than the list.
	InScroll,
	/// The field at the top of a scroll view with a long page under it.
	OnPage,
}

struct Page {
	layout: Layout,
	options: usize,
	open: bool,
	pick: Option<usize>,
	next: u32,
}

impl Page {
	fn new(layout: Layout, options: usize) -> Page {
		Page {
			layout,
			options,
			open: false,
			pick: None,
			next: 0,
		}
	}

	fn dropdown(&self) -> Element<Msg> {
		let options: Vec<DropdownOption> = if self.options == 4 {
			vec![
				DropdownOption::new(t(msg::FORMS_COUNTRY_CANADA)),
				DropdownOption::new(t(msg::FORMS_COUNTRY_IRELAND)),
				DropdownOption::new(t(msg::FORMS_COUNTRY_JAPAN)),
				DropdownOption::new(t(msg::FORMS_COUNTRY_NORWAY)).disabled(true),
			]
		} else {
			(0..self.options)
				.map(|n| DropdownOption::new(UiText::data(format!("Option {n}"))))
				.collect()
		};
		Dropdown::new(t(msg::FORMS_COUNTRY), options)
			.placeholder(t(msg::FORMS_COUNTRY_PLACEHOLDER))
			.selected(self.pick)
			.open(self.open)
			.on_open_change(Msg::Open)
			.on_select(Msg::Pick)
			.into()
	}
}

impl App for Page {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::Open(open) => self.open = open,
			Msg::Pick(index) => self.pick = Some(index),
			Msg::Next => self.next += 1,
		}
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let next = || -> Element<Msg> { Button::new(t(msg::COMMON_OK)).on_press(Msg::Next).into() };
		let filler = || Element::new(Filler).height(Dim::Px(600.0));
		let page = match self.layout {
			Layout::Plain => column([self.dropdown().width(Dim::Px(220.0)), next()]),
			Layout::Bottom => column([spacer(), self.dropdown().width(Dim::Px(220.0))]),
			Layout::InScroll => column([scroll_view(
				t(msg::FORMS_COUNTRY),
				column([self.dropdown().width(Dim::Px(220.0)), next()]),
			)
			.height(Dim::Px(90.0))]),
			Layout::OnPage => column([scroll_view(
				t(msg::FORMS_COUNTRY),
				column([self.dropdown().width(Dim::Px(220.0)), filler()]),
			)]),
		};
		page.padding(Padding::all(Space::S2)).gap(Space::S2)
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

/// An empty box of a height, so a page has something to scroll.
struct Filler;
impl<Msg: 'static> lintel_core::widget::Widget<Msg> for Filler {}

fn page(layout: Layout, options: usize, width: f64, height: f64) -> Harness<Page> {
	Harness::builder()
		.size(width, height)
		.build(Page::new(layout, options))
}

fn open_with_keyboard(ui: &mut Harness<Page>) {
	ui.tab().press(Key::ArrowDown);
	assert!(ui.app().open);
}

/// The field's box: the first stop in the Tab order.
fn field_box(ui: &mut Harness<Page>) -> Rect {
	let id = ui.runtime().focus_order()[0];
	ui.runtime().rect_of(id).expect("a box")
}

fn list(ui: &mut Harness<Page>) -> Rect {
	let id = *ui.runtime().overlays().first().expect("the list is open");
	ui.runtime().rect_of(id).expect("a box")
}

#[test]
fn the_open_list_floats_and_nothing_below_the_field_moves() {
	let mut ui = page(Layout::Plain, 4, 244.0, 200.0);
	let closed = ui.rect_named("OK");
	let field = field_box(&mut ui);
	open_with_keyboard(&mut ui);
	assert_eq!(ui.rect_named("OK"), closed, "the button below did not move");
	assert_eq!(field_box(&mut ui), field, "nor did the field");
	let list = list(&mut ui);
	assert!(list.y0 >= field.y1, "the list is under the field");
	assert!(list.intersect(closed).area() > 0.0, "and over the button");
	assert!(
		list.width() >= field.width() - 0.5,
		"at least as wide as the field"
	);
}

#[test]
fn the_list_is_at_least_as_wide_as_its_field() {
	let mut ui = page(Layout::Plain, 4, 400.0, 200.0);
	let field = field_box(&mut ui);
	open_with_keyboard(&mut ui);
	let list = list(&mut ui);
	assert!(
		(list.width() - field.width()).abs() < 0.5,
		"{list:?} {field:?}"
	);
	assert_eq!(list.x0, field.x0);
}

#[test]
fn the_list_flips_above_a_field_at_the_bottom_of_the_window() {
	let mut ui = page(Layout::Bottom, 4, 244.0, 200.0);
	let field = field_box(&mut ui);
	open_with_keyboard(&mut ui);
	let list = list(&mut ui);
	assert!(list.y1 <= field.y0, "it opens above: {list:?} {field:?}");
	ui.assert_png("widgets/dropdown-open-near-bottom", 1.0)
		.assert_png("widgets/dropdown-open-near-bottom", 2.0);
}

#[test]
fn a_long_list_is_twelve_rows_tall_and_scrolls_with_the_highlight_in_view() {
	let mut ui = page(Layout::Plain, 30, 244.0, 460.0);
	open_with_keyboard(&mut ui);
	let theme = lintel_tokens::Theme::load(lintel_tokens::ThemeId::Afterglow).expect("a theme");
	let row = f64::from(
		theme
			.type_style("ui-base")
			.map_or(0.0, |s| s.size * s.line_height),
	) + f64::from(theme.spacing.s1) * 2.0;
	let shown = list(&mut ui);
	let expected = row * 12.0 + f64::from(theme.spacing.s1) * 2.0;
	assert!(
		(shown.height() - expected).abs() < 0.5,
		"twelve rows: {} against {expected}",
		shown.height()
	);
	// Down past the twelfth row scrolls the list so the highlight stays inside it.
	for _ in 0..20 {
		ui.press(Key::ArrowDown);
	}
	let focused = ui.rect_named("Option 20");
	let shown = list(&mut ui);
	assert!(
		focused.y0 >= shown.y0 && focused.y1 <= shown.y1 + 0.5,
		"the highlighted row {focused:?} is inside the list {shown:?}"
	);
	ui.assert_png("widgets/dropdown-long", 1.0)
		.assert_png("widgets/dropdown-long", 2.0);
	// End goes to the last option and keeps it in view.
	ui.press(Key::End);
	let last = ui.rect_named("Option 29");
	let shown = list(&mut ui);
	assert!(last.y1 <= shown.y1 + 0.5 && last.y0 >= shown.y0);
	ui.press(Key::Enter);
	assert_eq!(ui.app().pick, Some(29));
}

#[test]
fn the_list_is_not_clipped_by_a_scroll_view_around_the_field() {
	let mut ui = page(Layout::InScroll, 4, 244.0, 260.0);
	let view = {
		let id = ui.runtime().ids()[2];
		ui.runtime().rect_of(id).expect("the scroll view's box")
	};
	open_with_keyboard(&mut ui);
	let list = list(&mut ui);
	assert!(
		list.y1 > view.y1 + 20.0,
		"the list {list:?} reaches below the scroll view {view:?}"
	);
	ui.assert_png("widgets/dropdown-in-scroll", 1.0)
		.assert_png("widgets/dropdown-in-scroll", 2.0);
}

#[test]
fn the_wheel_over_the_list_turns_the_list_and_not_the_page() {
	let mut ui = page(Layout::OnPage, 30, 244.0, 300.0);
	open_with_keyboard(&mut ui);
	let shown = list(&mut ui);
	let list_id = ui.runtime().overlays()[0];
	let page_id = ui.runtime().ids()[2];
	let (x, y) = ((shown.x0 + shown.x1) / 2.0, (shown.y0 + shown.y1) / 2.0);
	ui.wheel(x, y, 0.0, 60.0);
	assert!(ui.app().open, "the wheel over the list leaves it open");
	let page_offset = ui
		.runtime()
		.state()
		.get::<ScrollState>(page_id)
		.map_or(0.0, |scroll| scroll.offset);
	assert_eq!(page_offset, 0.0, "the page did not move");
	let ids = ui.runtime().ids();
	let scrolled = ids
		.iter()
		.filter(|id| **id != page_id)
		.filter_map(|id| {
			ui.runtime()
				.state()
				.get::<ScrollState>(*id)
				.map(|s| s.offset)
		})
		.any(|offset| offset > 0.0);
	assert!(scrolled, "the list scrolled");
	let _ = list_id;
}

#[test]
fn scrolling_the_page_under_an_open_list_closes_it() {
	let mut ui = page(Layout::OnPage, 4, 244.0, 300.0);
	open_with_keyboard(&mut ui);
	ui.wheel(230.0, 280.0, 0.0, 40.0);
	assert!(!ui.app().open);
}

#[test]
fn the_window_going_inactive_or_resizing_closes_the_list() {
	let mut ui = page(Layout::Plain, 4, 244.0, 200.0);
	open_with_keyboard(&mut ui);
	ui.window_focus(false);
	assert!(!ui.app().open, "deactivating the window closes it");
	let mut ui = page(Layout::Plain, 4, 244.0, 200.0);
	open_with_keyboard(&mut ui);
	ui.resize(300.0, 200.0);
	assert!(!ui.app().open, "resizing the window closes it");
}

#[test]
fn a_press_outside_closes_the_list_and_a_press_on_it_does_not() {
	let mut ui = page(Layout::Plain, 4, 244.0, 400.0);
	open_with_keyboard(&mut ui);
	let shown = list(&mut ui);
	// On the list's own edge, between rows: not outside.
	ui.click(shown.x0 + 1.0, shown.y0 + 1.0);
	assert!(ui.app().open, "a press on the list's padding keeps it open");
	assert!(
		ui.runtime().focused().is_some(),
		"and the field keeps the keyboard"
	);
	ui.click(230.0, 380.0);
	assert!(!ui.app().open, "a press elsewhere closes it");
}

#[test]
fn the_field_names_the_list_it_controls_and_the_highlighted_option() {
	let mut ui = page(Layout::Plain, 4, 244.0, 200.0);
	open_with_keyboard(&mut ui);
	ui.press(Key::ArrowDown);
	let update = ui.runtime().accessibility();
	let nodes: std::collections::HashMap<_, _> = update.nodes.iter().cloned().collect();
	let combo = nodes
		.values()
		.find(|node| node.role() == accesskit::Role::ComboBox)
		.expect("a combo box");
	let list = nodes
		.iter()
		.find(|(_, node)| node.role() == accesskit::Role::ListBox)
		.expect("a list box");
	assert_eq!(
		combo.controls(),
		[*list.0],
		"the combo box controls the list"
	);
	let active = combo.active_descendant().expect("an active option");
	assert_eq!(nodes[&active].label(), Some("Ireland"));
	assert!(list.1.children().contains(&active));
}

#[test]
fn the_open_list_mirrors_in_a_right_to_left_locale() {
	let mut ui = Harness::builder()
		.size(244.0, 200.0)
		.locale("ar-XB")
		.build(Page::new(Layout::Plain, 4));
	let field = field_box(&mut ui);
	open_with_keyboard(&mut ui);
	let list = list(&mut ui);
	assert!(
		(list.x1 - field.x1).abs() < 0.5,
		"it starts at the field's start edge"
	);
	ui.assert_png("widgets/dropdown-rtl", 1.0)
		.assert_png("widgets/dropdown-rtl", 2.0);
}
