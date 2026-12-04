// Goldens, keyboard and accessibility tests of the ribbon and the classic toolbar.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The ribbon in each variant and density, in Easy and Expert, with a contextual tab, a toggle,
//! a menu item and a disabled one, in three themes and mirrored; the classic toolbar; the
//! accessibility tree of each; how each is used with the pointer and the keyboard; the tooltips,
//! the fit to a narrow width, the folded ribbon's floating panel and the end slot. Goldens are in
//! `tests/golden/ribbon/`.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::Key;
use lintel_core::layout::{Align, column};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use lintel_widgets::button::Button;
use lintel_widgets::label::Label;
use lintel_widgets::ribbon::{
	Flyout, ItemSize, Ribbon, RibbonDensity, RibbonEvent, RibbonGroup, RibbonIcon, RibbonItem,
	RibbonMode, RibbonModel, RibbonState, RibbonTab, RibbonVariant, classic_toolbar,
};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Ribbon(RibbonEvent),
}

struct Demo {
	state: RibbonState,
	bold: bool,
	classic: bool,
	/// Whether the ribbon is told the window's width, as an app that fits it does.
	fit: bool,
	/// Whether the ribbon has something at the end of its tab row, before the switch.
	chip: bool,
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
					RibbonItem::new("open", data("Open"), RibbonIcon::Open)
						.menu()
						.describe(data("Open a document from disk.")) // check-i18n: allow
						.shortcut(data("Ctrl+O")), // check-i18n: allow
					RibbonItem::new("save", data("Save"), RibbonIcon::Save)
						.enabled(false)
						.describe(data("Save the document.")) // check-i18n: allow
						.reason(data("There is nothing to save yet.")), // check-i18n: allow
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
			fit: false,
			chip: false,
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

	fn width_changed(&mut self, width: f32) -> bool {
		if self.fit {
			self.state.width = Some(width);
		}
		self.fit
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
			let ribbon = Ribbon::new(model(self.bold), &self.state, Msg::Ribbon);
			if self.chip {
				ribbon
					.end_slot(Button::new(data("Update ready"))) // check-i18n: allow
					.into()
			} else {
				ribbon.into()
			}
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
			RibbonEvent::File { x: 8, y: 30 },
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
	assert_eq!(
		ui.app().log.last(),
		Some(&RibbonEvent::File { x: 8, y: 30 })
	);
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
	ui.tab(); // the fold chevron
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

// --- Measurements -----------------------------------------------------------------------------

#[test]
fn the_tab_row_the_pills_and_the_file_button_have_folios_sizes() {
	let mut ui = plain(Demo::new());
	let file = ui.rect_named("File");
	assert_eq!(file.height(), 24.0, "the File button is 24 px tall");
	let home = ui.rect_named("Home");
	assert_eq!(home.height(), 26.0, "a tab is a 26 px pill");
	let track = ui.rect_named("How do you like to work?");
	assert_eq!(
		track.height(),
		26.0,
		"the switch track is 22 px options and 2 px padding"
	);
	let easy = ui.rect_named("Easy");
	assert_eq!(easy.height(), 22.0);
	let new = ui.rect_named("New");
	assert_eq!(new.height(), 58.0, "a large button is 58 px tall");
	let undo = ui.rect_named("Undo");
	assert_eq!(undo.height(), 26.0, "a small button is 26 px tall");
	let compact = {
		let mut ui = plain(with(|state| state.density = RibbonDensity::Compact));
		(ui.rect_named("Home"), ui.rect_named("New"))
	};
	assert_eq!(compact.1.height(), 48.0, "and 48 px when compact");
	assert!(
		compact.0.y0 < home.y0 + 2.0,
		"the compact tab row is 4 px shorter"
	);
}

#[test]
fn the_tab_strip_draws_nothing_of_its_own_so_the_ribbon_has_one_hairline() {
	// The strip's pills sit on the ribbon's ground; the only rule is the one the ribbon draws
	// along its foot, which the picture shows.
	let mut ui = plain(Demo::new());
	ui.assert_png("ribbon/rows", 1.0);
}

// --- Tooltips ---------------------------------------------------------------------------------

#[test]
fn a_tooltip_shows_after_450_ms_and_a_warm_one_after_60() {
	let mut ui = plain(Demo::new());
	ui.hover_named("Open");
	let waiting = ui.describe().len();
	ui.advance(300);
	assert_eq!(
		ui.describe().len(),
		waiting,
		"nothing shows before the delay"
	);
	ui.advance(200);
	assert!(
		ui.describe().len() > waiting,
		"the tooltip shows after 450 ms"
	);
	ui.assert_png("ribbon/tooltip", 1.0);
	// Moving to the next button, within 400 ms of leaving one that showed, takes 60 ms.
	ui.hover_named("Undo");
	let waiting = ui.describe().len();
	ui.advance(100);
	assert!(
		ui.describe().len() > waiting,
		"a warm tooltip shows after 60 ms"
	);
	ui.leave();
	ui.advance(10);
	let resting = plain(Demo::new()).describe().len();
	assert_eq!(ui.describe().len(), resting, "leaving closes it");
}

#[test]
fn a_disabled_item_still_says_why() {
	let mut ui = plain(Demo::new());
	ui.hover_named("Save");
	ui.advance(500);
	ui.assert_png("ribbon/tooltip-reason", 1.0);
}

#[test]
fn a_press_closes_a_tooltip() {
	let mut ui = plain(Demo::new());
	ui.hover_named("Open");
	let waiting = ui.describe().len();
	ui.advance(500);
	assert!(ui.describe().len() > waiting);
	ui.click_named("Open");
	ui.advance(10);
	assert!(
		ui.describe().len() <= waiting + 20,
		"a press closes it (the menu button's own pressed fill is all that is left)"
	);
}

// --- Fit to the width -------------------------------------------------------------------------

fn fitted(width: f64) -> Harness<Demo> {
	let mut app = Demo::new();
	app.fit = true;
	let mut ui = Harness::builder().size(width, 190.0).build(app);
	ui.describe();
	ui
}

#[test]
fn a_wide_window_shows_every_group_in_full() {
	let mut ui = fitted(620.0);
	assert_eq!(ui.app().state.width, Some(620.0));
	let new = ui.rect_named("New");
	assert_eq!(new.height(), 58.0);
	assert!(!ui.names().iter().any(|name| name == "More"));
}

#[test]
fn a_narrower_window_drops_the_labels_of_small_buttons_first() {
	let mut ui = fitted(250.0);
	let undo = ui.rect_named("Undo");
	assert!(undo.width() <= 30.0, "Undo is an icon button now: {undo:?}");
	assert!(!ui.names().iter().any(|name| name == "More"));
	ui.assert_png("ribbon/fit-icons", 1.0);
}

#[test]
fn a_narrow_window_folds_groups_and_moves_the_last_under_more() {
	let mut ui = fitted(220.0);
	let names = ui.names();
	assert!(
		names.iter().any(|name| name == "Edit"),
		"Edit folds into a button: {names:?}"
	);
	ui.assert_png("ribbon/fit-folded", 1.0);
	// A folded group drops its contents under its button.
	ui.click_named("Edit");
	assert_eq!(ui.app().state.open, Some(Flyout::Group(1)));
	ui.assert_png("ribbon/fit-folded-open", 1.0);
	ui.click_named("Undo");
	assert_eq!(ui.app().log.last(), Some(&RibbonEvent::Command("undo")));
	assert_eq!(
		ui.app().state.open,
		None,
		"using an item closes the drop-down"
	);
	// Escape closes a drop-down.
	ui.click_named("Edit");
	ui.press(Key::Escape);
	assert_eq!(ui.app().state.open, None);
}

#[test]
fn what_cannot_fold_further_moves_under_more_and_more_opens_it() {
	let mut ui = fitted(150.0);
	assert!(ui.names().iter().any(|name| name == "More"));
	ui.assert_png("ribbon/fit-more", 1.0);
	ui.click_named("More");
	assert_eq!(ui.app().state.open, Some(Flyout::More));
	ui.assert_png("ribbon/fit-more-open", 1.0);
}

#[test]
fn the_ribbon_fits_again_when_the_window_widens() {
	let mut ui = fitted(220.0);
	assert!(ui.names().iter().any(|name| name == "Edit"));
	ui.resize(620.0, 190.0);
	assert!(
		ui.names().iter().any(|name| name == "Undo"),
		"the Edit group is whole again"
	);
	assert!(ui.rect_named("New").height() == 58.0);
}

// --- The folded ribbon ------------------------------------------------------------------------

#[test]
fn the_chevron_folds_the_ribbon_and_opens_it_again() {
	let mut ui = plain(Demo::new());
	let before = ui.rect_named("Home").y1;
	ui.click_named("Fold the ribbon to its tabs");
	assert_eq!(ui.app().state.variant, RibbonVariant::Collapsed);
	assert!(!ui.names().iter().any(|name| name == "New"), "no panel");
	ui.assert_png("ribbon/folded", 1.0);
	assert_eq!(ui.rect_named("Home").y1, before);
	ui.click_named("Open the ribbon");
	assert_eq!(ui.app().state.variant, RibbonVariant::Full);
	assert!(ui.names().iter().any(|name| name == "New"));
}

#[test]
fn a_folded_ribbons_panel_floats_over_the_page_and_pin_keeps_it_open() {
	let mut ui = plain(with(|state| state.variant = RibbonVariant::Collapsed));
	let strip = ui.rect_named("Ribbon tabs");
	ui.click_named("Home");
	assert!(ui.app().state.dropped);
	assert!(
		ui.names().iter().any(|name| name == "New"),
		"the panel is there"
	);
	assert_eq!(
		ui.rect_named("Ribbon tabs"),
		strip,
		"the tab row did not move"
	);
	ui.assert_png("ribbon/floating-panel", 1.0);
	ui.press(Key::Escape);
	assert!(!ui.app().state.dropped, "Escape lifts it");
	ui.click_named("Home");
	ui.click_named("Pin");
	assert_eq!(ui.app().state.variant, RibbonVariant::Full);
	assert!(!ui.app().state.dropped);
}

#[test]
fn using_an_item_on_the_floating_panel_closes_it() {
	let mut ui = plain(with(|state| state.variant = RibbonVariant::Collapsed));
	ui.click_named("Home");
	ui.click_named("New");
	assert!(!ui.app().state.dropped);
	assert_eq!(ui.app().log.last(), Some(&RibbonEvent::Command("new")));
}

// --- The rest ---------------------------------------------------------------------------------

#[test]
fn something_in_the_end_slot_sits_before_the_switch() {
	let mut app = Demo::new();
	app.chip = true;
	let mut ui = plain(app);
	let chip = ui.rect_named("Update ready");
	let easy = ui.rect_named("How do you like to work?");
	assert!(chip.x1 <= easy.x0, "{chip:?} then {easy:?}");
	ui.assert_png("ribbon/end-slot", 1.0);
}

#[test]
fn icons_only_drops_every_label_and_keeps_every_name() {
	let mut ui = plain(with(|state| state.icons_only = true));
	let new = ui.rect_named("New");
	assert!(new.width() <= 40.0, "{new:?}");
	assert!(
		ui.rect_named("Open").width() <= 40.0,
		"a menu caret needs 10 px"
	);
	ui.assert_png("ribbon/icons-only", 1.0);
}

#[test]
fn the_panel_is_a_tab_panel_holding_a_toolbar_and_groups_are_named() {
	let mut ui = plain(Demo::new());
	let tree = ui.a11y_text();
	for expected in ["tabpanel", "toolbar", "group", "tablist", "radiogroup"] {
		assert!(
			tree.to_lowercase().replace(' ', "").contains(expected),
			"{expected} is in the tree: {tree}"
		);
	}
	for group in ["Document", "Edit"] {
		assert!(ui.names().iter().any(|name| name == group), "{group}");
	}
}
