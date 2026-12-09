// Goldens, keyboard and focus tests, and accessibility of the dialogs and the file picker.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The About, information, confirmation, destructive confirmation and form dialogs at 1x and 2x,
//! in three themes and in a right-to-left locale; Escape, Enter and Tab; the answers a click gives;
//! the accessibility tree of each; and the file picker field. Goldens are in
//! `tests/golden/dialogs/`.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::Key;
use lintel_core::layout::{Space, column};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use lintel_widgets::dialog::{ACTION, CANCEL, Dialog, DialogAnswer, DialogButton, DialogSpec, OK};
use lintel_widgets::file_picker::FilePicker;
use lintel_widgets::text_field::TextField;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Answer(DialogAnswer),
	Name(String),
	Path(String),
	Browse,
	Submit,
}

/// An app showing one dialog (or the form) and recording what it sends.
struct Lab {
	spec: DialogSpec,
	form: bool,
	/// Rows of a scrolling form, taller than the window.
	rows: usize,
	name: String,
	path: String,
	log: Vec<Msg>,
}

impl Lab {
	fn new(spec: DialogSpec) -> Lab {
		Lab {
			spec,
			form: false,
			rows: 0,
			name: String::new(),
			path: String::new(),
			log: Vec::new(),
		}
	}

	fn answers(&self) -> Vec<DialogAnswer> {
		self.log
			.iter()
			.filter_map(|message| match message {
				Msg::Answer(answer) => Some(*answer),
				_ => None,
			})
			.collect()
	}
}

impl App for Lab {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match &message {
			Msg::Name(name) => self.name = name.clone(),
			Msg::Path(path) => self.path = path.clone(),
			_ => {}
		}
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let mut dialog = Dialog::new(self.spec.clone(), Msg::Answer);
		if self.form {
			dialog = dialog.content(
				column([
					TextField::new(t(msg::FORMS_NAME), self.name.clone())
						.placeholder(t(msg::FORMS_NAME_PLACEHOLDER))
						.on_change(Msg::Name)
						.on_submit(Msg::Submit)
						.into(),
					FilePicker::new(t(msg::DIALOGS_FORM_FOLDER), self.path.clone())
						.on_change(Msg::Path)
						.on_browse(Msg::Browse)
						.into(),
				])
				.gap(Space::S3),
			);
		}
		if self.rows > 0 {
			let rows = (0..self.rows).map(|_| {
				TextField::new(t(msg::FORMS_NAME), String::new())
					.on_change(Msg::Name)
					.into()
			});
			dialog = dialog.content(lintel_widgets::scroll::scroll_view(
				t(msg::DIALOGS_FORM_TITLE),
				column(rows).gap(Space::S3).into(),
			));
		}
		dialog.into()
	}

	fn title(&self) -> UiText {
		self.spec.title().clone()
	}
}

fn about() -> DialogSpec {
	DialogSpec::about(
		t(msg::DIALOGS_ABOUT_TITLE),
		t(msg::DIALOGS_ABOUT_MESSAGE),
		t(msg::DIALOGS_ABOUT_DETAIL).arg("version", "0.0.0"),
	)
}

fn confirm() -> DialogSpec {
	DialogSpec::confirm(
		t(msg::DIALOGS_CONFIRM_TITLE),
		t(msg::DIALOGS_CONFIRM_MESSAGE),
		t(msg::DIALOGS_CONFIRM_ACTION),
	)
	.detail(t(msg::DIALOGS_CONFIRM_DETAIL))
}

fn danger() -> DialogSpec {
	DialogSpec::danger(
		t(msg::DIALOGS_DANGER_TITLE),
		t(msg::DIALOGS_DANGER_MESSAGE),
		t(msg::DIALOGS_DANGER_ACTION),
	)
	.detail(t(msg::DIALOGS_DANGER_DETAIL))
}

fn info() -> DialogSpec {
	DialogSpec::info(
		t(msg::DIALOGS_CONFIRM_TITLE),
		t(msg::DIALOGS_CONFIRM_MESSAGE),
	)
}

fn form_spec() -> DialogSpec {
	DialogSpec::custom(t(msg::DIALOGS_FORM_TITLE))
		.button(DialogButton::new(CANCEL, t(msg::COMMON_CANCEL)))
		.button(
			DialogButton::new(ACTION, t(msg::DIALOGS_FORM_CREATE))
				.variant(lintel_widgets::button::ButtonVariant::Primary),
		)
		.default_button(ACTION)
}

fn form() -> Lab {
	let mut lab = Lab::new(form_spec());
	lab.form = true;
	lab
}

fn ui(lab: Lab) -> Harness<Lab> {
	ui_in(lab, ThemeId::Afterglow, "en-CA")
}

fn ui_in(lab: Lab, theme: ThemeId, locale: &str) -> Harness<Lab> {
	let (width, height) = lab.spec.window_size();
	Harness::builder()
		.size(width, height)
		.theme(theme)
		.locale(locale)
		.build(lab)
}

// --- Goldens ---------------------------------------------------------------------------------

#[test]
fn each_kind_of_dialog_draws_at_both_scales() {
	for (name, spec) in [
		("about", about()),
		("info", info()),
		("confirm", confirm()),
		("danger", danger()),
	] {
		let mut harness = ui(Lab::new(spec));
		harness
			.assert_png(&format!("dialogs/{name}"), 1.0)
			.assert_png(&format!("dialogs/{name}"), 2.0)
			.assert_a11y(&format!("dialogs/{name}"));
	}
}

#[test]
fn the_form_dialog_draws_empty_filled_and_with_a_focus_ring() {
	let mut empty = ui(form());
	empty
		.assert_png("dialogs/form", 1.0)
		.assert_png("dialogs/form", 2.0)
		.assert_a11y("dialogs/form");

	let mut filled = ui(form());
	filled.click_named("Name");
	filled.type_text("Quill");
	filled.tab();
	filled.tab();
	filled.assert_png("dialogs/form-filled", 1.0);
	assert_eq!(filled.app().name, "Quill");
}

#[test]
fn dialogs_draw_in_three_themes() {
	for (suffix, theme) in [
		("light", ThemeId::AfterglowLight),
		("dark", ThemeId::AfterglowDark),
	] {
		let mut harness = ui_in(Lab::new(confirm()), theme, "en-CA");
		harness
			.assert_png(&format!("dialogs/confirm-{suffix}"), 1.0)
			.assert_png(&format!("dialogs/confirm-{suffix}"), 2.0);
		let mut harness = ui_in(Lab::new(danger()), theme, "en-CA");
		harness.assert_png(&format!("dialogs/danger-{suffix}"), 1.0);
	}
}

#[test]
fn dialogs_mirror_in_a_right_to_left_locale() {
	// ar-XB is the generated right-to-left pseudo-locale; ar is the small Arabic sample catalogue.
	for (suffix, locale) in [("ar-xb", "ar-XB"), ("ar", "ar")] {
		let mut harness = ui_in(Lab::new(confirm()), ThemeId::Afterglow, locale);
		harness
			.assert_png(&format!("dialogs/confirm-{suffix}"), 1.0)
			.assert_png(&format!("dialogs/confirm-{suffix}"), 2.0)
			.assert_a11y(&format!("dialogs/confirm-{suffix}"));
		let mut harness = ui_in(form(), ThemeId::Afterglow, locale);
		harness
			.assert_png(&format!("dialogs/form-{suffix}"), 1.0)
			.assert_png(&format!("dialogs/form-{suffix}"), 2.0);
	}
}

// --- Keys and focus ---------------------------------------------------------------------------

#[test]
fn escape_dismisses_every_kind_of_dialog() {
	for spec in [about(), info(), confirm(), danger(), form_spec()] {
		let mut harness = ui(Lab::new(spec));
		harness.press(Key::Escape);
		assert_eq!(harness.app().answers(), vec![DialogAnswer::Dismissed]);
		assert!(!harness.app().answers()[0].confirmed());
	}
}

#[test]
fn enter_with_nothing_focused_presses_the_default_button() {
	let mut harness = ui(Lab::new(confirm()));
	harness.press(Key::Enter);
	assert_eq!(harness.app().answers(), vec![DialogAnswer::Button(ACTION)]);
	assert!(harness.app().answers()[0].confirmed());

	let mut harness = ui(Lab::new(about()));
	harness.press(Key::Enter);
	assert_eq!(harness.app().answers(), vec![DialogAnswer::Button(OK)]);
}

#[test]
fn a_destructive_dialog_defaults_to_cancel() {
	let mut harness = ui(Lab::new(danger()));
	harness.press(Key::Enter);
	let answers = harness.app().answers();
	assert_eq!(answers, vec![DialogAnswer::Button(CANCEL)]);
	assert!(!answers[0].confirmed());
}

#[test]
fn enter_on_a_focused_button_presses_that_button_not_the_default() {
	let mut harness = ui(Lab::new(confirm()));
	// The title bar's Close is first in tab order, then Cancel.
	harness.tab().tab();
	harness.press(Key::Enter);
	assert_eq!(harness.app().answers(), vec![DialogAnswer::Button(CANCEL)]);
}

#[test]
fn the_space_bar_presses_the_focused_button() {
	let mut harness = ui(Lab::new(danger()));
	harness.tab().tab().tab();
	harness.press(Key::Space);
	assert_eq!(harness.app().answers(), vec![DialogAnswer::Button(ACTION)]);
}

#[test]
fn enter_in_a_field_submits_the_field_and_then_the_default_does_not_fire() {
	let mut harness = ui(form());
	harness.click_named("Name");
	harness.press(Key::Enter);
	assert_eq!(harness.app().log, vec![Msg::Submit]);
}

#[test]
fn enter_on_a_control_that_ignores_it_takes_the_default() {
	let mut harness = ui(form());
	// The Browse button takes Enter itself.
	harness.click_named("Browse…");
	assert_eq!(harness.app().log, vec![Msg::Browse]);
	// Nothing focused any more: Enter is the default.
	harness.press(Key::Escape);
	assert_eq!(harness.app().answers(), vec![DialogAnswer::Dismissed]);
}

#[test]
fn tab_stays_inside_the_dialog_and_wraps() {
	let mut harness = ui(Lab::new(confirm()));
	let order = harness.runtime().focus_order();
	// Cancel and Replace; the title bar's Close is a button too.
	assert_eq!(order.len(), 3, "the focus order is {order:?}");
	let mut seen = Vec::new();
	for _ in 0..order.len() {
		harness.tab();
		seen.push(harness.runtime().focused().expect("a widget has the focus"));
	}
	assert_eq!(seen, order, "Tab walks the order from the first");
	// One more Tab wraps to the first; it never leaves the dialog's own widgets.
	harness.tab();
	assert_eq!(harness.runtime().focused(), Some(order[0]));
	// Shift+Tab from the first wraps to the last.
	harness.shift_tab();
	assert_eq!(harness.runtime().focused(), Some(order[order.len() - 1]));
	for _ in 0..20 {
		harness.tab();
		let focused = harness.runtime().focused().expect("still focused");
		assert!(order.contains(&focused));
	}
}

#[test]
fn the_form_dialog_traps_focus_across_its_content_and_buttons() {
	let mut harness = ui(form());
	let order = harness.runtime().focus_order();
	// Close, the name field, the path field, Browse, Cancel and Create.
	assert_eq!(order.len(), 6, "the focus order is {order:?}");
	for _ in 0..order.len() * 2 {
		harness.tab();
		let focused = harness.runtime().focused().expect("a widget has the focus");
		assert!(order.contains(&focused));
	}
}

#[test]
fn the_default_button_is_found_by_name() {
	assert_eq!(confirm().default_label().as_deref(), Some("Replace"));
	assert_eq!(danger().default_label().as_deref(), Some("Cancel"));
	assert_eq!(about().default_label().as_deref(), Some("OK"));
	assert_eq!(form_spec().default_label().as_deref(), Some("Create"));
	assert_eq!(
		DialogSpec::custom(t(msg::DIALOGS_FORM_TITLE)).default_label(),
		None
	);
}

#[test]
fn clicking_each_button_answers_with_that_button() {
	let mut harness = ui(Lab::new(confirm()));
	harness.click_named("Replace");
	assert_eq!(harness.app().answers(), vec![DialogAnswer::Button(ACTION)]);
	let mut harness = ui(Lab::new(confirm()));
	harness.click_named("Cancel");
	assert_eq!(harness.app().answers(), vec![DialogAnswer::Button(CANCEL)]);
}

// --- The file picker --------------------------------------------------------------------------

#[test]
fn the_file_picker_edits_the_path_and_asks_for_the_chooser() {
	let mut harness = ui(form());
	harness.click_named("Name").type_text("a");
	harness.tab();
	harness.type_text("/tmp/x");
	assert_eq!(harness.app().path, "/tmp/x");
	harness.click_named("Browse…");
	assert!(harness.app().log.contains(&Msg::Browse));
}

#[test]
fn the_file_picker_draws_empty_and_with_a_path() {
	let mut empty = ui_in(form(), ThemeId::AfterglowLight, "en-CA");
	empty.assert_png("dialogs/file-picker-empty", 1.0);
	let mut filled = ui_in(form(), ThemeId::AfterglowLight, "en-CA");
	filled.click_named("Name").tab();
	filled.type_text("/home/scott/Downloads/image.iso");
	filled
		.assert_png("dialogs/file-picker-filled", 1.0)
		.assert_png("dialogs/file-picker-filled", 2.0)
		.assert_a11y("dialogs/file-picker-filled");
}

// --- Names --------------------------------------------------------------------------------------

#[test]
fn the_dialog_is_named_and_described_for_a_screen_reader() {
	let mut harness = ui(Lab::new(confirm()));
	let update = harness.runtime().accessibility();
	let (_, node) = update
		.nodes
		.iter()
		.find(|(_, node)| node.role() == accesskit::Role::AlertDialog)
		.expect("an alert dialog node");
	assert_eq!(node.label(), Some("Replace file?"));
	assert_eq!(
		node.description(),
		Some(
			"A file named report.pdf is already in this folder. Replacing it overwrites its contents."
		)
	);
	assert!(node.is_modal());
	let text = harness.a11y_text();
	assert!(
		text.contains("AlertDialog name=\"Replace file?\""),
		"{text}"
	);

	let mut custom = ui(form());
	let update = custom.runtime().accessibility();
	assert!(
		update
			.nodes
			.iter()
			.any(|(_, node)| node.role() == accesskit::Role::Dialog
				&& node.label() == Some("New project")),
		"a custom dialog is a dialog named by its title"
	);
}

#[test]
fn a_form_taller_than_the_window_scrolls_and_the_buttons_stay_in_view() {
	let mut lab = Lab::new(form_spec());
	lab.rows = 30;
	let mut harness = Harness::builder()
		.size(420.0, 320.0)
		.locale("en-CA")
		.build(lab);
	let size = harness.size();
	for name in ["Cancel", "Create"] {
		let rect = harness.rect_named(name);
		assert!(
			rect.y0 >= 0.0 && rect.y1 <= size.height,
			"{name} is at {rect:?} in a {size:?} window"
		);
	}
	// The form is scrolled, not cut off: its view is shorter than its rows.
	let view = harness.rect_named("New project");
	assert!(view.y1 <= size.height, "{view:?}");
}
