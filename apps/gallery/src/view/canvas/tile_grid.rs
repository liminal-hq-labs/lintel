// The tile grid section of the canvas page.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The tile grid section of the canvas page: a wrapping grid of items with ticks, badges and a
//! rotate button, and under it a strip of scanned pages that can be reordered and removed. The
//! pictures are small pages cut from a pattern drawn in code, so the section needs no files.
//!
//! The section owns its state: the tiles, the selections and the order. The grids are controlled,
//! so every message they send is applied here.

use lintel_core::element::Element;
use lintel_core::layout::Dim;
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_scene::image::Image;
use lintel_widgets::tile_grid::{
	ItemId, SelectMode, Selection, Tile, TileAction, TileGrid, TileLayout,
};

use crate::app::{Gallery, Msg};
use crate::view::{TEXT_WIDTH, caption, section};

/// The pictures' size in pixels: a portrait page.
const PAGE: (u32, u32) = (96, 128);

/// One tile's data.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
	id: ItemId,
	picture: Image,
	checked: bool,
	/// How many quarter turns the tile has been given.
	turns: u32,
}

/// What this section remembers.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
	items: Vec<Entry>,
	item_selection: Selection,
	pages: Vec<Entry>,
	page_selection: Selection,
	activated: Option<ItemId>,
}

/// Which of the two grids an event is for.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Which {
	/// The wrapping grid of items.
	Items,
	/// The strip of pages.
	Pages,
}

/// What happens in this section.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
	/// The selection changed.
	Select(Which, Selection),
	/// A tick should flip.
	Toggle(Which, ItemId, bool),
	/// A button was pressed or Delete asked for removal.
	Action(Which, ItemId, TileAction),
	/// A tile should take this position.
	Move(Which, ItemId, usize),
	/// A tile was opened.
	Activate(ItemId),
}

/// A page cut from the pattern: a tinted gradient with ruled lines, and a corner mark that makes
/// a turn show.
fn cut(seed: u32) -> Image {
	let (width, height) = PAGE;
	let mut straight = Vec::with_capacity((width * height * 4) as usize);
	let tint = [
		[90.0, 140.0, 220.0],
		[220.0, 150.0, 80.0],
		[110.0, 190.0, 130.0],
		[200.0, 110.0, 170.0],
	][(seed % 4) as usize];
	for y in 0..height {
		for x in 0..width {
			let fx = f64::from(x) / f64::from(width);
			let fy = f64::from(y) / f64::from(height);
			let shade = 0.55 + 0.45 * (1.0 - fy * 0.6 - fx * 0.3);
			let mut pixel = [
				(tint[0] * shade) as u8,
				(tint[1] * shade) as u8,
				(tint[2] * shade) as u8,
				255,
			];
			let ruled = (12..height - 12).contains(&y) && y % 10 < 2 && (8..width - 8).contains(&x);
			if ruled {
				pixel = [235, 235, 235, 255];
			}
			if x < 18 && y < 18 {
				pixel = [30, 30, 30, 255];
			}
			straight.extend_from_slice(&pixel);
		}
	}
	Image::from_rgba8(width, height, &straight).expect("the page's size is right")
}

fn entries(range: std::ops::Range<u64>) -> Vec<Entry> {
	range
		.map(|id| Entry {
			id,
			picture: cut(id as u32),
			checked: id % 2 == 1,
			turns: 0,
		})
		.collect()
}

impl Default for State {
	fn default() -> Self {
		State {
			items: entries(1..6),
			item_selection: Selection::of([2]),
			pages: entries(11..21),
			page_selection: Selection::single(13),
			activated: None,
		}
	}
}

impl State {
	/// Applies `event` to the section's state.
	pub fn update(&mut self, event: Event) -> Task<Msg> {
		match event {
			Event::Select(Which::Items, selection) => self.item_selection = selection,
			Event::Select(Which::Pages, selection) => self.page_selection = selection,
			Event::Toggle(which, id, checked) => {
				if let Some(entry) = self.list(which).iter_mut().find(|e| e.id == id) {
					entry.checked = checked;
				}
			}
			Event::Action(which, id, TileAction::Rotate) => {
				if let Some(entry) = self.list(which).iter_mut().find(|e| e.id == id) {
					entry.turns = (entry.turns + 1) % 4;
				}
			}
			Event::Action(which, id, TileAction::Remove) => {
				self.list(which).retain(|e| e.id != id);
				match which {
					Which::Items => self.item_selection.retain(|kept| kept != id),
					Which::Pages => self.page_selection.retain(|kept| kept != id),
				}
			}
			Event::Move(which, id, to) => {
				let list = self.list(which);
				if let Some(from) = list.iter().position(|e| e.id == id) {
					let entry = list.remove(from);
					list.insert(to.min(list.len()), entry);
				}
			}
			Event::Activate(id) => self.activated = Some(id),
		}
		Task::none()
	}

	fn list(&mut self, which: Which) -> &mut Vec<Entry> {
		match which {
			Which::Items => &mut self.items,
			Which::Pages => &mut self.pages,
		}
	}
}

/// The tiles for `entries`, named with `name`.
fn tiles(entries: &[Entry], name: lintel_i18n::Msg) -> Vec<Tile> {
	entries
		.iter()
		.enumerate()
		.map(|(place, entry)| {
			let title = t(name).arg("number", entry.id);
			let detail = if entry.turns == 0 {
				t(msg::GALLERY_CANVAS_TILE_GRID_UPRIGHT)
			} else {
				t(msg::GALLERY_CANVAS_TILE_GRID_TURNED).arg("degrees", entry.turns * 90)
			};
			Tile::new(entry.id, title)
				.picture(entry.picture.clone())
				.detail(detail)
				.checked(entry.checked)
				.badge(UiText::data((place + 1).to_string()))
		})
		.collect()
}

/// A message that forwards `event` to this section.
fn forward(event: Event) -> Msg {
	Msg::TileGrid(event)
}

impl Gallery {
	pub(in crate::view) fn tile_grid_section(&self) -> Element<Msg> {
		let state = &self.tile_grid;
		let items = TileGrid::new(
			t(msg::GALLERY_CANVAS_TILE_GRID_ITEMS),
			TileLayout::Wrap { min_width: 108.0 },
			tiles(&state.items, msg::GALLERY_CANVAS_TILE_GRID_ITEM),
		)
		.mode(SelectMode::Multi)
		.selection(&state.item_selection)
		.actions(&[TileAction::Rotate])
		.empty_text(t(msg::GALLERY_CANVAS_TILE_GRID_EMPTY))
		.on_change(|selection| forward(Event::Select(Which::Items, selection)))
		.on_toggle(|id, on| forward(Event::Toggle(Which::Items, id, on)))
		.on_action(|id, action| forward(Event::Action(Which::Items, id, action)))
		.on_activate(|id| forward(Event::Activate(id)));
		let pages = TileGrid::new(
			t(msg::GALLERY_CANVAS_TILE_GRID_PAGES),
			TileLayout::Strip { height: 170.0 },
			tiles(&state.pages, msg::GALLERY_CANVAS_TILE_GRID_PAGE),
		)
		.selection(&state.page_selection)
		.actions(&[TileAction::Rotate, TileAction::Remove])
		.reorderable(true)
		.empty_text(t(msg::GALLERY_CANVAS_TILE_GRID_EMPTY))
		.on_change(|selection| forward(Event::Select(Which::Pages, selection)))
		.on_toggle(|id, on| forward(Event::Toggle(Which::Pages, id, on)))
		.on_action(|id, action| forward(Event::Action(Which::Pages, id, action)))
		.on_move(|id, to| forward(Event::Move(Which::Pages, id, to)))
		.on_activate(|id| forward(Event::Activate(id)));
		section(
			msg::GALLERY_CANVAS_TILE_GRID,
			[
				caption(msg::GALLERY_CANVAS_TILE_GRID_CAPTION),
				Element::from(items).width(Dim::Px(TEXT_WIDTH)),
				Element::from(pages).width(Dim::Px(TEXT_WIDTH)),
			],
		)
	}
}
