// Behaviour, goldens and speed of the slider and its pairing with a number field.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The slider: keys in both directions, a drag with the detent, a press on the track, the change
//! and commit sequence of a drag, double-click and Escape, the marker in the description, both
//! inline label forms in one 340 px column, the wheel only while focused, the pair staying in step,
//! the cursor, right to left, and the goldens in `tests/golden/widgets/`. A last test times a drag
//! frame; run it in release with `make slider-budget`.

use std::time::Instant;

use accesskit::{Action, Node, Role};
use lintel_core::app::App;
use lintel_core::cursor::CursorShape;
use lintel_core::element::Element;
use lintel_core::event::{Key, Modifiers};
use lintel_core::geometry::Rect;
use lintel_core::layout::{Align, Dim, Padding, Space, column};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_render::cpu::CpuBackend;
use lintel_render::{Backend, Target};
use lintel_test::Harness;
use lintel_widgets::button::Button;
use lintel_widgets::number_field::NumberField;
use lintel_widgets::ribbon::RibbonIcon;
use lintel_widgets::slider::{Slider, slider_with_field};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Change(f64),
	Commit(f64),
	Field(f64),
	Reset,
}

#[derive(Copy, Clone, Debug, PartialEq)]
enum Which {
	/// -100 to 100, a step of 1, no label.
	Plain,
	/// With a detent at 0 and a reset to 0.
	Detent,
	/// With a marker at 12 named "Auto".
	Marker,
	/// Gamma, 0.5 to 3, a step of 0.1, labelled ticks.
	Ticks,
	/// In error.
	Invalid,
	/// The one-row form: inline label, field, detent, marker and a reset button.
	Pair,
	/// The inline label alone (no field).
	Inline,
	/// A pair without a trailing element, no inline label.
	FieldOnly,
	/// A plain slider whose app never stores what it is sent.
	Ignoring,
}

struct Lab {
	which: Which,
	value: f64,
	log: Vec<Msg>,
}

impl Lab {
	fn new(which: Which) -> Lab {
		Lab {
			which,
			value: match which {
				Which::Ticks => 1.0,
				_ => 20.0,
			},
			log: Vec::new(),
		}
	}

	fn changes(&self) -> Vec<f64> {
		self.sent(|message| match message {
			Msg::Change(value) => Some(*value),
			_ => None,
		})
	}

	fn commits(&self) -> Vec<f64> {
		self.sent(|message| match message {
			Msg::Commit(value) => Some(*value),
			_ => None,
		})
	}

	fn sent(&self, pick: impl Fn(&Msg) -> Option<f64>) -> Vec<f64> {
		self.log.iter().filter_map(pick).collect()
	}

	fn slider(&self) -> Slider<Msg> {
		let label = t(msg::GALLERY_INPUTS_SLIDER_BRIGHTNESS);
		let base = |label: UiText| {
			Slider::new(label, self.value, -100.0, 100.0)
				.on_change(Msg::Change)
				.on_commit(Msg::Commit)
		};
		match self.which {
			Which::Plain => base(label),
			Which::Detent => base(label).detent(0.0).reset_to(0.0),
			Which::Marker => base(label).marker(12.0, text("Auto")),
			Which::Invalid => base(label).invalid(true),
			Which::Ticks => Slider::new(text("Gamma"), self.value, 0.5, 3.0)
				.step(0.1)
				.ticks(vec![
					(0.5, Some(text("0.5"))),
					(1.0, Some(text("1.0"))),
					(2.0, Some(text("2.0"))),
					(3.0, Some(text("3.0"))),
				])
				.on_change(Msg::Change)
				.on_commit(Msg::Commit),
			Which::Pair | Which::Inline => base(t(msg::GALLERY_INPUTS_SLIDER_SHADOWS))
				.detent(0.0)
				.reset_to(0.0)
				.marker(12.0, text("Auto"))
				.label_inline(96.0)
				.value_text(text("Brightness 20")),
			Which::FieldOnly | Which::Ignoring => base(label),
		}
	}

	fn field(&self) -> NumberField<Msg> {
		NumberField::new(text("Brightness value"), self.value)
			.range(-100.0, 100.0)
			.on_commit(Msg::Field)
	}

	fn control(&self) -> Element<Msg> {
		match self.which {
			Which::Pair => slider_with_field(
				self.slider(),
				self.field(),
				Some(
					Button::new(text("Reset brightness"))
						.icon_only(RibbonIcon::Reset)
						.on_press(Msg::Reset)
						.into(),
				),
			),
			Which::FieldOnly => slider_with_field(self.slider(), self.field(), None),
			_ => self.slider().into(),
		}
	}
}

impl App for Lab {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match &message {
			Msg::Change(value) | Msg::Commit(value) | Msg::Field(value)
				if self.which != Which::Ignoring =>
			{
				self.value = *value;
			}
			Msg::Reset if self.which != Which::Ignoring => self.value = 0.0,
			_ => {}
		}
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([self.control().width(Dim::Px(WIDTH))])
			.padding(Padding::all(Space::S2))
			.align(Align::Start)
	}

	fn title(&self) -> UiText {
		text("Slider")
	}
}

/// The column the controls sit in, as Platen's settings column is.
const WIDTH: f32 = 340.0;

fn text(words: &str) -> UiText {
	UiText::data(words.to_string())
}

fn lab(which: Which) -> Harness<Lab> {
	lab_in(which, "en-CA")
}

fn lab_in(which: Which, locale: &str) -> Harness<Lab> {
	let height = match which {
		Which::Ticks => 72.0,
		Which::Pair | Which::Inline | Which::FieldOnly => 84.0,
		_ => 52.0,
	};
	let mut ui = Harness::builder()
		.size(f64::from(WIDTH) + 16.0, height)
		.locale(locale)
		.build(Lab::new(which));
	ui.describe();
	ui
}

/// The slider's node in the current tree.
fn node(ui: &mut Harness<Lab>) -> Node {
	let update = ui.runtime().accessibility();
	update
		.nodes
		.into_iter()
		.find(|(_, node)| node.role() == Role::Slider)
		.map(|(_, node)| node)
		.expect("a slider node")
}

fn slider_rect(ui: &mut Harness<Lab>) -> Rect {
	let bounds = node(ui).bounds().expect("bounds");
	Rect::new(bounds.x0, bounds.y0, bounds.x1, bounds.y1)
}

/// The track's own box: the slider's, less the label before it in the inline form.
fn track_of(ui: &mut Harness<Lab>, inline: Option<f64>) -> Rect {
	let rect = slider_rect(ui);
	match inline {
		Some(room) => Rect::new(rect.x0 + room + 8.0, rect.y0, rect.x1, rect.y1),
		None => rect,
	}
}

/// The x of the thumb's centre for `value` on `track`, in a left-to-right locale.
fn x_for(track: Rect, min: f64, max: f64, value: f64) -> f64 {
	track.x0 + 7.0 + (value - min) / (max - min) * (track.width() - 14.0)
}

fn middle(rect: Rect) -> f64 {
	(rect.y0 + rect.y1) / 2.0
}

fn plain_x(ui: &mut Harness<Lab>, value: f64) -> (f64, f64) {
	let track = track_of(ui, None);
	(x_for(track, -100.0, 100.0, value), track.y0 + 14.0)
}

// --- Keys ------------------------------------------------------------------------------------

#[test]
fn arrows_page_keys_home_and_end_move_the_value_through_both() {
	let mut ui = lab(Which::Plain);
	ui.tab();
	ui.press(Key::ArrowRight);
	ui.press(Key::ArrowUp);
	ui.press(Key::ArrowLeft);
	ui.press(Key::ArrowDown);
	ui.press(Key::PageUp);
	ui.press(Key::PageDown);
	ui.press_with(Key::ArrowRight, Modifiers::SHIFT);
	ui.press(Key::Home);
	ui.press(Key::End);
	assert_eq!(
		ui.app().changes(),
		[21.0, 22.0, 21.0, 20.0, 40.0, 20.0, 40.0, -100.0, 100.0]
	);
	assert_eq!(ui.app().changes(), ui.app().commits());
	// Pressing End again changes nothing and sends nothing.
	let sent = ui.app().log.len();
	ui.press(Key::End);
	assert_eq!(ui.app().log.len(), sent);
}

#[test]
fn left_and_right_swap_in_right_to_left() {
	let mut ui = lab_in(Which::Plain, "ar-XB");
	ui.tab();
	ui.press(Key::ArrowLeft);
	assert_eq!(
		ui.app().changes(),
		[21.0],
		"Left raises it in right to left"
	);
	ui.press(Key::ArrowRight);
	ui.press(Key::ArrowDown);
	assert_eq!(ui.app().changes(), [21.0, 20.0, 19.0]);
}

#[test]
fn the_wheel_changes_the_value_only_while_focused() {
	let mut ui = lab(Which::Plain);
	let (x, y) = plain_x(&mut ui, 20.0);
	ui.wheel(x, y, 0.0, -40.0);
	assert!(
		ui.app().log.is_empty(),
		"an unfocused slider ignores the wheel"
	);
	ui.tab();
	ui.wheel(x, y, 0.0, -40.0);
	ui.wheel(x, y, 0.0, 40.0);
	ui.wheel(x, y, 0.0, 40.0);
	assert_eq!(ui.app().changes(), [21.0, 20.0, 19.0]);
	assert_eq!(ui.app().commits(), [21.0, 20.0, 19.0]);
}

#[test]
fn assistive_technology_sets_the_value_through_both() {
	let mut ui = lab(Which::Plain);
	let id = {
		let update = ui.runtime().accessibility();
		update
			.nodes
			.iter()
			.find(|(_, node)| node.role() == Role::Slider)
			.map(|(id, _)| *id)
			.expect("a slider")
	};
	ui.runtime()
		.access_action(id, Action::SetValue, Some("64".to_string()));
	ui.runtime()
		.access_action(id, Action::SetValue, Some("loud".to_string()));
	ui.runtime()
		.access_action(id, Action::SetValue, Some("900".to_string()));
	assert_eq!(ui.app().changes(), [64.0, 100.0]);
	assert_eq!(ui.app().commits(), [64.0, 100.0]);
}

// --- The pointer -----------------------------------------------------------------------------

#[test]
fn a_press_on_the_track_moves_the_thumb_there_and_a_drag_follows() {
	let mut ui = lab(Which::Plain);
	let (x, y) = plain_x(&mut ui, 60.0);
	ui.press_pointer(x, y);
	assert_eq!(ui.app().changes(), [60.0]);
	assert!(
		ui.app().commits().is_empty(),
		"a commit waits for the release"
	);
	ui.advance(16);
	let (to, _) = plain_x(&mut ui, 80.0);
	ui.hover(to, y);
	ui.advance(16);
	let (to, _) = plain_x(&mut ui, 90.0);
	ui.hover(to, y);
	ui.release_pointer(to, y);
	assert_eq!(ui.app().changes(), [60.0, 80.0, 90.0]);
	assert_eq!(ui.app().commits(), [90.0]);
	assert!(ui.app().log.last() == Some(&Msg::Commit(90.0)));
}

#[test]
fn a_drag_sends_at_most_one_change_a_frame_and_the_last_value_on_release() {
	let mut ui = lab(Which::Plain);
	let (x, y) = plain_x(&mut ui, 0.0);
	ui.press_pointer(x, y);
	let first = ui.app().changes().len();
	for value in [10.0, 20.0, 30.0, 40.0] {
		let (x, _) = plain_x(&mut ui, value);
		ui.hover(x, y);
	}
	// All four moves landed in the frame of the press: nothing more went.
	assert_eq!(ui.app().changes().len(), first);
	ui.advance(16);
	let (x, _) = plain_x(&mut ui, 50.0);
	ui.hover(x, y);
	ui.hover(x + 1.0, y);
	assert_eq!(ui.app().changes().len(), first + 1);
	ui.release_pointer(x + 1.0, y);
	let commits = ui.app().commits();
	assert_eq!(commits.len(), 1);
	assert_eq!(
		ui.app().changes().last(),
		commits.last(),
		"the commit's value was sent as a change too"
	);
}

#[test]
fn grabbing_the_thumb_does_not_jump_it() {
	let mut ui = lab(Which::Plain);
	let (x, y) = plain_x(&mut ui, 20.0);
	ui.press_pointer(x + 4.0, y);
	assert!(
		ui.app().changes().is_empty(),
		"a press on the thumb moves nothing"
	);
	ui.advance(16);
	ui.hover(x + 4.0 + 30.0, y);
	assert_eq!(ui.app().changes(), [38.0]);
	ui.release_pointer(x + 34.0, y);
	assert_eq!(ui.app().commits(), [38.0]);
}

#[test]
fn a_click_on_the_thumb_without_moving_sends_nothing() {
	let mut ui = lab(Which::Plain);
	let (x, y) = plain_x(&mut ui, 20.0);
	ui.click(x, y);
	assert!(ui.app().log.is_empty());
}

#[test]
fn the_detent_catches_within_two_pixels_while_dragging() {
	let mut ui = lab(Which::Detent);
	let (x, y) = plain_x(&mut ui, 40.0);
	let (zero, _) = plain_x(&mut ui, 0.0);
	ui.press_pointer(x, y);
	ui.advance(16);
	// 1.5 px short of the detent is 0.
	ui.hover(zero - 1.5, y);
	ui.advance(16);
	assert_eq!(
		ui.app().changes().last(),
		Some(&0.0),
		"{:?}",
		ui.app().changes()
	);
	// 3 px short is not caught; the value is the grid value nearest.
	ui.hover(zero - 3.0, y);
	let last = *ui.app().changes().last().expect("a change");
	assert!((-3.0..0.0).contains(&last), "{last}");
	ui.release_pointer(zero - 3.0, y);
}

#[test]
fn a_double_click_resets_through_both() {
	let mut ui = lab(Which::Detent);
	let (x, y) = plain_x(&mut ui, 20.0);
	ui.double_click(x + 40.0, y);
	assert_eq!(ui.app().changes().last(), Some(&0.0));
	assert_eq!(ui.app().commits().last(), Some(&0.0));
	assert_eq!(ui.app().value, 0.0);
	// A slider without `reset_to` ignores the second click.
	let mut ui = lab(Which::Plain);
	let (x, y) = plain_x(&mut ui, 20.0);
	ui.double_click(x, y);
	assert!(ui.app().log.is_empty());
}

#[test]
fn escape_during_a_drag_puts_the_value_back_through_both() {
	let mut ui = lab(Which::Plain);
	let (x, y) = plain_x(&mut ui, 20.0);
	ui.press_pointer(x, y);
	ui.advance(16);
	let (to, _) = plain_x(&mut ui, 70.0);
	ui.hover(to, y);
	assert_eq!(ui.app().changes(), [70.0]);
	ui.press(Key::Escape);
	assert_eq!(ui.app().changes(), [70.0, 20.0]);
	assert_eq!(ui.app().commits(), [20.0]);
	assert_eq!(ui.app().value, 20.0);
	// The release that follows sends nothing more, and further moves are ignored.
	ui.advance(16);
	ui.hover(to + 20.0, y);
	ui.release_pointer(to + 20.0, y);
	assert_eq!(ui.app().commits(), [20.0]);
	assert_eq!(ui.app().changes(), [70.0, 20.0]);
}

#[test]
fn an_app_that_ignores_the_value_shows_the_thumb_where_the_drag_is_then_snaps_back() {
	let mut ui = lab(Which::Ignoring);
	let (x, y) = plain_x(&mut ui, 20.0);
	ui.press_pointer(x, y);
	ui.advance(16);
	let (to, _) = plain_x(&mut ui, 60.0);
	ui.hover(to, y);
	assert_eq!(ui.app().value, 20.0);
	ui.release_pointer(to, y);
	assert_eq!(node(&mut ui).numeric_value(), Some(20.0));
}

#[test]
fn the_cursor_is_a_hand_over_the_thumb_and_a_closed_hand_while_dragging() {
	let mut ui = lab(Which::Plain);
	let (x, y) = plain_x(&mut ui, 20.0);
	ui.hover(x - 60.0, y);
	assert_eq!(ui.cursor(), CursorShape::Default);
	ui.hover(x, y);
	assert_eq!(ui.cursor(), CursorShape::Grab);
	ui.press_pointer(x, y);
	assert_eq!(ui.cursor(), CursorShape::Grabbing);
	ui.hover(x + 80.0, y);
	assert_eq!(ui.cursor(), CursorShape::Grabbing);
	ui.release_pointer(x + 80.0, y);
	assert_ne!(ui.cursor(), CursorShape::Grabbing);
}

// --- Accessibility ---------------------------------------------------------------------------

#[test]
fn the_node_is_a_slider_with_its_number_bounds_step_and_value_text() {
	let mut ui = lab(Which::Pair);
	let slider = node(&mut ui);
	assert_eq!(slider.label(), Some("Shadow detail"));
	assert_eq!(slider.numeric_value(), Some(20.0));
	assert_eq!(slider.min_numeric_value(), Some(-100.0));
	assert_eq!(slider.max_numeric_value(), Some(100.0));
	assert_eq!(slider.numeric_value_step(), Some(1.0));
	assert_eq!(slider.value(), Some("Brightness 20"));
	let mut ui = lab(Which::Plain);
	assert_eq!(node(&mut ui).value(), Some("20"));
}

#[test]
fn the_marker_is_drawn_and_named_in_the_description() {
	let mut ui = lab(Which::Marker);
	assert_eq!(node(&mut ui).description(), Some("Auto: 12"));
	let mut bare = lab(Which::Plain);
	assert_eq!(node(&mut bare).description(), None);
	assert_ne!(
		ui.describe(),
		bare.describe(),
		"the marker adds a mark to the display list"
	);
}

// --- The label forms -------------------------------------------------------------------------

/// How tall the slider is: a label above adds a line.
fn height_of(ui: &mut Harness<Lab>) -> f64 {
	let rect = slider_rect(ui);
	rect.height()
}

#[test]
fn the_inline_label_fits_in_en_ca_and_falls_back_above_in_en_xa_in_one_column() {
	let mut fits = lab_in(Which::Inline, "en-CA");
	let mut above = lab_in(Which::Inline, "en-XA");
	let one_row = height_of(&mut fits);
	let two_rows = height_of(&mut above);
	assert_eq!(one_row, 28.0, "label and track share a 28 px row");
	assert!(
		two_rows > 28.0 + 12.0,
		"the label sits on a line above: {two_rows}"
	);
	// The slider is the same 340 px wide in both.
	assert_eq!(slider_rect(&mut fits).width(), f64::from(WIDTH));
	assert_eq!(slider_rect(&mut above).width(), f64::from(WIDTH));
	// In the inline form the thumb travels a shorter track than the label-above form.
	let track = track_of(&mut fits, Some(96.0));
	assert!(track.width() < f64::from(WIDTH) - 96.0);
}

#[test]
fn a_narrow_column_gives_the_label_its_own_line_even_when_it_fits() {
	let mut ui = Harness::builder()
		.size(150.0, 84.0)
		.build(Narrow(Lab::new(Which::Inline)));
	ui.describe();
	let update = ui.runtime().accessibility();
	let bounds = update
		.nodes
		.iter()
		.find(|(_, node)| node.role() == Role::Slider)
		.and_then(|(_, node)| node.bounds())
		.expect("a slider");
	assert!(bounds.y1 - bounds.y0 > 40.0, "{bounds:?}");
}

struct Narrow(Lab);

impl App for Narrow {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.0.update(message)
	}

	fn view(&self) -> Element<Msg> {
		column([self.0.control().width(Dim::Px(130.0))])
			.padding(Padding::all(Space::S2))
			.align(Align::Start)
	}

	fn title(&self) -> UiText {
		text("Narrow")
	}
}

// --- The pair --------------------------------------------------------------------------------

fn rects_of(ui: &mut Harness<Lab>, role: Role) -> Vec<Rect> {
	let update = ui.runtime().accessibility();
	update
		.nodes
		.iter()
		.filter(|(_, node)| node.role() == role)
		.filter_map(|(_, node)| node.bounds())
		.map(|b| Rect::new(b.x0, b.y0, b.x1, b.y1))
		.collect()
}

#[test]
fn the_pair_shows_one_value_and_follows_it_from_either_side() {
	let mut ui = lab(Which::Pair);
	let spin = |ui: &mut Harness<Lab>| {
		let update = ui.runtime().accessibility();
		update
			.nodes
			.into_iter()
			.find(|(_, node)| node.role() == Role::SpinButton)
			.and_then(|(_, node)| node.numeric_value())
	};
	assert_eq!(spin(&mut ui), Some(20.0));
	// The slider moves the field.
	ui.tab();
	ui.press(Key::End);
	assert_eq!(spin(&mut ui), Some(100.0));
	assert_eq!(node(&mut ui).numeric_value(), Some(100.0));
	// The field moves the slider.
	ui.tab().type_text("-35");
	ui.press(Key::Enter);
	assert_eq!(ui.app().log.last(), Some(&Msg::Field(-35.0)));
	assert_eq!(node(&mut ui).numeric_value(), Some(-35.0));
	// The reset button moves both.
	let button = rects_of(&mut ui, Role::Button);
	let button = button.last().copied().expect("a reset button");
	ui.click(button.x0 + 4.0, middle(button));
	assert_eq!(node(&mut ui).numeric_value(), Some(0.0));
	assert_eq!(spin(&mut ui), Some(0.0));
}

#[test]
fn the_field_and_the_reset_button_sit_level_with_the_track_in_both_forms() {
	for locale in ["en-CA", "en-XA"] {
		let mut ui = lab_in(Which::Pair, locale);
		let slider = slider_rect(&mut ui);
		let track_middle = slider.y1 - 4.0 - 14.0;
		let field = rects_of(&mut ui, Role::SpinButton)[0];
		let button = rects_of(&mut ui, Role::Button)
			.last()
			.copied()
			.expect("a button");
		assert!(
			(middle(field) - track_middle).abs() <= 1.0,
			"{locale}: field {field:?} against the track at {track_middle}"
		);
		assert!(
			(middle(button) - track_middle).abs() <= 1.0,
			"{locale}: button {button:?} against the track at {track_middle}"
		);
		assert!(slider.x1 <= field.x0 && field.x1 <= button.x0, "{locale}");
	}
}

// --- Goldens ---------------------------------------------------------------------------------

fn golden(ui: &mut Harness<Lab>, name: &str) {
	ui.assert_png(&format!("widgets/{name}"), 1.0)
		.assert_png(&format!("widgets/{name}"), 2.0)
		.assert_a11y(&format!("widgets/{name}"));
}

#[test]
fn the_slider_at_rest_and_focused() {
	golden(&mut lab(Which::Plain), "slider-rest");
	let mut focused = lab(Which::Plain);
	focused.tab();
	golden(&mut focused, "slider-focus");
	let mut hover = lab(Which::Plain);
	let (x, y) = plain_x(&mut hover, 20.0);
	hover.hover(x, y);
	hover.assert_png("widgets/slider-hover", 1.0);
	let mut dragging = lab(Which::Plain);
	let (x, y) = plain_x(&mut dragging, 20.0);
	dragging.press_pointer(x, y);
	dragging.advance(16);
	let (to, _) = plain_x(&mut dragging, 55.0);
	dragging.hover(to, y);
	dragging.assert_png("widgets/slider-dragging", 1.0);
}

#[test]
fn the_slider_with_ticks_a_detent_a_marker_in_error_and_disabled() {
	golden(&mut lab(Which::Ticks), "slider-ticks");
	golden(&mut lab(Which::Detent), "slider-detent");
	let mut negative = lab(Which::Detent);
	negative.dispatch(Msg::Commit(-45.0));
	negative.assert_png("widgets/slider-detent-negative", 1.0);
	golden(&mut lab(Which::Marker), "slider-marker");
	golden(&mut lab(Which::Invalid), "slider-invalid");
	let mut disabled = Harness::builder()
		.size(356.0, 52.0)
		.build(Disabled(Lab::new(Which::Detent)));
	disabled
		.assert_png("widgets/slider-disabled", 1.0)
		.assert_png("widgets/slider-disabled", 2.0)
		.assert_a11y("widgets/slider-disabled");
}

struct Disabled(Lab);

impl App for Disabled {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.0.update(message)
	}

	fn view(&self) -> Element<Msg> {
		column([self.0.control().width(Dim::Px(WIDTH)).disabled(true)])
			.padding(Padding::all(Space::S2))
			.align(Align::Start)
	}

	fn title(&self) -> UiText {
		text("Disabled")
	}
}

#[test]
fn the_pair_and_the_one_row_form() {
	golden(&mut lab(Which::FieldOnly), "slider-pair");
	let mut row = lab(Which::Pair);
	golden(&mut row, "slider-row");
	let mut focused = lab(Which::Pair);
	focused.tab();
	golden(&mut focused, "slider-row-focus");
	golden(&mut lab_in(Which::Pair, "en-XA"), "slider-row-above-en-xa");
	golden(&mut lab_in(Which::Pair, "ar-XB"), "slider-row-ar-xb");
	golden(&mut lab_in(Which::Plain, "ar-XB"), "slider-ar-xb");
	golden(&mut lab_in(Which::Ticks, "ar-XB"), "slider-ticks-ar-xb");
	golden(&mut lab_in(Which::Plain, "en-XA"), "slider-en-xa");
}

// --- Speed -----------------------------------------------------------------------------------

/// A drag frame on the one-row form with a pair of sliders and fields around it, 1280 by 800 at 1x,
/// drawn on the CPU backend in its fast mode: the event, `update`, the view, layout, painting and
/// the raster. Only a release build holds the figure; a debug build runs a few frames so the path
/// stays exercised.
#[test]
fn a_slider_drag_frame_takes_8_ms_or_less() {
	const W: f64 = 1280.0;
	const H: f64 = 800.0;
	struct Full(Lab);
	impl App for Full {
		type Msg = Msg;
		fn update(&mut self, message: Msg) -> Task<Msg> {
			self.0.update(message)
		}
		fn view(&self) -> Element<Msg> {
			column([
				self.0.control().width(Dim::Px(WIDTH)),
				self.0.control().width(Dim::Px(WIDTH)),
				self.0.control().width(Dim::Px(WIDTH)),
			])
			.gap(Space::S3)
			.padding(Padding::all(Space::S4))
			.align(Align::Start)
		}
		fn title(&self) -> UiText {
			text("Budget")
		}
	}
	let mut ui = Harness::builder()
		.size(W, H)
		.build(Full(Lab::new(Which::Pair)));
	let mut backend = CpuBackend::fast();
	let mut draw = |ui: &mut Harness<Full>| {
		let list = ui.runtime().frame();
		backend
			.render(list, Target::from_logical(W, H, 1.0))
			.expect("the CPU draws");
	};
	ui.describe();
	draw(&mut ui);
	let update = ui.runtime().accessibility();
	let bounds = update
		.nodes
		.iter()
		.filter(|(_, node)| node.role() == Role::Slider)
		.filter_map(|(_, node)| node.bounds())
		.next()
		.expect("a slider");
	let track = Rect::new(bounds.x0 + 104.0, bounds.y0, bounds.x1, bounds.y1);
	let y = (bounds.y0 + bounds.y1) / 2.0;
	let start = x_for(track, -100.0, 100.0, 20.0);
	ui.press_pointer(start, y);
	let frames = if cfg!(debug_assertions) { 6 } else { 300 };
	let mut times: Vec<f64> = (0..frames)
		.map(|step| {
			let x = start + if step % 2 == 0 { 40.0 } else { -40.0 } * (step % 7) as f64 / 7.0;
			let begin = Instant::now();
			ui.advance(16);
			ui.hover(x, y);
			draw(&mut ui);
			begin.elapsed().as_secs_f64() * 1000.0
		})
		.collect();
	assert!(
		ui.app().0.changes().len() * 2 >= frames,
		"most frames moved the thumb: {} changes in {frames} frames",
		ui.app().0.changes().len()
	);
	times.sort_by(f64::total_cmp);
	let median = times[times.len() / 2];
	let p95 = times[times.len() * 95 / 100];
	let max = times[times.len() - 1];
	eprintln!(
		"slider drag: median {median:.3} ms, p95 {p95:.3} ms, max {max:.3} ms (budget p95 8 ms)"
	);
	if !cfg!(debug_assertions) {
		assert!(p95 <= 8.0, "p95 {p95:.3} ms is over the 8 ms budget");
	}
}
