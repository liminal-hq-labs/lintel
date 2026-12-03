// Goldens and keyboard tests of lists, trees, tabs, the sidebar and the scroll view.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A list in each of its modes, the tree, the tab strip, the sidebar and the scroll view, driven
//! through the harness: the keyboard (arrows, Home and End, Page Up and Page Down, type-ahead,
//! Shift and Ctrl selection, Tab order), the pointer, 1x and 2x goldens in the Afterglow theme with
//! a light and a dark sample and a mirrored right-to-left one, and accessibility goldens that also
//! list each node's position in its set, its selected or ticked state and its level. Goldens are in
//! `tests/golden/lists/`.

use std::collections::BTreeSet;

use accesskit::{Node, NodeId, Role, TreeUpdate};
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Key, Modifiers};
use lintel_core::layout::{Align, Dim, Padding, Space, column, row};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use lintel_widgets::filter::{filter_field, matches};
use lintel_widgets::label::Label;
use lintel_widgets::list::{ItemId, List, ListItem, SelectMode, Selection};
use lintel_widgets::scroll::scroll_view;
use lintel_widgets::sidebar::{SidebarItem, StepState, sidebar};
use lintel_widgets::tabs::{TabItem, tabs};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Select(Selection),
	Activate(ItemId),
	Toggle(ItemId, bool),
	Filter(String),
	Tab(usize),
	Step(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Which {
	Licences(SelectMode),
	Files,
	Tree,
	Tabs,
	Steps,
	Notes,
	Screen,
}

/// Software licences, by SPDX identifier: real data, so they are not in the catalogue.
const LICENCES: [&str; 19] = [
	"0BSD",
	"AGPL-3.0-only",
	"Apache-2.0",
	"Artistic-2.0",
	"BSD-2-Clause",
	"BSD-3-Clause",
	"BSL-1.0",
	"CC0-1.0",
	"EPL-2.0",
	"GPL-2.0-only",
	"GPL-3.0-only",
	"ISC",
	"LGPL-2.1-only",
	"LGPL-3.0-only",
	"MIT",
	"MPL-2.0",
	"Unicode-3.0",
	"Unlicense",
	"Zlib",
];

const FILES: [lintel_i18n::Msg; 6] = [
	msg::LISTS_DEMO_FILE_README,
	msg::LISTS_DEMO_FILE_LICENCE,
	msg::LISTS_DEMO_FILE_MANUAL,
	msg::LISTS_DEMO_FILE_CHANGELOG,
	msg::LISTS_DEMO_FILE_SOURCES,
	msg::LISTS_DEMO_FILE_FONTS,
];

/// The recipe tree: id, level, label, and whether it opens.
const TREE: [(ItemId, u16, lintel_i18n::Msg, bool); 9] = [
	(0, 0, msg::LISTS_DEMO_RECIPE_BASE, true),
	(1, 1, msg::LISTS_DEMO_RECIPE_KERNEL, false),
	(2, 1, msg::LISTS_DEMO_RECIPE_DRIVERS, false),
	(3, 0, msg::LISTS_DEMO_RECIPE_DESKTOP, true),
	(4, 1, msg::LISTS_DEMO_RECIPE_SHELL, false),
	(5, 1, msg::LISTS_DEMO_RECIPE_THEMES, false),
	(6, 0, msg::LISTS_DEMO_RECIPE_APPS, true),
	(7, 1, msg::LISTS_DEMO_RECIPE_EDITOR, false),
	(8, 1, msg::LISTS_DEMO_RECIPE_BROWSER, false),
];

const STEPS: [lintel_i18n::Msg; 6] = [
	msg::LISTS_DEMO_STEP_RECIPE,
	msg::LISTS_DEMO_STEP_INPUTS,
	msg::LISTS_DEMO_STEP_LOOK,
	msg::LISTS_DEMO_STEP_TRIM,
	msg::LISTS_DEMO_STEP_FILES,
	msg::LISTS_DEMO_STEP_BUILD,
];

struct Lab {
	which: Which,
	count: usize,
	selection: Selection,
	filter: String,
	expanded: BTreeSet<ItemId>,
	tab: usize,
	step: usize,
	log: Vec<Msg>,
}

impl Lab {
	fn new(which: Which) -> Lab {
		Lab {
			which,
			count: 0,
			selection: Selection::new(),
			filter: String::new(),
			expanded: BTreeSet::from([0, 3]),
			tab: 0,
			step: 2,
			log: Vec::new(),
		}
	}

	fn selecting(mut self, selection: Selection) -> Lab {
		self.selection = selection;
		self
	}

	fn rows(mut self, count: usize) -> Lab {
		self.count = count;
		self
	}

	fn licences(&self, mode: SelectMode) -> Element<Msg> {
		let shown: Vec<usize> = (0..LICENCES.len())
			.filter(|index| matches(&self.filter, LICENCES[*index]))
			.collect();
		let list = if self.count > 0 {
			List::virtual_rows(t(msg::LISTS_DEMO_LICENCES), mode, self.count, |index| {
				ListItem::new(
					index as ItemId,
					t(msg::LISTS_DEMO_PACKAGE).arg("number", index),
				)
				.detail(t(msg::LISTS_DEMO_VERSION).arg("number", format!("{}.0", index % 9 + 1)))
			})
		} else {
			List::new(
				t(msg::LISTS_DEMO_LICENCES),
				mode,
				shown.iter().map(|index| {
					ListItem::new(*index as ItemId, UiText::data(LICENCES[*index].to_string()))
						.disabled(*index == 6)
				}),
			)
		};
		let list = list
			.selection(&self.selection)
			.empty_text(t(msg::LISTS_EMPTY))
			.on_change(Msg::Select)
			.on_activate(Msg::Activate);
		column([
			filter_field(&self.filter, Msg::Filter),
			Element::from(list).grow(1.0),
		])
		.gap(Space::S2)
		.grow(1.0)
	}

	fn files(&self) -> Element<Msg> {
		List::new(
			t(msg::LISTS_DEMO_FILES),
			SelectMode::Check,
			FILES
				.iter()
				.enumerate()
				.map(|(index, key)| ListItem::new(index as ItemId, t(*key))),
		)
		.selection(&self.selection)
		.on_change(Msg::Select)
		.into()
	}

	fn tree(&self) -> Element<Msg> {
		let mut hidden_below: Option<u16> = None;
		let mut items = Vec::new();
		for (id, level, key, opens) in TREE {
			if let Some(limit) = hidden_below {
				if level > limit {
					continue;
				}
				hidden_below = None;
			}
			let mut item = ListItem::new(id, t(key)).level(level);
			if opens {
				let open = self.expanded.contains(&id);
				item = item.expandable(open);
				if !open {
					hidden_below = Some(level);
				}
			}
			items.push(item);
		}
		List::tree(t(msg::LISTS_DEMO_RECIPE), items)
			.selection(&self.selection)
			.on_change(Msg::Select)
			.on_toggle(Msg::Toggle)
			.into()
	}

	fn tab_strip(&self) -> Element<Msg> {
		tabs(
			t(msg::LISTS_DEMO_TABS),
			[
				TabItem::new(t(msg::LISTS_DEMO_TAB_OVERVIEW)),
				TabItem::new(t(msg::LISTS_DEMO_TAB_FILES)),
				TabItem::new(t(msg::LISTS_DEMO_TAB_SETTINGS)),
				TabItem::new(t(msg::LISTS_DEMO_TAB_ADVANCED)).disabled(true),
			],
			self.tab,
			Msg::Tab,
		)
	}

	fn steps(&self) -> Element<Msg> {
		let states = [
			StepState::Done,
			StepState::Done,
			StepState::Current,
			StepState::Plain,
			StepState::Blocked,
			StepState::Blocked,
		];
		sidebar(
			t(msg::LISTS_DEMO_STEPS),
			STEPS
				.iter()
				.zip(states)
				.map(|(key, state)| SidebarItem::new(t(*key)).state(state)),
			self.step,
			Msg::Step,
		)
	}

	fn notes(&self) -> Element<Msg> {
		scroll_view(
			t(msg::LISTS_DEMO_NOTES),
			column((1..=24).map(|number| {
				Label::new(t(msg::LISTS_DEMO_PARAGRAPH).arg("number", number)).into()
			}))
			.gap(Space::S2),
		)
		.height(Dim::Px(180.0))
	}

	fn screen(&self) -> Element<Msg> {
		row([
			self.steps().height(Dim::Px(290.0)).align_self(Align::Start),
			column([
				self.tab_strip(),
				Element::from(
					List::new(
						t(msg::LISTS_DEMO_LICENCES),
						SelectMode::Multi,
						LICENCES.iter().enumerate().take(8).map(|(index, name)| {
							ListItem::new(index as ItemId, UiText::data((*name).to_string()))
						}),
					)
					.selection(&self.selection)
					.on_change(Msg::Select),
				)
				.height(Dim::Px(220.0)),
			])
			.gap(Space::S3)
			.grow(1.0),
		])
		.gap(Space::S4)
	}
}

impl App for Lab {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match &message {
			Msg::Select(selection) => self.selection = selection.clone(),
			Msg::Toggle(id, open) => {
				if *open {
					self.expanded.insert(*id);
				} else {
					self.expanded.remove(id);
				}
			}
			Msg::Filter(text) => self.filter.clone_from(text),
			Msg::Tab(tab) => self.tab = *tab,
			Msg::Step(step) => self.step = *step,
			Msg::Activate(_) => {}
		}
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let body = match self.which {
			Which::Licences(mode) => self.licences(mode),
			Which::Files => self.files(),
			Which::Tree => self.tree(),
			Which::Tabs => self.tab_strip(),
			Which::Steps => self.steps(),
			Which::Notes => self.notes(),
			Which::Screen => self.screen(),
		};
		column([body.grow(1.0)])
			.padding(Padding::all(Space::S2))
			.align(Align::Stretch)
	}

	fn title(&self) -> UiText {
		t(msg::LISTS_DEMO_LICENCES)
	}
}

fn lab(app: Lab, width: f64, height: f64) -> Harness<Lab> {
	Harness::builder().size(width, height).build(app)
}

fn multi() -> Lab {
	Lab::new(Which::Licences(SelectMode::Multi))
}

fn picked(ui: &Harness<Lab>) -> Vec<ItemId> {
	ui.app().selection.iter().collect()
}

fn licence_id(name: &str) -> ItemId {
	LICENCES
		.iter()
		.position(|licence| *licence == name)
		.expect("a known licence") as ItemId
}

// --- A richer accessibility dump ------------------------------------------------------------

/// The tree as text with what the core dump leaves out: selection, ticks, position in the set, the
/// set's size, the level, whether a row is open, and the active descendant.
fn detail(update: &TreeUpdate) -> String {
	fn walk(update: &TreeUpdate, id: NodeId, depth: usize, out: &mut String) {
		let Some((_, node)) = update.nodes.iter().find(|(candidate, _)| *candidate == id) else {
			return;
		};
		out.push_str(&"  ".repeat(depth));
		out.push_str(&describe(update, node, id));
		out.push('\n');
		for child in node.children() {
			walk(update, *child, depth + 1, out);
		}
	}
	fn describe(update: &TreeUpdate, node: &Node, id: NodeId) -> String {
		let mut text = format!("{:?}", node.role());
		if let Some(label) = node.label() {
			text.push_str(&format!(" name={label:?}"));
		}
		if let Some(description) = node.description() {
			text.push_str(&format!(" description={description:?}"));
		}
		if let Some(selected) = node.is_selected() {
			text.push_str(if selected { " selected" } else { " unselected" });
		}
		if let Some(toggled) = node.toggled() {
			text.push_str(&format!(" toggled={toggled:?}"));
		}
		if let (Some(position), Some(size)) = (node.position_in_set(), node.size_of_set()) {
			text.push_str(&format!(" item={position} of {size}"));
		}
		if let Some(level) = node.level() {
			text.push_str(&format!(" level={level}"));
		}
		if let Some(expanded) = node.is_expanded() {
			text.push_str(if expanded { " expanded" } else { " collapsed" });
		}
		if node.is_multiselectable() {
			text.push_str(" multiselectable");
		}
		if node.is_disabled() {
			text.push_str(" disabled");
		}
		if let Some(active) = node.active_descendant() {
			let name = update
				.nodes
				.iter()
				.find(|(candidate, _)| *candidate == active)
				.and_then(|(_, target)| target.label())
				.unwrap_or("?");
			text.push_str(&format!(" active={name:?}"));
		}
		if update.focus == id {
			text.push_str(" focused");
		}
		text
	}
	let mut out = String::new();
	let root = update.tree.as_ref().map_or(NodeId(1), |tree| tree.root);
	walk(update, root, 0, &mut out);
	out
}

fn assert_detail(ui: &mut Harness<Lab>, name: &str) {
	let update = ui.runtime().accessibility();
	lintel_test::golden::assert_text(name, &detail(&update));
}

/// The nodes with `role`, by name.
fn nodes_with(ui: &mut Harness<Lab>, role: Role) -> Vec<String> {
	ui.runtime()
		.accessibility()
		.nodes
		.iter()
		.filter(|(_, node)| node.role() == role)
		.map(|(_, node)| node.label().unwrap_or_default().to_string())
		.collect()
}

fn centre(ui: &mut Harness<Lab>, name: &str) -> (f64, f64) {
	let rect = ui.rect_named(name);
	((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0)
}

fn click_row(ui: &mut Harness<Lab>, name: &str, modifiers: Modifiers) {
	let (x, y) = centre(ui, name);
	ui.click_with(x, y, modifiers);
}

const BOTH: Modifiers = Modifiers {
	shift: true,
	ctrl: true,
	alt: false,
	logo: false,
};

// --- Selection by pointer -------------------------------------------------------------------

#[test]
fn a_click_selects_one_row_and_a_ctrl_click_adds_another() {
	let mut ui = lab(multi(), 360.0, 760.0);
	click_row(&mut ui, "ISC", Modifiers::NONE);
	assert_eq!(picked(&ui), vec![licence_id("ISC")]);
	click_row(&mut ui, "MIT", Modifiers::CTRL);
	assert_eq!(picked(&ui), vec![licence_id("ISC"), licence_id("MIT")]);
	click_row(&mut ui, "ISC", Modifiers::CTRL);
	assert_eq!(
		picked(&ui),
		vec![licence_id("MIT")],
		"Ctrl on a selected row removes it"
	);
	click_row(&mut ui, "Zlib", Modifiers::NONE);
	assert_eq!(picked(&ui), vec![licence_id("Zlib")]);
}

#[test]
fn a_shift_click_selects_the_range_and_skips_the_disabled_row() {
	let mut ui = lab(multi(), 360.0, 760.0);
	click_row(&mut ui, "Artistic-2.0", Modifiers::NONE);
	click_row(&mut ui, "CC0-1.0", Modifiers::SHIFT);
	// BSL-1.0 (the seventh row) is disabled and stays out of the range.
	assert_eq!(
		picked(&ui),
		["Artistic-2.0", "BSD-2-Clause", "BSD-3-Clause", "CC0-1.0"]
			.map(licence_id)
			.to_vec()
	);
	click_row(&mut ui, "EPL-2.0", BOTH);
	assert!(picked(&ui).contains(&licence_id("EPL-2.0")));
	assert!(picked(&ui).contains(&licence_id("Artistic-2.0")));
}

#[test]
fn a_disabled_row_cannot_be_clicked() {
	let mut ui = lab(multi(), 360.0, 760.0);
	click_row(&mut ui, "BSL-1.0", Modifiers::NONE);
	assert!(picked(&ui).is_empty());
}

#[test]
fn a_single_list_keeps_one_row_whatever_is_held() {
	let mut ui = lab(Lab::new(Which::Licences(SelectMode::Single)), 360.0, 760.0);
	click_row(&mut ui, "ISC", Modifiers::NONE);
	click_row(&mut ui, "MIT", Modifiers::CTRL);
	click_row(&mut ui, "Zlib", Modifiers::SHIFT);
	assert_eq!(picked(&ui), vec![licence_id("Zlib")]);
}

// --- The keyboard ---------------------------------------------------------------------------

#[test]
fn tab_reaches_the_filter_then_the_list_and_down_moves_between_them() {
	let mut ui = lab(multi(), 360.0, 760.0);
	let order = |ui: &mut Harness<Lab>| {
		let update = ui.runtime().accessibility();
		update
			.nodes
			.iter()
			.find(|(id, _)| *id == update.focus)
			.map(|(_, node)| format!("{:?}", node.role()))
			.unwrap_or_default()
	};
	ui.tab();
	assert_eq!(order(&mut ui), "TextInput");
	ui.tab();
	assert_eq!(order(&mut ui), "List");
	ui.shift_tab();
	assert_eq!(order(&mut ui), "TextInput");
	ui.press(Key::ArrowDown);
	assert_eq!(
		order(&mut ui),
		"List",
		"Down leaves the filter for the list"
	);
	ui.tab();
	assert_eq!(order(&mut ui), "TextInput", "Tab wraps round");
}

#[test]
fn arrows_move_the_active_row_and_select_it() {
	let mut ui = lab(multi(), 360.0, 760.0);
	ui.tab().tab();
	// The first row that can be chosen is active; nothing is selected until a key does it.
	assert!(picked(&ui).is_empty());
	ui.press(Key::ArrowDown);
	assert_eq!(
		picked(&ui),
		vec![1],
		"the cursor starts on the first row, so Down goes to the second"
	);
	ui.press(Key::ArrowDown).press(Key::ArrowDown);
	assert_eq!(picked(&ui), vec![3]);
	ui.press(Key::ArrowUp);
	assert_eq!(picked(&ui), vec![2]);
	ui.press(Key::End);
	assert_eq!(picked(&ui), vec![licence_id("Zlib")]);
	ui.press(Key::ArrowDown);
	assert_eq!(picked(&ui), vec![licence_id("Zlib")], "stops at the end");
	ui.press(Key::Home);
	assert_eq!(picked(&ui), vec![0]);
}

#[test]
fn page_keys_move_by_a_screenful_and_scroll_to_follow() {
	let mut ui = lab(multi(), 360.0, 240.0);
	ui.tab().tab();
	ui.press(Key::Home);
	ui.press(Key::PageDown);
	let after_one = picked(&ui)[0];
	assert!(
		after_one > 1 && after_one < 8,
		"a page is a few rows: {after_one}"
	);
	ui.press(Key::PageDown);
	assert!(picked(&ui)[0] > after_one);
	// The active row is always on screen: it has a node, so it is in the visible window.
	let active = ui.runtime().accessibility();
	let focused_list = active
		.nodes
		.iter()
		.find(|(_, node)| node.role() == Role::List)
		.expect("a list");
	assert!(focused_list.1.active_descendant().is_some());
	ui.press(Key::PageUp).press(Key::PageUp).press(Key::PageUp);
	assert_eq!(picked(&ui), vec![0]);
}

#[test]
fn shift_and_ctrl_with_the_arrows_extend_and_move() {
	let mut ui = lab(multi(), 360.0, 760.0);
	ui.tab().tab();
	ui.press(Key::ArrowDown).press(Key::ArrowDown);
	assert_eq!(picked(&ui), vec![2]);
	ui.press_with(Key::ArrowDown, Modifiers::SHIFT)
		.press_with(Key::ArrowDown, Modifiers::SHIFT);
	assert_eq!(picked(&ui), vec![2, 3, 4]);
	ui.press_with(Key::ArrowUp, Modifiers::SHIFT);
	assert_eq!(
		picked(&ui),
		vec![2, 3],
		"Shift moves the end of the range back"
	);
	// Ctrl moves the cursor and Space picks the row it is on.
	ui.press_with(Key::ArrowDown, Modifiers::CTRL)
		.press_with(Key::ArrowDown, Modifiers::CTRL)
		.press_with(Key::ArrowDown, Modifiers::CTRL);
	assert_eq!(picked(&ui), vec![2, 3], "Ctrl+Arrow leaves the selection");
	// The cursor went 4, 5 and then past the disabled BSL-1.0 to 7.
	ui.press(Key::Space);
	assert_eq!(picked(&ui), vec![2, 3, 7]);
	ui.press(Key::Space);
	assert_eq!(picked(&ui), vec![2, 3]);
	ui.press_with(Key::Character("a".into()), Modifiers::CTRL);
	assert_eq!(
		picked(&ui).len(),
		LICENCES.len() - 1,
		"all but the disabled row"
	);
}

#[test]
fn enter_activates_the_active_row() {
	let mut ui = lab(multi(), 360.0, 760.0);
	ui.tab().tab().press(Key::ArrowDown).press(Key::ArrowDown);
	ui.press(Key::Enter);
	assert_eq!(ui.app().log.last(), Some(&Msg::Activate(2)));
}

#[test]
fn typing_finds_rows_by_prefix_and_a_repeated_letter_cycles() {
	let mut ui = lab(multi(), 360.0, 760.0);
	ui.tab().tab();
	ui.type_text("m");
	assert_eq!(picked(&ui), vec![licence_id("MIT")]);
	ui.type_text("p");
	assert_eq!(picked(&ui), vec![licence_id("MPL-2.0")]);
	ui.type_text("l");
	assert_eq!(picked(&ui), vec![licence_id("MPL-2.0")], "\"mpl\" stays");
	// Leaving the list forgets what was typed, as a pause does.
	ui.shift_tab().tab();
	ui.press(Key::Home);
	ui.type_text("b");
	assert_eq!(picked(&ui), vec![licence_id("BSD-2-Clause")]);
	ui.type_text("b");
	assert_eq!(
		picked(&ui),
		vec![licence_id("BSD-3-Clause")],
		"typing the letter again walks on"
	);
	ui.type_text("b");
	assert_eq!(
		picked(&ui),
		vec![licence_id("BSD-2-Clause")],
		"the disabled BSL-1.0 is skipped and the search wraps to the first"
	);
}

#[test]
fn a_check_list_toggles_ticks_with_space_and_clicks() {
	let mut ui = lab(Lab::new(Which::Files), 300.0, 300.0);
	ui.tab().press(Key::ArrowDown);
	assert!(picked(&ui).is_empty(), "arrows only move in a check list");
	ui.press(Key::Space);
	assert_eq!(picked(&ui), vec![1]);
	ui.press(Key::ArrowDown)
		.press(Key::ArrowDown)
		.press(Key::Space);
	assert_eq!(picked(&ui), vec![1, 3]);
	click_row(&mut ui, "Fonts", Modifiers::NONE);
	assert_eq!(picked(&ui), vec![1, 3, 5]);
	click_row(&mut ui, "Fonts", Modifiers::NONE);
	assert_eq!(picked(&ui), vec![1, 3]);
	click_row(&mut ui, "Source code", Modifiers::SHIFT);
	assert_eq!(
		picked(&ui),
		vec![1, 3, 4, 5],
		"the range runs from the last row ticked"
	);
}

#[test]
fn the_filter_narrows_the_list_and_escape_clears_it() {
	let mut ui = lab(multi(), 360.0, 760.0);
	ui.tab().type_text("gpl 3");
	assert_eq!(ui.app().filter, "gpl 3");
	assert_eq!(
		nodes_with(&mut ui, Role::ListItem),
		["AGPL-3.0-only", "GPL-3.0-only", "LGPL-3.0-only"]
	);
	ui.press(Key::Escape);
	assert_eq!(ui.app().filter, "");
	assert_eq!(nodes_with(&mut ui, Role::ListItem).len(), LICENCES.len());
	ui.type_text("zzz");
	assert!(nodes_with(&mut ui, Role::ListItem).is_empty());
	ui.assert_png("lists/filter-empty", 1.0)
		.assert_a11y("lists/filter-empty");
}

#[test]
fn the_selection_survives_the_filter() {
	let mut ui = lab(
		multi().selecting(Selection::single(licence_id("MIT"))),
		360.0,
		760.0,
	);
	ui.tab().type_text("gpl");
	assert_eq!(
		picked(&ui),
		vec![licence_id("MIT")],
		"a hidden row stays selected"
	);
	ui.press(Key::Escape);
	let update = ui.runtime().accessibility();
	let selected: Vec<_> = update
		.nodes
		.iter()
		.filter(|(_, node)| node.role() == Role::ListItem && node.is_selected() == Some(true))
		.filter_map(|(_, node)| node.label())
		.collect();
	assert_eq!(selected, vec!["MIT"]);
}

// --- A long list ----------------------------------------------------------------------------

#[test]
fn ten_thousand_rows_describe_only_the_ones_in_view() {
	let mut ui = lab(multi().rows(10_000), 360.0, 400.0);
	let items = nodes_with(&mut ui, Role::ListItem);
	assert!(items.len() < 20, "{} items described", items.len());
	assert_eq!(items[0], "Package 0");
	ui.tab().tab();
	ui.press(Key::End);
	assert_eq!(picked(&ui), vec![9_999]);
	let items = nodes_with(&mut ui, Role::ListItem);
	assert_eq!(items.last().map(String::as_str), Some("Package 9999"));
	ui.press(Key::Home);
	assert_eq!(nodes_with(&mut ui, Role::ListItem)[0], "Package 0");
}

#[test]
fn the_wheel_scrolls_and_the_rows_move() {
	let mut ui = lab(multi().rows(10_000), 360.0, 400.0);
	let before = ui.rect_named("Package 3").y0;
	ui.wheel(100.0, 200.0, 0.0, 70.0);
	let after = ui.rect_named("Package 3").y0;
	assert!(after < before, "rows moved up: {before} to {after}");
	ui.wheel(100.0, 200.0, 0.0, -10_000.0);
	assert_eq!(
		nodes_with(&mut ui, Role::ListItem)[0],
		"Package 0",
		"clamped at the top"
	);
}

#[test]
fn a_long_list_in_goldens() {
	let mut ui = lab(
		multi().rows(10_000).selecting(Selection::of([1, 2])),
		360.0,
		300.0,
	);
	ui.assert_png("lists/virtual", 1.0)
		.assert_png("lists/virtual", 2.0);
	ui.wheel(100.0, 150.0, 0.0, 3_500.0);
	ui.assert_png("lists/virtual-scrolled", 1.0)
		.assert_a11y("lists/virtual-scrolled");
	assert_detail(&mut ui, "lists/virtual-scrolled-detail");
}

// --- The tree -------------------------------------------------------------------------------

#[test]
fn the_tree_opens_and_closes_with_the_keyboard_and_the_chevron() {
	let mut ui = lab(Lab::new(Which::Tree), 300.0, 320.0);
	assert_eq!(nodes_with(&mut ui, Role::TreeItem).len(), 7);
	ui.tab().press(Key::Home);
	assert_eq!(picked(&ui), vec![0]);
	// Left on an open row closes it; Right opens it again; Right again steps in.
	ui.press(Key::ArrowLeft);
	assert!(!ui.app().expanded.contains(&0));
	assert_eq!(nodes_with(&mut ui, Role::TreeItem).len(), 5);
	ui.press(Key::ArrowRight);
	assert!(ui.app().expanded.contains(&0));
	ui.press(Key::ArrowRight);
	assert_eq!(
		picked(&ui),
		vec![1],
		"Right on an open row steps to its first child"
	);
	ui.press(Key::ArrowLeft);
	assert_eq!(
		picked(&ui),
		vec![0],
		"Left on a leaf steps up to its parent"
	);
	// The chevron of Applications is at the start edge of its row.
	let row = ui.rect_named("Applications");
	ui.click(row.x0 + 20.0, (row.y0 + row.y1) / 2.0);
	assert!(ui.app().expanded.contains(&6));
	assert_eq!(nodes_with(&mut ui, Role::TreeItem).len(), 9);
}

#[test]
fn the_tree_is_described_with_levels_and_sibling_positions() {
	let mut ui = lab(
		Lab::new(Which::Tree).selecting(Selection::single(4)),
		300.0,
		320.0,
	);
	ui.tab();
	ui.assert_png("lists/tree", 1.0)
		.assert_png("lists/tree", 2.0)
		.assert_a11y("lists/tree");
	assert_detail(&mut ui, "lists/tree-detail");
}

#[test]
fn the_tree_mirrors_and_swaps_its_keys_in_a_right_to_left_locale() {
	let mut ui = Harness::builder()
		.size(300.0, 320.0)
		.locale("ar-XB")
		.build(Lab::new(Which::Tree).selecting(Selection::single(4)));
	ui.assert_png("lists/tree-ar-xb", 1.0)
		.assert_png("lists/tree-ar-xb", 2.0)
		.assert_a11y("lists/tree-ar-xb");
	let mut ui = Harness::builder()
		.size(300.0, 320.0)
		.locale("ar-XB")
		.build(Lab::new(Which::Tree));
	ui.tab().press(Key::Home);
	assert_eq!(picked(&ui), vec![0]);
	// Left is "towards the end" in a right-to-left locale: it opens, and Right closes.
	ui.press(Key::ArrowRight);
	assert!(!ui.app().expanded.contains(&0), "Right closes in Arabic");
	ui.press(Key::ArrowLeft);
	assert!(ui.app().expanded.contains(&0), "Left opens in Arabic");
}

// --- Tabs -----------------------------------------------------------------------------------

#[test]
fn the_tab_strip_is_one_tab_stop_and_arrows_choose_a_tab() {
	let mut ui = lab(Lab::new(Which::Tabs), 420.0, 60.0);
	ui.tab();
	ui.press(Key::ArrowRight);
	assert_eq!(ui.app().tab, 1);
	ui.press(Key::ArrowRight);
	assert_eq!(ui.app().tab, 2);
	ui.press(Key::ArrowRight);
	assert_eq!(ui.app().tab, 2, "the last tab is disabled, so Right stays");
	ui.press(Key::Home);
	assert_eq!(ui.app().tab, 0);
	ui.press(Key::End);
	assert_eq!(ui.app().tab, 2);
	ui.press(Key::ArrowLeft);
	assert_eq!(ui.app().tab, 1);
	click_row(&mut ui, "Settings", Modifiers::NONE);
	assert_eq!(ui.app().tab, 2);
	click_row(&mut ui, "Advanced", Modifiers::NONE);
	assert_eq!(ui.app().tab, 2, "a disabled tab ignores clicks");
}

#[test]
fn tabs_in_goldens_and_the_tab_roles() {
	let mut ui = lab(Lab::new(Which::Tabs), 420.0, 60.0);
	ui.assert_png("lists/tabs", 1.0)
		.assert_png("lists/tabs", 2.0)
		.assert_a11y("lists/tabs");
	ui.tab();
	ui.press(Key::ArrowRight);
	ui.assert_png("lists/tabs-second", 1.0)
		.assert_png("lists/tabs-second", 2.0);
	assert_detail(&mut ui, "lists/tabs-detail");
	assert_eq!(nodes_with(&mut ui, Role::Tab).len(), 4);
	let mut ar = Harness::builder()
		.size(420.0, 60.0)
		.locale("ar-XB")
		.build(Lab::new(Which::Tabs));
	ar.assert_png("lists/tabs-ar-xb", 1.0)
		.assert_png("lists/tabs-ar-xb", 2.0);
	ar.tab().press(Key::ArrowLeft);
	assert_eq!(
		ar.app().tab,
		1,
		"Left goes to the next tab in a right-to-left locale"
	);
}

// --- The sidebar ----------------------------------------------------------------------------

#[test]
fn the_sidebar_skips_blocked_steps() {
	let mut ui = lab(Lab::new(Which::Steps), 240.0, 300.0);
	ui.tab();
	ui.press(Key::ArrowDown);
	assert_eq!(ui.app().step, 3);
	ui.press(Key::ArrowDown);
	assert_eq!(ui.app().step, 3, "the next two steps are blocked");
	ui.press(Key::Home);
	assert_eq!(ui.app().step, 0);
	ui.press(Key::End);
	assert_eq!(ui.app().step, 3);
	click_row(&mut ui, "Files", Modifiers::NONE);
	assert_eq!(ui.app().step, 3, "a blocked step cannot be clicked");
	click_row(&mut ui, "Inputs", Modifiers::NONE);
	assert_eq!(ui.app().step, 1);
}

#[test]
fn the_sidebar_in_goldens_and_with_its_step_states() {
	let mut ui = lab(Lab::new(Which::Steps), 240.0, 300.0);
	ui.assert_png("lists/sidebar", 1.0)
		.assert_png("lists/sidebar", 2.0)
		.assert_a11y("lists/sidebar");
	assert_detail(&mut ui, "lists/sidebar-detail");
	ui.tab();
	ui.assert_png("lists/sidebar-focus", 1.0);
	for (suffix, theme) in [
		("light", ThemeId::AfterglowLight),
		("dark", ThemeId::AfterglowDark),
	] {
		let mut themed = Harness::builder()
			.size(240.0, 300.0)
			.theme(theme)
			.build(Lab::new(Which::Steps));
		themed
			.assert_png(&format!("lists/sidebar-{suffix}"), 1.0)
			.assert_png(&format!("lists/sidebar-{suffix}"), 2.0);
	}
	let mut ar = Harness::builder()
		.size(240.0, 300.0)
		.locale("ar-XB")
		.build(Lab::new(Which::Steps));
	ar.assert_png("lists/sidebar-ar-xb", 1.0)
		.assert_png("lists/sidebar-ar-xb", 2.0);
}

// --- The scroll view ------------------------------------------------------------------------

#[test]
fn the_scroll_view_scrolls_by_line_page_and_end_from_the_keyboard() {
	let mut ui = lab(Lab::new(Which::Notes), 360.0, 200.0);
	// The frame without the focus ring, which comes and goes with the keyboard.
	let first = |ui: &mut Harness<Lab>| {
		ui.runtime()
			.frame()
			.describe()
			.lines()
			.filter(|line| !line.starts_with("stroke rrect"))
			.collect::<Vec<_>>()
			.join("\n")
	};
	let at_top = first(&mut ui);
	ui.tab();
	ui.press(Key::ArrowDown);
	let one_line = first(&mut ui);
	assert_ne!(at_top, one_line, "Down scrolls");
	ui.press(Key::PageDown);
	let paged = first(&mut ui);
	assert_ne!(one_line, paged);
	ui.press(Key::End);
	let at_end = first(&mut ui);
	ui.press(Key::ArrowDown);
	assert_eq!(first(&mut ui), at_end, "stops at the end");
	ui.press(Key::Home);
	assert_eq!(first(&mut ui), at_top, "Home comes back");
	ui.wheel(100.0, 100.0, 0.0, 50.0);
	assert_ne!(first(&mut ui), at_top, "the wheel scrolls");
}

#[test]
fn the_scroll_view_in_goldens() {
	let mut ui = lab(Lab::new(Which::Notes), 360.0, 200.0);
	ui.assert_png("lists/scroll", 1.0)
		.assert_png("lists/scroll", 2.0)
		.assert_a11y("lists/scroll");
	ui.tab().press(Key::End);
	ui.assert_png("lists/scroll-end", 1.0)
		.assert_png("lists/scroll-end", 2.0);
}

// --- Goldens of the lists -------------------------------------------------------------------

#[test]
fn the_licence_list_in_each_mode_and_state() {
	let selection = Selection::of([licence_id("Apache-2.0"), licence_id("BSD-2-Clause")]);
	let mut ui = lab(multi().selecting(selection.clone()), 360.0, 330.0);
	assert_eq!(selection.len(), 2);
	ui.assert_png("lists/licences", 1.0)
		.assert_png("lists/licences", 2.0)
		.assert_a11y("lists/licences");
	assert_detail(&mut ui, "lists/licences-detail");
	ui.tab().tab();
	ui.assert_png("lists/licences-focus", 1.0)
		.assert_png("lists/licences-focus", 2.0);
	ui.hover_named("BSD-3-Clause");
	ui.assert_png("lists/licences-hover", 1.0);

	let mut single = lab(
		Lab::new(Which::Licences(SelectMode::Single))
			.selecting(Selection::single(licence_id("Artistic-2.0"))),
		360.0,
		330.0,
	);
	single.assert_png("lists/licences-single", 1.0);

	let mut plain = lab(multi(), 360.0, 330.0);
	assert!(plain.frame(1.0) != single.frame(1.0), "the selection shows");
}

#[test]
fn the_check_list_in_goldens() {
	let mut ui = lab(
		Lab::new(Which::Files).selecting(Selection::of([0, 2, 3])),
		300.0,
		300.0,
	);
	ui.assert_png("lists/files", 1.0)
		.assert_png("lists/files", 2.0)
		.assert_a11y("lists/files");
	assert_detail(&mut ui, "lists/files-detail");
	ui.tab().press(Key::ArrowDown);
	ui.assert_png("lists/files-focus", 1.0);
}

#[test]
fn the_remix_screen_in_three_themes_and_a_right_to_left_locale() {
	let screen = || Lab::new(Which::Screen).selecting(Selection::of([1, 3]));
	for (suffix, theme) in [
		("afterglow", ThemeId::Afterglow),
		("light", ThemeId::AfterglowLight),
		("dark", ThemeId::AfterglowDark),
	] {
		let mut ui = Harness::builder()
			.size(640.0, 320.0)
			.theme(theme)
			.build(screen());
		ui.assert_png(&format!("lists/screen-{suffix}"), 1.0)
			.assert_png(&format!("lists/screen-{suffix}"), 2.0);
		if suffix == "afterglow" {
			ui.assert_a11y("lists/screen");
		}
	}
	let mut ar = Harness::builder()
		.size(640.0, 320.0)
		.locale("ar-XB")
		.build(screen());
	ar.assert_png("lists/screen-ar-xb", 1.0)
		.assert_png("lists/screen-ar-xb", 2.0)
		.assert_a11y("lists/screen-ar-xb");
}
