// Behaviour, goldens and speed of the tile grid and strip.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The tile grid and strip: keys in both layouts and both reading directions, selection by click,
//! Shift and Ctrl, the tick, the action buttons by pointer and by key, reorder by keys and by
//! drag (and a drag cut short by an interruption, Escape or a release outside), scrolling that
//! keeps the highlighted tile in view, the empty text, the accessibility tree, the cursor, and the
//! goldens in `tests/golden/widgets/`. A last test times a key step over 200 tiles with pictures;
//! run it in release with `make tile-grid-budget`.

use std::time::Instant;

use accesskit::{Role, Toggled};
use lintel_core::app::App;
use lintel_core::cursor::CursorShape;
use lintel_core::element::Element;
use lintel_core::event::{Event, Key, Modifiers};
use lintel_core::geometry::{Point, Rect};
use lintel_core::layout::{Align, Dim, Padding, Space, column};
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_render::cpu::CpuBackend;
use lintel_render::{Backend, Target};
use lintel_scene::image::Image;
use lintel_test::Harness;
use lintel_widgets::tile_grid::{
	ItemId, SelectMode, Selection, Tile, TileAction, TileGrid, TileLayout,
};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Select(Selection),
	Activate(ItemId),
	Toggle(ItemId, bool),
	Action(ItemId, TileAction),
	Move(ItemId, usize),
}

/// How the grid under test is set up.
#[derive(Clone)]
struct Setup {
	layout: TileLayout,
	count: u64,
	mode: SelectMode,
	actions: Vec<TileAction>,
	reorderable: bool,
	detail: bool,
	width: f32,
}

impl Setup {
	fn wrap(count: u64) -> Setup {
		Setup {
			layout: TileLayout::Wrap { min_width: 120.0 },
			count,
			mode: SelectMode::Single,
			actions: Vec::new(),
			reorderable: false,
			detail: false,
			width: 400.0,
		}
	}

	fn strip(count: u64) -> Setup {
		Setup {
			layout: TileLayout::Strip { height: 150.0 },
			..Setup::wrap(count)
		}
	}
}

struct Lab {
	setup: Setup,
	order: Vec<ItemId>,
	ticks: Vec<(ItemId, bool)>,
	selection: Selection,
	log: Vec<Msg>,
	pictures: bool,
}

fn text(words: &str) -> UiText {
	UiText::data(words.to_string())
}

fn picture(seed: u8) -> Image {
	let (w, h) = (24_u32, 32_u32);
	let mut straight = Vec::new();
	for y in 0..h {
		for x in 0..w {
			straight.extend_from_slice(&[
				seed.wrapping_mul(40).wrapping_add((x * 8) as u8),
				100_u8.wrapping_add((y * 6) as u8),
				200_u8.wrapping_sub(seed.wrapping_mul(17)),
				255,
			]);
		}
	}
	Image::from_rgba8(w, h, &straight).expect("the size is right")
}

impl Lab {
	fn new(setup: Setup) -> Lab {
		Lab {
			order: (1..=setup.count).collect(),
			ticks: (1..=setup.count).map(|id| (id, id % 2 == 1)).collect(),
			selection: Selection::new(),
			setup,
			log: Vec::new(),
			pictures: true,
		}
	}

	fn selected(&self) -> Vec<ItemId> {
		self.selection.iter().collect()
	}

	fn moves(&self) -> Vec<(ItemId, usize)> {
		self.log
			.iter()
			.filter_map(|m| match m {
				Msg::Move(id, to) => Some((*id, *to)),
				_ => None,
			})
			.collect()
	}

	fn grid(&self) -> TileGrid<Msg> {
		let tiles = self
			.order
			.iter()
			.map(|id| {
				let mut tile = Tile::new(*id, text(&format!("Page {id}")));
				if self.pictures {
					tile = tile.picture(picture(*id as u8));
				}
				if self.setup.detail {
					tile = tile.detail(text("A4, colour"));
				}
				if *id % 3 == 0 {
					tile = tile.badge(text(&id.to_string()));
				}
				if let Some((_, on)) = self.ticks.iter().find(|(tick, _)| tick == id) {
					tile = tile.checked(*on);
				}
				tile
			})
			.collect();
		TileGrid::new(text("Pages"), self.setup.layout, tiles)
			.mode(self.setup.mode)
			.selection(&self.selection)
			.actions(&self.setup.actions)
			.reorderable(self.setup.reorderable)
			.empty_text(text("Nothing scanned yet"))
			.on_change(Msg::Select)
			.on_activate(Msg::Activate)
			.on_toggle(Msg::Toggle)
			.on_action(Msg::Action)
			.on_move(Msg::Move)
	}
}

impl App for Lab {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match &message {
			Msg::Select(selection) => self.selection = selection.clone(),
			Msg::Toggle(id, on) => {
				if let Some(tick) = self.ticks.iter_mut().find(|(tick, _)| tick == id) {
					tick.1 = *on;
				}
			}
			Msg::Move(id, to) => {
				if let Some(from) = self.order.iter().position(|o| o == id) {
					let id = self.order.remove(from);
					self.order.insert(*to, id);
				}
			}
			Msg::Action(id, TileAction::Remove) => self.order.retain(|o| o != id),
			_ => {}
		}
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([Element::from(self.grid()).width(Dim::Px(self.setup.width))])
			.padding(Padding::all(Space::S2))
			.align(Align::Start)
	}

	fn title(&self) -> UiText {
		text("Tiles")
	}
}

fn lab(setup: Setup) -> Harness<Lab> {
	lab_in(setup, "en-CA")
}

fn lab_in(setup: Setup, locale: &str) -> Harness<Lab> {
	let wrap = matches!(setup.layout, TileLayout::Wrap { .. });
	let height = if wrap { 360.0 } else { 190.0 };
	let width = f64::from(setup.width) + 16.0;
	let mut ui = Harness::builder()
		.size(width, height)
		.locale(locale)
		.build(Lab::new(setup));
	ui.describe();
	ui
}

fn centre(rect: Rect) -> Point {
	Point::new((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0)
}

/// The middle of the tile `id`'s box.
fn at(ui: &mut Harness<Lab>, id: ItemId) -> Point {
	centre(ui.rect_named(&format!("Page {id}")))
}

/// Focuses the grid with Tab, so the keys reach it.
fn focus(ui: &mut Harness<Lab>) {
	ui.tab();
}

fn press(ui: &mut Harness<Lab>, key: Key) {
	ui.press(key);
}

fn ctrl() -> Modifiers {
	Modifiers {
		ctrl: true,
		..Modifiers::NONE
	}
}

fn shift() -> Modifiers {
	Modifiers {
		shift: true,
		..Modifiers::NONE
	}
}

// --- Layout -----------------------------------------------------------------------------------

#[test]
fn a_wrapped_grid_fits_columns_to_the_width() {
	let mut ui = lab(Setup::wrap(5));
	let (a, b, c, d) = (
		ui.rect_named("Page 1"),
		ui.rect_named("Page 2"),
		ui.rect_named("Page 3"),
		ui.rect_named("Page 4"),
	);
	assert_eq!(a.y0, b.y0, "tiles one and two share a row");
	assert_eq!(
		b.y0, c.y0,
		"so does the third: three columns of at least 120 px"
	);
	assert!(d.y0 > a.y1, "the fourth starts the next row");
	assert_eq!(d.x0, a.x0, "under the first");
	assert!(b.x0 >= a.x1, "tiles do not overlap");
}

#[test]
fn a_narrower_grid_has_fewer_columns() {
	let mut ui = lab(Setup {
		width: 260.0,
		..Setup::wrap(3)
	});
	let (a, b, c) = (
		ui.rect_named("Page 1"),
		ui.rect_named("Page 2"),
		ui.rect_named("Page 3"),
	);
	assert_eq!(a.y0, b.y0);
	assert!(c.y0 > a.y1, "two columns at 260 px");
}

// --- Keys -------------------------------------------------------------------------------------

#[test]
fn arrows_move_in_two_dimensions_in_a_wrapped_grid() {
	let mut ui = lab(Setup::wrap(8));
	focus(&mut ui);
	assert!(
		ui.app().selected().is_empty(),
		"Tab highlights the first tile without selecting it"
	);
	press(&mut ui, Key::ArrowRight);
	assert_eq!(ui.app().selected(), vec![2]);
	press(&mut ui, Key::ArrowRight);
	assert_eq!(ui.app().selected(), vec![3]);
	press(&mut ui, Key::ArrowDown);
	assert_eq!(ui.app().selected(), vec![6], "down is one row of three");
	press(&mut ui, Key::ArrowLeft);
	assert_eq!(ui.app().selected(), vec![5]);
	press(&mut ui, Key::ArrowUp);
	assert_eq!(ui.app().selected(), vec![2]);
	press(&mut ui, Key::ArrowUp);
	assert_eq!(ui.app().selected(), vec![2], "up from the first row stays");
}

#[test]
fn down_from_above_a_short_last_row_goes_to_the_last_tile() {
	let mut ui = lab(Setup::wrap(8));
	focus(&mut ui);
	press(&mut ui, Key::Home);
	for _ in 0..2 {
		press(&mut ui, Key::ArrowRight);
	}
	assert_eq!(ui.app().selected(), vec![3]);
	press(&mut ui, Key::ArrowDown);
	press(&mut ui, Key::ArrowDown);
	assert_eq!(
		ui.app().selected(),
		vec![8],
		"tile 9 does not exist, so the last tile"
	);
	press(&mut ui, Key::ArrowDown);
	assert_eq!(
		ui.app().selected(),
		vec![8],
		"and there is nothing below it"
	);
}

#[test]
fn home_end_and_the_page_keys_move_a_screen() {
	let mut ui = lab(Setup::wrap(30));
	focus(&mut ui);
	press(&mut ui, Key::End);
	assert_eq!(ui.app().selected(), vec![30]);
	press(&mut ui, Key::Home);
	assert_eq!(ui.app().selected(), vec![1]);
	press(&mut ui, Key::PageDown);
	let after = ui.app().selected()[0];
	assert!(
		after > 1 && after < 30,
		"a page is part of the grid: {after}"
	);
	press(&mut ui, Key::PageUp);
	assert_eq!(ui.app().selected(), vec![1]);
}

#[test]
fn a_strip_moves_with_left_and_right_only() {
	let mut ui = lab(Setup::strip(6));
	focus(&mut ui);
	press(&mut ui, Key::ArrowRight);
	assert_eq!(ui.app().selected(), vec![2]);
	press(&mut ui, Key::ArrowDown);
	press(&mut ui, Key::ArrowUp);
	assert_eq!(
		ui.app().selected(),
		vec![2],
		"up and down are not the strip's"
	);
	press(&mut ui, Key::ArrowLeft);
	assert_eq!(ui.app().selected(), vec![1]);
	press(&mut ui, Key::End);
	assert_eq!(ui.app().selected(), vec![6]);
}

#[test]
fn right_to_left_swaps_the_arrows_and_starts_at_the_right() {
	let mut ui = lab_in(Setup::strip(6), "ar-XB");
	let (first, second) = (ui.rect_named("Page 1"), ui.rect_named("Page 2"));
	assert!(first.x0 > second.x0, "the first tile is at the right");
	focus(&mut ui);
	press(&mut ui, Key::ArrowLeft);
	assert_eq!(
		ui.app().selected(),
		vec![2],
		"Left goes to the next tile when reading right to left"
	);
	press(&mut ui, Key::ArrowRight);
	assert_eq!(ui.app().selected(), vec![1]);
}

#[test]
fn a_multi_grid_extends_with_shift_and_selects_all() {
	let mut ui = lab(Setup {
		mode: SelectMode::Multi,
		..Setup::wrap(8)
	});
	focus(&mut ui);
	press(&mut ui, Key::Home);
	ui.press_with(Key::ArrowRight, shift());
	ui.press_with(Key::ArrowRight, shift());
	assert_eq!(ui.app().selected(), vec![1, 2, 3]);
	ui.press_with(Key::Character("a".into()), ctrl());
	assert_eq!(ui.app().selected().len(), 8);
}

#[test]
fn space_ticks_a_tile_with_a_tick_and_selects_one_without() {
	let mut ui = lab(Setup {
		mode: SelectMode::Multi,
		..Setup::wrap(4)
	});
	focus(&mut ui);
	press(&mut ui, Key::Home);
	press(&mut ui, Key::Space);
	assert!(
		ui.app().log.contains(&Msg::Toggle(1, false)),
		"tile 1 was ticked, so Space unticks it: {:?}",
		ui.app().log
	);
	let mut ui = {
		let mut lab = Lab::new(Setup {
			mode: SelectMode::Multi,
			..Setup::wrap(3)
		});
		lab.ticks.clear();
		Harness::builder().size(416.0, 360.0).build(lab)
	};
	ui.describe();
	focus(&mut ui);
	press(&mut ui, Key::Home);
	assert_eq!(ui.app().selected(), vec![1], "a move selects");
	press(&mut ui, Key::Space);
	assert!(
		ui.app().selected().is_empty(),
		"no tick, so Space toggles the selection"
	);
	press(&mut ui, Key::Space);
	assert_eq!(ui.app().selected(), vec![1]);
}

#[test]
fn enter_and_a_double_click_activate() {
	let mut ui = lab(Setup::wrap(4));
	focus(&mut ui);
	press(&mut ui, Key::ArrowRight);
	press(&mut ui, Key::Enter);
	assert_eq!(ui.app().log.last(), Some(&Msg::Activate(2)));
	let mut ui = lab(Setup::wrap(4));
	let target = at(&mut ui, 3);
	// Away from the tick and the corners.
	let target = Point::new(target.x, target.y + 10.0);
	ui.click(target.x, target.y);
	assert!(
		!ui.app().log.contains(&Msg::Activate(3)),
		"one click selects only"
	);
	ui.click(target.x, target.y);
	assert!(
		ui.app().log.contains(&Msg::Activate(3)),
		"the second press is a double-click"
	);
}

#[test]
fn delete_removes_only_when_the_action_is_offered() {
	let mut ui = lab(Setup::wrap(4));
	focus(&mut ui);
	press(&mut ui, Key::Home);
	press(&mut ui, Key::Delete);
	assert!(!ui.app().log.iter().any(|m| matches!(m, Msg::Action(..))));
	let mut ui = lab(Setup {
		actions: vec![TileAction::Rotate, TileAction::Remove],
		..Setup::wrap(4)
	});
	focus(&mut ui);
	press(&mut ui, Key::ArrowRight);
	press(&mut ui, Key::Delete);
	assert_eq!(
		ui.app().log.last(),
		Some(&Msg::Action(2, TileAction::Remove))
	);
	assert_eq!(ui.app().order, vec![1, 3, 4]);
}

// --- Pointer ----------------------------------------------------------------------------------

#[test]
fn a_click_selects_and_ctrl_and_shift_extend_in_a_multi_grid() {
	let mut ui = lab(Setup {
		mode: SelectMode::Multi,
		..Setup::wrap(6)
	});
	let (a, b, d) = (at(&mut ui, 1), at(&mut ui, 2), at(&mut ui, 4));
	let down = |p: Point| (p.x, p.y + 12.0);
	let a = down(a);
	ui.click(a.0, a.1);
	assert_eq!(ui.app().selected(), vec![1]);
	let b = down(b);
	ui.click_with(b.0, b.1, ctrl());
	assert_eq!(ui.app().selected(), vec![1, 2]);
	let d = down(d);
	ui.click_with(d.0, d.1, shift());
	assert_eq!(
		ui.app().selected(),
		vec![2, 3, 4],
		"a range from the anchor, which the Ctrl-click moved to tile two"
	);
}

#[test]
fn a_click_on_the_tick_toggles_it_and_leaves_the_selection() {
	let mut ui = lab(Setup::wrap(3));
	let tile = ui.rect_named("Page 1");
	// The tick is at the top start corner of the picture: 8 px of padding and 4 px of corner in.
	let tick = Point::new(tile.x0 + 8.0 + 4.0 + 9.0, tile.y0 + 8.0 + 4.0 + 9.0);
	ui.click(tick.x, tick.y);
	assert_eq!(ui.app().log, vec![Msg::Toggle(1, false)]);
	assert!(ui.app().selected().is_empty());
}

#[test]
fn action_buttons_show_on_hover_and_work_by_pointer() {
	let mut ui = lab(Setup {
		actions: vec![TileAction::Rotate, TileAction::Remove],
		..Setup::wrap(3)
	});
	assert_eq!(
		ui.names()
			.iter()
			.filter(|name| name.starts_with("Rotate "))
			.count(),
		3,
		"every tile names its buttons to assistive technology"
	);
	ui.click_named("Remove Page 2");
	assert_eq!(
		ui.app().log.last(),
		Some(&Msg::Action(2, TileAction::Remove))
	);
	ui.click_named("Rotate Page 1");
	assert_eq!(
		ui.app().log.last(),
		Some(&Msg::Action(1, TileAction::Rotate))
	);
}

// --- Reordering -------------------------------------------------------------------------------

fn reorderable(count: u64) -> Setup {
	Setup {
		reorderable: true,
		..Setup::strip(count)
	}
}

#[test]
fn ctrl_and_an_arrow_move_the_tile_when_reorderable() {
	let mut ui = lab(reorderable(5));
	focus(&mut ui);
	press(&mut ui, Key::ArrowRight);
	ui.press_with(Key::ArrowRight, ctrl());
	assert_eq!(ui.app().moves(), vec![(2, 2)]);
	assert_eq!(ui.app().order, vec![1, 3, 2, 4, 5]);
	ui.press_with(Key::ArrowLeft, ctrl());
	assert_eq!(
		ui.app().order,
		vec![1, 2, 3, 4, 5],
		"the highlight followed the tile"
	);
	let mut fixed = lab(Setup::strip(5));
	focus(&mut fixed);
	press(&mut fixed, Key::ArrowRight);
	fixed.press_with(Key::ArrowRight, ctrl());
	assert!(
		fixed.app().moves().is_empty(),
		"not reorderable, nothing moves"
	);
}

#[test]
fn a_drag_moves_a_tile_to_where_it_is_dropped() {
	let mut ui = lab(reorderable(5));
	let from = at(&mut ui, 1);
	let to = at(&mut ui, 3);
	let to = Point::new(to.x + 20.0, from.y);
	ui.drag(from, to, 6);
	assert_eq!(
		ui.app().moves(),
		vec![(1, 2)],
		"dropped past the middle of tile three"
	);
	assert_eq!(ui.app().order, vec![2, 3, 1, 4, 5]);
	assert!(ui.app().selected().is_empty(), "a drag selects nothing");
}

#[test]
fn a_drag_to_the_start_lands_first() {
	let mut ui = lab(reorderable(5));
	let from = at(&mut ui, 3);
	let first = ui.rect_named("Page 1");
	ui.drag(from, Point::new(first.x0 + 2.0, from.y), 6);
	assert_eq!(ui.app().moves(), vec![(3, 0)]);
}

#[test]
fn a_drag_that_is_interrupted_moves_nothing() {
	let mut ui = lab(reorderable(5));
	let from = at(&mut ui, 1);
	let to = at(&mut ui, 3);
	ui.press_pointer(from.x, from.y);
	for step in 1..=6 {
		let x = from.x + (to.x - from.x) * f64::from(step) / 6.0;
		ui.hover(x, from.y);
	}
	assert_eq!(ui.cursor(), CursorShape::Grabbing, "a drag is under way");
	ui.event(Event::InputInterrupted);
	assert!(
		ui.app().moves().is_empty(),
		"the interruption is not a drop"
	);
	ui.hover(to.x, from.y);
	assert!(ui.app().moves().is_empty());
	assert_eq!(ui.app().order, vec![1, 2, 3, 4, 5]);
	assert_ne!(ui.cursor(), CursorShape::Grabbing, "the drag is over");
	// The next press starts clean.
	ui.click(from.x, from.y + 10.0);
	assert!(ui.app().moves().is_empty());
}

#[test]
fn a_window_that_loses_the_focus_ends_a_drag_without_a_move() {
	let mut ui = lab(reorderable(5));
	let from = at(&mut ui, 1);
	let to = at(&mut ui, 3);
	ui.press_pointer(from.x, from.y);
	ui.hover(to.x, from.y);
	ui.window_focus(false);
	assert!(ui.app().moves().is_empty());
}

#[test]
fn escape_puts_a_drag_back() {
	let mut ui = lab(reorderable(5));
	let from = at(&mut ui, 1);
	let to = at(&mut ui, 3);
	ui.press_pointer(from.x, from.y);
	ui.hover(from.x + 30.0, from.y);
	ui.hover(to.x, from.y);
	press(&mut ui, Key::Escape);
	ui.release_pointer(to.x, from.y);
	assert!(ui.app().moves().is_empty());
	assert!(
		ui.app().selected().is_empty(),
		"the release after a drag is not a click"
	);
}

#[test]
fn a_release_outside_the_grid_moves_nothing() {
	let mut ui = lab(reorderable(5));
	let from = at(&mut ui, 1);
	ui.press_pointer(from.x, from.y);
	ui.hover(from.x + 60.0, from.y);
	ui.hover(from.x + 60.0, 185.0);
	ui.release_pointer(from.x + 60.0, 185.0);
	assert!(ui.app().moves().is_empty());
}

#[test]
fn a_press_that_never_travels_far_is_a_click() {
	let mut ui = lab(reorderable(5));
	let from = at(&mut ui, 2);
	let from = Point::new(from.x, from.y + 12.0);
	ui.press_pointer(from.x, from.y);
	ui.hover(from.x + 2.0, from.y);
	ui.release_pointer(from.x + 2.0, from.y);
	assert!(ui.app().moves().is_empty());
	assert_eq!(ui.app().selected(), vec![2]);
}

// --- Scrolling --------------------------------------------------------------------------------

#[test]
fn a_strip_keeps_the_highlighted_tile_in_view() {
	let mut ui = lab(Setup::strip(20));
	focus(&mut ui);
	press(&mut ui, Key::End);
	let last = ui.rect_named("Page 20");
	assert!(
		last.x1 <= 416.0 + 0.5,
		"the last tile is inside the window: {last:?}"
	);
	assert!(
		last.x1 > 300.0 && last.width() > 20.0,
		"and visible: {last:?}"
	);
	press(&mut ui, Key::Home);
	let first = ui.rect_named("Page 1");
	assert!(first.x0 >= 8.0 - 0.5, "back at the start: {first:?}");
	for _ in 0..8 {
		press(&mut ui, Key::ArrowRight);
	}
	let ninth = ui.rect_named("Page 9");
	assert!(ninth.x0 >= 0.0 && ninth.x1 <= 416.0 + 0.5, "{ninth:?}");
}

#[test]
fn shift_and_the_wheel_scroll_a_strip_sideways() {
	let mut ui = lab(Setup::strip(20));
	let before = ui.rect_named("Page 1").x1;
	ui.wheel(200.0, 80.0, 0.0, 40.0);
	assert_eq!(
		ui.rect_named("Page 1").x1,
		before,
		"a plain wheel is left to what is around"
	);
	ui.event(Event::ModifiersChanged(shift()));
	ui.wheel(200.0, 80.0, 0.0, 40.0);
	ui.event(Event::ModifiersChanged(Modifiers::NONE));
	assert!(
		ui.rect_named("Page 1").x1 < before,
		"shift turns it sideways"
	);
}

#[test]
fn a_wrapped_grid_given_a_short_box_scrolls_itself_and_follows_the_keys() {
	let mut ui = lab(Setup::wrap(30));
	focus(&mut ui);
	press(&mut ui, Key::End);
	let last = ui.rect_named("Page 30");
	assert!(
		last.y1 <= 360.0 + 0.5 && last.y1 > 100.0,
		"the last row came into view: {last:?}"
	);
}

// --- Empty, accessibility, cursor -------------------------------------------------------------

#[test]
fn an_empty_grid_has_no_options_and_one_stop() {
	let mut ui = lab(Setup::wrap(0));
	let update = ui.accessibility();
	assert!(
		!update
			.nodes
			.iter()
			.any(|(_, node)| node.role() == Role::ListBoxOption)
	);
	focus(&mut ui);
	press(&mut ui, Key::ArrowRight);
	assert!(ui.app().log.is_empty());
}

#[test]
fn the_tree_names_every_visible_tile_and_its_buttons() {
	let mut ui = lab(Setup {
		mode: SelectMode::Multi,
		actions: vec![TileAction::Rotate, TileAction::Remove],
		detail: true,
		..Setup::wrap(5)
	});
	focus(&mut ui);
	press(&mut ui, Key::Home);
	press(&mut ui, Key::ArrowRight);
	let update = ui.accessibility();
	let list = update
		.nodes
		.iter()
		.find(|(_, node)| node.role() == Role::ListBox)
		.expect("a list box");
	assert_eq!(list.1.label(), Some("Pages"));
	assert!(list.1.is_multiselectable());
	let options: Vec<_> = update
		.nodes
		.iter()
		.filter(|(_, node)| node.role() == Role::ListBoxOption)
		.collect();
	assert_eq!(options.len(), 5);
	let second = &options[1].1;
	assert_eq!(second.label(), Some("Page 2"));
	assert_eq!(second.position_in_set(), Some(2));
	assert_eq!(second.size_of_set(), Some(5));
	assert_eq!(second.is_selected(), Some(true));
	assert_eq!(second.description(), Some("A4, colour"));
	assert_eq!(second.toggled(), Some(Toggled::False));
	assert_eq!(options[0].1.toggled(), Some(Toggled::True));
	assert_eq!(list.1.active_descendant(), Some(options[1].0));
	let buttons: Vec<_> = update
		.nodes
		.iter()
		.filter(|(_, node)| node.role() == Role::Button)
		.filter_map(|(_, node)| node.label())
		.collect();
	assert!(buttons.contains(&"Rotate Page 3") && buttons.contains(&"Remove Page 5"));
}

#[test]
fn the_cursor_shows_what_can_be_done() {
	let mut ui = lab(Setup {
		actions: vec![TileAction::Remove],
		reorderable: true,
		..Setup::wrap(4)
	});
	let tile = at(&mut ui, 1);
	ui.hover(tile.x, tile.y + 12.0);
	assert_eq!(ui.cursor(), CursorShape::Grab, "a tile that can be moved");
	let remove = centre(ui.rect_named("Remove Page 1"));
	ui.hover(remove.x, remove.y);
	assert_eq!(ui.cursor(), CursorShape::Pointer, "a button");
	ui.hover(2.0, 2.0);
	assert_eq!(ui.cursor(), CursorShape::Default);
}

// --- Goldens ----------------------------------------------------------------------------------

fn golden(ui: &mut Harness<Lab>, name: &str) {
	ui.assert_png(&format!("widgets/{name}"), 1.0)
		.assert_png(&format!("widgets/{name}"), 2.0)
		.assert_a11y(&format!("widgets/{name}"));
}

fn gold_setup(count: u64) -> Setup {
	Setup {
		mode: SelectMode::Multi,
		detail: true,
		..Setup::wrap(count)
	}
}

#[test]
fn goldens_none_one_and_five_tiles() {
	golden(&mut lab(gold_setup(0)), "tile_grid-none");
	let mut one = lab(gold_setup(1));
	one.dispatch(Msg::Select(Selection::single(1)));
	golden(&mut one, "tile_grid-one");
	let mut five = lab(Setup {
		actions: vec![TileAction::Rotate],
		..gold_setup(5)
	});
	five.dispatch(Msg::Select(Selection::of([2, 3])));
	golden(&mut five, "tile_grid-five");
}

#[test]
fn golden_a_strip_that_overflows() {
	let mut ui = lab(Setup {
		reorderable: true,
		detail: true,
		actions: vec![TileAction::Rotate, TileAction::Remove],
		..Setup::strip(12)
	});
	ui.dispatch(Msg::Select(Selection::single(3)));
	focus(&mut ui);
	for _ in 0..4 {
		press(&mut ui, Key::ArrowRight);
	}
	golden(&mut ui, "tile_grid-strip");
}

#[test]
fn golden_hover_shows_the_actions() {
	let mut ui = lab(Setup {
		actions: vec![TileAction::Rotate, TileAction::Remove],
		..gold_setup(5)
	});
	ui.dispatch(Msg::Select(Selection::single(1)));
	let tile = at(&mut ui, 2);
	ui.hover(tile.x, tile.y + 20.0);
	golden(&mut ui, "tile_grid-hover");
}

#[test]
fn golden_a_drag_in_progress() {
	let mut ui = lab(Setup {
		reorderable: true,
		..Setup::strip(8)
	});
	let from = at(&mut ui, 2);
	let to = at(&mut ui, 3);
	ui.press_pointer(from.x, from.y);
	ui.hover(from.x + 40.0, from.y);
	ui.hover(to.x, to.y);
	ui.assert_png("widgets/tile_grid-drag", 1.0);
	ui.event(Event::InputInterrupted);
}

#[test]
fn goldens_right_to_left_and_pseudo_locale() {
	let mut rtl = lab_in(
		Setup {
			actions: vec![TileAction::Rotate],
			..gold_setup(5)
		},
		"ar-XB",
	);
	rtl.dispatch(Msg::Select(Selection::single(2)));
	golden(&mut rtl, "tile_grid-ar-xb");
	let mut strip = lab_in(
		Setup {
			reorderable: true,
			..Setup::strip(8)
		},
		"ar-XB",
	);
	strip.dispatch(Msg::Select(Selection::single(2)));
	golden(&mut strip, "tile_grid-strip-ar-xb");
	let mut accented = lab_in(
		Setup {
			actions: vec![TileAction::Remove],
			..gold_setup(4)
		},
		"en-XA",
	);
	golden(&mut accented, "tile_grid-en-xa");
}

// --- Speed ------------------------------------------------------------------------------------

/// A key step over 200 tiles with pictures, 1280 by 800 at 1x, drawn on the CPU backend's fast
/// mode: the key, `update`, the view, layout, painting and the raster. Only a release build holds
/// the figure; a debug build runs a few steps so the path stays exercised.
#[test]
fn a_key_step_over_200_tiles_takes_8_ms_or_less() {
	const W: f64 = 1280.0;
	const H: f64 = 800.0;
	let mut ui = Harness::builder().size(W, H).build(Lab::new(Setup {
		width: 1200.0,
		detail: true,
		mode: SelectMode::Multi,
		..Setup::wrap(200)
	}));
	let mut backend = CpuBackend::fast();
	let mut draw = |ui: &mut Harness<Lab>| {
		let list = ui.runtime().frame();
		backend
			.render(list, Target::from_logical(W, H, 1.0))
			.expect("the CPU draws");
	};
	ui.describe();
	draw(&mut ui);
	focus(&mut ui);
	let frames = if cfg!(debug_assertions) { 6 } else { 300 };
	let mut times: Vec<f64> = (0..frames)
		.map(|step| {
			let key = match step % 4 {
				0 => Key::ArrowRight,
				1 => Key::ArrowDown,
				2 => Key::ArrowLeft,
				_ => Key::ArrowUp,
			};
			let begin = Instant::now();
			ui.press(key);
			draw(&mut ui);
			begin.elapsed().as_secs_f64() * 1000.0
		})
		.collect();
	times.sort_by(f64::total_cmp);
	let median = times[times.len() / 2];
	let p95 = times[times.len() * 95 / 100];
	let max = times[times.len() - 1];
	eprintln!(
		"tile grid key step: median {median:.3} ms, p95 {p95:.3} ms, max {max:.3} ms (budget p95 8 ms)"
	);
	if !cfg!(debug_assertions) {
		assert!(p95 <= 8.0, "p95 {p95:.3} ms is over the 8 ms budget");
	}
}

// --- Large text -------------------------------------------------------------------------------

#[test]
fn tile_captions_make_room_at_200_percent_text() {
	let mut setup = Setup::wrap(4);
	setup.detail = true;
	let mut ui = lab(setup);
	let normal = ui.rect_named("Page 1").height();
	ui.event(Event::Appearance(lintel_core::appearance::Appearance {
		text_scale: 2.0,
		..Default::default()
	}));
	ui.describe();
	let large = ui.rect_named("Page 1").height();
	assert!(
		large > normal + 28.0,
		"the caption and detail lines grow with the text: {normal} then {large}"
	);
	ui.assert_png("widgets/tile_grid-text-200", 1.0);
}
