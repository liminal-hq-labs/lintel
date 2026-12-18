// Segmented fill, the one-line dropdown label and the disabled button, from the Platen design review.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! WP-UIK-31: a segmented switch is as wide as its options unless it fills (and then they share
//! the track equally); a dropdown's closed label is one line with an ellipsis in a field of any
//! width, keeps its 28 px height and its full text in the accessibility tree; a disabled
//! button's border and text differ plainly from an enabled one's. Goldens are in
//! `tests/golden/widgets/`.

use accesskit::Role;
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Padding, Space, column};
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::dropdown::{Dropdown, DropdownOption};
use lintel_widgets::segmented::Segmented;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Pick(usize),
}

fn text(words: &str) -> UiText {
	UiText::data(words.to_string())
}

fn golden<A: App>(ui: &mut Harness<A>, name: &str) {
	ui.assert_png(&format!("widgets/{name}"), 1.0)
		.assert_png(&format!("widgets/{name}"), 2.0);
}

/// The boxes of the tabs, left to right, in window pixels.
fn tabs<A: App>(ui: &mut Harness<A>) -> Vec<(f64, f64)> {
	let update = ui.runtime().accessibility();
	let mut boxes: Vec<(f64, f64)> = update
		.nodes
		.iter()
		.filter(|(_, node)| node.role() == Role::Tab)
		.map(|(_, node)| {
			let bounds = node.bounds().expect("bounds");
			(bounds.x0, bounds.x1)
		})
		.collect();
	boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
	boxes
}

// --- Segmented -------------------------------------------------------------------------------

struct Switches {
	fill: bool,
	selected: usize,
}

impl App for Switches {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		let Msg::Pick(at) = message;
		self.selected = at;
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let switch = Segmented::new(
			text("Kind"),
			[text("Photo"), text("Document"), text("Auto")],
			self.selected,
			Msg::Pick,
		)
		.fill(self.fill);
		column([switch.into()])
			.padding(Padding::all(Space::S2))
			.width(Dim::Px(320.0))
	}

	fn title(&self) -> UiText {
		text("Switches")
	}
}

fn switches(fill: bool, theme: ThemeId) -> Harness<Switches> {
	Harness::builder()
		.size(320.0, 44.0)
		.theme(theme)
		.build(Switches { fill, selected: 1 })
}

#[test]
fn a_switch_without_fill_is_as_wide_as_its_options_at_the_start_of_the_column() {
	let mut ui = switches(false, ThemeId::AfterglowDark);
	let boxes = tabs(&mut ui);
	assert_eq!(boxes.len(), 3);
	let last = boxes.last().expect("a tab").1;
	assert!(
		last < 250.0,
		"the track ends at {last}, not near the 320 px edge"
	);
	assert!(
		boxes[0].0 < 16.0,
		"the first option starts at the column's start"
	);
	golden(&mut ui, "segmented-shrink-dark");
	golden(
		&mut switches(false, ThemeId::AfterglowLight),
		"segmented-shrink-light",
	);
}

#[test]
fn a_switch_with_fill_shares_the_track_equally() {
	let mut ui = switches(true, ThemeId::AfterglowDark);
	let boxes = tabs(&mut ui);
	let widths: Vec<f64> = boxes.iter().map(|(a, b)| b - a).collect();
	assert!(
		widths
			.windows(2)
			.all(|pair| (pair[0] - pair[1]).abs() < 0.5),
		"unequal options: {widths:?}"
	);
	let last = boxes.last().expect("a tab").1;
	assert!(last > 300.0, "the track fills the column: ends at {last}");
	golden(&mut ui, "segmented-fill-dark");
	golden(
		&mut switches(true, ThemeId::AfterglowLight),
		"segmented-fill-light",
	);
}

#[test]
fn a_filling_switch_still_chooses_by_click() {
	let mut ui = switches(true, ThemeId::AfterglowDark);
	ui.click_named("Auto");
	assert_eq!(ui.app().selected, 2);
}

// --- Dropdown --------------------------------------------------------------------------------

struct Presets {
	width: f64,
}

const LONG: &str = "Photos 600 (changed)";

impl App for Presets {
	type Msg = Msg;

	fn update(&mut self, _message: Msg) -> Task<Msg> {
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let field = Dropdown::new(
			text("Preset"),
			[
				DropdownOption::new(text(LONG)),
				DropdownOption::new(text("Documents 300")),
			],
		)
		.selected(Some(0))
		.on_select(Msg::Pick);
		column([Element::from(field).width(Dim::Px(self.width as f32))])
			.padding(Padding::all(Space::S2))
			.align(Align::Start)
	}

	fn title(&self) -> UiText {
		text("Presets")
	}
}

fn presets(width: f64) -> Harness<Presets> {
	Harness::builder()
		.size(width + 16.0, 44.0)
		.build(Presets { width })
}

fn field_height(ui: &mut Harness<Presets>) -> f64 {
	let id = ui.runtime().focus_order()[0];
	ui.runtime().rect_of(id).expect("a box").height()
}

#[test]
fn a_long_dropdown_label_is_one_line_with_an_ellipsis_at_the_same_height() {
	let mut roomy = presets(240.0);
	let mut narrow = presets(120.0);
	let height = field_height(&mut roomy);
	assert_eq!(field_height(&mut narrow), height);
	golden(&mut roomy, "dropdown-label-fits");
	golden(&mut narrow, "dropdown-label-ellipsis");
	golden(&mut presets(72.0), "dropdown-label-ellipsis-tiny");
}

#[test]
fn the_dropdown_keeps_the_full_label_as_its_accessible_value() {
	let mut ui = presets(120.0);
	let update = ui.runtime().accessibility();
	let value = update
		.nodes
		.iter()
		.find(|(_, node)| node.role() == Role::ComboBox)
		.and_then(|(_, node)| node.value().map(str::to_string));
	assert_eq!(value.as_deref(), Some(LONG));
}

// --- Disabled buttons ------------------------------------------------------------------------

struct Buttons;

impl App for Buttons {
	type Msg = Msg;

	fn update(&mut self, _message: Msg) -> Task<Msg> {
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let one = |variant, disabled| -> Element<Msg> {
			Element::from(
				Button::new(text("Detect"))
					.variant(variant)
					.on_press(Msg::Pick(0)),
			)
			.disabled(disabled)
		};
		lintel_core::layout::row([
			one(ButtonVariant::Secondary, false),
			one(ButtonVariant::Secondary, true),
			one(ButtonVariant::Primary, false),
			one(ButtonVariant::Primary, true),
			one(ButtonVariant::Ghost, false),
			one(ButtonVariant::Ghost, true),
		])
		.padding(Padding::all(Space::S2))
		.gap(Space::S2)
	}

	fn title(&self) -> UiText {
		text("Buttons")
	}
}

#[test]
fn a_disabled_button_differs_plainly_from_an_enabled_one_in_each_theme() {
	for theme in [ThemeId::AfterglowLight, ThemeId::AfterglowDark] {
		let mut ui = Harness::builder()
			.size(540.0, 44.0)
			.theme(theme)
			.build(Buttons);
		golden(
			&mut ui,
			&format!("button-disabled-pairs-{}", theme.as_str()),
		);
	}
}
