// Keyboard walks of focus regions: F6, Shift+F6, a named jump and the landmarks in the tree.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A window with a sidebar, content and a status bar marked as focus regions. F6 and Shift+F6 move
//! between them and wrap, the focus returns to where it was in a region, a region with nothing to
//! focus is skipped, a modal dialog keeps F6 inside it, `Command::FocusRegion` jumps by name, and
//! each region is a landmark in the accessibility tree.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Key, Modifiers};
use lintel_core::layout::{column, row};
use lintel_core::overlay::{Anchor, Overlay};
use lintel_core::region::{Landmark, Region};
use lintel_core::task::{Command, Task};
use lintel_i18n::UiText;
use lintel_test::Harness;
use lintel_widgets::button::Button;
use lintel_widgets::label::Label;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Jump(&'static str),
	Press,
	Open(bool),
}

struct Shell {
	/// Whether the content region holds anything focusable.
	content_buttons: bool,
	/// Whether a modal dialog with a region of its own is open.
	dialog: bool,
}

fn text(text: &'static str) -> UiText {
	UiText::data(text) // check-i18n: allow
}

fn button(label: &'static str) -> Element<Msg> {
	Button::new(text(label)).on_press(Msg::Press).into()
}

impl App for Shell {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::Jump(name) => return Task::command(Command::focus_region(name)),
			Msg::Open(open) => self.dialog = open,
			Msg::Press => {}
		}
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let sidebar = column([button("Inbox"), button("Sent")])
			.region(Region::new("sidebar", text("Folders")).landmark(Landmark::Navigation));
		let mut inside = vec![Label::new(text("Nothing to press")).into()];
		if self.content_buttons {
			inside = vec![button("Reply"), button("Forward")];
		}
		let content =
			column(inside).region(Region::new("content", text("Message")).landmark(Landmark::Main));
		let status = row([button("Zoom")]).region(Region::new("status", text("Status bar")));
		let mut root = column([row([sidebar, content]), status]);
		if self.dialog {
			let dialog = column([button("OK")])
				.region(Region::new("dialog", text("Confirm")))
				.overlay(Overlay::new(Anchor::Fill).modal(true).take_focus(true));
			root = root.child(dialog);
		}
		root
	}

	fn title(&self) -> UiText {
		text("Regions")
	}
}

fn shell() -> Harness<Shell> {
	let mut ui = Harness::builder().size(480.0, 240.0).build(Shell {
		content_buttons: true,
		dialog: false,
	});
	ui.describe();
	ui
}

/// The name of the focused node, from the accessibility tree.
fn focused(ui: &mut Harness<Shell>) -> String {
	let tree = ui.a11y_text();
	let line = tree
		.lines()
		.find(|line| line.contains(" focused"))
		.unwrap_or("")
		.trim();
	line.split('"').nth(1).unwrap_or("").to_string()
}

fn f6(ui: &mut Harness<Shell>) {
	ui.press(Key::Function(6));
}

fn shift_f6(ui: &mut Harness<Shell>) {
	ui.press_with(
		Key::Function(6),
		Modifiers {
			shift: true,
			..Modifiers::NONE
		},
	);
}

#[test]
fn f6_walks_the_regions_forward_and_wraps() {
	let mut ui = shell();
	f6(&mut ui);
	assert_eq!(focused(&mut ui), "Inbox");
	f6(&mut ui);
	assert_eq!(focused(&mut ui), "Reply");
	f6(&mut ui);
	assert_eq!(focused(&mut ui), "Zoom");
	f6(&mut ui);
	assert_eq!(focused(&mut ui), "Inbox", "wraps to the first region");
}

#[test]
fn shift_f6_walks_backward_and_wraps() {
	let mut ui = shell();
	shift_f6(&mut ui);
	assert_eq!(focused(&mut ui), "Zoom", "from nowhere, the last region");
	shift_f6(&mut ui);
	assert_eq!(focused(&mut ui), "Reply");
	shift_f6(&mut ui);
	assert_eq!(focused(&mut ui), "Inbox");
	shift_f6(&mut ui);
	assert_eq!(focused(&mut ui), "Zoom");
}

#[test]
fn the_focus_returns_to_where_it_was_in_a_region() {
	let mut ui = shell();
	f6(&mut ui);
	ui.tab();
	assert_eq!(focused(&mut ui), "Sent");
	f6(&mut ui);
	assert_eq!(focused(&mut ui), "Reply");
	ui.tab();
	assert_eq!(focused(&mut ui), "Forward");
	shift_f6(&mut ui);
	assert_eq!(focused(&mut ui), "Sent", "back to the sidebar's last place");
	f6(&mut ui);
	assert_eq!(focused(&mut ui), "Forward");
}

#[test]
fn a_region_with_nothing_to_focus_is_skipped() {
	let mut ui = Harness::builder().size(480.0, 240.0).build(Shell {
		content_buttons: false,
		dialog: false,
	});
	ui.describe();
	f6(&mut ui);
	assert_eq!(focused(&mut ui), "Inbox");
	f6(&mut ui);
	assert_eq!(focused(&mut ui), "Zoom");
	f6(&mut ui);
	assert_eq!(focused(&mut ui), "Inbox");
}

#[test]
fn a_modal_dialog_keeps_f6_inside_it() {
	let mut ui = shell();
	f6(&mut ui);
	ui.dispatch(Msg::Open(true));
	assert_eq!(focused(&mut ui), "OK", "the dialog took the focus");
	f6(&mut ui);
	assert_eq!(focused(&mut ui), "OK", "its one region is the only one");
	shift_f6(&mut ui);
	assert_eq!(focused(&mut ui), "OK");
}

#[test]
fn a_command_focuses_a_region_by_name() {
	let mut ui = shell();
	ui.dispatch(Msg::Jump("status"));
	assert_eq!(focused(&mut ui), "Zoom");
	ui.dispatch(Msg::Jump("sidebar"));
	assert_eq!(focused(&mut ui), "Inbox");
	ui.dispatch(Msg::Jump("no such region"));
	assert_eq!(focused(&mut ui), "Inbox", "an unknown name changes nothing");
	assert!(
		ui.take_commands().is_empty(),
		"core takes the command itself; the shell never sees it"
	);
}

#[test]
fn the_regions_are_landmarks_in_the_accessibility_tree() {
	let mut ui = shell();
	let tree = ui.a11y_text();
	for expected in [
		"Navigation name=\"Folders\"",
		"Main name=\"Message\"",
		"Region name=\"Status bar\"",
	] {
		assert!(tree.contains(expected), "{expected} in:\n{tree}");
	}
	ui.assert_a11y("app/regions");
}

// --- No frame around a region (UIK-237) ---------------------------------------------------------

/// A content region of a scroll view that holds `buttons` or only text.
struct Page {
	buttons: bool,
}

impl App for Page {
	type Msg = Msg;

	fn update(&mut self, _msg: Msg) -> Task<Msg> {
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let inside = if self.buttons {
			column([button("Reply"), button("Forward")])
		} else {
			column([Label::new(text("Only words here")).into()])
		};
		column([lintel_widgets::scroll::scroll_view(text("Message"), inside).grow(1.0)])
			.region(Region::new("content", text("Content")).landmark(Landmark::Main))
	}

	fn title(&self) -> UiText {
		text("Page")
	}
}

fn page(buttons: bool) -> Harness<Page> {
	let mut ui = Harness::builder()
		.size(300.0, 160.0)
		.build(Page { buttons });
	ui.describe();
	ui
}

fn ring_strokes(ui: &mut Harness<Page>) -> usize {
	ui.runtime()
		.frame()
		.describe()
		.lines()
		.filter(|line| line.starts_with("stroke rrect"))
		.count()
}

#[test]
fn f6_lands_on_the_control_and_the_scroll_view_is_not_a_tab_stop() {
	let mut ui = page(true);
	ui.press(Key::Function(6));
	assert_eq!(focused_page(&mut ui), "Reply");
	ui.tab();
	assert_eq!(focused_page(&mut ui), "Forward");
	ui.tab();
	assert_eq!(
		focused_page(&mut ui),
		"Reply",
		"Tab wraps past the scroll view, which only stands in when nothing inside takes the focus"
	);
}

#[test]
fn a_region_of_words_draws_no_frame_when_it_takes_the_focus() {
	let mut ui = page(false);
	let before = ring_strokes(&mut ui);
	ui.press(Key::Function(6));
	assert_eq!(
		focused_page(&mut ui),
		"Message",
		"the scroll view takes the focus"
	);
	assert_eq!(
		ring_strokes(&mut ui),
		before,
		"and draws no ring around the region"
	);
}

#[test]
fn a_click_in_empty_space_draws_no_frame() {
	let mut ui = page(true);
	let before = ring_strokes(&mut ui);
	ui.click(150.0, 150.0);
	assert_eq!(ring_strokes(&mut ui), before);
}

fn focused_page(ui: &mut Harness<Page>) -> String {
	let tree = ui.a11y_text();
	let line = tree
		.lines()
		.find(|line| line.contains(" focused"))
		.unwrap_or("")
		.trim();
	line.split('"').nth(1).unwrap_or("").to_string()
}
