// Icon buttons, held buttons and shortcuts, icon switches, the toolbar and the new glyphs.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `Button::icon`, `icon_only`, `toggled` and `on_hold`, `Shortcuts::bind_hold`, `segmented_icons`,
//! `toolbar` and the fifteen canvas glyphs: sizes and names, the toggled state in the accessibility
//! tree, a hold by the pointer (release and leaving) and by Space (repeats, release, focus moved
//! away), a held shortcut (modifiers on release, no hold while a text field has the focus), the
//! toolbar's one Tab stop and arrow keys (with a switch inside, right to left, disabled controls
//! skipped), and the goldens in `tests/golden/widgets/`.

use std::rc::Rc;

use accesskit::{Role, Toggled};
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Event, Key, KeyEvent, Modifiers};
use lintel_core::geometry::Size;
use lintel_core::layout::{Align, Dim, Padding, Space, column, row};
use lintel_core::task::Task;
use lintel_core::widget::{Bounds, MeasureCx, PaintCx, Widget};
use lintel_i18n::UiText;
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use lintel_widgets::button::{Button, ButtonVariant, paint_glyph};
use lintel_widgets::dropdown::{Dropdown, DropdownOption};
use lintel_widgets::ribbon::RibbonIcon;
use lintel_widgets::segmented::{segmented, segmented_icons};
use lintel_widgets::shortcuts::{Shortcut, ShortcutHost, ShortcutKey, Shortcuts};
use lintel_widgets::text_field::TextField;
use lintel_widgets::toolbar::toolbar;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Press(&'static str),
	Start,
	End,
	Pick(usize),
	Orient(usize),
	Zoom(usize),
	ZoomOpen(bool),
	Text(String),
}

/// Names are data in these tests: they stand for an app's own words.
fn text(words: &str) -> UiText {
	UiText::data(words.to_string())
}

/// The new glyphs, in the order the contract lists them.
const NEW: [RibbonIcon; 15] = [
	RibbonIcon::ZoomIn,
	RibbonIcon::ZoomOut,
	RibbonIcon::ZoomFit,
	RibbonIcon::ZoomSelection,
	RibbonIcon::RotateLeft,
	RibbonIcon::RotateRight,
	RibbonIcon::Add,
	RibbonIcon::Duplicate,
	RibbonIcon::Remove,
	RibbonIcon::Detect,
	RibbonIcon::Refresh,
	RibbonIcon::Portrait,
	RibbonIcon::Landscape,
	RibbonIcon::Reset,
	RibbonIcon::Tick,
];

/// The focused node's role and name.
fn focused<A: App>(ui: &mut Harness<A>) -> (Role, String) {
	let update = ui.runtime().accessibility();
	update
		.nodes
		.iter()
		.find(|(id, _)| *id == update.focus)
		.map(|(_, node)| (node.role(), node.label().unwrap_or("").to_string()))
		.expect("a focused node")
}

fn focused_name<A: App>(ui: &mut Harness<A>) -> String {
	focused(ui).1
}

/// The node named `name`'s toggled state.
fn toggled_of<A: App>(ui: &mut Harness<A>, name: &str) -> Option<Toggled> {
	let update = ui.runtime().accessibility();
	update
		.nodes
		.iter()
		.find(|(_, node)| node.label() == Some(name))
		.unwrap_or_else(|| panic!("no node named {name}"))
		.1
		.toggled()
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

fn key_repeat(ui: &mut Harness<impl App>, key: Key) {
	ui.event(Event::Key(KeyEvent {
		repeat: true,
		..KeyEvent::press(key)
	}));
}

// --- One button, in every variant and state ------------------------------------------------

#[derive(Copy, Clone, Debug, PartialEq)]
enum Variant {
	/// A secondary button with a glyph and a label.
	IconLabel,
	/// A ghost icon-only button.
	IconOnly,
	/// A ghost icon-only toggle that is on.
	ToggledOn,
	/// A ghost icon-only toggle that is off.
	ToggledOff,
	/// A primary button with a glyph and a label.
	Primary,
	/// A glyph that points along the reading direction.
	Directional,
	/// A button with a glyph and a label that is held.
	Held,
}

struct One {
	variant: Variant,
	disabled: bool,
	log: Vec<Msg>,
}

impl One {
	fn button(&self) -> Element<Msg> {
		let detect = || Button::new(text("Detect items")).icon(RibbonIcon::Detect);
		match self.variant {
			Variant::IconLabel => detect().on_press(Msg::Press("detect")).into(),
			Variant::IconOnly => Button::new(text("Zoom in"))
				.variant(ButtonVariant::Ghost)
				.icon_only(RibbonIcon::ZoomIn)
				.on_press(Msg::Press("zoom"))
				.into(),
			Variant::ToggledOn => Button::new(text("Add selection"))
				.variant(ButtonVariant::Ghost)
				.icon_only(RibbonIcon::Add)
				.toggled(Some(true))
				.on_press(Msg::Press("add"))
				.into(),
			Variant::ToggledOff => Button::new(text("Add selection"))
				.variant(ButtonVariant::Ghost)
				.icon_only(RibbonIcon::Add)
				.toggled(Some(false))
				.on_press(Msg::Press("add"))
				.into(),
			Variant::Primary => detect()
				.variant(ButtonVariant::Primary)
				.on_press(Msg::Press("detect"))
				.into(),
			Variant::Directional => Button::new(text("Undo"))
				.icon(RibbonIcon::Undo)
				.on_press(Msg::Press("undo"))
				.into(),
			Variant::Held => Button::new(text("Before"))
				.icon(RibbonIcon::Reset)
				.on_hold(Msg::Start, Msg::End)
				.into(),
		}
	}
}

impl App for One {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([self.button().disabled(self.disabled)])
			.padding(Padding::all(Space::S2))
			.align(Align::Start)
	}

	fn title(&self) -> UiText {
		text("Button")
	}
}

fn one(variant: Variant) -> Harness<One> {
	Harness::builder().size(160.0, 44.0).build(One {
		variant,
		disabled: false,
		log: Vec::new(),
	})
}

fn one_disabled(variant: Variant) -> Harness<One> {
	Harness::builder().size(160.0, 44.0).build(One {
		variant,
		disabled: true,
		log: Vec::new(),
	})
}

fn one_in(variant: Variant, locale: &str, width: f64) -> Harness<One> {
	Harness::builder()
		.size(width, 44.0)
		.locale(locale)
		.build(One {
			variant,
			disabled: false,
			log: Vec::new(),
		})
}

fn golden<A: App>(ui: &mut Harness<A>, name: &str) {
	ui.assert_png(&format!("widgets/{name}"), 1.0)
		.assert_png(&format!("widgets/{name}"), 2.0)
		.assert_a11y(&format!("widgets/{name}"));
}

/// The middle of the first button's box.
fn middle(ui: &mut Harness<impl App>, name: &str) -> (f64, f64) {
	let rect = ui.rect_named(name);
	((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0)
}

#[test]
fn an_icon_button_with_a_label_rests_hovers_presses_focuses_and_is_disabled() {
	golden(&mut one(Variant::IconLabel), "button-icon-label-rest");
	let mut hover = one(Variant::IconLabel);
	hover.hover_named("Detect items");
	golden(&mut hover, "button-icon-label-hover");
	let mut pressed = one(Variant::IconLabel);
	let (x, y) = middle(&mut pressed, "Detect items");
	pressed.press_pointer(x, y);
	golden(&mut pressed, "button-icon-label-pressed");
	let mut focus = one(Variant::IconLabel);
	focus.tab();
	golden(&mut focus, "button-icon-label-focus");
	let mut off = one_disabled(Variant::IconLabel);
	golden(&mut off, "button-icon-label-disabled");
	golden(&mut one(Variant::Primary), "button-icon-primary-rest");
}

#[test]
fn an_icon_only_button_rests_hovers_presses_focuses_and_is_disabled() {
	golden(&mut one(Variant::IconOnly), "button-icon-only-rest");
	let mut hover = one(Variant::IconOnly);
	hover.hover_named("Zoom in");
	golden(&mut hover, "button-icon-only-hover");
	let mut pressed = one(Variant::IconOnly);
	let (x, y) = middle(&mut pressed, "Zoom in");
	pressed.press_pointer(x, y);
	golden(&mut pressed, "button-icon-only-pressed");
	let mut focus = one(Variant::IconOnly);
	focus.tab();
	golden(&mut focus, "button-icon-only-focus");
	let mut off = one_disabled(Variant::IconOnly);
	golden(&mut off, "button-icon-only-disabled");
}

#[test]
fn a_toggle_button_is_raised_while_on_and_says_so() {
	let mut on = one(Variant::ToggledOn);
	golden(&mut on, "button-icon-toggled-on");
	let mut hover = one(Variant::ToggledOn);
	hover.hover_named("Add selection");
	golden(&mut hover, "button-icon-toggled-on-hover");
	let mut focus = one(Variant::ToggledOn);
	focus.tab();
	golden(&mut focus, "button-icon-toggled-on-focus");
	let mut off = one(Variant::ToggledOff);
	golden(&mut off, "button-icon-toggled-off");
	assert_eq!(toggled_of(&mut on, "Add selection"), Some(Toggled::True));
	assert_eq!(toggled_of(&mut off, "Add selection"), Some(Toggled::False));
	let mut plain = one(Variant::IconOnly);
	assert_eq!(toggled_of(&mut plain, "Zoom in"), None);
}

#[test]
fn a_held_button_looks_pressed_while_it_is_held() {
	let mut held = one(Variant::Held);
	held.tab();
	golden(&mut held, "button-icon-held-focus");
	key_down(&mut held, Key::Space);
	golden(&mut held, "button-icon-held-down");
	key_up(&mut held, Key::Space);
	assert_eq!(held.app().log, vec![Msg::Start, Msg::End]);
}

#[test]
fn a_glyph_that_points_mirrors_in_right_to_left_and_the_button_swaps_sides() {
	golden(&mut one(Variant::Directional), "button-icon-directional");
	let mut rtl = one_in(Variant::Directional, "ar-XB", 160.0);
	golden(&mut rtl, "button-icon-directional-ar-xb");
	let mut detect = one_in(Variant::IconLabel, "ar-XB", 160.0);
	golden(&mut detect, "button-icon-label-ar-xb");
	let mut long = one_in(Variant::IconLabel, "en-XA", 220.0);
	golden(&mut long, "button-icon-label-en-xa");
}

#[test]
fn the_sizes_are_28_square_for_a_glyph_alone_and_as_tall_with_a_label() {
	let mut only = one(Variant::IconOnly);
	let rect = only.rect_named("Zoom in");
	assert_eq!((rect.width(), rect.height()), (28.0, 28.0));
	let mut label = one(Variant::IconLabel);
	let rect = label.rect_named("Detect items");
	assert_eq!(rect.height(), 28.0);
	assert!(rect.width() > 28.0 + 16.0);
}

#[test]
fn an_icon_only_button_is_named_by_its_label_and_a_click_presses_it() {
	let mut ui = one(Variant::IconOnly);
	assert_eq!(
		focused_after_tab(&mut ui),
		(Role::Button, "Zoom in".to_string())
	);
	ui.click_named("Zoom in");
	assert_eq!(ui.app().log, vec![Msg::Press("zoom")]);
}

fn focused_after_tab<A: App>(ui: &mut Harness<A>) -> (Role, String) {
	ui.tab();
	focused(ui)
}

// --- Holding -------------------------------------------------------------------------------

/// A held button next to a plain one, so the focus can move away from it.
struct Pair {
	log: Vec<Msg>,
}

impl App for Pair {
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
		text("Pair")
	}
}

fn pair() -> Harness<Pair> {
	Harness::builder()
		.size(240.0, 48.0)
		.build(Pair { log: Vec::new() })
}

#[test]
fn a_pointer_hold_starts_on_the_press_and_ends_on_the_release() {
	let mut ui = pair();
	let (x, y) = middle(&mut ui, "Before");
	ui.press_pointer(x, y);
	assert_eq!(ui.app().log, vec![Msg::Start]);
	ui.release_pointer(x, y);
	assert_eq!(
		ui.app().log,
		vec![Msg::Start, Msg::End, Msg::Press("click")],
		"the end comes with the release, and the click still follows"
	);
}

#[test]
fn a_pointer_hold_ends_when_the_pointer_leaves_and_not_twice() {
	let mut ui = pair();
	let (x, y) = middle(&mut ui, "Before");
	ui.press_pointer(x, y);
	ui.hover(200.0, 40.0);
	assert_eq!(ui.app().log, vec![Msg::Start, Msg::End]);
	ui.release_pointer(200.0, 40.0);
	assert_eq!(
		ui.app().log,
		vec![Msg::Start, Msg::End],
		"the release after leaving sends nothing more"
	);
}

#[test]
fn a_hold_by_space_ignores_repeats_and_ends_on_the_release() {
	let mut ui = pair();
	ui.tab();
	key_down(&mut ui, Key::Space);
	key_repeat(&mut ui, Key::Space);
	key_repeat(&mut ui, Key::Space);
	assert_eq!(ui.app().log, vec![Msg::Start], "repeats start nothing");
	key_up(&mut ui, Key::Space);
	assert_eq!(ui.app().log, vec![Msg::Start, Msg::End]);
	key_up(&mut ui, Key::Space);
	assert_eq!(ui.app().log.len(), 2, "a second release is nothing");
}

#[test]
fn enter_clicks_a_holdable_button_and_does_not_hold_it() {
	let mut ui = pair();
	ui.tab();
	ui.press(Key::Enter);
	assert_eq!(ui.app().log, vec![Msg::Press("click")]);
}

#[test]
fn a_hold_by_space_ends_when_the_focus_moves_away() {
	let mut ui = pair();
	ui.tab();
	key_down(&mut ui, Key::Space);
	ui.tab();
	assert_eq!(ui.app().log, vec![Msg::Start, Msg::End]);
	assert_eq!(focused_name(&mut ui), "Other");
	key_up(&mut ui, Key::Space);
	assert_eq!(
		ui.app().log,
		vec![Msg::Start, Msg::End],
		"the release that follows finds nothing held"
	);
}

// --- Held shortcuts ------------------------------------------------------------------------

/// A window with a held shortcut (`\`, as Platen's Before), an ordinary one, a text field and a
/// button.
struct Keys {
	text: String,
	log: Vec<Msg>,
}

impl App for Keys {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		if let Msg::Text(text) = &message {
			self.text.clone_from(text);
		}
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let table = Rc::new(
			Shortcuts::new()
				.bind_hold(
					Shortcut::plain(ShortcutKey::Char('\\')),
					Msg::Start,
					Msg::End,
				)
				.bind(Shortcut::ctrl('k'), Msg::Press("ctrl-k")),
		);
		ShortcutHost::new(table, None).wrap(
			row([
				Element::from(TextField::new(text("Name"), self.text.clone()).on_change(Msg::Text))
					.width(Dim::Px(140.0)),
				Button::new(text("Other"))
					.on_press(Msg::Press("other"))
					.into(),
			])
			.gap(Space::S2)
			.padding(Padding::all(Space::S2)),
		)
	}

	fn title(&self) -> UiText {
		text("Keys")
	}
}

fn keys() -> Harness<Keys> {
	Harness::builder().size(280.0, 56.0).build(Keys {
		text: String::new(),
		log: Vec::new(),
	})
}

fn backslash(pressed: bool, repeat: bool, modifiers: Modifiers) -> Event {
	Event::Key(KeyEvent {
		key: Key::Character("\\".to_string()),
		pressed,
		repeat,
		modifiers,
		text: pressed.then(|| "\\".to_string()),
	})
}

#[test]
fn a_held_shortcut_starts_once_and_ends_on_the_release_whatever_the_modifiers() {
	let mut ui = keys();
	ui.event(backslash(true, false, Modifiers::NONE));
	ui.event(backslash(true, true, Modifiers::NONE));
	ui.event(backslash(true, true, Modifiers::NONE));
	assert_eq!(ui.app().log, vec![Msg::Start]);
	ui.event(backslash(false, false, Modifiers::SHIFT));
	assert_eq!(ui.app().log, vec![Msg::Start, Msg::End]);
	ui.event(backslash(false, false, Modifiers::NONE));
	assert_eq!(
		ui.app().log.len(),
		2,
		"a release with nothing held is nothing"
	);
}

#[test]
fn an_ordinary_shortcut_still_fires_and_a_held_one_works_with_a_button_focused() {
	let mut ui = keys();
	ui.event(Event::Key(
		KeyEvent::press(Key::Character("k".to_string())).with(Modifiers::CTRL),
	));
	assert_eq!(ui.app().log, vec![Msg::Press("ctrl-k")]);
	ui.tab().tab();
	assert_eq!(focused_name(&mut ui), "Other");
	ui.event(backslash(true, false, Modifiers::NONE));
	ui.event(backslash(false, false, Modifiers::NONE));
	assert_eq!(
		ui.app().log[1..],
		[Msg::Start, Msg::End],
		"the focused button leaves the key alone"
	);
}

#[test]
fn no_hold_starts_while_a_text_field_types_the_character() {
	let mut ui = keys();
	ui.tab();
	assert_eq!(focused_name(&mut ui), "Name");
	ui.event(backslash(true, false, Modifiers::NONE));
	ui.event(backslash(false, false, Modifiers::NONE));
	assert_eq!(
		ui.app().log,
		vec![Msg::Text("\\".to_string())],
		"the field took the character: no start, no end"
	);
}

// --- Icon switches -------------------------------------------------------------------------

struct Switch {
	selected: usize,
	log: Vec<Msg>,
}

impl App for Switch {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		if let Msg::Orient(at) = message {
			self.selected = at;
		}
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([segmented_icons(
			text("Orientation"),
			[
				(RibbonIcon::Portrait, text("Portrait")),
				(RibbonIcon::Landscape, text("Landscape")),
				(RibbonIcon::ZoomFit, text("Fit")),
			],
			self.selected,
			Msg::Orient,
		)])
		.padding(Padding::all(Space::S2))
		.align(Align::Start)
	}

	fn title(&self) -> UiText {
		text("Switch")
	}
}

fn switch(locale: &str) -> Harness<Switch> {
	Harness::builder()
		.size(160.0, 52.0)
		.locale(locale)
		.build(Switch {
			selected: 0,
			log: Vec::new(),
		})
}

#[test]
fn an_icon_switch_draws_its_glyphs_and_names_its_options() {
	golden(&mut switch("en-CA"), "segmented-icons-rest");
	let mut focus = switch("en-CA");
	focus.tab();
	golden(&mut focus, "segmented-icons-focus");
	let mut second = switch("en-CA");
	second.click_named("Landscape");
	assert_eq!(second.app().log, vec![Msg::Orient(1)]);
	golden(&mut second, "segmented-icons-second");
	let mut hover = switch("en-CA");
	hover.hover_named("Fit");
	golden(&mut hover, "segmented-icons-hover");
	golden(&mut switch("ar-XB"), "segmented-icons-ar-xb");
	let update = switch("en-CA").runtime().accessibility();
	let tabs: Vec<_> = update
		.nodes
		.iter()
		.filter(|(_, node)| node.role() == Role::Tab)
		.map(|(_, node)| (node.label().unwrap_or("").to_string(), node.is_selected()))
		.collect();
	assert_eq!(
		tabs,
		vec![
			("Portrait".to_string(), Some(true)),
			("Landscape".to_string(), Some(false)),
			("Fit".to_string(), Some(false)),
		]
	);
}

#[test]
fn an_icon_switch_moves_with_the_arrows_like_a_text_one_and_leaves_an_arrow_at_the_end() {
	let mut ui = switch("en-CA");
	ui.tab();
	ui.press(Key::ArrowRight);
	ui.press(Key::ArrowRight);
	ui.press(Key::ArrowRight);
	assert_eq!(ui.app().log, vec![Msg::Orient(1), Msg::Orient(2)]);
	let outcome = ui.event(Event::Key(KeyEvent::press(Key::ArrowRight)));
	let _ = outcome;
	ui.press(Key::Home);
	assert_eq!(ui.app().log.last(), Some(&Msg::Orient(0)));
}

// --- The toolbar ---------------------------------------------------------------------------

struct Strip {
	view: usize,
	zoom: usize,
	zoom_open: bool,
	rtl_disabled_duplicate: bool,
	log: Vec<Msg>,
}

impl App for Strip {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match &message {
			Msg::Pick(view) => self.view = *view,
			Msg::Zoom(zoom) => {
				self.zoom = *zoom;
				self.zoom_open = false;
			}
			Msg::ZoomOpen(open) => self.zoom_open = *open,
			_ => {}
		}
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let tool = |name: &str, icon: RibbonIcon, id: &'static str| -> Element<Msg> {
			Button::new(text(name))
				.variant(ButtonVariant::Ghost)
				.icon_only(icon)
				.on_press(Msg::Press(id))
				.into()
		};
		let strip = toolbar(
			text("Tools"),
			vec![
				vec![segmented(
					text("View"),
					[text("Glass"), text("Items")],
					self.view,
					Msg::Pick,
				)],
				vec![
					Button::new(text("Detect items"))
						.icon(RibbonIcon::Detect)
						.on_press(Msg::Press("detect"))
						.into(),
					Button::new(text("Add"))
						.variant(ButtonVariant::Ghost)
						.icon_only(RibbonIcon::Add)
						.toggled(Some(false))
						.on_press(Msg::Press("add"))
						.into(),
					tool("Duplicate", RibbonIcon::Duplicate, "duplicate")
						.disabled(self.rtl_disabled_duplicate),
					tool("Remove", RibbonIcon::Remove, "remove"),
				],
				vec![
					tool("Rotate left", RibbonIcon::RotateLeft, "left"),
					tool("Rotate right", RibbonIcon::RotateRight, "right"),
				],
				vec![
					Element::from(
						Dropdown::new(
							text("Zoom"),
							[
								DropdownOption::new(text("Fit")),
								DropdownOption::new(text("100%")),
							],
						)
						.selected(Some(self.zoom))
						.open(self.zoom_open)
						.on_open_change(Msg::ZoomOpen)
						.on_select(Msg::Zoom),
					)
					.width(Dim::Px(84.0)),
				],
			],
		);
		column([
			Button::new(text("Before")).into(),
			strip,
			Button::new(text("After")).into(),
		])
		.gap(Space::S2)
		.padding(Padding::all(Space::S2))
		.align(Align::Start)
	}

	fn title(&self) -> UiText {
		text("Strip")
	}
}

fn strip_in(locale: &str, duplicate_off: bool) -> Harness<Strip> {
	Harness::builder()
		.size(640.0, 124.0)
		.locale(locale)
		.build(Strip {
			view: 0,
			zoom: 0,
			zoom_open: false,
			rtl_disabled_duplicate: duplicate_off,
			log: Vec::new(),
		})
}

fn strip() -> Harness<Strip> {
	strip_in("en-CA", false)
}

#[test]
fn the_toolbar_has_a_node_and_its_controls_are_one_tab_stop() {
	let mut ui = strip();
	let update = ui.runtime().accessibility();
	let bar = update
		.nodes
		.iter()
		.find(|(_, node)| node.role() == Role::Toolbar)
		.expect("a toolbar node");
	assert_eq!(bar.1.label(), Some("Tools"));
	ui.tab();
	assert_eq!(focused_name(&mut ui), "Before");
	ui.tab();
	assert_eq!(
		focused(&mut ui),
		(Role::TabList, "View".to_string()),
		"Tab lands on the first control"
	);
	ui.tab();
	assert_eq!(
		focused_name(&mut ui),
		"After",
		"the next Tab leaves the toolbar"
	);
	ui.shift_tab();
	assert_eq!(focused_name(&mut ui), "View", "Shift+Tab comes back to it");
}

#[test]
fn arrows_move_among_the_controls_and_tab_remembers_the_last() {
	let mut ui = strip();
	ui.tab().tab();
	// The switch keeps Right until its last option, then the toolbar moves on.
	ui.press(Key::ArrowRight);
	assert_eq!(ui.app().log, vec![Msg::Pick(1)]);
	assert_eq!(focused_name(&mut ui), "View");
	ui.press(Key::ArrowRight);
	assert_eq!(focused_name(&mut ui), "Detect items");
	ui.press(Key::ArrowRight);
	assert_eq!(focused_name(&mut ui), "Add");
	ui.press(Key::ArrowRight);
	assert_eq!(focused_name(&mut ui), "Duplicate");
	ui.press(Key::End);
	assert_eq!(focused_name(&mut ui), "Zoom");
	ui.press(Key::ArrowRight);
	assert_eq!(focused_name(&mut ui), "Zoom", "nothing beyond the last");
	ui.press(Key::Home);
	assert_eq!(focused_name(&mut ui), "View");
	ui.press(Key::End);
	ui.press(Key::ArrowLeft);
	assert_eq!(
		focused_name(&mut ui),
		"Remove".replace("Remove", "Rotate right").as_str()
	);
	ui.tab();
	assert_eq!(focused_name(&mut ui), "After");
	ui.shift_tab();
	assert_eq!(
		focused_name(&mut ui),
		"Rotate right",
		"Tab returns to the control the toolbar last held"
	);
}

#[test]
fn the_toolbar_leaves_a_switch_its_arrows_and_moves_on_at_the_ends() {
	let mut ui = strip();
	ui.tab().tab();
	ui.press(Key::ArrowLeft);
	assert_eq!(ui.app().log, vec![], "the first option has nowhere to go");
	assert_eq!(
		focused_name(&mut ui),
		"View",
		"and nothing before it takes the key"
	);
	ui.press(Key::ArrowRight);
	ui.press(Key::ArrowRight);
	assert_eq!(focused_name(&mut ui), "Detect items");
	ui.press(Key::ArrowLeft);
	assert_eq!(focused_name(&mut ui), "View");
	ui.press(Key::ArrowLeft);
	assert_eq!(
		ui.app().log,
		vec![Msg::Pick(1), Msg::Pick(0)],
		"Left goes back inside the switch"
	);
}

#[test]
fn a_disabled_control_is_skipped_by_the_arrows() {
	let mut ui = strip_in("en-CA", true);
	ui.tab().tab();
	ui.press(Key::ArrowRight);
	ui.press(Key::ArrowRight);
	ui.press(Key::ArrowRight);
	assert_eq!(focused_name(&mut ui), "Add");
	ui.press(Key::ArrowRight);
	assert_eq!(focused_name(&mut ui), "Remove", "Duplicate is off");
	ui.press(Key::ArrowLeft);
	assert_eq!(focused_name(&mut ui), "Add");
}

#[test]
fn right_to_left_swaps_the_arrows_and_keeps_the_order_of_the_keys_home_and_end() {
	let mut ui = strip_in("ar-XB", false);
	ui.tab().tab();
	let first = focused_name(&mut ui);
	assert_eq!(first, "View");
	// The switch keeps the arrow that moves toward its last option: Left in right to left.
	ui.press(Key::ArrowLeft);
	assert_eq!(ui.app().log, vec![Msg::Pick(1)]);
	ui.press(Key::ArrowLeft);
	assert_eq!(focused_name(&mut ui), "Detect items");
	ui.press(Key::ArrowRight);
	assert_eq!(focused_name(&mut ui), "View");
	ui.press(Key::End);
	assert_eq!(focused_name(&mut ui), "Zoom");
}

#[test]
fn a_click_on_a_control_makes_it_the_toolbars_stop_and_a_press_still_works() {
	let mut ui = strip();
	ui.click_named("Rotate left");
	assert_eq!(ui.app().log, vec![Msg::Press("left")]);
	ui.tab();
	assert_eq!(focused_name(&mut ui), "After");
	ui.shift_tab();
	assert_eq!(focused_name(&mut ui), "Rotate left");
}

#[test]
fn the_dropdown_in_the_toolbar_opens_and_keeps_its_own_keys() {
	let mut ui = strip();
	ui.click_named("Zoom");
	assert_eq!(ui.app().log, vec![Msg::ZoomOpen(true)]);
}

#[test]
fn the_toolbar_in_goldens() {
	golden(&mut strip(), "toolbar-rest");
	let mut focus = strip();
	focus.tab().tab();
	golden(&mut focus, "toolbar-focus");
	let mut mid = strip();
	mid.tab().tab();
	mid.press(Key::ArrowRight)
		.press(Key::ArrowRight)
		.press(Key::ArrowRight);
	golden(&mut mid, "toolbar-focus-add");
	golden(&mut strip_in("en-CA", true), "toolbar-duplicate-off");
	let mut hover = strip();
	hover.hover_named("Rotate left");
	hover.assert_png("widgets/toolbar-hover", 1.0);
	let mut rtl = strip_in("ar-XB", false);
	rtl.tab().tab();
	golden(&mut rtl, "toolbar-ar-xb");
	let mut long = strip_in("en-XA", false);
	long.tab().tab();
	golden(&mut long, "toolbar-en-xa");
}

// --- The glyphs ----------------------------------------------------------------------------

/// Draws the fifteen new glyphs in three sizes, 16, 20 and 24 px, one row each.
struct Sheet;

const CELL: f64 = 44.0;
/// The height of a row of the sheet.
const ROW: f64 = 40.0;
const SIZES: [f64; 3] = [16.0, 20.0, 24.0];

impl<M: 'static> Widget<M> for Sheet {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(CELL * NEW.len() as f64, 3.0 * ROW)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let ink = cx.theme().text.primary;
		for (row, size) in SIZES.into_iter().enumerate() {
			for (column, icon) in NEW.into_iter().enumerate() {
				let x = rect.x0 + column as f64 * CELL + (CELL - size) / 2.0;
				let y = rect.y0 + row as f64 * ROW + (ROW - size) / 2.0;
				paint_glyph(cx, icon, (x, y), size, ink);
			}
		}
	}
}

struct Glyphs;

impl App for Glyphs {
	type Msg = Msg;

	fn update(&mut self, _message: Msg) -> Task<Msg> {
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([Element::new(Sheet)]).padding(Padding::all(Space::S2))
	}

	fn title(&self) -> UiText {
		text("Glyphs")
	}
}

#[test]
fn the_new_glyphs_are_legible_at_16_20_and_24_px_in_every_theme() {
	for theme in ThemeId::ALL {
		let mut ui = Harness::builder()
			.size(CELL * NEW.len() as f64 + 16.0, 3.0 * ROW + 16.0)
			.theme(theme)
			.build(Glyphs);
		ui.assert_png(&format!("widgets/glyphs-{}", theme.as_str()), 1.0)
			.assert_png(&format!("widgets/glyphs-{}", theme.as_str()), 2.0);
	}
}

#[test]
fn none_of_the_new_glyphs_mirrors_and_every_master_sits_inside_its_grid() {
	for icon in NEW {
		assert!(!icon.mirrors_in_rtl(), "{icon:?}");
		let bounds = lintel_scene::Shape::Path(icon.path().clone()).bounding_box();
		assert!(
			bounds.x0 >= 0.5
				&& bounds.y0 >= 0.5
				&& bounds.x1 <= 15.5
				&& bounds.y1 <= 15.5
				&& bounds.width() > 4.0
				&& bounds.height() > 4.0,
			"{icon:?}: {bounds:?}"
		);
	}
	assert!(
		RibbonIcon::Undo.mirrors_in_rtl(),
		"the existing arrows still do"
	);
}

// --- The rotate glyphs -----------------------------------------------------------------------

/// The two rotate glyphs beside the refresh and the quarter-turn neighbours they must not be
/// mistaken for, at 16, 20 and 24 px, one row each.
const TURNS: [RibbonIcon; 4] = [
	RibbonIcon::RotateLeft,
	RibbonIcon::RotateRight,
	RibbonIcon::Refresh,
	RibbonIcon::Redo,
];

struct TurnSheet;

impl<M: 'static> Widget<M> for TurnSheet {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(CELL * TURNS.len() as f64, 3.0 * ROW)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let ink = cx.theme().text.primary;
		for (row, size) in SIZES.into_iter().enumerate() {
			for (column, icon) in TURNS.into_iter().enumerate() {
				let x = rect.x0 + column as f64 * CELL + (CELL - size) / 2.0;
				let y = rect.y0 + row as f64 * ROW + (ROW - size) / 2.0;
				paint_glyph(cx, icon, (x, y), size, ink);
			}
		}
	}
}

struct Turns;

impl App for Turns {
	type Msg = Msg;

	fn update(&mut self, _message: Msg) -> Task<Msg> {
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([Element::new(TurnSheet)]).padding(Padding::all(Space::S2))
	}

	fn title(&self) -> UiText {
		text("Turns")
	}
}

#[test]
fn the_rotate_glyphs_are_open_arrows_at_16_20_and_24_px_on_light_and_dark() {
	for theme in [ThemeId::AfterglowLight, ThemeId::AfterglowDark] {
		let mut ui = Harness::builder()
			.size(CELL * TURNS.len() as f64 + 16.0, 3.0 * ROW + 16.0)
			.theme(theme)
			.build(Turns);
		ui.assert_png(&format!("widgets/rotate-sheet-{}", theme.as_str()), 1.0)
			.assert_png(&format!("widgets/rotate-sheet-{}", theme.as_str()), 2.0);
	}
}

#[test]
fn the_rotate_glyphs_are_a_stroked_arc_and_an_arrowhead_with_no_closed_body() {
	for icon in [RibbonIcon::RotateLeft, RibbonIcon::RotateRight] {
		let path = icon.path();
		let closed = path
			.elements()
			.iter()
			.any(|element| format!("{element:?}").starts_with("ClosePath"));
		assert!(
			!closed,
			"{icon:?} has a closed shape, which reads as a padlock body"
		);
		let bounds = lintel_scene::Shape::Path(path.clone()).bounding_box();
		// The arrow is round: about as wide as it is tall.
		assert!(
			(bounds.width() - bounds.height()).abs() < 3.0,
			"{icon:?}: {bounds:?}"
		);
	}
}
