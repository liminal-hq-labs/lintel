// Tests of announcements (polite live regions) and of describing the tree again on reconnect.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tests of announcements (polite live regions) and of describing the tree again when a screen
//! reader connects after another one left.

use accesskit::{Live, Role, TreeUpdate};
use lintel_core::a11y;
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::geometry::Size;
use lintel_core::layout::column;
use lintel_core::reference::{Button, ButtonKind};
use lintel_core::runtime::Runtime;
use lintel_core::task::{Command, Task};
use lintel_core::testing::FakeMeasure;
use lintel_i18n::{UiText, msg, t};
use lintel_tokens::{Theme, ThemeId};

#[derive(Clone, Debug)]
enum Say {
	Text(&'static str),
}

struct Announcer;

impl App for Announcer {
	type Msg = Say;

	fn update(&mut self, message: Say) -> Task<Say> {
		let Say::Text(text) = message;
		Task::command(Command::Announce(UiText::data(text)))
	}

	fn view(&self) -> Element<Say> {
		column([Button::new(t(msg::COMMON_OK))
			.kind(ButtonKind::Primary)
			.on_press(Say::Text("pressed"))
			.into()])
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

fn announcer() -> Runtime<Announcer> {
	let theme = Theme::load(ThemeId::Afterglow).expect("the default theme loads");
	let mut runtime = Runtime::new(Announcer, theme, FakeMeasure);
	runtime.set_viewport(Size::new(400.0, 300.0), 1.0);
	runtime
}

fn live_node_with_text(update: &TreeUpdate) -> accesskit::NodeId {
	update
		.nodes
		.iter()
		.find(|(_, node)| {
			node.live() == Some(Live::Polite) && node.label().is_some_and(|text| !text.is_empty())
		})
		.map(|(id, _)| *id)
		.expect("a live node with text")
}

#[test]
fn nothing_is_a_live_region_until_something_is_announced() {
	let mut app = announcer();
	let update = app.accessibility();
	assert!(a11y::live_text(&update).is_empty());
	assert!(
		update.nodes.iter().all(|(_, node)| node.live().is_none()),
		"no live node before the first announcement"
	);
}

#[test]
fn an_announce_command_becomes_a_polite_live_region_and_marks_the_tree_changed() {
	let mut app = announcer();
	let _ = app.accessibility();
	let outcome = app.dispatch(Say::Text("Saved"));
	assert!(outcome.access, "the shell must send a new tree");
	assert!(
		app.take_commands().is_empty(),
		"core takes the announcement itself"
	);
	let update = app.accessibility();
	assert_eq!(a11y::live_text(&update), vec!["Saved".to_string()]);
	let (id, node) = update
		.nodes
		.iter()
		.find(|(id, _)| *id == live_node_with_text(&update))
		.expect("the live node");
	assert!(a11y::LIVE_NODES.contains(id));
	assert_eq!(node.live(), Some(Live::Polite));
	assert_eq!(node.role(), Role::Status);
	let window = update
		.nodes
		.iter()
		.find(|(id, _)| *id == a11y::WINDOW_NODE)
		.expect("the window");
	assert!(window.1.children().contains(id), "a child of the window");
	assert_eq!(
		update.focus,
		a11y::WINDOW_NODE,
		"an announcement moves no focus"
	);
}

#[test]
fn announcing_the_same_text_twice_changes_a_live_node_both_times() {
	let mut app = announcer();
	app.dispatch(Say::Text("Saved"));
	let first = live_node_with_text(&app.accessibility());
	app.dispatch(Say::Text("Saved"));
	let second = live_node_with_text(&app.accessibility());
	assert_ne!(
		first, second,
		"the text moves to the other node, so a reader speaks it again"
	);
	app.dispatch(Say::Text("Saved"));
	assert_eq!(live_node_with_text(&app.accessibility()), first);
}

#[test]
fn live_regions_are_not_focusable_and_need_no_name_check() {
	let mut app = announcer();
	app.dispatch(Say::Text("Saved"));
	assert!(a11y::unnamed_focusable(&app.accessibility()).is_empty());
}

#[test]
fn announcements_reach_the_tree_one_per_update_oldest_first() {
	let mut app = announcer();
	app.dispatch(Say::Text("One"));
	app.dispatch(Say::Text("Two"));
	assert_eq!(
		a11y::live_text(&app.accessibility()),
		vec!["One".to_string()]
	);
	assert!(
		app.outcome().access && app.wants_frame(),
		"the second one is owed, so the shell asks again"
	);
	assert_eq!(
		a11y::live_text(&app.accessibility()),
		vec!["Two".to_string()]
	);
	assert!(!app.outcome().access, "nothing is owed after that");
}

#[test]
fn announcements_nobody_was_listening_for_collapse_to_the_last() {
	let mut app = announcer();
	app.dispatch(Say::Text("One"));
	app.dispatch(Say::Text("Two"));
	app.discard_accessibility();
	assert_eq!(
		a11y::live_text(&app.accessibility()),
		vec!["Two".to_string()]
	);
}

#[test]
fn the_tree_can_be_described_again_when_a_reader_reconnects() {
	let mut app = announcer();
	let first = app.accessibility();
	assert!(first.tree.is_some());
	assert!(app.accessibility().tree.is_none(), "later updates do not");
	app.reset_accessibility();
	assert!(
		app.outcome().access,
		"the shell is told to send the tree again"
	);
	let again = app.accessibility();
	assert!(again.tree.is_some(), "the description is back");
	assert_eq!(
		a11y::dump(&again),
		a11y::dump(&first),
		"and it is the same whole tree"
	);
	assert!(app.accessibility().tree.is_none());
}

#[test]
fn a_reconnect_carries_the_announcement_too() {
	let mut app = announcer();
	let _ = app.accessibility();
	app.dispatch(Say::Text("Saved"));
	let _ = app.accessibility();
	app.reset_accessibility();
	let again = app.accessibility();
	assert!(again.tree.is_some());
	assert_eq!(a11y::live_text(&again), vec!["Saved".to_string()]);
}

#[test]
fn with_no_reader_the_pending_change_is_dropped_and_the_next_connection_gets_the_whole_tree() {
	let mut app = announcer();
	app.dispatch(Say::Text("Saved"));
	assert!(app.outcome().access);
	app.discard_accessibility();
	assert!(!app.outcome().access, "the shell is not asked again");
	let update = app.accessibility();
	assert!(update.tree.is_some(), "the first connection is described");
	assert_eq!(a11y::live_text(&update), vec!["Saved".to_string()]);
}
