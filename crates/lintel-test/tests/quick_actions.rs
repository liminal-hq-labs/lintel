// The title bar's names and quick actions: goldens, keyboard, tooltip and the window title.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The title bar's names rule and quick actions (UIK-400 to UIK-405): the centre holds the
//! instance name and stays empty without one, the window's own title falls back to the app's name,
//! and the strip of icon buttons right of the app menu button is one Tab stop with arrow keys,
//! shows its tooltip and collapses when the bar is narrow. Goldens are in `tests/golden/chrome/`.

use lintel_core::app::App;
use lintel_core::appearance::Appearance;
use lintel_core::element::Element;
use lintel_core::event::{Event, Key};
use lintel_core::layout::{Align, Dim, column};
use lintel_core::reference::Label;
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_widgets::button::Button;
use lintel_widgets::quick_actions::{QuickAction, QuickActions};
use lintel_widgets::ribbon::RibbonIcon;
use lintel_widgets::shortcuts::Shortcut;
use lintel_widgets::title_bar::{TitleAlign, TitleBar};
use lintel_widgets::window_buttons::ControlsStyle;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Save,
	Undo,
	Grid,
	Below,
}

fn data(text: &'static str) -> UiText {
	UiText::data(text) // check-i18n: allow
}

struct Demo {
	instance: Option<&'static str>,
	/// Whether the strip is in the bar at all.
	strip: bool,
	width: f32,
	log: Vec<Msg>,
	appearance: Appearance,
	align: TitleAlign,
}

impl Demo {
	fn new() -> Demo {
		Demo {
			instance: Some("Contract.docx"), // check-i18n: allow
			strip: true,
			width: 0.0,
			log: Vec::new(),
			appearance: Appearance::default(),
			align: TitleAlign::Center,
		}
	}
}

impl App for Demo {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let mut bar = TitleBar::new()
			.controls_style(ControlsStyle::Gnome)
			.title_align(self.align)
			.appearance(&self.appearance)
			.available_width(self.width)
			.instance_title(self.instance.map(data))
			.start(Label::new(t(msg::FORMS_TITLE)));
		if self.strip {
			bar = bar.quick_actions(QuickActions::new(
				data("Quick actions"), // check-i18n: allow
				vec![
					QuickAction::new("save", data("Save"), RibbonIcon::Save, Msg::Save) // check-i18n: allow
						.shortcut(Shortcut::ctrl('s'))
						.badge(data("unsaved changes")), // check-i18n: allow
					QuickAction::new("undo", data("Undo"), RibbonIcon::Undo, Msg::Undo) // check-i18n: allow
						.shortcut(Shortcut::ctrl('z'))
						.disabled(true),
					QuickAction::new("grid", data("Show grid"), RibbonIcon::Page, Msg::Grid) // check-i18n: allow
						.pressed(true),
					QuickAction::new("plain", data("Open"), RibbonIcon::Open, Msg::Below) // check-i18n: allow
						.shortcut(Shortcut::ctrl('o')),
				],
			));
		}
		column([
			bar.into(),
			Button::new(data("Below")) // check-i18n: allow
				.on_press(Msg::Below)
				.into(),
			column([]).grow(1.0),
		])
		.align(Align::Stretch)
		.width(Dim::Percent(100.0))
	}

	fn title(&self) -> UiText {
		t(msg::FORMS_TITLE)
	}

	fn instance_title(&self) -> Option<UiText> {
		self.instance.map(data)
	}

	fn width_changed(&mut self, width: f32) -> bool {
		self.width = width;
		true
	}

	fn appearance_changed(&mut self, appearance: &Appearance) -> Task<Msg> {
		self.appearance = appearance.clone();
		Task::none()
	}
}

fn bar(demo: Demo, width: f64) -> Harness<Demo> {
	bar_high(demo, width, 60.0)
}

fn bar_high(demo: Demo, width: f64, height: f64) -> Harness<Demo> {
	let mut ui = Harness::builder().size(width, height).build(demo);
	ui.describe();
	ui
}

const SAVE: &str = "Save, unsaved changes (Ctrl+S)";
const UNDO: &str = "Undo (Ctrl+Z)";
const GRID: &str = "Show grid";
const OPEN: &str = "Open (Ctrl+O)";

// --- Goldens --------------------------------------------------------------------------------

#[test]
fn the_bar_with_an_instance_name_and_quick_actions() {
	let mut ui = bar(Demo::new(), 620.0);
	ui.assert_png("chrome/quick-actions", 1.0);
	ui.assert_a11y("chrome/quick-actions");
}

#[test]
fn the_bar_without_an_instance_name_has_an_empty_centre() {
	let mut ui = bar(
		Demo {
			instance: None,
			..Demo::new()
		},
		620.0,
	);
	ui.assert_png("chrome/quick-actions-no-name", 1.0);
}

#[test]
fn the_bar_without_quick_actions_is_as_before() {
	let mut ui = bar(
		Demo {
			strip: false,
			..Demo::new()
		},
		620.0,
	);
	ui.assert_png("chrome/quick-actions-none", 1.0);
}

#[test]
fn a_narrow_bar_collapses_the_strip() {
	let mut ui = bar(Demo::new(), 330.0);
	assert!(!ui.names().iter().any(|name| name == SAVE), "no Save");
	ui.assert_png("chrome/quick-actions-collapsed", 1.0);
	// A wider window brings it back.
	ui.resize(620.0, 60.0);
	ui.describe();
	assert!(ui.names().iter().any(|name| name == SAVE));
}

#[test]
fn the_strip_in_right_to_left_and_at_large_text() {
	let mut ui = Harness::builder()
		.size(620.0, 60.0)
		.locale("ar-XB")
		.build(Demo::new());
	ui.describe();
	ui.assert_png("chrome/quick-actions-rtl", 1.0);
	let mut ui = bar(Demo::new(), 1500.0);
	ui.event(Event::Appearance(Appearance {
		text_scale: 2.0,
		..Appearance::default()
	}));
	ui.describe();
	ui.assert_png("chrome/quick-actions-text-200", 1.0);
}

#[test]
fn a_focused_and_a_hovered_button_show_their_state() {
	let mut ui = bar(Demo::new(), 620.0);
	ui.tab();
	ui.hover_named(OPEN);
	ui.assert_png("chrome/quick-actions-focus-hover", 1.0);
}

// --- Behaviour ------------------------------------------------------------------------------

fn focused_name(ui: &mut Harness<Demo>) -> Option<String> {
	let update = ui.accessibility();
	let id = update.focus;
	update
		.nodes
		.iter()
		.find(|(node_id, _)| *node_id == id)
		.and_then(|(_, node)| node.label().map(str::to_string))
}

#[test]
fn the_strip_is_one_tab_stop_with_arrows_home_and_end() {
	let mut ui = bar(Demo::new(), 620.0);
	ui.tab();
	assert_eq!(focused_name(&mut ui).as_deref(), Some(SAVE));
	ui.press(Key::ArrowRight);
	assert_eq!(
		focused_name(&mut ui).as_deref(),
		Some(UNDO),
		"disabled is reachable"
	);
	ui.press(Key::ArrowDown);
	assert_eq!(focused_name(&mut ui).as_deref(), Some(GRID));
	ui.press(Key::End);
	assert_eq!(focused_name(&mut ui).as_deref(), Some(OPEN));
	ui.press(Key::ArrowRight);
	assert_eq!(focused_name(&mut ui).as_deref(), Some(SAVE), "wraps");
	ui.press(Key::ArrowLeft);
	assert_eq!(focused_name(&mut ui).as_deref(), Some(OPEN));
	ui.press(Key::Home);
	assert_eq!(focused_name(&mut ui).as_deref(), Some(SAVE));
	// Leave on Open: Tab goes past the strip (to the window buttons) and Shift+Tab comes back to
	// the same button.
	ui.press(Key::End);
	ui.tab();
	assert_eq!(focused_name(&mut ui).as_deref(), Some("Minimise"));
	ui.shift_tab();
	assert_eq!(focused_name(&mut ui).as_deref(), Some(OPEN));
}

#[test]
fn escape_gives_the_focus_back_to_where_it_came_from() {
	let mut ui = bar(Demo::new(), 620.0);
	// Focus the button below the bar first, then walk back into the strip through the window
	// buttons; Escape returns to the one the focus came from.
	ui.click_named("Below");
	for _ in 0..3 {
		ui.shift_tab();
	}
	assert_eq!(focused_name(&mut ui).as_deref(), Some("Minimise"));
	ui.shift_tab();
	assert_eq!(focused_name(&mut ui).as_deref(), Some(SAVE));
	ui.press(Key::ArrowRight);
	ui.press(Key::Escape);
	assert_eq!(focused_name(&mut ui).as_deref(), Some("Minimise"));
}

#[test]
fn a_disabled_action_does_nothing_and_an_enabled_one_sends_its_message() {
	let mut ui = bar(Demo::new(), 620.0);
	ui.tab();
	ui.press(Key::ArrowRight);
	ui.press(Key::Space);
	ui.press(Key::Enter);
	ui.click_named(UNDO);
	assert!(ui.app().log.is_empty(), "disabled: {:?}", ui.app().log);
	ui.press(Key::ArrowRight);
	ui.press(Key::Space);
	assert_eq!(ui.app().log, vec![Msg::Grid]);
	ui.click_named(SAVE);
	assert_eq!(ui.app().log, vec![Msg::Grid, Msg::Save]);
}

#[test]
fn the_buttons_state_is_announced() {
	let mut ui = bar(Demo::new(), 620.0);
	let text = ui.a11y_text();
	assert!(text.contains(SAVE), "{text}");
	assert!(text.contains("disabled"), "{text}");
	assert!(
		text.contains("toggled") || text.contains("True") || text.contains("pressed"),
		"{text}"
	);
}

#[test]
fn the_tooltip_names_the_action_with_its_key_and_badge() {
	let actions = QuickAction::new("save", data("Save"), RibbonIcon::Save, ()) // check-i18n: allow
		.shortcut(Shortcut::ctrl('s'))
		.badge(data("unsaved changes")); // check-i18n: allow
	assert_eq!(actions.tooltip_text(), SAVE);
	let mut ui = bar_high(Demo::new(), 620.0, 110.0);
	ui.hover_named(SAVE);
	let waiting = ui.describe().len();
	ui.advance(500);
	assert!(ui.describe().len() > waiting, "the tooltip shows");
	ui.assert_png("chrome/quick-actions-tooltip", 1.0);
	ui.leave();
	ui.advance(10);
}

#[test]
fn the_pointer_is_a_hand_over_an_enabled_action_only() {
	let mut ui = bar(Demo::new(), 620.0);
	ui.hover_named(SAVE);
	assert_eq!(ui.cursor(), lintel_core::cursor::CursorShape::Pointer);
	ui.hover_named(UNDO);
	assert_eq!(ui.cursor(), lintel_core::cursor::CursorShape::Default);
}

// --- The window's title -----------------------------------------------------------------------

#[test]
fn the_window_title_is_the_instance_name_or_the_app_name() {
	let with = Demo::new();
	assert_eq!(with.window_title().resolve(), "Contract.docx");
	let without = Demo {
		instance: None,
		..Demo::new()
	};
	assert_eq!(without.window_title(), t(msg::FORMS_TITLE));
	// The accessible window name follows the same rule.
	let mut ui = bar(without, 620.0);
	assert!(ui.a11y_text().contains(&t(msg::FORMS_TITLE).resolve()));
	let mut ui = bar(with, 620.0);
	assert!(ui.a11y_text().contains("Contract.docx"));
}

#[test]
fn an_app_that_only_sets_title_keeps_its_window_title() {
	struct Old;
	impl App for Old {
		type Msg = ();
		fn update(&mut self, _: ()) -> Task<()> {
			Task::none()
		}
		fn view(&self) -> Element<()> {
			column([])
		}
		fn title(&self) -> UiText {
			data("Scanner A") // check-i18n: allow
		}
	}
	assert_eq!(Old.window_title().resolve(), "Scanner A");
	assert!(Old.instance_title().is_none());
}
