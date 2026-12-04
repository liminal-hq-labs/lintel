// Goldens, keyboard and accessibility tests of the ribbon and the classic toolbar.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The ribbon in each variant and density, in Easy and Expert, with a contextual tab, a toggle,
//! a menu item and a disabled one, in three themes and mirrored; the classic toolbar; the
//! accessibility tree of each; and how each is used with the pointer and the keyboard. Goldens
//! are in `tests/golden/ribbon/`.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::Key;
use lintel_core::layout::{Align, column};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use lintel_widgets::label::Label;
use lintel_widgets::ribbon::{
	ItemSize, Ribbon, RibbonDensity, RibbonEvent, RibbonGroup, RibbonIcon, RibbonItem, RibbonMode,
	RibbonModel, RibbonState, RibbonTab, RibbonVariant, classic_toolbar,
};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Ribbon(RibbonEvent),
}

struct Demo {
	state: RibbonState,
	bold: bool,
	classic: bool,
	log: Vec<RibbonEvent>,
}

fn data(text: &'static str) -> UiText {
	UiText::data(text) // check-i18n: allow
}

fn model(bold: bool) -> RibbonModel {
	let home = RibbonTab::new(
		"home",
		data("Home"), // check-i18n: allow
		[
			RibbonGroup::new(
				data("Document"), // check-i18n: allow
				[
					RibbonItem::new("new", data("New"), RibbonIcon::Page), // check-i18n: allow
					RibbonItem::new("open", data("Open"), RibbonIcon::Open).menu(), // check-i18n: allow
					RibbonItem::new("save", data("Save"), RibbonIcon::Save).enabled(false), // check-i18n: allow
				],
			),
			RibbonGroup::new(
				data("Edit"), // check-i18n: allow
				[
					RibbonItem::new("undo", data("Undo"), RibbonIcon::Undo).small(), // check-i18n: allow
					RibbonItem::new("redo", data("Redo"), RibbonIcon::Redo).small(), // check-i18n: allow
					RibbonItem::new("bold", data("Bold"), RibbonIcon::Letter) // check-i18n: allow
						.small()
						.toggle(bold),
				],
			),
			RibbonGroup::new(
				data("Advanced"), // check-i18n: allow
				[RibbonItem::new(
					"chip",
					data("Renderer"),
					RibbonIcon::Renderer,
				)], // check-i18n: allow
			)
			.expert(),
		],
	);
	let view = RibbonTab::new(
		"view",
		data("View"), // check-i18n: allow
		[RibbonGroup::new(
			data("Show"), // check-i18n: allow
			[
				RibbonItem::new("bar", data("Menu bar"), RibbonIcon::MenuBar).toggle(true), // check-i18n: allow
				RibbonItem::new("title", data("Title bar"), RibbonIcon::TitleBar).toggle(true), // check-i18n: allow
			],
		)],
	);
	let picture = RibbonTab::new(
		"picture",
		data("Picture"), // check-i18n: allow
		[RibbonGroup::new(
			data("Adjust"),                                                // check-i18n: allow
			[RibbonItem::new("scale", data("Resize"), RibbonIcon::Scale)], // check-i18n: allow
		)],
	)
	.contextual();
	RibbonModel {
		tabs: vec![home, view, picture],
	}
}

impl Demo {
	fn new() -> Demo {
		Demo {
			state: RibbonState::default(),
			bold: false,
			classic: false,
			log: Vec::new(),
		}
	}
}

impl App for Demo {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		let Msg::Ribbon(event) = message;
		self.state.apply(&event);
		if event == RibbonEvent::Command("bold") {
			self.bold = !self.bold;
		}
		self.log.push(event);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let bar: Element<Msg> = if self.classic {
			let items = model(self.bold);
			let groups: Vec<Vec<RibbonItem>> = items
				.tabs
				.iter()
				.take(1)
				.flat_map(|tab| tab.groups.iter().take(2))
				.map(|group| {
					group
						.items
						.iter()
						.cloned()
						.map(|mut item| {
							item.size = ItemSize::Large;
							item
						})
						.collect()
				})
				.collect();
			classic_toolbar(&groups, Msg::Ribbon)
		} else {
			Ribbon::new(model(self.bold), &self.state, Msg::Ribbon).into()
		};
		column([bar, Label::new(t(msg::FORMS_CARD_BODY)).into()]).align(Align::Stretch)
	}

	fn title(&self) -> UiText {
		t(msg::FORMS_TITLE)
	}
}

fn shown(app: Demo, theme: ThemeId, locale: &str) -> Harness<Demo> {
	let mut ui = Harness::builder()
		.size(620.0, 190.0)
		.theme(theme)
		.locale(locale)
		.build(app);
	ui.describe();
	ui
}

fn plain(app: Demo) -> Harness<Demo> {
	shown(app, ThemeId::Afterglow, "en-CA")
}

fn with(edit: impl FnOnce(&mut RibbonState)) -> Demo {
	let mut app = Demo::new();
	edit(&mut app.state);
	app
}

// --- Goldens ----------------------------------------------------------------------------------

#[test]
fn the_full_ribbon_comfortable_and_compact_in_three_themes() {
	for (theme, name) in [
		(ThemeId::Afterglow, "afterglow"),
		(ThemeId::AfterglowLight, "light"),
		(ThemeId::AfterglowClassic, "classic"),
	] {
		let mut ui = shown(Demo::new(), theme, "en-CA");
		ui.assert_png(&format!("ribbon/full-{name}"), 1.0);
	}
	let mut ui = plain(with(|state| state.density = RibbonDensity::Compact));
	ui.assert_png("ribbon/full-compact", 1.0);
	let mut ui = plain(Demo::new());
	ui.assert_png("ribbon/full-afterglow", 2.0)
		.assert_a11y("ribbon/full");
}

#[test]
fn easy_hides_the_expert_group_and_expert_shows_it() {
	let mut easy = plain(Demo::new());
	let names = easy.names();
	assert!(!names.iter().any(|name| name == "Renderer"));
	let mut expert = plain(with(|state| state.mode = RibbonMode::Expert));
	assert!(expert.names().iter().any(|name| name == "Renderer"));
	expert.assert_png("ribbon/expert", 1.0);
}

#[test]
fn a_contextual_tab_shows_only_while_listed() {
	let mut without = plain(Demo::new());
	assert!(!without.names().iter().any(|name| name == "Picture"));
	let mut with_it = plain(with(|state| {
		state.contextual = vec!["picture"];
		state.tab = 2;
	}));
	assert!(with_it.names().iter().any(|name| name == "Picture"));
	with_it.assert_png("ribbon/contextual", 1.0);
}

#[test]
fn the_simplified_and_collapsed_variants() {
	let mut simple = plain(with(|state| state.variant = RibbonVariant::Simplified));
	simple.assert_png("ribbon/simplified", 1.0);
	let mut collapsed = plain(with(|state| state.variant = RibbonVariant::Collapsed));
	collapsed.assert_png("ribbon/collapsed", 1.0);
	collapsed.click_named("Home");
	assert!(collapsed.app().state.dropped, "a tab click drops the panel");
	collapsed.assert_png("ribbon/collapsed-dropped", 1.0);
	collapsed.click_named("Home");
	assert!(!collapsed.app().state.dropped, "and the same tab lifts it");
}

#[test]
fn a_toggle_shows_pressed_and_a_hover_and_the_mirrored_ribbon() {
	let mut app = Demo::new();
	app.bold = true;
	let mut ui = plain(app);
	ui.hover_named("Undo");
	ui.assert_png("ribbon/toggle-and-hover", 1.0);
	let mut ui = shown(Demo::new(), ThemeId::Afterglow, "ar-XB");
	ui.assert_png("ribbon/mirrored", 1.0);
}

#[test]
fn the_classic_toolbar_is_one_row_of_icon_buttons() {
	let mut app = Demo::new();
	app.classic = true;
	let mut ui = plain(app);
	ui.assert_png("ribbon/classic", 1.0)
		.assert_a11y("ribbon/classic");
}

// --- Behaviour --------------------------------------------------------------------------------

#[test]
fn a_click_reports_the_item_and_a_toggle_keeps_the_apps_state() {
	let mut ui = plain(Demo::new());
	ui.click_named("New");
	ui.click_named("Bold");
	assert_eq!(
		ui.app().log,
		[RibbonEvent::Command("new"), RibbonEvent::Command("bold")]
	);
	assert!(ui.app().bold, "the app flipped it and the ribbon follows");
}

#[test]
fn a_disabled_item_does_nothing() {
	let mut ui = plain(Demo::new());
	ui.click_named("Save");
	assert!(ui.app().log.is_empty());
}

#[test]
fn the_file_button_the_mode_switch_and_the_tabs_report() {
	let mut ui = plain(Demo::new());
	ui.click_named("File");
	ui.click_named("Expert");
	ui.click_named("View");
	assert_eq!(
		ui.app().log,
		[
			RibbonEvent::File,
			RibbonEvent::Mode(RibbonMode::Expert),
			RibbonEvent::Tab(1)
		]
	);
	assert_eq!(ui.app().state.mode, RibbonMode::Expert);
}

#[test]
fn tab_walks_the_file_button_the_tab_strip_the_switch_and_the_panel_and_enter_presses() {
	let mut ui = plain(Demo::new());
	ui.tab(); // File
	ui.press(Key::Enter);
	assert_eq!(ui.app().log.last(), Some(&RibbonEvent::File));
	ui.tab(); // the tab strip
	ui.press(Key::ArrowRight);
	assert_eq!(ui.app().state.tab, 1, "the arrows move between tabs");
	ui.press(Key::ArrowLeft);
	assert_eq!(ui.app().state.tab, 0);
	ui.press(Key::End);
	assert_eq!(ui.app().state.tab, 1);
	ui.press(Key::Home);
	assert_eq!(ui.app().state.tab, 0);
	ui.tab(); // Easy
	ui.tab(); // Expert
	ui.tab(); // the first panel button: New
	ui.press(Key::Space);
	assert_eq!(ui.app().log.last(), Some(&RibbonEvent::Command("new")));
	ui.tab(); // Open, a menu
	ui.press(Key::Enter);
	assert_eq!(ui.app().log.last(), Some(&RibbonEvent::Command("open")));
	ui.tab(); // Save is disabled, so the next stop is Undo
	ui.press(Key::Enter);
	assert_eq!(ui.app().log.last(), Some(&RibbonEvent::Command("undo")));
}

#[test]
fn every_focusable_ribbon_widget_has_a_name_and_the_roles_are_right() {
	let mut ui = plain(Demo::new());
	let tree = ui.a11y_text();
	for expected in [
		"Ribbon", "Home", "View", "New", "Open", "Bold", "Easy", "Expert", "File",
	] {
		assert!(tree.contains(expected), "{expected} is in the tree: {tree}");
	}
	assert!(
		tree.contains("Toolbar") || tree.contains("toolbar"),
		"{tree}"
	);
}
