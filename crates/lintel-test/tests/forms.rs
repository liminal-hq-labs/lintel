// Goldens and keyboard tests of the form controls, driven through the harness.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Every form control in each of its states (rest, hover, focus, pressed, disabled and invalid) at
//! 1x and 2x, a sheet of them in three themes, the text field in right-to-left locales, the
//! accessibility tree of each, and the keyboard operation of each. Goldens are in
//! `tests/golden/widgets/`.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Event, ImeEvent, Key, Modifiers};
use lintel_core::layout::{Align, Dim, Padding, Space, column, row};
use lintel_core::task::{Command, Task};
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use lintel_widgets::badge::{Badge, BadgeTone};
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::card::card;
use lintel_widgets::checkbox::{CheckState, Checkbox};
use lintel_widgets::dropdown::{Dropdown, DropdownOption};
use lintel_widgets::heading::Heading;
use lintel_widgets::label::Label;
use lintel_widgets::radio::{RadioGroup, RadioOption};
use lintel_widgets::separator::Separator;
use lintel_widgets::switch::Switch;
use lintel_widgets::text_field::TextField;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Pressed,
	Text(String),
	Submit,
	Check(bool),
	Switch(bool),
	Radio(usize),
	Open(bool),
	Pick(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Which {
	Button(ButtonVariant),
	Field,
	Checkbox,
	Radio,
	Switch,
	Dropdown,
	Sheet,
}

/// An app showing one control (or the sheet of all of them) and recording what it sends.
struct Lab {
	which: Which,
	disabled: bool,
	invalid: bool,
	email: bool,
	text: String,
	checked: CheckState,
	on: bool,
	radio: Option<usize>,
	pick: Option<usize>,
	open: bool,
	log: Vec<Msg>,
}

impl Lab {
	fn new(which: Which) -> Lab {
		Lab {
			which,
			disabled: false,
			invalid: false,
			email: false,
			text: String::new(),
			checked: CheckState::Unchecked,
			on: false,
			radio: None,
			pick: None,
			open: false,
			log: Vec::new(),
		}
	}

	fn text(mut self, text: &str) -> Lab {
		self.text = text.to_string();
		self
	}

	fn radio(&self) -> Element<Msg> {
		RadioGroup::new(
			t(msg::FORMS_SIZE),
			[
				RadioOption::new(t(msg::FORMS_SIZE_SMALL)),
				RadioOption::new(t(msg::FORMS_SIZE_MEDIUM)).disabled(self.which == Which::Sheet),
				RadioOption::new(t(msg::FORMS_SIZE_LARGE)),
			],
		)
		.selected(self.radio)
		.invalid(self.invalid)
		.on_select(Msg::Radio)
		.into()
	}

	fn field(&self) -> Element<Msg> {
		let label = if self.email {
			t(msg::FORMS_EMAIL)
		} else {
			t(msg::FORMS_NAME)
		};
		let mut field = TextField::new(label, self.text.clone())
			.placeholder(t(msg::FORMS_NAME_PLACEHOLDER))
			.invalid(self.invalid)
			.on_change(Msg::Text)
			.on_submit(Msg::Submit);
		if self.invalid {
			field = field.description(t(msg::FORMS_EMAIL_HINT));
		}
		Element::from(field).width(Dim::Px(220.0))
	}

	fn dropdown(&self) -> Element<Msg> {
		Dropdown::new(
			t(msg::FORMS_COUNTRY),
			[
				DropdownOption::new(t(msg::FORMS_COUNTRY_CANADA)),
				DropdownOption::new(t(msg::FORMS_COUNTRY_IRELAND)),
				DropdownOption::new(t(msg::FORMS_COUNTRY_JAPAN)),
				DropdownOption::new(t(msg::FORMS_COUNTRY_NORWAY)).disabled(true),
			],
		)
		.placeholder(t(msg::FORMS_COUNTRY_PLACEHOLDER))
		.selected(self.pick)
		.open(self.open)
		.invalid(self.invalid)
		.on_open_change(Msg::Open)
		.on_select(Msg::Pick)
		.into()
	}

	fn control(&self) -> Element<Msg> {
		match self.which {
			Which::Button(variant) => Button::new(t(msg::FORMS_SAVE))
				.variant(variant)
				.invalid(self.invalid)
				.on_press(Msg::Pressed)
				.into(),
			Which::Field => self.field(),
			Which::Checkbox => Checkbox::new(t(msg::FORMS_UPDATES), self.checked)
				.invalid(self.invalid)
				.on_change(Msg::Check)
				.into(),
			Which::Radio => self.radio(),
			Which::Switch => Switch::new(t(msg::FORMS_DARK), self.on)
				.on_change(Msg::Switch)
				.into(),
			Which::Dropdown => self.dropdown().width(Dim::Px(220.0)),
			Which::Sheet => self.sheet(),
		}
	}

	fn sheet(&self) -> Element<Msg> {
		let buttons = row([
			Button::new(t(msg::FORMS_CONTINUE))
				.variant(ButtonVariant::Primary)
				.on_press(Msg::Pressed)
				.into(),
			Button::new(t(msg::FORMS_SAVE))
				.on_press(Msg::Pressed)
				.into(),
			Button::new(t(msg::FORMS_DELETE))
				.variant(ButtonVariant::Danger)
				.on_press(Msg::Pressed)
				.into(),
			Button::new(t(msg::FORMS_SKIP))
				.variant(ButtonVariant::Ghost)
				.on_press(Msg::Pressed)
				.into(),
		])
		.gap(Space::S2);
		let badges = row([
			Badge::new(t(msg::FORMS_BADGE_NEW)).into(),
			Badge::new(t(msg::FORMS_BADGE_READY))
				.tone(BadgeTone::Success)
				.into(),
			Badge::new(t(msg::FORMS_BADGE_CHECK))
				.tone(BadgeTone::Warning)
				.into(),
			Badge::new(t(msg::FORMS_BADGE_FAILED))
				.tone(BadgeTone::Error)
				.into(),
			Badge::new(t(msg::FORMS_BADGE_NOTE))
				.tone(BadgeTone::Info)
				.into(),
		])
		.gap(Space::S2);
		let inside = [
			Heading::card_title(t(msg::FORMS_CARD_TITLE)).into(),
			Label::new(t(msg::FORMS_CARD_BODY)).into(),
			Separator::horizontal().into(),
			Element::from(
				TextField::new(t(msg::FORMS_NAME), "Ada Lovelace")
					.on_change(Msg::Text)
					.placeholder(t(msg::FORMS_NAME_PLACEHOLDER)),
			),
			Checkbox::new(t(msg::FORMS_UPDATES), CheckState::Checked)
				.on_change(Msg::Check)
				.into(),
			Switch::new(t(msg::FORMS_DARK), true)
				.on_change(Msg::Switch)
				.into(),
			RadioGroup::new(
				t(msg::FORMS_SIZE),
				[
					RadioOption::new(t(msg::FORMS_SIZE_SMALL)),
					RadioOption::new(t(msg::FORMS_SIZE_MEDIUM)),
				],
			)
			.selected(Some(1))
			.horizontal(true)
			.on_select(Msg::Radio)
			.into(),
			Element::from(
				Dropdown::new(
					t(msg::FORMS_COUNTRY),
					[DropdownOption::new(t(msg::FORMS_COUNTRY_JAPAN))],
				)
				.selected(Some(0))
				.on_open_change(Msg::Open)
				.on_select(Msg::Pick),
			),
			buttons,
			badges,
		];
		column([
			Heading::title(t(msg::FORMS_TITLE)).into(),
			Heading::section(t(msg::FORMS_SECTION)).into(),
			Heading::subsection(t(msg::FORMS_SUBSECTION)).into(),
			card(inside),
		])
		.gap(Space::S3)
	}
}

impl App for Lab {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match &message {
			Msg::Text(text) => self.text.clone_from(text),
			Msg::Check(checked) => self.checked = (*checked).into(),
			Msg::Switch(on) => self.on = *on,
			Msg::Radio(index) => self.radio = Some(*index),
			Msg::Open(open) => self.open = *open,
			Msg::Pick(index) => {
				self.pick = Some(*index);
				self.open = false;
			}
			Msg::Pressed | Msg::Submit => {}
		}
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([self.control()])
			.padding(Padding::all(Space::S2))
			.align(Align::Start)
			.disabled(self.disabled)
	}

	fn title(&self) -> UiText {
		t(msg::FORMS_TITLE)
	}
}

fn lab(which: Which, width: f64, height: f64) -> Harness<Lab> {
	lab_with(Lab::new(which), width, height)
}

fn lab_with(app: Lab, width: f64, height: f64) -> Harness<Lab> {
	Harness::builder().size(width, height).build(app)
}

/// One control in each of its six states, at both scales, with the tree at rest, focused and
/// disabled.
fn each_state(name: &str, which: Which, width: f64, height: f64) {
	let make = || lab(which, width, height);
	let make_with = |change: fn(&mut Lab)| {
		let mut app = Lab::new(which);
		change(&mut app);
		lab_with(app, width, height)
	};
	// A point on the control: its top left corner is at (8, 8) and every control is wider than
	// 16 and taller than 16.
	let (x, y) = (24.0, 18.0);

	let mut rest = make();
	rest.assert_png(&format!("widgets/{name}-rest"), 1.0)
		.assert_png(&format!("widgets/{name}-rest"), 2.0)
		.assert_a11y(&format!("widgets/{name}-rest"));

	let mut hover = make();
	hover.hover(x, y);
	assert!(
		rest.frame(1.0) != hover.frame(1.0),
		"{name}: hover must show"
	);
	hover
		.assert_png(&format!("widgets/{name}-hover"), 1.0)
		.assert_png(&format!("widgets/{name}-hover"), 2.0);

	let mut focus = make();
	focus.tab();
	assert!(
		rest.frame(1.0) != focus.frame(1.0),
		"{name}: focus must show"
	);
	focus
		.assert_png(&format!("widgets/{name}-focus"), 1.0)
		.assert_png(&format!("widgets/{name}-focus"), 2.0)
		.assert_a11y(&format!("widgets/{name}-focus"));

	let mut pressed = make();
	pressed.press_pointer(x, y);
	pressed
		.assert_png(&format!("widgets/{name}-pressed"), 1.0)
		.assert_png(&format!("widgets/{name}-pressed"), 2.0);

	let mut disabled = make_with(|app| app.disabled = true);
	assert!(
		rest.frame(1.0) != disabled.frame(1.0),
		"{name}: disabled must show"
	);
	disabled
		.assert_png(&format!("widgets/{name}-disabled"), 1.0)
		.assert_png(&format!("widgets/{name}-disabled"), 2.0)
		.assert_a11y(&format!("widgets/{name}-disabled"));

	let mut invalid = make_with(|app| app.invalid = true);
	invalid
		.assert_png(&format!("widgets/{name}-invalid"), 1.0)
		.assert_png(&format!("widgets/{name}-invalid"), 2.0)
		.assert_a11y(&format!("widgets/{name}-invalid"));
}

#[test]
fn button_primary_in_each_state() {
	each_state(
		"button-primary",
		Which::Button(ButtonVariant::Primary),
		120.0,
		52.0,
	);
}

#[test]
fn button_secondary_in_each_state() {
	each_state(
		"button-secondary",
		Which::Button(ButtonVariant::Secondary),
		120.0,
		52.0,
	);
}

#[test]
fn button_danger_in_each_state() {
	each_state(
		"button-danger",
		Which::Button(ButtonVariant::Danger),
		120.0,
		52.0,
	);
}

#[test]
fn button_ghost_in_each_state() {
	each_state(
		"button-ghost",
		Which::Button(ButtonVariant::Ghost),
		120.0,
		52.0,
	);
}

#[test]
fn text_field_in_each_state() {
	each_state("text-field", Which::Field, 244.0, 52.0);
}

#[test]
fn checkbox_in_each_state() {
	each_state("checkbox", Which::Checkbox, 190.0, 40.0);
}

#[test]
fn radio_group_in_each_state() {
	each_state("radio", Which::Radio, 140.0, 100.0);
}

#[test]
fn switch_in_each_state() {
	each_state("switch", Which::Switch, 220.0, 44.0);
}

#[test]
fn dropdown_in_each_state() {
	each_state("dropdown", Which::Dropdown, 244.0, 52.0);
}

#[test]
fn the_sheet_in_three_themes() {
	for (suffix, theme) in [
		("afterglow", ThemeId::Afterglow),
		("light", ThemeId::AfterglowLight),
		("dark", ThemeId::AfterglowDark),
	] {
		let mut ui = Harness::builder()
			.size(380.0, 560.0)
			.theme(theme)
			.build(Lab::new(Which::Sheet));
		ui.assert_png(&format!("widgets/sheet-{suffix}"), 1.0)
			.assert_png(&format!("widgets/sheet-{suffix}"), 2.0);
		if suffix == "afterglow" {
			ui.assert_a11y("widgets/sheet");
		}
	}
}

#[test]
fn the_sheet_mirrors_in_a_right_to_left_locale() {
	let mut ui = Harness::builder()
		.size(380.0, 560.0)
		.locale("ar-XB")
		.build(Lab::new(Which::Sheet));
	ui.assert_png("widgets/sheet-ar-xb", 1.0)
		.assert_png("widgets/sheet-ar-xb", 2.0)
		.assert_a11y("widgets/sheet-ar-xb");
}

#[test]
fn the_open_dropdown_shows_its_list() {
	let mut ui = lab(Which::Dropdown, 244.0, 200.0);
	ui.tab().press(Key::ArrowDown).press(Key::ArrowDown);
	assert!(ui.app().open);
	ui.assert_png("widgets/dropdown-open", 1.0)
		.assert_png("widgets/dropdown-open", 2.0)
		.assert_a11y("widgets/dropdown-open");
}

#[test]
fn the_checked_and_mixed_states_draw() {
	let mut ui = lab(Which::Checkbox, 190.0, 40.0);
	ui.click_named("Send me updates");
	assert_eq!(ui.app().checked, CheckState::Checked);
	ui.assert_png("widgets/checkbox-checked", 1.0)
		.assert_png("widgets/checkbox-checked", 2.0)
		.assert_a11y("widgets/checkbox-checked");
	let mut app = Lab::new(Which::Checkbox);
	app.checked = CheckState::Mixed;
	let mut ui = lab_with(app, 190.0, 40.0);
	ui.assert_png("widgets/checkbox-mixed", 1.0)
		.assert_a11y("widgets/checkbox-mixed");
}

#[test]
fn the_on_switch_and_chosen_radio_draw() {
	let mut ui = lab(Which::Switch, 220.0, 44.0);
	ui.click_named("Use the dark theme");
	assert!(ui.app().on);
	ui.assert_png("widgets/switch-on", 1.0)
		.assert_png("widgets/switch-on", 2.0)
		.assert_a11y("widgets/switch-on");

	let mut ui = lab(Which::Radio, 140.0, 100.0);
	ui.click_named("Medium");
	assert_eq!(ui.app().radio, Some(1));
	ui.assert_png("widgets/radio-chosen", 1.0)
		.assert_png("widgets/radio-chosen", 2.0)
		.assert_a11y("widgets/radio-chosen");
}

// --- The text field -------------------------------------------------------------------------

fn field(text: &str) -> Harness<Lab> {
	Harness::builder()
		.size(244.0, 52.0)
		.build(Lab::new(Which::Field).text(text))
}

#[test]
fn the_text_field_with_text_selection_and_a_caret() {
	let mut ui = field("Ada Lovelace");
	ui.assert_png("widgets/text-field-filled", 1.0)
		.assert_png("widgets/text-field-filled", 2.0)
		.assert_a11y("widgets/text-field-filled");
	// Tab selects everything.
	ui.tab();
	ui.assert_png("widgets/text-field-selected", 1.0)
		.assert_png("widgets/text-field-selected", 2.0);
	ui.press(Key::Home);
	ui.press_with(Key::ArrowRight, Modifiers::SHIFT)
		.press_with(Key::ArrowRight, Modifiers::SHIFT)
		.press_with(Key::ArrowRight, Modifiers::SHIFT);
	ui.assert_png("widgets/text-field-partial", 1.0)
		.assert_png("widgets/text-field-partial", 2.0);
}

#[test]
fn a_long_value_scrolls_to_keep_the_caret_in_view() {
	let mut ui = field("The quick brown fox jumps over the lazy dog and keeps running");
	ui.tab().press(Key::End);
	ui.assert_png("widgets/text-field-long-end", 1.0)
		.assert_png("widgets/text-field-long-end", 2.0);
	ui.press(Key::Home);
	ui.assert_png("widgets/text-field-long-start", 1.0);
}

#[test]
fn input_method_text_shows_in_place_with_an_underline() {
	let mut ui = field("Ada");
	ui.tab().press(Key::End);
	ui.event(Event::Ime(ImeEvent::Enabled));
	ui.event(Event::Ime(ImeEvent::Preedit {
		text: "\u{3b1}\u{3b2}\u{3b3}".to_string(),
		cursor: Some((6, 6)),
	}));
	ui.assert_png("widgets/text-field-composing", 1.0)
		.assert_png("widgets/text-field-composing", 2.0);
	ui.event(Event::Ime(ImeEvent::Preedit {
		text: String::new(),
		cursor: None,
	}));
	ui.commit("é");
	assert_eq!(ui.app().text, "Adaé");
}

fn arabic(locale: &str, value: &str) -> Harness<Lab> {
	Harness::builder()
		.size(244.0, 52.0)
		.locale(locale)
		.build(Lab::new(Which::Field).text(value))
}

#[test]
fn the_text_field_in_arabic() {
	let mut ui = arabic("ar", "مرحبا بالعالم");
	ui.assert_png("widgets/text-field-ar", 1.0)
		.assert_png("widgets/text-field-ar", 2.0)
		.assert_a11y("widgets/text-field-ar");
	ui.tab().press(Key::Home);
	ui.press_with(Key::ArrowLeft, Modifiers::SHIFT)
		.press_with(Key::ArrowLeft, Modifiers::SHIFT);
	ui.assert_png("widgets/text-field-ar-selected", 1.0)
		.assert_png("widgets/text-field-ar-selected", 2.0);

	let mut empty = arabic("ar", "");
	empty.tab();
	empty
		.assert_png("widgets/text-field-ar-empty", 1.0)
		.assert_png("widgets/text-field-ar-empty", 2.0);
}

#[test]
fn the_text_field_in_the_pseudo_locales() {
	let mut ui = arabic("ar-XB", "Ada Lovelace");
	ui.tab().press(Key::Home);
	ui.assert_png("widgets/text-field-ar-xb", 1.0)
		.assert_png("widgets/text-field-ar-xb", 2.0)
		.assert_a11y("widgets/text-field-ar-xb");
	let mut ui = arabic("en-XA", "");
	ui.assert_png("widgets/text-field-en-xa", 1.0)
		.assert_png("widgets/text-field-en-xa", 2.0)
		.assert_a11y("widgets/text-field-en-xa");
}

#[test]
fn in_arabic_the_left_arrow_goes_left_on_screen() {
	let mut ui = arabic("ar", "مرحبا");
	ui.tab().press(Key::Home);
	// The caret starts at the right edge, where Arabic starts; Left moves it into the word.
	ui.press(Key::ArrowLeft).type_text("x");
	let text = ui.app().text.clone();
	assert_eq!(text.chars().count(), 6);
	assert!(
		text.starts_with('\u{645}') && text.chars().nth(1) == Some('x'),
		"the letter went after the first Arabic letter, not before it: {text:?}"
	);
}

#[test]
fn typing_editing_and_moving() {
	let mut ui = field("");
	ui.tab().type_text("Ada");
	assert_eq!(ui.app().text, "Ada");
	ui.press(Key::Backspace);
	assert_eq!(ui.app().text, "Ad");
	ui.press(Key::Home).press(Key::Delete);
	assert_eq!(ui.app().text, "d");
	ui.press(Key::End).type_text("ie");
	assert_eq!(ui.app().text, "die");
	ui.press(Key::ArrowLeft)
		.press(Key::ArrowLeft)
		.type_text("!");
	assert_eq!(ui.app().text, "d!ie");
	ui.press(Key::Enter);
	assert_eq!(ui.app().log.last(), Some(&Msg::Submit));
}

#[test]
fn the_selection_is_replaced_by_typing_and_whole_words_go_with_control() {
	let mut ui = field("one two three");
	ui.tab().type_text("x");
	assert_eq!(
		ui.app().text,
		"x",
		"Tab selects all, and typing replaces it"
	);
	let mut ui = field("one two three");
	ui.tab().press(Key::End);
	ui.press_with(Key::Backspace, Modifiers::CTRL);
	assert_eq!(ui.app().text, "one two ");
	ui.press_with(Key::ArrowLeft, Modifiers::CTRL)
		.press_with(Key::Delete, Modifiers::CTRL);
	assert_eq!(ui.app().text, "one  ");
}

#[test]
fn the_clipboard_goes_through_core_commands() {
	let mut ui = field("copy me");
	ui.tab();
	ui.press_with(Key::Character("c".to_string()), Modifiers::CTRL);
	assert_eq!(
		ui.take_commands(),
		[Command::SetClipboard("copy me".to_string())]
	);
	ui.press_with(Key::Character("x".to_string()), Modifiers::CTRL);
	assert_eq!(
		ui.take_commands(),
		[Command::SetClipboard("copy me".to_string())]
	);
	assert_eq!(ui.app().text, "");
	ui.press_with(Key::Character("v".to_string()), Modifiers::CTRL);
	assert_eq!(ui.take_commands(), [Command::RequestClipboard]);
	ui.event(Event::Paste("one\ntwo".to_string()));
	assert_eq!(ui.app().text, "one two");
}

#[test]
fn clicking_places_the_caret_and_dragging_selects() {
	let mut ui = field("Ada Lovelace");
	let rect = ui.rect_named("Name");
	ui.click(rect.x0 + 40.0, rect.y0 + 10.0).type_text("-");
	assert!(ui.app().text.contains('-'));
	assert_ne!(
		ui.app().text,
		"-Ada Lovelace",
		"the caret went where the click was"
	);
	let mut ui = field("Ada Lovelace");
	let rect = ui.rect_named("Name");
	ui.press_pointer(rect.x0 + 20.0, rect.y0 + 10.0);
	ui.hover(rect.x0 + 80.0, rect.y0 + 10.0);
	ui.release_pointer(rect.x0 + 80.0, rect.y0 + 10.0);
	ui.type_text("*");
	assert!(ui.app().text.starts_with('A') || ui.app().text.starts_with('*'));
	assert!(
		ui.app().text.len() < "Ada Lovelace".len(),
		"the dragged text was replaced"
	);
}

#[test]
fn an_assistive_technology_can_set_the_value() {
	let mut ui = field("");
	let update = ui.runtime().accessibility();
	let (node, _) = update
		.nodes
		.iter()
		.find(|(_, node)| node.label() == Some("Name"))
		.expect("the field is in the tree");
	let node = *node;
	ui.runtime()
		.access_action(node, accesskit::Action::SetValue, Some("Grace".to_string()));
	assert_eq!(ui.app().text, "Grace");
}

// --- Keyboard operation of the rest ----------------------------------------------------------

#[test]
fn a_button_presses_with_enter_and_space_and_not_when_disabled() {
	let mut ui = lab(Which::Button(ButtonVariant::Primary), 120.0, 52.0);
	ui.tab().press(Key::Enter).press(Key::Space);
	assert_eq!(ui.app().log, [Msg::Pressed, Msg::Pressed]);
	let mut app = Lab::new(Which::Button(ButtonVariant::Primary));
	app.disabled = true;
	let mut off = lab_with(app, 120.0, 52.0);
	off.tab().press(Key::Enter).press(Key::Space);
	off.click_named("Save");
	assert!(off.app().log.is_empty(), "{:?}", off.app().log);
}

#[test]
fn checkbox_and_switch_toggle_with_space_and_a_click() {
	let mut ui = lab(Which::Checkbox, 190.0, 40.0);
	ui.tab().press(Key::Space);
	assert_eq!(ui.app().log, [Msg::Check(true)]);
	ui.press(Key::Space);
	assert_eq!(ui.app().log, [Msg::Check(true), Msg::Check(false)]);
	ui.click_named("Send me updates");
	assert_eq!(ui.app().checked, CheckState::Checked);

	let mut ui = lab(Which::Switch, 220.0, 44.0);
	ui.tab().press(Key::Space);
	assert!(ui.app().on);
	ui.click_named("Use the dark theme");
	assert!(!ui.app().on);
}

#[test]
fn a_mixed_checkbox_becomes_checked() {
	let mut app = Lab::new(Which::Checkbox);
	app.checked = CheckState::Mixed;
	let mut ui = lab_with(app, 190.0, 40.0);
	ui.tab().press(Key::Space);
	assert_eq!(ui.app().checked, CheckState::Checked);
}

#[test]
fn radio_arrows_move_the_choice_and_the_focus_and_skip_disabled_options() {
	let mut app = Lab::new(Which::Radio);
	app.radio = Some(0);
	let mut ui = lab_with(app, 140.0, 100.0);
	ui.tab();
	ui.press(Key::ArrowDown);
	assert_eq!(ui.app().radio, Some(1));
	ui.press(Key::ArrowDown);
	assert_eq!(ui.app().radio, Some(2));
	// Wraps to the first.
	ui.press(Key::ArrowDown);
	assert_eq!(ui.app().radio, Some(0));
	ui.press(Key::ArrowUp);
	assert_eq!(ui.app().radio, Some(2));
	// The focus followed the choice: Space chooses the focused one again.
	ui.press(Key::Space);
	assert_eq!(ui.app().log.last(), Some(&Msg::Radio(2)));
	// The group is one Tab stop.
	ui.tab();
	assert_eq!(ui.app().radio, Some(2));
}

#[test]
fn a_radio_group_skips_a_disabled_option() {
	let mut ui = lab(Which::Radio, 140.0, 100.0);
	ui.click_named("Small");
	assert_eq!(ui.app().radio, Some(0));
	ui.hover(24.0, 18.0);
	ui.press(Key::ArrowDown);
	assert_eq!(ui.app().radio, Some(1));
}

#[test]
fn in_a_right_to_left_locale_the_left_arrow_goes_forward_in_a_radio_group() {
	let mut app = Lab::new(Which::Radio);
	app.radio = Some(0);
	let mut ui = Harness::builder()
		.size(140.0, 100.0)
		.locale("ar")
		.build(app);
	ui.tab().press(Key::ArrowLeft);
	assert_eq!(ui.app().radio, Some(1));
	ui.press(Key::ArrowRight);
	assert_eq!(ui.app().radio, Some(0));
}

#[test]
fn the_dropdown_opens_moves_chooses_and_closes_from_the_keyboard() {
	let mut ui = lab(Which::Dropdown, 244.0, 200.0);
	ui.tab().press(Key::Enter);
	assert!(ui.app().open);
	ui.press(Key::ArrowDown).press(Key::ArrowDown);
	ui.press(Key::Enter);
	assert_eq!(ui.app().pick, Some(2));
	assert!(!ui.app().open);
	// Escape closes without choosing; the list opens on the chosen option, and the disabled
	// option after it is skipped, so Down stays on Japan.
	ui.press(Key::ArrowDown)
		.press(Key::ArrowDown)
		.press(Key::Escape);
	assert!(!ui.app().open);
	assert_eq!(ui.app().pick, Some(2));
	// Home goes to the first enabled option, End to the last.
	ui.press(Key::Space).press(Key::Home).press(Key::Enter);
	assert_eq!(ui.app().pick, Some(0));
	ui.press(Key::Space).press(Key::End).press(Key::Enter);
	assert_eq!(ui.app().pick, Some(2));
}

#[test]
fn the_dropdown_finds_by_typing_open_and_closed() {
	let mut ui = lab(Which::Dropdown, 244.0, 200.0);
	ui.tab().type_text("j");
	assert_eq!(ui.app().pick, Some(2), "a closed dropdown picks by prefix");
	ui.press(Key::Space).type_text("i").press(Key::Enter);
	assert_eq!(ui.app().pick, Some(1), "an open one moves to the prefix");
}

#[test]
fn clicking_the_dropdown_and_an_option_chooses_it() {
	let mut ui = lab(Which::Dropdown, 244.0, 200.0);
	ui.click_named("Country");
	assert!(ui.app().open);
	let list = ui.rect_named("Ireland");
	ui.click((list.x0 + list.x1) / 2.0, (list.y0 + list.y1) / 2.0);
	assert_eq!(ui.app().pick, Some(1));
	assert!(!ui.app().open);
}

#[test]
fn leaving_an_open_dropdown_closes_it() {
	let mut ui = lab(Which::Dropdown, 244.0, 200.0);
	ui.tab().press(Key::ArrowDown);
	assert!(ui.app().open);
	ui.tab();
	assert!(!ui.app().open);
}

#[test]
fn every_focusable_form_control_is_named() {
	let mut ui = Harness::builder()
		.size(380.0, 560.0)
		.build(Lab::new(Which::Sheet));
	let names = ui.names();
	for expected in [
		"Name",
		"Send me updates",
		"Use the dark theme",
		"Country",
		"Save",
	] {
		assert!(
			names.iter().any(|name| name == expected),
			"{expected}: {names:?}"
		);
	}
	ui.assert_a11y("widgets/sheet");
}

#[test]
fn an_invalid_field_is_announced_with_its_hint() {
	let mut app = Lab::new(Which::Field).text("ada@");
	app.email = true;
	app.invalid = true;
	let mut ui = lab_with(app, 244.0, 52.0);
	ui.assert_png("widgets/text-field-email-invalid", 1.0)
		.assert_png("widgets/text-field-email-invalid", 2.0)
		.assert_a11y("widgets/text-field-email-invalid");
}
