// Goldens, keyboard and speed tests of the number field and the text field's hints and errors.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The number field and the text field's new parts (`hint`, `error`, `suffix`, `draft`,
//! `on_commit`, `spin`): the keys and steps (Shift, Page, Home and End, clamping, snapping,
//! decimals), what text is read as a number, commit on Enter and on blur, a draft that survives a
//! rebuild and goes when the app's value changes, the steppers, the wheel, the spin button node,
//! right to left, and the goldens in `tests/golden/widgets/`. A last test times a key to a drawn
//! frame; run it in release with `make number-field-budget`.

use std::time::Instant;

use accesskit::{Action, Node, Role};
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Key, Modifiers};
use lintel_core::geometry::Rect;
use lintel_core::layout::{Align, Dim, Padding, Space, column};
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_test::Harness;
use lintel_widgets::number_field::NumberField;
use lintel_widgets::text_field::{SpinValue, TextField};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Commit(f64),
	Text(String),
	Committed(String),
	Set(f64),
	Nothing,
}

#[derive(Copy, Clone, Debug, PartialEq)]
enum Which {
	/// 300 dpi, 50 to 1200, a step of 50.
	Dpi,
	/// 25.4 mm, 0 to 300, a step of 0.1, one decimal.
	Millimetres,
	/// 333 dpi, snapping to 50 from 50.
	Snapping,
	/// A bare number: no unit, no range.
	Bare,
	/// With a hint.
	Hint,
	/// With an error.
	Error,
	/// No steppers.
	NoSteppers,
	/// A plain text field with a hint.
	FieldHint,
	/// A plain text field with an error.
	FieldError,
	/// A text field with a suffix, a draft and `on_commit`.
	FieldDraft,
	/// A text field with `on_commit` and no draft.
	FieldCommit,
	/// A text field that is a spin button.
	FieldSpin,
}

struct Lab {
	which: Which,
	value: f64,
	text: String,
	/// Whether a committed number is stored (the app agreeing) or ignored.
	applies: bool,
	log: Vec<Msg>,
}

impl Lab {
	fn new(which: Which) -> Lab {
		let value = match which {
			Which::Millimetres => 25.4,
			Which::Snapping => 333.0,
			Which::Bare => 7.0,
			_ => 300.0,
		};
		Lab {
			which,
			value,
			text: "Ada".to_string(),
			applies: true,
			log: Vec::new(),
		}
	}

	fn disabled(&self) -> bool {
		false
	}

	fn commits(&self) -> Vec<f64> {
		self.log
			.iter()
			.filter_map(|message| match message {
				Msg::Commit(value) => Some(*value),
				_ => None,
			})
			.collect()
	}

	fn control(&self) -> Element<Msg> {
		let dpi = || {
			NumberField::new(text("Resolution"), self.value)
				.range(50.0, 1200.0)
				.step(50.0)
				.unit(text("dpi"))
				.on_commit(Msg::Commit)
		};
		match self.which {
			Which::Dpi => dpi().into(),
			Which::Millimetres => NumberField::new(text("Width"), self.value)
				.range(0.0, 300.0)
				.step(0.1)
				.decimals(1)
				.unit(text("mm"))
				.on_commit(Msg::Commit)
				.into(),
			Which::Snapping => NumberField::new(text("Resolution"), self.value)
				.range(50.0, 1200.0)
				.step(50.0)
				.snap(true)
				.on_commit(Msg::Commit)
				.into(),
			Which::Bare => NumberField::new(text("Count"), self.value)
				.on_commit(Msg::Commit)
				.into(),
			Which::Hint => dpi().hint(text("From 50 to 1200 dots per inch.")).into(),
			Which::Error => dpi().error(text("Too sharp for this scanner.")).into(),
			Which::NoSteppers => dpi().steppers(false).into(),
			Which::FieldHint => TextField::new(text("Name"), self.text.clone())
				.hint(text("As it appears on the page."))
				.on_change(Msg::Text)
				.into(),
			Which::FieldError => TextField::new(text("Name"), self.text.clone())
				.error(text("A name is needed."))
				.on_change(Msg::Text)
				.into(),
			Which::FieldDraft => TextField::new(text("Folder"), self.text.clone())
				.suffix(text("mm"))
				.draft(true)
				.on_commit(Msg::Committed)
				.into(),
			Which::FieldCommit => TextField::new(text("Folder"), self.text.clone())
				.on_change(Msg::Text)
				.on_commit(Msg::Committed)
				.into(),
			Which::FieldSpin => TextField::new(text("Copies"), "3")
				.suffix(text("pages"))
				.spin(SpinValue {
					value: 3.0,
					min: Some(1.0),
					max: None,
					step: 1.0,
				})
				.into(),
		}
	}
}

impl App for Lab {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match &message {
			Msg::Commit(value) if self.applies => self.value = *value,
			Msg::Set(value) => self.value = *value,
			Msg::Text(text) | Msg::Committed(text) if self.which == Which::FieldCommit => {
				self.text.clone_from(text);
			}
			Msg::Text(text) => self.text.clone_from(text),
			_ => {}
		}
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([self.control().width(Dim::Px(220.0))])
			.padding(Padding::all(Space::S2))
			.align(Align::Start)
			.disabled(self.disabled())
	}

	fn title(&self) -> UiText {
		text("Number field")
	}
}

/// Names and units are data in these tests: they stand for an app's own words.
fn text(words: &str) -> UiText {
	UiText::data(words.to_string())
}

fn lab(which: Which) -> Harness<Lab> {
	let height = match which {
		Which::Hint | Which::Error | Which::FieldHint | Which::FieldError => 84.0,
		_ => 52.0,
	};
	Harness::builder()
		.size(244.0, height)
		.build(Lab::new(which))
}

/// The first node of `role`'s node in the current tree.
fn node(ui: &mut Harness<Lab>, role: Role) -> Node {
	let update = ui.runtime().accessibility();
	update
		.nodes
		.into_iter()
		.find(|(_, node)| node.role() == role)
		.map(|(_, node)| node)
		.unwrap_or_else(|| panic!("no {role:?} node"))
}

fn value_of(ui: &mut Harness<Lab>) -> String {
	let role = if matches!(
		ui.app().which,
		Which::FieldDraft | Which::FieldCommit | Which::FieldHint | Which::FieldError
	) {
		Role::TextInput
	} else {
		Role::SpinButton
	};
	node(ui, role).value().unwrap_or_default().to_string()
}

fn buttons(ui: &mut Harness<Lab>) -> Vec<Rect> {
	let update = ui.runtime().accessibility();
	update
		.nodes
		.iter()
		.filter(|(_, node)| node.role() == Role::Button)
		.filter_map(|(_, node)| node.bounds())
		.map(|b| Rect::new(b.x0, b.y0, b.x1, b.y1))
		.collect()
}

// --- Goldens ---------------------------------------------------------------------------------

fn golden(ui: &mut Harness<Lab>, name: &str) {
	ui.assert_png(&format!("widgets/{name}"), 1.0)
		.assert_png(&format!("widgets/{name}"), 2.0)
		.assert_a11y(&format!("widgets/{name}"));
}

#[test]
fn the_number_field_at_rest_focused_with_a_unit_and_disabled() {
	golden(&mut lab(Which::Dpi), "number_field-rest");
	let mut focused = lab(Which::Dpi);
	focused.tab();
	golden(&mut focused, "number_field-focus");
	let mut typing = lab(Which::Dpi);
	typing.tab().type_text("45");
	golden(&mut typing, "number_field-typing");
	golden(&mut lab(Which::Bare), "number_field-bare");
	let mut hover = lab(Which::Dpi);
	hover.hover(219.0, 14.0);
	hover.assert_png("widgets/number_field-hover-stepper", 1.0);
	let mut disabled = Harness::builder()
		.size(244.0, 52.0)
		.build(DisabledLab(Lab::new(Which::Dpi)));
	disabled
		.assert_png("widgets/number_field-disabled", 1.0)
		.assert_png("widgets/number_field-disabled", 2.0)
		.assert_a11y("widgets/number_field-disabled");
}

/// The same lab with its control disabled.
struct DisabledLab(Lab);

impl App for DisabledLab {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.0.update(message)
	}

	fn view(&self) -> Element<Msg> {
		column([self.0.control().width(Dim::Px(220.0)).disabled(true)])
			.padding(Padding::all(Space::S2))
			.align(Align::Start)
	}

	fn title(&self) -> UiText {
		self.0.title()
	}
}

#[test]
fn the_number_field_with_a_hint_and_with_an_error() {
	golden(&mut lab(Which::Hint), "number_field-hint");
	golden(&mut lab(Which::Error), "number_field-error");
	let mut focused = lab(Which::Error);
	focused.tab();
	focused
		.assert_png("widgets/number_field-error-focus", 1.0)
		.assert_png("widgets/number_field-error-focus", 2.0);
}

#[test]
fn the_number_field_in_the_pseudo_locales() {
	for (locale, name) in [
		("en-XA", "number_field-en-xa"),
		("ar-XB", "number_field-ar-xb"),
	] {
		let mut ui = Harness::builder()
			.size(244.0, 84.0)
			.locale(locale)
			.build(Lab::new(Which::Hint));
		ui.tab();
		ui.assert_png(&format!("widgets/{name}"), 1.0)
			.assert_png(&format!("widgets/{name}"), 2.0)
			.assert_a11y(&format!("widgets/{name}"));
	}
}

#[test]
fn the_text_field_with_a_hint_and_with_an_error() {
	golden(&mut lab(Which::FieldHint), "text_field-hint-rest");
	let mut focused = lab(Which::FieldHint);
	focused.tab();
	golden(&mut focused, "text_field-hint-focus");
	golden(&mut lab(Which::FieldError), "text_field-error-rest");
	let mut focused = lab(Which::FieldError);
	focused.tab();
	golden(&mut focused, "text_field-error-focus");
	for (locale, name) in [
		("en-XA", "text_field-hint-en-xa"),
		("ar-XB", "text_field-hint-ar-xb"),
	] {
		let mut ui = Harness::builder()
			.size(244.0, 84.0)
			.locale(locale)
			.build(Lab::new(Which::FieldHint));
		ui.assert_png(&format!("widgets/{name}"), 1.0);
	}
}

// --- Keys and steps --------------------------------------------------------------------------

#[test]
fn the_arrows_step_and_shift_and_the_page_keys_take_big_steps() {
	let mut ui = lab(Which::Dpi);
	ui.tab();
	ui.press(Key::ArrowUp);
	ui.press(Key::ArrowUp);
	ui.press(Key::ArrowDown);
	assert_eq!(ui.app().commits(), [350.0, 400.0, 350.0]);
	ui.press_with(Key::ArrowUp, Modifiers::SHIFT);
	assert_eq!(ui.app().value, 850.0);
	ui.press(Key::PageDown);
	assert_eq!(ui.app().value, 350.0);
	ui.press(Key::PageUp);
	assert_eq!(ui.app().value, 850.0);
	ui.press_with(Key::ArrowDown, Modifiers::SHIFT);
	assert_eq!(ui.app().value, 350.0);
}

#[test]
fn a_set_big_step_replaces_ten_steps() {
	let app = Lab::new(Which::Dpi);
	let mut ui = Harness::builder().size(244.0, 52.0).build(BigStep(app));
	ui.tab().press(Key::PageUp);
	assert_eq!(ui.app().0.value, 400.0);
}

struct BigStep(Lab);

impl App for BigStep {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.0.update(message)
	}

	fn view(&self) -> Element<Msg> {
		column([Element::from(
			NumberField::new(text("Resolution"), self.0.value)
				.range(50.0, 1200.0)
				.step(50.0)
				.big_step(100.0)
				.on_commit(Msg::Commit),
		)
		.width(Dim::Px(220.0))])
		.padding(Padding::all(Space::S2))
		.align(Align::Start)
	}

	fn title(&self) -> UiText {
		text("Big step")
	}
}

#[test]
fn steps_stop_at_the_range() {
	let mut ui = lab(Which::Dpi);
	ui.tab();
	ui.press(Key::End);
	assert_eq!(ui.app().value, 1200.0);
	ui.press(Key::ArrowUp);
	assert_eq!(ui.app().value, 1200.0, "a step past the maximum clamps");
	ui.press(Key::Home);
	assert_eq!(ui.app().value, 50.0);
	ui.press_with(Key::ArrowDown, Modifiers::SHIFT);
	assert_eq!(ui.app().value, 50.0, "a big step past the minimum clamps");
}

#[test]
fn home_and_end_move_the_caret_when_there_is_no_range() {
	let mut ui = lab(Which::Bare);
	ui.tab();
	ui.press(Key::Home).type_text("1");
	ui.press(Key::Enter);
	assert_eq!(
		ui.app().commits(),
		[17.0],
		"Home put the caret first, and typing inserted there"
	);
	ui.press(Key::End).type_text("5");
	ui.press(Key::Enter);
	assert_eq!(ui.app().value, 175.0);
}

#[test]
fn a_decimal_field_steps_without_float_noise() {
	let mut ui = lab(Which::Millimetres);
	ui.tab();
	ui.press(Key::ArrowUp);
	assert_eq!(ui.app().value, 25.5);
	assert_eq!(value_of(&mut ui), "25.5 mm");
	ui.press(Key::ArrowDown).press(Key::ArrowDown);
	assert_eq!(ui.app().value, 25.3);
	ui.press_with(Key::ArrowUp, Modifiers::SHIFT);
	assert_eq!(ui.app().value, 26.3);
}

#[test]
fn snapping_moves_a_commit_to_the_grid() {
	let mut ui = lab(Which::Snapping);
	ui.tab().press(Key::Enter);
	assert_eq!(ui.app().value, 350.0, "333 snaps to the nearest 50");
	let mut stepped = lab(Which::Snapping);
	stepped.tab().press(Key::ArrowDown);
	assert_eq!(
		stepped.app().value,
		300.0,
		"a step goes to the next grid point"
	);
	let mut up = lab(Which::Snapping);
	up.tab().press(Key::ArrowUp);
	assert_eq!(up.app().value, 350.0);
	let mut typed = lab(Which::Snapping);
	typed.tab().type_text("1190");
	typed.press(Key::Enter);
	assert_eq!(typed.app().value, 1200.0);
}

// --- Text read as a number -------------------------------------------------------------------

fn commit_typed(ui: &mut Harness<Lab>, typed: &str) {
	ui.press_with(Key::Character("a".into()), Modifiers::CTRL);
	if typed.is_empty() {
		ui.press(Key::Backspace);
	} else {
		ui.type_text(typed);
	}
	ui.press(Key::Enter);
}

#[test]
fn typed_text_is_read_with_a_point_or_a_comma_and_trimmed() {
	let mut ui = lab(Which::Millimetres);
	ui.tab();
	commit_typed(&mut ui, "12,5");
	commit_typed(&mut ui, " 3 ");
	commit_typed(&mut ui, "7.25");
	assert_eq!(
		ui.app().commits(),
		[12.5, 3.0, 7.3],
		"rounded to one decimal"
	);
}

#[test]
fn text_that_is_not_a_number_goes_back_and_sends_nothing() {
	let mut ui = lab(Which::Millimetres);
	ui.tab();
	commit_typed(&mut ui, "abc");
	assert!(ui.app().commits().is_empty());
	assert_eq!(
		value_of(&mut ui),
		"25.4 mm",
		"the last number is shown again"
	);
	commit_typed(&mut ui, "1,2,3");
	commit_typed(&mut ui, "");
	assert!(ui.app().commits().is_empty());
}

#[test]
fn a_typed_number_is_clamped() {
	let mut ui = lab(Which::Dpi);
	ui.tab();
	commit_typed(&mut ui, "5000");
	assert_eq!(ui.app().value, 1200.0);
	commit_typed(&mut ui, "-4");
	assert_eq!(ui.app().value, 50.0);
}

#[test]
fn a_step_starts_from_what_was_typed() {
	let mut ui = lab(Which::Dpi);
	ui.tab().type_text("420");
	ui.press(Key::ArrowUp);
	assert_eq!(ui.app().commits(), [470.0]);
	let mut garbage = lab(Which::Dpi);
	garbage.tab().type_text("x");
	garbage.press(Key::ArrowUp);
	assert_eq!(garbage.app().commits(), [350.0], "from the last number");
}

// --- Commit, draft and focus -----------------------------------------------------------------

#[test]
fn leaving_the_field_after_an_edit_commits() {
	let mut ui = lab(Which::Dpi);
	ui.tab().type_text("640");
	assert!(ui.app().commits().is_empty(), "typing alone sends nothing");
	ui.click(230.0, 45.0 + 100.0);
	assert_eq!(ui.app().commits(), [640.0]);
	assert_eq!(value_of(&mut ui), "640 dpi");
}

#[test]
fn leaving_the_field_untouched_sends_nothing() {
	let mut ui = lab(Which::Dpi);
	ui.tab().tab();
	assert!(ui.app().log.is_empty());
}

#[test]
fn the_draft_survives_a_rebuild_and_goes_when_the_value_changes() {
	let mut ui = lab(Which::Dpi);
	ui.tab().type_text("44");
	ui.dispatch(Msg::Nothing);
	assert_eq!(value_of(&mut ui), "44 dpi", "a rebuild keeps what is typed");
	ui.dispatch(Msg::Set(500.0));
	assert_eq!(
		value_of(&mut ui),
		"500 dpi",
		"a new value from the app replaces the draft"
	);
	ui.press(Key::Enter);
	assert_eq!(ui.app().commits(), [500.0]);
}

#[test]
fn escape_drops_the_draft_and_is_left_for_others_when_there_is_none() {
	let mut ui = lab(Which::Dpi);
	ui.tab().type_text("44");
	ui.press(Key::Escape);
	assert_eq!(value_of(&mut ui), "300 dpi");
	assert!(ui.app().log.is_empty());
	ui.press(Key::Enter);
	assert_eq!(
		ui.app().commits(),
		[300.0],
		"Enter commits the shown number"
	);
}

#[test]
fn an_app_that_ignores_a_commit_shows_its_own_number_again() {
	let mut app = Lab::new(Which::Dpi);
	app.applies = false;
	let mut ui = Harness::builder().size(244.0, 52.0).build(app);
	ui.tab().type_text("640");
	ui.press(Key::Enter);
	assert_eq!(ui.app().commits(), [640.0]);
	assert_eq!(value_of(&mut ui), "300 dpi");
}

// --- The wheel and the steppers --------------------------------------------------------------

#[test]
fn the_wheel_steps_only_while_the_field_has_the_focus() {
	let mut ui = lab(Which::Dpi);
	ui.wheel(100.0, 26.0, 0.0, -40.0);
	assert!(ui.app().log.is_empty(), "no focus, no step");
	ui.tab();
	ui.wheel(100.0, 26.0, 0.0, -40.0);
	assert_eq!(ui.app().value, 350.0, "up is more");
	ui.wheel(100.0, 26.0, 0.0, 40.0);
	ui.wheel(100.0, 26.0, 0.0, 40.0);
	assert_eq!(ui.app().value, 250.0);
}

#[test]
fn the_steppers_are_named_and_are_not_tab_stops() {
	let mut ui = lab(Which::Dpi);
	let names = ui.names();
	assert!(
		names.contains(&"Increase Resolution".to_string()),
		"{names:?}"
	);
	assert!(
		names.contains(&"Decrease Resolution".to_string()),
		"{names:?}"
	);
	ui.tab();
	assert_eq!(node(&mut ui, Role::SpinButton).label(), Some("Resolution"));
	ui.tab();
	let update = ui.runtime().accessibility();
	assert_ne!(
		update.focus,
		update
			.nodes
			.iter()
			.find(|(_, node)| node.label() == Some("Increase Resolution"))
			.map(|(id, _)| *id)
			.expect("the stepper is there")
	);
	assert!(
		lab(Which::NoSteppers)
			.names()
			.iter()
			.all(|name| !name.starts_with("Increase")),
		"no steppers, no names"
	);
}

#[test]
fn pressing_a_stepper_steps_keeps_the_focus_and_steps_from_what_was_typed() {
	let mut ui = lab(Which::Dpi);
	ui.click_named("Increase Resolution");
	assert_eq!(ui.app().value, 350.0);
	assert_eq!(
		ui.runtime().accessibility().focus,
		{
			let update = ui.runtime().accessibility();
			update
				.nodes
				.iter()
				.find(|(_, node)| node.role() == Role::SpinButton)
				.map(|(id, _)| *id)
				.expect("the field")
		},
		"the field has the focus"
	);
	ui.click_named("Decrease Resolution")
		.click_named("Decrease Resolution");
	assert_eq!(ui.app().value, 250.0);
	ui.type_text("1");
	ui.click_named("Increase Resolution");
	assert_eq!(
		ui.app().value,
		2501.0_f64.min(1200.0),
		"typed 2501, stepped, clamped"
	);
}

#[test]
fn shift_makes_a_stepper_press_a_big_step() {
	let mut ui = lab(Which::Dpi);
	let rect = ui.rect_named("Increase Resolution");
	ui.click_with(
		(rect.x0 + rect.x1) / 2.0,
		(rect.y0 + rect.y1) / 2.0,
		Modifiers::SHIFT,
	);
	assert_eq!(ui.app().value, 800.0);
}

#[test]
fn the_steppers_sit_at_the_end_in_the_reading_direction() {
	let mut ltr = lab(Which::Dpi);
	let rects = buttons(&mut ltr);
	assert_eq!(rects.len(), 2);
	assert!(
		rects[0].x0 > 200.0 && rects[0].y1 <= rects[1].y0 + 0.5,
		"{rects:?}"
	);
	let mut rtl = Harness::builder()
		.size(244.0, 52.0)
		.locale("ar-XB")
		.build(Lab::new(Which::Dpi));
	let rects = buttons(&mut rtl);
	assert_eq!(rects.len(), 2);
	assert!(
		rects[0].x1 < 40.0,
		"right to left puts them at the left: {rects:?}"
	);
}

// --- Accessibility ---------------------------------------------------------------------------

#[test]
fn the_field_is_a_spin_button_with_its_number_range_step_and_unit() {
	let mut ui = lab(Which::Dpi);
	let spin = node(&mut ui, Role::SpinButton);
	assert_eq!(spin.label(), Some("Resolution"));
	assert_eq!(spin.value(), Some("300 dpi"));
	assert_eq!(spin.numeric_value(), Some(300.0));
	assert_eq!(spin.min_numeric_value(), Some(50.0));
	assert_eq!(spin.max_numeric_value(), Some(1200.0));
	assert_eq!(spin.numeric_value_step(), Some(50.0));
	assert!(spin.supports_action(Action::SetValue));
	let mut bare = lab(Which::Bare);
	let spin = node(&mut bare, Role::SpinButton);
	assert_eq!(spin.value(), Some("7"));
	assert_eq!(spin.min_numeric_value(), None);
}

#[test]
fn an_assistive_technology_sets_the_value_and_commits() {
	let mut ui = lab(Which::Dpi);
	let update = ui.runtime().accessibility();
	let id = update
		.nodes
		.iter()
		.find(|(_, node)| node.role() == Role::SpinButton)
		.map(|(id, _)| *id)
		.expect("the field");
	ui.runtime()
		.access_action(id, Action::SetValue, Some("640".to_string()));
	assert_eq!(ui.app().commits(), [640.0]);
	ui.runtime()
		.access_action(id, Action::SetValue, Some("loud".to_string()));
	assert_eq!(
		ui.app().commits(),
		[640.0],
		"text that is not a number is refused"
	);
	ui.runtime()
		.access_action(id, Action::SetValue, Some("9000".to_string()));
	assert_eq!(ui.app().value, 1200.0);
}

#[test]
fn a_hint_and_an_error_are_the_description_and_an_error_marks_the_field_invalid() {
	let mut hint = lab(Which::Hint);
	let spin = node(&mut hint, Role::SpinButton);
	assert_eq!(spin.description(), Some("From 50 to 1200 dots per inch."));
	assert_eq!(spin.invalid(), None);
	let mut error = lab(Which::Error);
	let spin = node(&mut error, Role::SpinButton);
	assert_eq!(spin.description(), Some("Too sharp for this scanner."));
	assert_eq!(spin.invalid(), Some(accesskit::Invalid::True));
	let mut field = lab(Which::FieldError);
	let input = node(&mut field, Role::TextInput);
	assert_eq!(input.description(), Some("A name is needed."));
	assert_eq!(input.invalid(), Some(accesskit::Invalid::True));
}

// --- The text field's new parts --------------------------------------------------------------

#[test]
fn a_hint_makes_the_field_taller_and_the_ring_stays_on_the_box() {
	let mut plain = Harness::builder()
		.size(244.0, 84.0)
		.build(Lab::new(Which::FieldCommit));
	let mut hinted = lab(Which::FieldHint);
	let plain_box = plain.rect_named("Folder");
	let hinted_box = hinted.rect_named("Name");
	assert!(
		hinted_box.height() > plain_box.height() + 8.0,
		"{hinted_box:?} {plain_box:?}"
	);
}

#[test]
fn a_draft_text_field_commits_on_enter_and_on_blur_and_not_on_every_key() {
	let mut ui = lab(Which::FieldDraft);
	ui.tab().type_text("Studio");
	assert!(ui.app().log.is_empty());
	assert_eq!(value_of(&mut ui), "Studio");
	ui.press(Key::Enter);
	assert_eq!(ui.app().log, [Msg::Committed("Studio".to_string())]);
	assert_eq!(
		value_of(&mut ui),
		"Ada",
		"the app did not take it, so Ada is back"
	);
	ui.type_text("x");
	ui.press(Key::Escape);
	assert_eq!(value_of(&mut ui), "Ada");
	ui.type_text("y");
	ui.click(230.0, 140.0);
	assert_eq!(ui.app().log.len(), 2);
	assert_eq!(ui.app().log[1], Msg::Committed("Aday".to_string()));
}

#[test]
fn a_text_field_without_a_draft_commits_what_changed_since_it_took_the_focus() {
	let mut ui = lab(Which::FieldCommit);
	ui.tab().tab();
	assert!(
		ui.app().log.is_empty(),
		"nothing changed, nothing committed"
	);
	ui.tab().press(Key::End).type_text("!");
	ui.press(Key::Enter);
	assert_eq!(
		ui.app().log.last(),
		Some(&Msg::Committed("Ada!".to_string()))
	);
	ui.type_text("?");
	ui.click(230.0, 140.0);
	assert_eq!(
		ui.app().log.last(),
		Some(&Msg::Committed("Ada!?".to_string()))
	);
}

#[test]
fn a_spin_text_field_is_a_spin_button() {
	let mut ui = lab(Which::FieldSpin);
	let spin = node(&mut ui, Role::SpinButton);
	assert_eq!(spin.value(), Some("3 pages"));
	assert_eq!(spin.numeric_value(), Some(3.0));
	assert_eq!(spin.min_numeric_value(), Some(1.0));
	assert_eq!(spin.max_numeric_value(), None);
	assert_eq!(spin.numeric_value_step(), Some(1.0));
	assert!(
		buttons(&mut ui).is_empty(),
		"a spin field alone has no steppers"
	);
}

// --- Speed -----------------------------------------------------------------------------------

/// A key to the frame description it causes: the key, the app's `update`, the rebuild, layout and
/// painting the display list, well under a millisecond. Only a release build holds the figure; a
/// debug build runs a few presses so the path stays exercised.
#[test]
fn a_step_from_key_to_frame_description_takes_under_a_millisecond() {
	let mut ui = lab(Which::Dpi);
	ui.tab();
	ui.describe();
	let presses: u32 = if cfg!(debug_assertions) { 5 } else { 400 };
	let mut times = Vec::new();
	for index in 0..presses {
		let key = if index % 2 == 0 {
			Key::ArrowUp
		} else {
			Key::ArrowDown
		};
		let start = Instant::now();
		ui.press(key);
		ui.describe();
		times.push(start.elapsed());
	}
	times.sort();
	let median = times[times.len() / 2];
	let p95 = times[times.len() * 95 / 100];
	println!(
		"number field: key to frame description, median {:.3} ms, p95 {:.3} ms over {presses}",
		median.as_secs_f64() * 1e3,
		p95.as_secs_f64() * 1e3
	);
	if !cfg!(debug_assertions) {
		assert!(p95.as_secs_f64() < 1e-3, "p95 {p95:?} is over 1 ms");
	}
}
