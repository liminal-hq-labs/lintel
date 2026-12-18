// The gaps WP-UIK-32 closes: toast inset, centred labels, first appearance, cursors, menu keys, isolates.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! One test per gap the Platen design review found (G-PLT-31b, 31c, 31e, S6, S7, S8). The marquee
//! chip (31a) is in `image_view.rs` and the tile captions (S5) in `tile_grid.rs`.

use std::cell::Cell;
use std::rc::Rc;

use lintel_core::app::App;
use lintel_core::appearance::Appearance;
use lintel_core::cursor::CursorShape;
use lintel_core::element::Element;
use lintel_core::event::{Key, Modifiers};
use lintel_core::layout::{Align, Dim, Padding, Space, column};
use lintel_core::task::Task;
use lintel_core::widget::TextAlign;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_widgets::button::Button;
use lintel_widgets::checkbox::Checkbox;
use lintel_widgets::dropdown::{Dropdown, DropdownOption};
use lintel_widgets::label::Label;
use lintel_widgets::menu_model::{Menu, MenuState};
use lintel_widgets::menu_model::{MenuEntry, MenuItem, MenuModel, Menus};
use lintel_widgets::shortcuts::Shortcut;
use lintel_widgets::text_field::TextField;
use lintel_widgets::toast::{Toast, ToastQueue, ToastTone, toast_layer, toast_layer_inset};

fn data(text: &'static str) -> UiText {
	UiText::data(text) // check-i18n: allow
}

// --- G-PLT-31b: the toasts' bottom inset ---------------------------------------------------------

#[derive(Clone, Debug)]
enum ToastMsg {
	Dismiss(lintel_widgets::toast::ToastId),
}

struct Toasts {
	queue: ToastQueue<ToastMsg>,
	inset: f32,
}

impl App for Toasts {
	type Msg = ToastMsg;

	fn update(&mut self, message: ToastMsg) -> Task<ToastMsg> {
		let ToastMsg::Dismiss(id) = message;
		self.queue.dismiss(id);
		Task::none()
	}

	fn view(&self) -> Element<ToastMsg> {
		let content = column([]).grow(1.0);
		if self.inset > 0.0 {
			toast_layer_inset(content, &self.queue, ToastMsg::Dismiss, self.inset)
		} else {
			toast_layer(content, &self.queue, ToastMsg::Dismiss)
		}
	}

	fn title(&self) -> UiText {
		t(msg::FORMS_TITLE)
	}
}

fn toasts(inset: f32) -> Harness<Toasts> {
	let mut queue = ToastQueue::new();
	queue.push(Toast::new(ToastTone::Info, data("Saved")));
	let mut ui = Harness::builder()
		.size(360.0, 200.0)
		.build(Toasts { queue, inset });
	ui.describe();
	ui
}

#[test]
fn the_toasts_lift_by_the_inset() {
	let mut plain = toasts(0.0);
	let low = plain.rect_named("Dismiss");
	plain.assert_png("widgets/toast-no-inset", 1.0);
	let mut lifted = toasts(44.0);
	let high = lifted.rect_named("Dismiss");
	assert!(
		(low.y0 - high.y0 - 44.0).abs() < 0.5,
		"{low:?} then {high:?}"
	);
	assert_eq!(low.x0, high.x0, "the end edge is unchanged");
	lifted.assert_png("widgets/toast-inset", 1.0);
}

// --- G-PLT-31c: centred paragraphs ---------------------------------------------------------------

struct Words(TextAlign);

impl App for Words {
	type Msg = ();

	fn update(&mut self, _: ()) -> Task<()> {
		Task::none()
	}

	fn view(&self) -> Element<()> {
		Element::from(
			Label::new(data("No scanner is connected. Plug one in and turn it on.")) // check-i18n: allow
				.wrap(true)
				.align(self.0),
		)
		.width(Dim::Px(150.0))
		.align_self(Align::Start)
	}

	fn title(&self) -> UiText {
		t(msg::FORMS_TITLE)
	}
}

#[test]
fn every_line_of_a_centred_paragraph_is_centred() {
	let list = |align| {
		let mut ui = Harness::builder().size(190.0, 120.0).build(Words(align));
		ui.display_list()
	};
	let lines = |align| -> Vec<(f64, f64)> {
		// (left edge, right edge) of each line's glyphs, by baseline.
		let mut rows: Vec<(f64, f64, f64)> = Vec::new();
		for item in list(align).items() {
			if let lintel_scene::Item::Glyphs(run) = item {
				let (min, max) = run.glyphs.iter().fold((f64::MAX, f64::MIN), |(lo, hi), g| {
					(
						lo.min(run.origin.x + f64::from(g.x)),
						hi.max(run.origin.x + f64::from(g.x)),
					)
				});
				match rows
					.iter_mut()
					.find(|row| (row.0 - run.origin.y).abs() < 0.5)
				{
					Some(row) => {
						row.1 = row.1.min(min);
						row.2 = row.2.max(max);
					}
					None => rows.push((run.origin.y, min, max)),
				}
			}
		}
		rows.into_iter().map(|(_, a, b)| (a, b)).collect()
	};
	let start = lines(TextAlign::Start);
	let centred = lines(TextAlign::Center);
	assert!(start.len() >= 2, "it wraps: {start:?}");
	// Start: every line begins at the same x. Centre: the lines begin at different x, and each
	// line's middle is within a few pixels of the others'.
	assert!(start.iter().all(|line| (line.0 - start[0].0).abs() < 0.5));
	let middles: Vec<f64> = centred.iter().map(|line| (line.0 + line.1) / 2.0).collect();
	assert!(
		centred
			.iter()
			.any(|line| (line.0 - centred[0].0).abs() > 4.0),
		"{centred:?}"
	);
	let spread = middles
		.iter()
		.fold(0.0_f64, |m, x| m.max((x - middles[0]).abs()));
	assert!(spread < 12.0, "the lines share a middle: {middles:?}");
}

#[test]
fn a_centred_paragraph_golden() {
	let mut ui = Harness::builder()
		.size(190.0, 120.0)
		.build(Words(TextAlign::Center));
	ui.describe();
	ui.assert_png("widgets/label-centred-paragraph", 1.0);
}

// --- G-PLT-31e: the first appearance is always told ---------------------------------------------

struct Started(Rc<Cell<usize>>);

impl App for Started {
	type Msg = ();

	fn update(&mut self, _: ()) -> Task<()> {
		Task::none()
	}

	fn view(&self) -> Element<()> {
		column([])
	}

	fn title(&self) -> UiText {
		t(msg::FORMS_TITLE)
	}

	fn appearance_changed(&mut self, _: &Appearance) -> Task<()> {
		self.0.set(self.0.get() + 1);
		Task::none()
	}
}

#[test]
fn the_app_is_told_the_first_appearance_even_when_it_is_the_default() {
	let told = Rc::new(Cell::new(0));
	let mut ui = Harness::builder()
		.size(100.0, 100.0)
		.build(Started(told.clone()));
	ui.describe();
	assert_eq!(told.get(), 1, "once, with no portal event");
	ui.event(lintel_core::event::Event::Appearance(Appearance::default()));
	assert_eq!(told.get(), 1, "the same appearance again says nothing");
	ui.event(lintel_core::event::Event::Appearance(Appearance {
		text_scale: 1.5,
		..Appearance::default()
	}));
	assert_eq!(told.get(), 2, "a change is still told");
}

// --- G-PLT-S6: cursors -------------------------------------------------------------------------

struct Controls;

impl App for Controls {
	type Msg = ();

	fn update(&mut self, _: ()) -> Task<()> {
		Task::none()
	}

	fn view(&self) -> Element<()> {
		column([
			Button::new(data("Press")).on_press(()).into(), // check-i18n: allow
			Button::new(data("Off")).on_press(()).into(),   // check-i18n: allow
			TextField::new(data("Name"), String::new()).into(), // check-i18n: allow
			Dropdown::new(
				data("Size"),                             // check-i18n: allow
				vec![DropdownOption::new(data("Small"))], // check-i18n: allow
			)
			.into(),
			Checkbox::new(data("Tick"), false).into(), // check-i18n: allow
		])
		.padding(Padding::all(Space::S2))
		.align(Align::Start)
		.gap(Space::S2)
	}

	fn title(&self) -> UiText {
		t(msg::FORMS_TITLE)
	}
}

#[test]
fn buttons_dropdowns_checkboxes_get_a_hand_and_text_fields_an_i_beam() {
	let mut ui = Harness::builder().size(260.0, 260.0).build(Controls);
	ui.describe();
	ui.hover_named("Press");
	assert_eq!(ui.cursor(), CursorShape::Pointer, "a button");
	ui.hover_named("Name");
	assert_eq!(ui.cursor(), CursorShape::Text, "a text field");
	ui.hover_named("Size");
	assert_eq!(ui.cursor(), CursorShape::Pointer, "a drop-down");
	ui.hover_named("Tick");
	assert_eq!(ui.cursor(), CursorShape::Pointer, "a checkbox");
	ui.hover(250.0, 250.0);
	assert_eq!(ui.cursor(), CursorShape::Default, "empty space");
}

// --- G-PLT-S7: the flat app menu binds the keys it shows ----------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum MenuMsg {
	Menu(lintel_widgets::menu_model::MenuEvent),
	Flat,
	InBar,
}

struct Flat {
	menus: MenuState,
	log: Vec<MenuMsg>,
}

impl App for Flat {
	type Msg = MenuMsg;

	fn update(&mut self, message: MenuMsg) -> Task<MenuMsg> {
		if let MenuMsg::Menu(event) = &message {
			self.menus.apply(event.clone());
		} else {
			self.log.push(message);
		}
		Task::none()
	}

	fn view(&self) -> Element<MenuMsg> {
		let model = MenuModel::new([Menu::new(
			data("File"), // check-i18n: allow
			[MenuEntry::from(
				MenuItem::new(data("In the bar"), MenuMsg::InBar).shortcut(Shortcut::ctrl('b')), // check-i18n: allow
			)],
		)]);
		let menus = Menus::new(model, &self.menus, MenuMsg::Menu).app_entries(vec![
			MenuItem::new(data("Only in the app menu"), MenuMsg::Flat) // check-i18n: allow
				.shortcut(Shortcut::ctrl('g'))
				.into(),
		]);
		menus.host(column([menus.app_button(data("Menu"))])) // check-i18n: allow
	}

	fn title(&self) -> UiText {
		t(msg::FORMS_TITLE)
	}
}

#[test]
fn a_key_the_flat_app_menu_shows_runs_without_the_app_binding_it() {
	let mut ui = Harness::builder().size(240.0, 120.0).build(Flat {
		menus: MenuState::new(),
		log: Vec::new(),
	});
	ui.describe();
	let ctrl = Modifiers {
		ctrl: true,
		..Modifiers::default()
	};
	ui.press_with(Key::Character("g".into()), ctrl);
	assert_eq!(ui.app().log, vec![MenuMsg::Flat]);
	ui.press_with(Key::Character("b".into()), ctrl);
	assert_eq!(ui.app().log, vec![MenuMsg::Flat, MenuMsg::InBar]);
}

// --- G-PLT-S8: a left-to-right isolate for data runs --------------------------------------------

#[test]
fn a_shortcut_label_is_one_left_to_right_run_in_a_right_to_left_locale() {
	let mut ui = Harness::builder()
		.size(10.0, 10.0)
		.locale("ar-XB")
		.build(Started(Rc::new(Cell::new(0))));
	ui.describe();
	let label = Shortcut::ctrl('p').label();
	assert!(
		label.starts_with('\u{2066}') && label.ends_with('\u{2069}'),
		"{label:?}"
	);
	let inner: Vec<char> = label.chars().collect();
	assert!(
		!inner[1..inner.len() - 1]
			.iter()
			.any(|c| lintel_i18n::is_direction_control(*c)),
		"{label:?}"
	);
	assert_eq!(label.replace(['\u{2066}', '\u{2069}'], ""), "Ctrl+P");
}

#[test]
fn a_data_run_can_be_isolated_and_keeps_its_own_order() {
	let text = UiText::data_ltr("\u{202B}Ctrl+P\u{202C}");
	assert_eq!(text.resolve(), "\u{2066}Ctrl+P\u{2069}");
	let mut ui = Harness::builder()
		.size(200.0, 40.0)
		.locale("ar-XB")
		.build(IsolatedLabel);
	ui.describe();
	ui.assert_png("widgets/label-isolated-run-rtl", 1.0);
}

struct IsolatedLabel;

impl App for IsolatedLabel {
	type Msg = ();

	fn update(&mut self, _: ()) -> Task<()> {
		Task::none()
	}

	fn view(&self) -> Element<()> {
		column([
			Label::new(UiText::data_ltr("Ctrl+P")).into(), // check-i18n: allow
			Label::new(data("Ctrl+P")).into(),             // check-i18n: allow
		])
		.padding(Padding::all(Space::S2))
	}

	fn title(&self) -> UiText {
		t(msg::FORMS_TITLE)
	}
}
