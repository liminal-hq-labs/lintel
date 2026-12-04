// The lists page: lists, the tree, tabs, the step sidebar and the scroll view.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The lists page: a filtered list of 10,000 rows, ticked files, the tree, the tab strip, the
//! step sidebar and a scroll view.

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, column, row};
use lintel_i18n::{msg, t};
use lintel_widgets::filter::{filter_field, matches};
use lintel_widgets::label::Label;
use lintel_widgets::list::{ItemId, List, ListItem, SelectMode};
use lintel_widgets::scroll::scroll_view;
use lintel_widgets::sidebar::{SidebarItem, StepState, sidebar};
use lintel_widgets::tabs::{TabItem, tabs};

use super::{caption_in, section};
use crate::app::{Gallery, ListId, Msg};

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

/// How many rows the long list has.
const ROWS: usize = 10_000;

impl Gallery {
	fn licences(&self) -> Element<Msg> {
		fn name(index: usize) -> lintel_i18n::UiText {
			t(msg::LISTS_DEMO_PACKAGE).arg("number", index)
		}
		fn version(index: usize) -> lintel_i18n::UiText {
			t(msg::LISTS_DEMO_VERSION).arg("number", format!("{}.0", index % 9 + 1))
		}
		let label = t(msg::LISTS_DEMO_LICENCES);
		// With no filter the rows are built on demand, so ten thousand cost what a screenful does.
		// With one, the matching rows are listed, and the same list draws them.
		let list = if self.filter.is_empty() {
			List::virtual_rows(label, SelectMode::Multi, ROWS, |index| {
				ListItem::new(index as ItemId, name(index)).detail(version(index))
			})
		} else {
			List::new(
				label,
				SelectMode::Multi,
				(0..ROWS)
					.filter(|index| matches(&self.filter, &name(*index).resolve()))
					.map(|index| {
						ListItem::new(index as ItemId, name(index)).detail(version(index))
					}),
			)
		}
		.visible_rows(6)
		.selection(&self.licences)
		.empty_text(t(msg::LISTS_EMPTY))
		.on_change(|selection| Msg::Select(ListId::Licences, selection))
		.on_activate(Msg::Activate);
		column([filter_field(&self.filter, Msg::Filter), list.into()])
			.gap(Space::S2)
			.width(Dim::Px(340.0))
	}

	fn files(&self) -> Element<Msg> {
		Element::from(
			List::new(
				t(msg::LISTS_DEMO_FILES),
				SelectMode::Check,
				FILES
					.iter()
					.enumerate()
					.map(|(index, key)| ListItem::new(index as ItemId, t(*key))),
			)
			.selection(&self.files)
			.on_change(|selection| Msg::Select(ListId::Files, selection)),
		)
		.height(Dim::Px(190.0))
		.width(Dim::Px(230.0))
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
		Element::from(
			List::tree(t(msg::LISTS_DEMO_RECIPE), items)
				.selection(&self.tree)
				.on_change(|selection| Msg::Select(ListId::Tree, selection))
				.on_toggle(Msg::Toggle),
		)
		.height(Dim::Px(260.0))
		.width(Dim::Px(340.0))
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
		.height(Dim::Px(290.0))
		.align_self(Align::Start)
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
		.width(Dim::Px(super::TEXT_WIDTH))
	}

	fn notes(&self) -> Element<Msg> {
		let paragraph = |number: usize| -> Element<Msg> {
			Label::new(t(msg::LISTS_DEMO_PARAGRAPH).arg("number", number)).into()
		};
		scroll_view(
			t(msg::LISTS_DEMO_NOTES),
			column((1..=24).map(paragraph)).gap(Space::S2),
		)
		.height(Dim::Px(150.0))
		.width(Dim::Px(super::TEXT_WIDTH))
	}

	pub(super) fn lists_page(&self) -> Vec<Element<Msg>> {
		vec![
			row([
				section(
					msg::GALLERY_LISTS_LONG,
					[
						caption_in(msg::GALLERY_LISTS_LONG_NOTE, 340.0),
						self.licences(),
					],
				)
				.width(Dim::Px(340.0)),
				section(
					msg::GALLERY_LISTS_TICKED,
					[
						caption_in(msg::GALLERY_LISTS_TICKED_NOTE, 230.0),
						self.files(),
					],
				)
				.width(Dim::Px(230.0)),
			])
			.gap(Space::S5),
			row([
				section(msg::GALLERY_LISTS_TREE, [self.tree()]).width(Dim::Px(340.0)),
				section(msg::GALLERY_LISTS_STEPS, [self.steps()]).width(Dim::Px(230.0)),
			])
			.gap(Space::S5),
			section(
				msg::GALLERY_LISTS_TABS,
				[
					self.tab_strip(),
					caption_in(msg::GALLERY_LISTS_SCROLL_NOTE, super::TEXT_WIDTH),
					self.notes(),
				],
			),
		]
	}
}
