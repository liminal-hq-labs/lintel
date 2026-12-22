// Tests of what a setup window needs: where the focus starts, the default button, mnemonics,
// fixed-size windows, automation ids, high contrast and headless pictures.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! What a setup window needs (UIK-446 to UIK-454): `Element::initial_focus` and the Tab order,
//! `Button::default_button`, mnemonics, fixed-size windows, `Element::automation_id`, high
//! contrast in the appearance, and a view drawn to a PNG with no window.

use lintel_core::app::App;
use lintel_core::appearance::Appearance;
use lintel_core::element::Element;
use lintel_core::event::{Event, Key, Modifiers};
use lintel_core::layout::{column, row};
use lintel_core::task::{Command, Task};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::UiText;
use lintel_render::picture;
use lintel_test::{Harness, golden};
use lintel_widgets::button::Button;
use lintel_widgets::checkbox::Checkbox;
use lintel_widgets::list::{List, ListItem, SelectMode};
use lintel_widgets::radio::{RadioGroup, RadioOption};
use lintel_widgets::switch::Switch;
use lintel_widgets::title_bar::TitleBar;
use lintel_widgets::window_buttons::ControlsStyle;

fn words(text: &str) -> UiText {
	UiText::data(text.to_string()) // i18n-exempt: test data
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Back,
	Next,
	Choose(usize),
	Tick(bool),
	Flip(bool),
	Page(u8),
	Noted,
}

#[derive(Default)]
struct Setup {
	page: u8,
	seen: Vec<Msg>,
	blocked: bool,
	with_list: bool,
	high_contrast: bool,
	note: u32,
}

impl App for Setup {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		if let Msg::Page(page) = message {
			self.page = page;
		} else {
			self.note += 1;
			self.seen.push(message);
		}
		Task::none()
	}

	fn appearance_changed(&mut self, appearance: &Appearance) -> Task<Msg> {
		self.high_contrast = appearance.high_contrast;
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let body: Element<Msg> = match self.page {
			0 => column([
				RadioGroup::new(
					words("Licence"),
					[
						RadioOption::new(words("I accept"))
							.mnemonic('a')
							.automation_id("accept"),
						RadioOption::new(words("I do not accept")).mnemonic('d'),
					],
				)
				.selected(Some(1))
				.on_select(Msg::Choose)
				.into(),
				Checkbox::new(words("Launch"), false)
					.mnemonic('l')
					.on_change(Msg::Tick)
					.into(),
				Switch::new(words("Shortcut"), false)
					.mnemonic('s')
					.on_change(Msg::Flip)
					.into(),
			]),
			_ => column([Checkbox::new(words("Samples"), true)
				.on_change(Msg::Tick)
				.into()]),
		};
		let list: Vec<Element<Msg>> = if self.with_list {
			vec![
				List::new(
					words("Files"),
					SelectMode::Single,
					[ListItem::new(1_u64, words("One"))],
				)
				.into(),
			]
		} else {
			Vec::new()
		};
		column([
			TitleBar::new()
				.title(words("Setup"))
				.controls_style(ControlsStyle::Win11)
				.into(),
			body.initial_focus(self.page),
		])
		.children(list)
		.child(row([
			Element::from(Button::new(words("Back")).mnemonic('b').on_press(Msg::Back))
				.automation_id("back"),
			Element::from(
				Button::new(words("Next"))
					.mnemonic('n')
					.default_button(true)
					.on_press(Msg::Next),
			)
			.automation_id("next")
			.disabled(self.blocked),
		]))
	}

	fn title(&self) -> UiText {
		words("Setup")
	}
}

fn harness(app: Setup) -> Harness<Setup> {
	Harness::builder().size(640.0, 420.0).build(app)
}

fn focused_name(harness: &mut Harness<Setup>) -> String {
	let tree = harness.accessibility();
	let focus = tree.focus;
	tree.nodes
		.iter()
		.find(|(id, _)| *id == focus)
		.and_then(|(_, node)| node.label())
		.unwrap_or_default()
		.to_string()
}

fn alt(harness: &mut Harness<Setup>, letter: &str) {
	harness.press_with(
		Key::Character(letter.to_string()),
		Modifiers {
			alt: true,
			..Modifiers::NONE
		},
	);
}

#[test]
fn a_view_starts_the_focus_and_window_buttons_come_last() {
	let mut harness = harness(Setup::default());
	harness.display_list();
	// The chosen radio is the group's tab stop.
	assert_eq!(focused_name(&mut harness), "I do not accept");
	let mut order = Vec::new();
	for _ in 0..7 {
		harness.tab();
		order.push(focused_name(&mut harness));
	}
	assert_eq!(
		order,
		[
			"Launch", "Shortcut", "Back", "Next", "Minimise", "Maximise", "Close"
		]
	);
	// A new view takes the focus; a rebuild of the same one leaves it.
	harness.dispatch(Msg::Page(1));
	assert_eq!(focused_name(&mut harness), "Samples");
	harness.tab();
	assert_eq!(focused_name(&mut harness), "Back");
	harness.dispatch(Msg::Noted);
	assert_eq!(focused_name(&mut harness), "Back");
}

#[test]
fn tab_from_nothing_starts_in_the_content() {
	let mut harness = harness(Setup::default());
	harness.display_list();
	harness.click(630.0, 200.0);
	harness.tab();
	assert_eq!(focused_name(&mut harness), "I do not accept");
}

#[test]
fn enter_presses_the_default_button_unless_a_button_or_a_list_has_the_focus() {
	let mut harness = harness(Setup::default());
	harness.display_list();
	// On a radio, Enter is the default button's.
	harness.press(Key::Enter);
	assert_eq!(harness.app().seen, [Msg::Next]);
	// On another button it is that button's.
	for _ in 0..3 {
		harness.tab();
	}
	assert_eq!(focused_name(&mut harness), "Back");
	harness.press(Key::Enter);
	assert_eq!(harness.app().seen, [Msg::Next, Msg::Back]);
	// Ctrl+Enter is the default's from anywhere.
	harness.press_with(Key::Enter, Modifiers::CTRL);
	assert_eq!(harness.app().seen, [Msg::Next, Msg::Back, Msg::Next]);
}

#[test]
fn a_list_keeps_enter_and_a_disabled_default_is_not_pressed() {
	let mut listed = harness(Setup {
		with_list: true,
		page: 9,
		..Setup::default()
	});
	listed.display_list();
	listed.tab();
	assert_eq!(focused_name(&mut listed), "Files");
	listed.press(Key::Enter);
	assert!(!listed.app().seen.contains(&Msg::Next));
	listed.press_with(Key::Enter, Modifiers::CTRL);
	assert!(listed.app().seen.contains(&Msg::Next));

	let mut blocked = harness(Setup {
		blocked: true,
		..Setup::default()
	});
	blocked.display_list();
	blocked.press(Key::Enter);
	blocked.press_with(Key::Enter, Modifiers::CTRL);
	alt(&mut blocked, "n");
	assert!(blocked.app().seen.is_empty());
}

#[test]
fn alt_and_the_mnemonic_presses_buttons_and_choices() {
	let mut harness = harness(Setup::default());
	harness.display_list();
	alt(&mut harness, "b");
	alt(&mut harness, "N");
	assert_eq!(harness.app().seen, [Msg::Back, Msg::Next]);
	alt(&mut harness, "l");
	assert_eq!(focused_name(&mut harness), "Launch");
	alt(&mut harness, "s");
	alt(&mut harness, "a");
	assert_eq!(focused_name(&mut harness), "I accept");
	assert_eq!(
		harness.app().seen[2..],
		[Msg::Tick(true), Msg::Flip(true), Msg::Choose(0)]
	);
	// AltGr (Ctrl with Alt) types, and presses nothing.
	harness.press_with(
		Key::Character("b".to_string()),
		Modifiers {
			alt: true,
			ctrl: true,
			..Modifiers::NONE
		},
	);
	assert_eq!(harness.app().seen.len(), 5);
}

#[test]
fn mnemonics_are_underlined_only_while_alt_is_held_and_are_told_to_assistive_technology() {
	let mut harness = harness(Setup::default());
	let plain = harness.display_list().describe();
	harness.event(Event::ModifiersChanged(Modifiers {
		alt: true,
		..Modifiers::NONE
	}));
	harness.assert_png("widgets/mnemonics-alt", 1.0);
	let held = harness.display_list().describe();
	assert_ne!(plain, held);
	// Losing the window's focus lets go of Alt.
	harness.window_focus(false);
	harness.window_focus(true);
	assert_eq!(harness.display_list().describe(), plain);
	let text = harness.a11y_text();
	for expected in [
		"name=\"Next\" id=\"next\" access_key=\"Alt+N\"",
		"name=\"Back\" id=\"back\" access_key=\"Alt+B\"",
		"name=\"I accept\" id=\"accept\" access_key=\"Alt+A\"",
	] {
		assert!(text.contains(expected), "{expected} in:\n{text}");
	}
}

#[test]
fn a_fixed_size_window_has_no_maximise_button_and_no_double_click_maximise() {
	let toggle = Command::Window(WindowAction::ToggleMaximise);
	let mut resizable = harness(Setup::default());
	assert!(resizable.names().contains(&"Maximise".to_string()));
	resizable.double_click(120.0, 12.0);
	assert!(resizable.take_commands().contains(&toggle));

	let mut fixed = harness(Setup::default());
	fixed.runtime().set_resizable(false);
	assert!(!fixed.names().contains(&"Maximise".to_string()));
	assert!(fixed.names().contains(&"Minimise".to_string()));
	fixed.double_click(120.0, 12.0);
	assert!(!fixed.take_commands().contains(&toggle));
}

#[test]
fn high_contrast_reaches_the_app() {
	let mut harness = harness(Setup::default());
	harness.display_list();
	harness.event(Event::Appearance(Appearance {
		high_contrast: true,
		..Appearance::default()
	}));
	assert!(harness.app().high_contrast);
}

#[test]
fn a_picture_with_no_window_is_the_frame_the_harness_draws() {
	let mut harness = harness(Setup::default());
	let (size, ground, list) = harness.drawing(2.0);
	let frame = picture::draw(&list, ground, size.width, size.height, 2.0).expect("a frame");
	assert_eq!(frame, harness.frame(2.0));
	let decoded = golden::decode_png(&picture::encode_png(&frame)).expect("a PNG");
	assert_eq!((decoded.width, decoded.height), (1280, 840));
	assert_eq!(decoded.rgba, frame.to_straight());
}
