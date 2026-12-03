// Tests of assertive announcements: alert live regions apart from the polite pair.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tests of assertive announcements: an alert becomes the text of an assertive live region that is
//! separate from the polite pair, so an error is never queued behind what is being read.

mod common;

use accesskit::{Live, Role};
use common::runtime;
use lintel_core::a11y;
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::column;
use lintel_core::runtime::Runtime;
use lintel_core::task::{Command, Politeness, Task};
use lintel_core::testing::FakeMeasure;
use lintel_i18n::{UiText, msg, t};
use lintel_tokens::{Theme, ThemeId};

#[test]
fn nothing_is_assertive_before_an_alert() {
	let mut app = runtime(|_| column([]));
	app.announce("polite only");
	let update = app.accessibility();
	assert!(a11y::assertive_text(&update).is_empty());
	assert!(
		update
			.nodes
			.iter()
			.all(|(_, node)| node.live() != Some(Live::Assertive))
	);
}

#[test]
fn an_alert_is_an_assertive_alert_region_apart_from_the_polite_ones() {
	let mut app = runtime(|_| column([]));
	app.announce("Saved");
	app.announce_with("The build failed", Politeness::Assertive);
	let update = app.accessibility();
	assert_eq!(a11y::live_text(&update), vec!["Saved".to_string()]);
	assert_eq!(
		a11y::assertive_text(&update),
		vec!["The build failed".to_string()]
	);
	let alerts: Vec<_> = update
		.nodes
		.iter()
		.filter(|(id, _)| a11y::ALERT_NODES.contains(id))
		.collect();
	assert_eq!(alerts.len(), 2, "both alert nodes are present");
	assert!(alerts.iter().all(|(_, node)| node.role() == Role::Alert));
}

#[test]
fn the_same_alert_twice_moves_the_text_to_the_other_node() {
	let mut app = runtime(|_| column([]));
	let carrier = |app: &mut lintel_core::runtime::Runtime<_>| {
		app.accessibility()
			.nodes
			.iter()
			.find(|(_, node)| node.live() == Some(Live::Assertive) && node.label().is_some())
			.map(|(id, _)| *id)
			.expect("an alert carries the text")
	};
	app.announce_with("Disk full", Politeness::Assertive);
	let first = carrier(&mut app);
	app.announce_with("Disk full", Politeness::Assertive);
	assert_ne!(first, carrier(&mut app));
}

struct Alarm;

impl App for Alarm {
	type Msg = ();

	fn update(&mut self, _: ()) -> Task<()> {
		Task::command(Command::alert(UiText::data("Out of memory"))) // check-i18n: allow
	}

	fn view(&self) -> Element<()> {
		column([])
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

#[test]
fn a_command_makes_an_alert_and_the_shell_never_sees_it() {
	let theme = Theme::load(ThemeId::Afterglow).expect("the default theme loads");
	let mut app = Runtime::new(Alarm, theme, FakeMeasure);
	app.dispatch(());
	assert!(app.outcome().access, "the tree changed");
	assert!(app.take_commands().is_empty());
	assert_eq!(
		a11y::assertive_text(&app.accessibility()),
		vec!["Out of memory".to_string()]
	);
	assert_eq!(
		Command::announce(UiText::data("x")), // check-i18n: allow
		Command::Announce(UiText::data("x"))  // check-i18n: allow
	);
}
