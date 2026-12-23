// The tile grid and strip.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The tile grid and strip: pictures with a caption, a tick and a badge, in a wrapping grid or in
//! one scrolling row.
//!
//! One widget draws, scrolls and describes every tile (as [`crate::list::List`] does for rows) and
//! is one Tab stop. The app owns the tiles, their order and the [`Selection`]; the widget sends
//! what the person did.
//!
//! - **Tiles.** A [`Tile`] has a picture (an [`Image`], which may be a snapshot of a
//!   [`lintel_scene::LiveImage`]), a caption, an optional detail line, an optional tick (`checked`),
//!   an optional badge and the name and description assistive technology reads. The picture is
//!   drawn contained and smooth on `surface.deep`, never tinted.
//! - **Layouts.** [`TileLayout::Wrap`] fills the width with as many columns as fit `min_width` and
//!   grows tall, so a surrounding scroll view scrolls it; given a height smaller than its content
//!   (a flex child that shrinks) it scrolls itself. [`TileLayout::Strip`] is one row of fixed
//!   height that scrolls sideways along the reading direction and keeps the highlighted tile in
//!   view.
//! - **Selection.** Single or multi ([`TileGrid::mode`]), by click, Shift and Ctrl ranges as in a
//!   list, and by the keyboard. The tick is separate from the selection: Space flips the tick of a
//!   tile that has one (`on_toggle`), and the selection of one that does not.
//! - **Keyboard.** Arrows move in two dimensions (in the strip, Left and Right only; they swap in
//!   right to left), Home and End, Page Up and Page Down by a screen, Space, Enter (`on_activate`),
//!   Delete (`Remove`, when offered), Ctrl and the arrows move the tile when it is
//!   [`reorderable`](TileGrid::reorderable), Escape puts a drag back.
//! - **Pointer.** A click selects, a double-click activates, a click on the tick toggles it, a click
//!   on an action button sends the action, and a drag past 3 px moves a tile in a reorderable
//!   grid. The drop is committed when the button comes up over the grid; a drag cut short by
//!   [`lintel_core::event::Event::InputInterrupted`], by Escape or by releasing outside the grid
//!   moves nothing.
//! - **Accessibility.** A list box named by the label, an option per visible tile with its name,
//!   description, position, set size, selected and ticked state, and a button node per offered
//!   action named "Rotate {name}" or "Remove {name}". The highlighted tile is the active
//!   descendant.

use std::ops::Range;
use std::rc::Rc;

use accesskit::{Action, Node, NodeId, Orientation, Role, Toggled};
use lintel_core::a11y::node_id;
use lintel_core::cursor::{CursorCx, CursorShape};
use lintel_core::element::Element;
use lintel_core::event::{Key, KeyEvent, PointerButton, WidgetEvent};
use lintel_core::geometry::{BezPath, Point, Rect, Size};
use lintel_core::layout::Dim;
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::{Direction, UiText, msg, t};
use lintel_scene::Shape;
use lintel_scene::image::{Image, ImageFilter};
use lintel_tokens::{Rgba, Theme};

use crate::button::paint_glyph;
use crate::ribbon::RibbonIcon;
use crate::selection::Gesture;
pub use crate::selection::{ItemId, SelectMode, Selection};

/// How far from the end edge the scrollbar gutter reaches: the view's own end padding, so it never
/// overlaps the tiles (the scroll view's value).
const GUTTER: f64 = 16.0;

/// How far the thumb's outer edge is from the view's end edge.
const THUMB_INSET: f64 = 10.0;

/// The shortest scrollbar thumb.
const MIN_THUMB: f64 = 24.0;

/// How far the pointer travels before a press becomes a drag.
const DRAG_SLOP: f64 = 3.0;

/// How near the viewport's edge a drag scrolls, and how far each move scrolls.
const EDGE: f64 = 24.0;
const EDGE_STEP: f64 = 16.0;

/// The side of an action button and of the tick box.
const BUTTON: f64 = 24.0;
const TICK: f64 = 18.0;

/// Where the tick, the badge and the buttons sit from the picture's corners.
const CORNER: f64 = 4.0;

/// How many rows tall an empty grid is.
const EMPTY_ROWS: f64 = 3.0;

/// One tile.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
	/// What names the tile: stable across reordering and filtering, chosen by the app.
	pub id: ItemId,
	/// The picture, drawn contained and smooth on `surface.deep`.
	pub picture: Option<Image>,
	/// The line under the picture.
	pub caption: UiText,
	/// A muted line under the caption: a size, a mode.
	pub detail: Option<UiText>,
	/// `Some` gives the tile a tick box at the top start corner, ticked when `true`.
	pub checked: Option<bool>,
	/// A short label beside the tick: a number, a state.
	pub badge: Option<UiText>,
	/// What assistive technology calls the tile.
	pub name: UiText,
	/// What assistive technology reads after the name; the detail when absent.
	pub description: Option<UiText>,
}

impl Tile {
	/// A tile named `id` whose name and caption are both `name`.
	pub fn new(id: ItemId, name: UiText) -> Tile {
		Tile {
			id,
			picture: None,
			caption: name.clone(),
			detail: None,
			checked: None,
			badge: None,
			name,
			description: None,
		}
	}

	/// Sets the picture.
	pub fn picture(mut self, picture: Image) -> Tile {
		self.picture = Some(picture);
		self
	}

	/// Sets the caption, when it should differ from the name.
	pub fn caption(mut self, caption: UiText) -> Tile {
		self.caption = caption;
		self
	}

	/// Sets the detail line.
	pub fn detail(mut self, detail: UiText) -> Tile {
		self.detail = Some(detail);
		self
	}

	/// Gives the tile a tick box, ticked or not.
	pub fn checked(mut self, checked: bool) -> Tile {
		self.checked = Some(checked);
		self
	}

	/// Sets the badge.
	pub fn badge(mut self, badge: UiText) -> Tile {
		self.badge = Some(badge);
		self
	}

	/// Sets the description assistive technology reads.
	pub fn description(mut self, description: UiText) -> Tile {
		self.description = Some(description);
		self
	}
}

/// A small button a tile offers while it is hovered or highlighted.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TileAction {
	/// Turn the tile's picture a quarter.
	Rotate,
	/// Take the tile away. Delete does the same from the keyboard.
	Remove,
}

impl TileAction {
	fn icon(self) -> RibbonIcon {
		match self {
			TileAction::Rotate => RibbonIcon::RotateRight,
			TileAction::Remove => RibbonIcon::Remove,
		}
	}

	fn label(self, name: &UiText) -> UiText {
		let key = match self {
			TileAction::Rotate => msg::TILE_GRID_ROTATE,
			TileAction::Remove => msg::TILE_GRID_REMOVE,
		};
		t(key).arg("name", name.resolve())
	}
}

/// How the tiles are laid out.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum TileLayout {
	/// As many columns as fit tiles at least `min_width` wide; the tiles share the width.
	Wrap {
		/// The narrowest a tile may be, in logical pixels.
		min_width: f32,
	},
	/// One row of tiles `height` tall, scrolling sideways.
	Strip {
		/// The tile's height, in logical pixels.
		height: f32,
	},
}

type Change<T, Msg> = Rc<dyn Fn(T) -> Msg>;

/// A grid or strip of tiles.
pub struct TileGrid<Msg> {
	label: UiText,
	layout: TileLayout,
	tiles: Vec<Tile>,
	mode: SelectMode,
	selection: Selection,
	actions: Vec<TileAction>,
	reorderable: bool,
	empty: Option<UiText>,
	on_change: Option<Change<Selection, Msg>>,
	on_activate: Option<Change<ItemId, Msg>>,
	on_toggle: Option<Rc<dyn Fn(ItemId, bool) -> Msg>>,
	on_action: Option<Rc<dyn Fn(ItemId, TileAction) -> Msg>>,
	on_move: Option<Rc<dyn Fn(ItemId, usize) -> Msg>>,
}

impl<Msg: 'static> TileGrid<Msg> {
	/// A grid named `label` (what it holds, for assistive technology) showing `tiles`.
	pub fn new(label: UiText, layout: TileLayout, tiles: Vec<Tile>) -> Self {
		TileGrid {
			label,
			layout,
			tiles,
			mode: SelectMode::Single,
			selection: Selection::new(),
			actions: Vec::new(),
			reorderable: false,
			empty: None,
			on_change: None,
			on_activate: None,
			on_toggle: None,
			on_action: None,
			on_move: None,
		}
	}

	/// The selected tiles.
	pub fn selection(mut self, selection: &Selection) -> Self {
		self.selection = selection.clone();
		self
	}

	/// Whether one tile is selected at a time (the default) or any number. A check mode is treated
	/// as multi: ticks are the tiles' own.
	pub fn mode(mut self, mode: SelectMode) -> Self {
		self.mode = if mode == SelectMode::Check {
			SelectMode::Multi
		} else {
			mode
		};
		self
	}

	/// The buttons each tile offers, in order from the start to the end of its corner.
	pub fn actions(mut self, actions: &[TileAction]) -> Self {
		self.actions = actions.to_vec();
		self
	}

	/// Whether tiles can be moved, by drag and by Ctrl and the arrows.
	pub fn reorderable(mut self, on: bool) -> Self {
		self.reorderable = on;
		self
	}

	/// What shows while there are no tiles.
	pub fn empty_text(mut self, text: UiText) -> Self {
		self.empty = Some(text);
		self
	}

	/// What the app receives when the selection changes: the selection it should now hold.
	pub fn on_change(mut self, f: impl Fn(Selection) -> Msg + 'static) -> Self {
		self.on_change = Some(Rc::new(f));
		self
	}

	/// What the app receives when Enter is pressed on a tile, or it is double-clicked.
	pub fn on_activate(mut self, f: impl Fn(ItemId) -> Msg + 'static) -> Self {
		self.on_activate = Some(Rc::new(f));
		self
	}

	/// What the app receives when a tile's tick should flip (Space, a click on the tick): the tile
	/// and whether it should now be ticked.
	pub fn on_toggle(mut self, f: impl Fn(ItemId, bool) -> Msg + 'static) -> Self {
		self.on_toggle = Some(Rc::new(f));
		self
	}

	/// What the app receives when an action button is pressed, or Delete asks for `Remove`.
	pub fn on_action(mut self, f: impl Fn(ItemId, TileAction) -> Msg + 'static) -> Self {
		self.on_action = Some(Rc::new(f));
		self
	}

	/// What the app receives when a tile should move: its id and the position it should have
	/// among the tiles once it has been taken out and put back.
	pub fn on_move(mut self, f: impl Fn(ItemId, usize) -> Msg + 'static) -> Self {
		self.on_move = Some(Rc::new(f));
		self
	}

	fn strip(&self) -> bool {
		matches!(self.layout, TileLayout::Strip { .. })
	}

	fn has_detail(&self) -> bool {
		self.tiles.iter().any(|tile| tile.detail.is_some())
	}

	fn count(&self) -> usize {
		self.tiles.len()
	}

	fn index_of(&self, id: ItemId, hint: Option<usize>) -> Option<usize> {
		if let Some(hint) = hint
			&& self.tiles.get(hint).is_some_and(|tile| tile.id == id)
		{
			return Some(hint);
		}
		self.tiles.iter().position(|tile| tile.id == id)
	}

	/// The highlighted tile's position. A tile that has gone leaves the highlight at its place.
	fn active_index(&self, state: &TileState) -> Option<usize> {
		let (hint, id) = state.active?;
		self.index_of(id, Some(hint))
			.or_else(|| (self.count() > 0).then(|| hint.min(self.count() - 1)))
	}

	fn starting_tile(&self) -> Option<usize> {
		self.tiles
			.iter()
			.position(|tile| self.selection.contains(tile.id))
			.or_else(|| (self.count() > 0).then_some(0))
	}

	fn offers(&self, action: TileAction) -> bool {
		self.actions.contains(&action)
	}

	fn frame(
		&self,
		theme: &Theme,
		scale: f32,
		rect: Rect,
		rtl: bool,
		offsets: (f64, f64),
	) -> Frame {
		let detail = self.has_detail();
		let count = self.count();
		let mut m = Metrics::new(theme, scale, self.layout, rect.width().max(0.0), detail);
		let mut content = m.content(count, rect.width().max(0.0));
		// A wrapped grid that is taller than its box makes room for the bar and wraps again.
		if !m.strip && content.height > rect.height() {
			let narrow = (rect.width() - GUTTER).max(0.0);
			m = Metrics::new(theme, scale, self.layout, narrow, detail);
			content = m.content(count, narrow);
		}
		let max_x = if m.strip {
			(content.width - rect.width()).max(0.0)
		} else {
			0.0
		};
		let max_y = if m.strip {
			0.0
		} else {
			(content.height - rect.height()).max(0.0)
		};
		Frame {
			m,
			rect,
			rtl,
			off_x: offsets.0.clamp(0.0, max_x),
			off_y: offsets.1.clamp(0.0, max_y),
			max_x,
			max_y,
			content,
			count,
		}
	}

	fn frame_of(&self, cx: &mut EventCx<'_, Msg>) -> Frame {
		let state = cx.state_mut::<TileState>();
		let offsets = (state.offset_x, state.offset_y);
		self.frame(
			cx.theme(),
			cx.appearance().clamped_text_scale(),
			cx.rect(),
			cx.direction() == Direction::RightToLeft,
			offsets,
		)
	}

	fn emit_selection(&self, cx: &mut EventCx<'_, Msg>, next: Selection) {
		if next != self.selection
			&& let Some(on_change) = &self.on_change
		{
			cx.emit(on_change(next));
		}
	}

	fn select(&self, cx: &mut EventCx<'_, Msg>, gesture: Gesture) {
		let ids: Vec<ItemId> = self.tiles.iter().map(|tile| tile.id).collect();
		let next = self.selection.apply(self.mode, &ids, &|_| true, gesture);
		self.emit_selection(cx, next);
	}

	/// Makes `index` the highlighted tile and scrolls it into view.
	fn highlight(&self, cx: &mut EventCx<'_, Msg>, index: usize) {
		let Some(tile) = self.tiles.get(index) else {
			return;
		};
		cx.state_mut::<TileState>().active = Some((index, tile.id));
		self.reveal(cx, index);
	}

	/// Scrolls so that the tile at `index` is wholly in view.
	fn reveal(&self, cx: &mut EventCx<'_, Msg>, index: usize) {
		let frame = self.frame_of(cx);
		let (from, to) = frame.along(index);
		let state = cx.state_mut::<TileState>();
		if self.strip() {
			let delta = reveal(frame.off_x, frame.rect.width(), from, to);
			state.offset_x = (frame.off_x + delta).clamp(0.0, frame.max_x);
		} else {
			let delta = reveal(frame.off_y, frame.rect.height(), from, to);
			state.offset_y = (frame.off_y + delta).clamp(0.0, frame.max_y);
		}
		// A move of the tiles changes where assistive technology finds them.
		cx.request_layout();
		cx.request_repaint();
	}

	fn toggle_tick(&self, cx: &mut EventCx<'_, Msg>, index: usize) {
		if let (Some(tile), Some(on_toggle)) = (self.tiles.get(index), &self.on_toggle)
			&& let Some(checked) = tile.checked
		{
			cx.emit(on_toggle(tile.id, !checked));
		}
	}

	fn act(&self, cx: &mut EventCx<'_, Msg>, index: usize, action: TileAction) {
		if let (Some(tile), Some(on_action)) = (self.tiles.get(index), &self.on_action) {
			cx.emit(on_action(tile.id, action));
		}
	}
}

impl<Msg: 'static> From<TileGrid<Msg>> for Element<Msg> {
	fn from(grid: TileGrid<Msg>) -> Self {
		// A box shorter than the tiles scrolls them, so the grid may shrink to nothing.
		Element::new(grid).min_height(Dim::Px(0.0))
	}
}

// --- Geometry -------------------------------------------------------------------------------

/// The height of one line of the text style `token`.
/// `scale` is the appearance's text scale, which every text style is drawn at.
fn line_height(theme: &Theme, scale: f32, token: &str, fallback: f32) -> f64 {
	let height = theme
		.type_style(token)
		.map_or(theme.font_size.base * fallback, |style| {
			style.size * style.line_height
		});
	f64::from(height * scale).ceil()
}

/// What a tile measures, at one width.
#[derive(Copy, Clone, Debug)]
struct Metrics {
	strip: bool,
	cols: usize,
	tile_w: f64,
	tile_h: f64,
	gap: f64,
	pad: f64,
	inner: f64,
	pic_h: f64,
	caption_h: f64,
	detail_h: f64,
}

impl Metrics {
	fn new(theme: &Theme, scale: f32, layout: TileLayout, width: f64, detail: bool) -> Metrics {
		let gap = f64::from(theme.spacing.s2);
		let pad = f64::from(theme.spacing.s2);
		let inner = f64::from(theme.spacing.s1);
		let caption_h = line_height(theme, scale, "ui-base", 1.45);
		let detail_h = if detail {
			line_height(theme, scale, "ui-sm", 1.4)
		} else {
			0.0
		};
		let text = caption_h + detail_h;
		match layout {
			TileLayout::Wrap { min_width } => {
				let least = f64::from(min_width).max(1.0);
				let cols = (((width + gap) / (least + gap)).floor() as usize).max(1);
				let tile_w = ((width - gap * (cols - 1) as f64) / cols as f64).max(1.0);
				let pic_h = (tile_w - pad * 2.0).max(8.0);
				Metrics {
					strip: false,
					cols,
					tile_w,
					tile_h: pad + pic_h + inner + text + pad,
					gap,
					pad,
					inner,
					pic_h,
					caption_h,
					detail_h,
				}
			}
			TileLayout::Strip { height } => {
				let pic_h = (f64::from(height) - pad * 2.0 - inner - text).max(8.0);
				Metrics {
					strip: true,
					cols: usize::MAX,
					tile_w: pic_h + pad * 2.0,
					tile_h: f64::from(height).max(pad * 2.0 + inner + text + 8.0),
					gap,
					pad,
					inner,
					pic_h,
					caption_h,
					detail_h,
				}
			}
		}
	}

	fn rows(&self, count: usize) -> usize {
		if self.strip || count == 0 {
			usize::from(count > 0)
		} else {
			count.div_ceil(self.cols)
		}
	}

	/// The size of all the tiles together.
	fn content(&self, count: usize, width: f64) -> Size {
		if self.strip {
			let n = count as f64;
			let wide = if count == 0 {
				0.0
			} else {
				n * self.tile_w + (n - 1.0) * self.gap
			};
			Size::new(wide, self.tile_h)
		} else {
			let rows = self.rows(count) as f64;
			let tall = if count == 0 {
				0.0
			} else {
				rows * self.tile_h + (rows - 1.0) * self.gap
			};
			Size::new(width, tall)
		}
	}
}

/// Where the tiles are, for one grid at one size and scroll position.
struct Frame {
	m: Metrics,
	rect: Rect,
	rtl: bool,
	off_x: f64,
	off_y: f64,
	max_x: f64,
	max_y: f64,
	content: Size,
	count: usize,
}

/// Where a span `from` to `to` away from the start edge of `rect` lies, as left and right.
fn span(rect: Rect, rtl: bool, from: f64, to: f64) -> (f64, f64) {
	if rtl {
		(rect.x1 - to, rect.x1 - from)
	} else {
		(rect.x0 + from, rect.x0 + to)
	}
}

/// How far to scroll so that a span `from` to `to` lies inside a view `view` long scrolled by
/// `offset`: the least move, and a span longer than the view shows its start.
fn reveal(offset: f64, view: f64, from: f64, to: f64) -> f64 {
	if from < offset {
		from - offset
	} else if to > offset + view {
		(to - offset - view).min(from - offset)
	} else {
		0.0
	}
}

/// How far a drag near an end of the view scrolls: `start` and `end` are how far the pointer is
/// from each end, along the scrolling axis.
fn edge_step(start: f64, end: f64) -> f64 {
	if start < EDGE {
		-EDGE_STEP
	} else if end < EDGE {
		EDGE_STEP
	} else {
		0.0
	}
}

impl Frame {
	/// Tile `index`'s place as columns and rows.
	fn cell(&self, index: usize) -> (usize, usize) {
		if self.m.strip {
			(index, 0)
		} else {
			(index % self.m.cols, index / self.m.cols)
		}
	}

	/// The tile's start and end along the scrolling axis, in content coordinates.
	fn along(&self, index: usize) -> (f64, f64) {
		let (col, row) = self.cell(index);
		if self.m.strip {
			let from = col as f64 * (self.m.tile_w + self.m.gap);
			(from, from + self.m.tile_w)
		} else {
			let from = row as f64 * (self.m.tile_h + self.m.gap);
			(from, from + self.m.tile_h)
		}
	}

	fn tile_rect(&self, index: usize) -> Rect {
		let (col, row) = self.cell(index);
		let from = col as f64 * (self.m.tile_w + self.m.gap) - self.off_x;
		let (x0, x1) = span(self.rect, self.rtl, from, from + self.m.tile_w);
		let y = self.rect.y0 + row as f64 * (self.m.tile_h + self.m.gap) - self.off_y;
		Rect::new(x0, y, x1, y + self.m.tile_h)
	}

	/// What a tile may draw into: the grid's box less the gutter that holds the bar.
	fn clip(&self) -> Rect {
		if self.m.strip {
			Rect::new(
				self.rect.x0,
				self.rect.y0,
				self.rect.x1,
				self.rect.y1 - GUTTER,
			)
		} else {
			self.rect
		}
	}

	/// The tiles that may show.
	fn window(&self) -> Range<usize> {
		let m = &self.m;
		if self.count == 0 {
			return 0..0;
		}
		if m.strip {
			let step = m.tile_w + m.gap;
			let first = (self.off_x / step).floor() as usize;
			let last = ((self.off_x + self.rect.width()) / step).ceil() as usize;
			first.min(self.count)..last.min(self.count)
		} else {
			let step = m.tile_h + m.gap;
			let first = (self.off_y / step).floor() as usize;
			let last = ((self.off_y + self.rect.height()) / step).ceil() as usize;
			(first * m.cols).min(self.count)..(last * m.cols).min(self.count)
		}
	}

	fn tile_at(&self, pos: Point) -> Option<usize> {
		if !self.clip().contains(pos) {
			return None;
		}
		self.window()
			.find(|index| self.tile_rect(*index).contains(pos))
	}

	fn picture_rect(&self, tile: Rect) -> Rect {
		Rect::new(
			tile.x0 + self.m.pad,
			tile.y0 + self.m.pad,
			tile.x1 - self.m.pad,
			tile.y0 + self.m.pad + self.m.pic_h,
		)
	}

	fn tick_rect(&self, tile: Rect) -> Rect {
		let picture = self.picture_rect(tile);
		let (x0, x1) = span(picture, self.rtl, CORNER, CORNER + TICK);
		Rect::new(x0, picture.y0 + CORNER, x1, picture.y0 + CORNER + TICK)
	}

	/// The action buttons of a tile, the last at the end corner.
	fn action_rects(&self, tile: Rect, actions: &[TileAction]) -> Vec<(TileAction, Rect)> {
		let picture = self.picture_rect(tile);
		let width = picture.width();
		actions
			.iter()
			.rev()
			.enumerate()
			.map(|(place, action)| {
				let to = width - CORNER - place as f64 * (BUTTON + CORNER);
				let (x0, x1) = span(picture, self.rtl, to - BUTTON, to);
				(
					*action,
					Rect::new(x0, picture.y0 + CORNER, x1, picture.y0 + CORNER + BUTTON),
				)
			})
			.collect()
	}

	/// The slot a tile dropped at `pos` would take: 0 is before the first tile, the count after
	/// the last.
	fn slot_at(&self, pos: Point) -> usize {
		for index in 0..self.count {
			let rect = self.tile_rect(index);
			if !self.m.strip {
				if pos.y < rect.y0 {
					return index;
				}
				if pos.y > rect.y1 {
					continue;
				}
			}
			let middle = (rect.x0 + rect.x1) / 2.0;
			let before = if self.rtl {
				pos.x > middle
			} else {
				pos.x < middle
			};
			if before {
				return index;
			}
		}
		self.count
	}

	/// The position a tile at `from` takes when dropped in `slot`.
	fn landing(from: usize, slot: usize) -> usize {
		if slot > from { slot - 1 } else { slot }
	}

	/// The thumb of the bar along the scrolling axis, with its track start, when the tiles
	/// overflow.
	fn thumb(&self) -> Option<Thumb> {
		let (along, max, track, content, offset) = if self.m.strip {
			(
				true,
				self.max_x,
				self.rect.width(),
				self.content.width,
				self.off_x,
			)
		} else {
			(
				false,
				self.max_y,
				self.rect.height(),
				self.content.height,
				self.off_y,
			)
		};
		if max <= 0.0 {
			return None;
		}
		let length = (track * track / content).clamp(MIN_THUMB.min(track), track);
		Some(Thumb {
			along,
			at: offset / max * (track - length),
			length,
			track,
			max,
		})
	}
}

/// The scrollbar's thumb: where it starts along its track and how long it is.
struct Thumb {
	/// Whether the bar runs sideways (the strip's), else up and down.
	along: bool,
	at: f64,
	length: f64,
	track: f64,
	max: f64,
}

impl Thumb {
	fn rect(&self, frame: &Frame) -> Rect {
		let rect = frame.rect;
		let width = 4.0;
		if self.along {
			let (x0, x1) = span(rect, frame.rtl, self.at, self.at + self.length);
			let y = rect.y1 - THUMB_INSET - width;
			Rect::new(x0, y, x1, y + width)
		} else {
			let x = if frame.rtl {
				rect.x0 + THUMB_INSET
			} else {
				rect.x1 - THUMB_INSET - width
			};
			Rect::new(
				x,
				rect.y0 + self.at,
				x + width,
				rect.y0 + self.at + self.length,
			)
		}
	}

	/// Where `pos` is along the track.
	fn position(&self, frame: &Frame, pos: Point) -> f64 {
		if !self.along {
			pos.y - frame.rect.y0
		} else if frame.rtl {
			frame.rect.x1 - pos.x
		} else {
			pos.x - frame.rect.x0
		}
	}

	/// The offset that puts the thumb's grab point under `along`.
	fn offset_for(&self, along: f64, grab: f64) -> f64 {
		let room = (self.track - self.length).max(1.0);
		((along - grab) / room).clamp(0.0, 1.0) * self.max
	}
}

// --- State ----------------------------------------------------------------------------------

/// What the pointer is over.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Hit {
	Tile(usize),
	Tick(usize),
	Action(usize, TileAction),
}

impl Hit {
	fn tile(self) -> usize {
		match self {
			Hit::Tile(index) | Hit::Tick(index) | Hit::Action(index, _) => index,
		}
	}
}

/// A drag of one tile.
#[derive(Copy, Clone, Debug)]
struct Drag {
	index: usize,
	id: ItemId,
	at: Point,
	slot: usize,
}

/// What a grid remembers between rebuilds.
#[derive(Default)]
struct TileState {
	/// The highlighted tile, with the position it was last seen at.
	active: Option<(usize, ItemId)>,
	/// How far the tiles are scrolled sideways (along the reading direction) and up, in logical
	/// pixels. Clamped when read.
	offset_x: f64,
	offset_y: f64,
	/// Where inside the thumb it was grabbed, while it is dragged.
	thumb_grab: Option<f64>,
	hover: Option<Hit>,
	/// The tile a press landed on and where.
	press: Option<(usize, Point)>,
	drag: Option<Drag>,
	/// Where the last drag would land if the release turns out to be a real one: the tile and the
	/// position it takes. A click right after commits it; anything else drops it.
	pending_drop: Option<(ItemId, usize)>,
	/// The press became a drag, so its click is not a selection.
	moved_press: bool,
}

// --- Widget -----------------------------------------------------------------------------------

impl<Msg: 'static> Widget<Msg> for TileGrid<Msg> {
	fn keeps_enter(&self) -> bool {
		true
	}

	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let scale = cx.appearance().clamped_text_scale();
		let m = Metrics::new(theme, scale, self.layout, 0.0, self.has_detail());
		let width = bounds
			.known_width
			.map(f64::from)
			.or_else(|| bounds.max_width.map(f64::from))
			.unwrap_or_else(|| match self.layout {
				TileLayout::Wrap { min_width } => f64::from(min_width) * 3.0 + m.gap * 2.0,
				TileLayout::Strip { .. } => m.tile_w * 3.0 + m.gap * 2.0,
			})
			.max(0.0);
		let m = Metrics::new(theme, scale, self.layout, width, self.has_detail());
		let height = if self.count() == 0 {
			// Room for the empty text, and for the strip's tiles and bar.
			let row =
				line_height(theme, scale, "ui-base", 1.45) + f64::from(theme.spacing.s2) * 2.0;
			if m.strip {
				m.tile_h + GUTTER
			} else {
				row * EMPTY_ROWS
			}
		} else if m.strip {
			m.tile_h + GUTTER
		} else {
			m.content(self.count(), width).height
		};
		Size::new(width, bounds.known_height.map_or(height, f64::from))
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let interaction = cx.interaction();
		let rtl = cx.is_rtl();
		let rect = cx.rect();
		let offsets = cx
			.state::<TileState>()
			.map_or((0.0, 0.0), |state| (state.offset_x, state.offset_y));
		let frame = self.frame(
			cx.theme(),
			cx.appearance().clamped_text_scale(),
			rect,
			rtl,
			offsets,
		);
		let opened = interaction.disabled;
		if opened {
			cx.push_layer(0.5);
		}
		if self.count() == 0 {
			if let Some(empty) = &self.empty {
				let colour = cx.theme().text.muted;
				let style = cx.text_style("ui-base");
				cx.draw_text(&empty.resolve(), &style, rect, colour, TextAlign::Center);
			}
			if opened {
				cx.pop_layer();
			}
			return;
		}
		let (active, hover, drag) = cx.state::<TileState>().map_or((None, None, None), |state| {
			(state.active.map(|(_, id)| id), state.hover, state.drag)
		});
		cx.push_clip(frame.clip());
		for index in frame.window() {
			let tile = &self.tiles[index];
			let rect = frame.tile_rect(index);
			let lifted = drag.is_some_and(|drag| drag.index == index);
			if lifted {
				cx.push_layer(0.35);
			}
			let ring = active == Some(tile.id) && interaction.focus_visible;
			let hovered = interaction.hovered && hover.is_some_and(|hit| hit.tile() == index);
			let show = (hovered || ring) && !lifted;
			let look = Look {
				selected: self.selection.contains(tile.id),
				hovered,
				ring,
				actions: if show { &self.actions } else { &[] },
				hot: hover.filter(|_| hovered),
				index,
			};
			paint_tile(cx, &frame, tile, rect, &look);
			if lifted {
				cx.pop_layer();
			}
		}
		if let Some(drag) = drag {
			self.paint_drag(cx, &frame, drag);
		}
		cx.pop_clip();
		if let Some(thumb) = frame.thumb() {
			let colour = if interaction.hovered {
				cx.theme().text.muted
			} else {
				cx.theme().border.strong
			};
			let bar = thumb.rect(&frame);
			cx.fill(
				Shape::rounded(bar, bar.height().min(bar.width()) / 2.0),
				colour,
			);
		}
		if opened {
			cx.pop_layer();
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		if !matches!(
			event,
			WidgetEvent::Click { .. } | WidgetEvent::PointerUp { .. }
		) {
			cx.state_mut::<TileState>().pending_drop = None;
		}
		match event {
			WidgetEvent::PointerMove { pos } => self.pointer_move(cx, *pos),
			WidgetEvent::PointerLeave => {
				let state = cx.state_mut::<TileState>();
				if state.hover.take().is_some() {
					cx.request_repaint();
				}
			}
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				pos,
			} => self.pointer_down(cx, *pos),
			WidgetEvent::PointerUp { .. } => self.pointer_up(cx),
			WidgetEvent::Click {
				button: PointerButton::Primary,
				pos,
			} => self.click(cx, *pos),
			WidgetEvent::Wheel { delta } => self.wheel(cx, *delta),
			WidgetEvent::FocusGained { .. } => {
				let known = self.active_index(cx.state_mut::<TileState>());
				if known.is_none()
					&& let Some(start) = self.starting_tile()
				{
					self.highlight(cx, start);
				}
				cx.request_repaint();
			}
			WidgetEvent::FocusLost => {
				let state = cx.state_mut::<TileState>();
				state.drag = None;
				state.press = None;
				cx.request_repaint();
			}
			WidgetEvent::Key(key) if key.pressed => self.key(cx, key),
			_ => {}
		}
	}

	fn cursor(&self, cx: &CursorCx<'_>, _pos: Point) -> Option<CursorShape> {
		let state = cx.state::<TileState>()?;
		if state.drag.is_some() {
			return Some(CursorShape::Grabbing);
		}
		// The hover is kept current by every pointer move, so it names what is under the pointer.
		match state.hover {
			Some(Hit::Tick(_) | Hit::Action(..)) => Some(CursorShape::Pointer),
			Some(Hit::Tile(_)) if self.reorderable => Some(CursorShape::Grab),
			_ => None,
		}
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::ListBox);
		node.set_label(self.label.resolve());
		node.set_clips_children();
		node.set_orientation(if self.strip() {
			Orientation::Horizontal
		} else {
			Orientation::Vertical
		});
		if self.mode == SelectMode::Multi {
			node.set_multiselectable();
		}
		let count = self.count();
		let offsets = cx
			.state::<TileState>()
			.map_or((0.0, 0.0), |state| (state.offset_x, state.offset_y));
		let frame = self.frame(
			cx.theme(),
			cx.appearance().clamped_text_scale(),
			cx.rect(),
			cx.direction() == Direction::RightToLeft,
			offsets,
		);
		if self.strip() {
			node.set_scroll_x_min(0.0);
			node.set_scroll_x_max(frame.max_x);
			node.set_scroll_x(frame.off_x);
		} else if frame.max_y > 0.0 {
			node.set_scroll_y_min(0.0);
			node.set_scroll_y_max(frame.max_y);
			node.set_scroll_y(frame.off_y);
		}
		let active = cx
			.state::<TileState>()
			.and_then(|state| state.active.map(|(_, id)| id));
		let scale = cx.scale();
		let bounds = |rect: Rect| {
			let visible = rect.intersect(frame.clip());
			accesskit::Rect {
				x0: visible.x0 * scale,
				y0: visible.y0 * scale,
				x1: visible.x1.max(visible.x0) * scale,
				y1: visible.y1.max(visible.y0) * scale,
			}
		};
		let mut access = Access::new(node);
		let mut active_node: Option<NodeId> = None;
		let parts_per = 1 + self.actions.len() as u64;
		for index in frame.window() {
			let tile = &self.tiles[index];
			let rect = frame.tile_rect(index);
			let part = cx.id().part(index as u64 * parts_per + 1);
			let mut node = Node::new(Role::ListBoxOption);
			node.set_label(tile.name.resolve());
			if let Some(description) = tile.description.as_ref().or(tile.detail.as_ref()) {
				node.set_description(description.resolve());
			}
			node.set_selected(self.selection.contains(tile.id));
			if let Some(checked) = tile.checked {
				node.set_toggled(if checked {
					Toggled::True
				} else {
					Toggled::False
				});
			}
			node.set_position_in_set(index + 1);
			node.set_size_of_set(count);
			node.set_bounds(bounds(rect));
			node.add_action(Action::Click);
			if active == Some(tile.id) {
				active_node = Some(node_id(part));
			}
			access.parts.push((part, node));
			for (place, (action, button)) in frame
				.action_rects(rect, &self.actions)
				.into_iter()
				.enumerate()
			{
				let mut node = Node::new(Role::Button);
				node.set_label(action.label(&tile.name).resolve());
				node.set_bounds(bounds(button));
				node.add_action(Action::Click);
				access.parts.push((
					cx.id().part(index as u64 * parts_per + 2 + place as u64),
					node,
				));
			}
		}
		if let Some(active_node) = active_node {
			access.node.set_active_descendant(active_node);
		}
		Some(access)
	}

	fn focusable(&self) -> bool {
		true
	}

	fn draws_own_focus(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.md
	}
}

// --- Painting ---------------------------------------------------------------------------------

/// How one tile is drawn.
struct Look<'a> {
	selected: bool,
	hovered: bool,
	ring: bool,
	actions: &'a [TileAction],
	hot: Option<Hit>,
	index: usize,
}

/// Draws one line of text in `area`, clipped to it and never wrapped.
fn line(cx: &mut PaintCx<'_>, text: &str, area: Rect, colour: Rgba, token: &str) {
	const WIDE: f64 = 4096.0;
	if area.width() <= 0.0 || text.is_empty() {
		return;
	}
	let style = cx.text_style(token);
	let wide = if cx.is_rtl() {
		Rect::new(area.x1 - WIDE, area.y0, area.x1, area.y1)
	} else {
		Rect::new(area.x0, area.y0, area.x0 + WIDE, area.y1)
	};
	cx.push_clip(area);
	cx.draw_text(text, &style, wide, colour, TextAlign::Start);
	cx.pop_clip();
}

/// A tick, fitted to a box.
fn tick(boxed: Rect) -> BezPath {
	let mut path = BezPath::new();
	let (x, y, side) = (boxed.x0, boxed.y0, boxed.width());
	path.move_to((x + side * 0.26, y + side * 0.52));
	path.line_to((x + side * 0.43, y + side * 0.69));
	path.line_to((x + side * 0.75, y + side * 0.33));
	path
}

/// The largest rectangle of `image`'s proportions that fits in `area`, centred.
fn contained(image: &Image, area: Rect) -> Rect {
	let (w, h) = (
		f64::from(image.width.max(1)),
		f64::from(image.height.max(1)),
	);
	let scale = (area.width() / w).min(area.height() / h);
	let (dw, dh) = (w * scale, h * scale);
	let x = area.x0 + (area.width() - dw) / 2.0;
	let y = area.y0 + (area.height() - dh) / 2.0;
	Rect::new(x, y, x + dw, y + dh)
}

fn paint_tile(cx: &mut PaintCx<'_>, frame: &Frame, tile: &Tile, rect: Rect, look: &Look<'_>) {
	let radius = f64::from(cx.theme().radius.md);
	let small = f64::from(cx.theme().radius.sm);
	if look.selected {
		let wash = cx.theme().chrome.accent_soft;
		cx.fill(Shape::rounded(rect, radius), wash);
		let accent = cx.theme().chrome.accent;
		cx.stroke(
			Shape::rounded(rect.inflate(-0.5, -0.5), radius),
			1.0,
			accent,
		);
	} else if look.hovered {
		let wash = cx.theme().surface.hover;
		cx.fill(Shape::rounded(rect, radius), wash);
	}
	let picture = frame.picture_rect(rect);
	let deep = cx.theme().surface.deep;
	cx.fill(Shape::rounded(picture, small), deep);
	if let Some(image) = &tile.picture {
		cx.push_clip(Shape::rounded(picture, small));
		cx.image_with(image, contained(image, picture), ImageFilter::Smooth);
		cx.pop_clip();
	}
	// The caption and the detail, under the picture.
	let text_from = picture.y1 + frame.m.inner;
	let (tx0, tx1) = (rect.x0 + frame.m.pad, rect.x1 - frame.m.pad);
	let caption_colour = if look.selected {
		cx.theme().text.bright
	} else {
		cx.theme().text.primary
	};
	line(
		cx,
		&tile.caption.resolve(),
		Rect::new(tx0, text_from, tx1, text_from + frame.m.caption_h),
		caption_colour,
		"ui-base",
	);
	if let Some(detail) = &tile.detail {
		let muted = cx.theme().text.muted;
		line(
			cx,
			&detail.resolve(),
			Rect::new(
				tx0,
				text_from + frame.m.caption_h,
				tx1,
				text_from + frame.m.caption_h + frame.m.detail_h,
			),
			muted,
			"ui-sm",
		);
	}
	// The tick and the badge, at the top start corner of the picture.
	let mut after = CORNER;
	if let Some(checked) = tile.checked {
		let boxed = frame.tick_rect(rect);
		let corner = small;
		if checked {
			let accent = cx.theme().chrome.accent;
			cx.fill(Shape::rounded(boxed, corner), accent);
			let contrast = cx.theme().chrome.accent_contrast;
			cx.stroke(tick(boxed), 2.0, contrast);
		} else {
			let field = cx.theme().chrome.field_bg;
			cx.fill(Shape::rounded(boxed, corner), field);
			let border = cx.theme().border.strong;
			cx.stroke(
				Shape::rounded(boxed.inflate(-0.5, -0.5), corner),
				1.0,
				border,
			);
		}
		after += TICK + CORNER;
	}
	if let Some(badge) = &tile.badge {
		let style = cx.text_style("ui-xs");
		let text = badge.resolve();
		let measured = cx.measure_text(&text, &style, None);
		let across = f64::from(cx.theme().spacing.s2);
		let width = (measured.width + across).min((picture.width() - after - CORNER).max(0.0));
		if width > 0.0 {
			let (x0, x1) = span(picture, cx.is_rtl(), after, after + width);
			let pill = Rect::new(x0, picture.y0 + CORNER, x1, picture.y0 + CORNER + TICK);
			let accent = cx.theme().chrome.accent;
			cx.fill(
				Shape::rounded(pill, pill.height() / 2.0),
				cx.theme().chrome.field_bg,
			);
			cx.stroke(
				Shape::rounded(pill.inflate(-0.5, -0.5), pill.height() / 2.0),
				1.0,
				accent,
			);
			cx.push_clip(pill);
			cx.draw_text(
				&text,
				&style,
				pill,
				cx.theme().text.bright,
				TextAlign::Center,
			);
			cx.pop_clip();
		}
	}
	// The action buttons, at the top end corner, while hovered or highlighted.
	for (action, button) in frame.action_rects(rect, look.actions) {
		let hot = look.hot == Some(Hit::Action(look.index, action));
		let fill = if hot {
			cx.theme().surface.hover
		} else {
			cx.theme().chrome.field_bg
		};
		cx.fill(Shape::rounded(button, small), fill);
		let border = if hot {
			cx.theme().border.strong
		} else {
			cx.theme().border.default
		};
		cx.stroke(
			Shape::rounded(button.inflate(-0.5, -0.5), small),
			1.0,
			border,
		);
		let glyph = (BUTTON - 16.0) / 2.0;
		let colour = cx.theme().text.primary;
		paint_glyph(
			cx,
			action.icon(),
			(button.x0 + glyph, button.y0 + glyph),
			16.0,
			colour,
		);
	}
	if look.ring {
		let ring = cx.theme().chrome.focus_ring;
		cx.stroke(
			Shape::rounded(rect.inflate(-1.0, -1.0), radius - 1.0),
			2.0,
			ring,
		);
	}
}

impl<Msg: 'static> TileGrid<Msg> {
	/// The tile being dragged, under the pointer, and the bar where it would land.
	fn paint_drag(&self, cx: &mut PaintCx<'_>, frame: &Frame, drag: Drag) {
		let Some(tile) = self.tiles.get(drag.index) else {
			return;
		};
		let landing = Frame::landing(drag.index, drag.slot);
		if landing != drag.index {
			let accent = cx.theme().chrome.accent;
			let gap = frame.m.gap;
			let (rect, edge_before) = if drag.slot < frame.count {
				(frame.tile_rect(drag.slot), true)
			} else {
				(frame.tile_rect(frame.count - 1), false)
			};
			let at = if frame.m.strip || !drag.slot.is_multiple_of(frame.m.cols) || !edge_before {
				// Beside a neighbour: at its start edge, or past the last tile's end edge.
				let before_start = if frame.rtl { rect.x1 } else { rect.x0 };
				let after_end = if frame.rtl { rect.x0 } else { rect.x1 };
				let toward = if frame.rtl { -1.0 } else { 1.0 };
				if edge_before {
					before_start - toward * gap / 2.0
				} else {
					after_end + toward * gap / 2.0
				}
			} else if frame.rtl {
				rect.x1 + gap / 2.0
			} else {
				rect.x0 - gap / 2.0
			};
			cx.fill(
				Shape::Rect(Rect::new(at - 1.0, rect.y0, at + 1.0, rect.y1)),
				accent,
			);
		}
		let rect = frame.tile_rect(drag.index);
		let (w, h) = (rect.width(), rect.height());
		let ghost = Rect::new(
			drag.at.x - w / 2.0,
			drag.at.y - h / 2.0,
			drag.at.x + w / 2.0,
			drag.at.y + h / 2.0,
		);
		cx.push_layer(0.8);
		let look = Look {
			selected: self.selection.contains(tile.id),
			hovered: false,
			ring: false,
			actions: &[],
			hot: None,
			index: drag.index,
		};
		paint_tile(cx, frame, tile, ghost, &look);
		cx.pop_layer();
	}
}

// --- Events -----------------------------------------------------------------------------------

impl<Msg: 'static> TileGrid<Msg> {
	/// What is at `pos`: an action button or the tick of a tile, or the tile. The buttons show
	/// only on a hovered or highlighted tile, and a pointer cannot reach one without hovering.
	fn hit_at(&self, frame: &Frame, pos: Point) -> Option<Hit> {
		let index = frame.tile_at(pos)?;
		let rect = frame.tile_rect(index);
		let tile = &self.tiles[index];
		for (action, button) in frame.action_rects(rect, &self.actions) {
			if button.contains(pos) {
				return Some(Hit::Action(index, action));
			}
		}
		if tile.checked.is_some() && frame.tick_rect(rect).contains(pos) {
			return Some(Hit::Tick(index));
		}
		Some(Hit::Tile(index))
	}

	fn pointer_move(&self, cx: &mut EventCx<'_, Msg>, pos: Point) {
		let frame = self.frame_of(cx);
		// A scrollbar thumb being dragged.
		if let Some(grab) = cx.state_mut::<TileState>().thumb_grab
			&& let Some(thumb) = frame.thumb()
		{
			if !cx.interaction().pressed {
				cx.state_mut::<TileState>().thumb_grab = None;
				return;
			}
			let wanted = thumb.offset_for(thumb.position(&frame, pos), grab);
			let state = cx.state_mut::<TileState>();
			if thumb.along {
				state.offset_x = wanted;
			} else {
				state.offset_y = wanted;
			}
			cx.request_layout();
			cx.request_repaint();
			cx.consume();
			return;
		}
		let pressed = cx.interaction().pressed;
		let state = cx.state_mut::<TileState>();
		if state.drag.is_none()
			&& pressed
			&& self.reorderable
			&& let Some((index, start)) = state.press
			&& (pos.x - start.x).hypot(pos.y - start.y) > DRAG_SLOP
			&& let Some(tile) = self.tiles.get(index)
		{
			state.moved_press = true;
			state.drag = Some(Drag {
				index,
				id: tile.id,
				at: pos,
				slot: index,
			});
		}
		if state.drag.is_some() {
			let slot = frame.slot_at(pos);
			if let Some(drag) = state.drag.as_mut() {
				drag.at = pos;
				drag.slot = slot;
			}
			// Near the viewport's ends, a drag scrolls.
			let view = frame.clip();
			let step = if self.strip() {
				let (start, end) = if frame.rtl {
					(view.x1 - pos.x, pos.x - view.x0)
				} else {
					(pos.x - view.x0, view.x1 - pos.x)
				};
				edge_step(start, end)
			} else {
				edge_step(pos.y - view.y0, view.y1 - pos.y)
			};
			if step != 0.0 {
				if self.strip() {
					state.offset_x = (frame.off_x + step).clamp(0.0, frame.max_x);
				} else {
					state.offset_y = (frame.off_y + step).clamp(0.0, frame.max_y);
				}
			}
			cx.request_repaint();
			return;
		}
		let hit = self.hit_at(&frame, pos);
		let state = cx.state_mut::<TileState>();
		if state.hover != hit {
			state.hover = hit;
			cx.request_repaint();
		}
	}

	fn pointer_down(&self, cx: &mut EventCx<'_, Msg>, pos: Point) {
		let frame = self.frame_of(cx);
		{
			let state = cx.state_mut::<TileState>();
			state.pending_drop = None;
			state.moved_press = false;
			state.press = None;
		}
		if let Some(thumb) = frame.thumb() {
			let bar = thumb.rect(&frame).inflate(4.0, 4.0);
			if bar.contains(pos) {
				let along = thumb.position(&frame, pos);
				let grab = (along - thumb.at).clamp(0.0, thumb.length);
				cx.state_mut::<TileState>().thumb_grab = Some(grab);
				cx.consume();
				return;
			}
		}
		if let Some(index) = frame.tile_at(pos) {
			cx.state_mut::<TileState>().press = Some((index, pos));
		}
		cx.consume();
	}

	fn pointer_up(&self, cx: &mut EventCx<'_, Msg>) {
		let state = cx.state_mut::<TileState>();
		state.thumb_grab = None;
		state.press = None;
		if let Some(drag) = state.drag.take() {
			let to = Frame::landing(drag.index, drag.slot);
			if to != drag.index {
				state.pending_drop = Some((drag.id, to));
			}
			cx.request_repaint();
		}
	}

	fn click(&self, cx: &mut EventCx<'_, Msg>, pos: Point) {
		cx.consume();
		let state = cx.state_mut::<TileState>();
		if let Some((id, to)) = state.pending_drop.take() {
			if let Some(on_move) = &self.on_move {
				cx.emit(on_move(id, to));
			}
			return;
		}
		if std::mem::take(&mut state.moved_press) {
			return;
		}
		let frame = self.frame_of(cx);
		match self.hit_at(&frame, pos) {
			Some(Hit::Tick(index)) => {
				self.highlight(cx, index);
				self.toggle_tick(cx, index);
			}
			Some(Hit::Action(index, action)) => {
				self.highlight(cx, index);
				self.act(cx, index, action);
			}
			Some(Hit::Tile(index)) => {
				self.highlight(cx, index);
				let modifiers = cx.modifiers();
				self.select(cx, Gesture::Click(index, modifiers));
				if cx.click_count() == 2
					&& let (Some(tile), Some(on_activate)) =
						(self.tiles.get(index), &self.on_activate)
				{
					cx.emit(on_activate(tile.id));
				}
			}
			None => {}
		}
	}

	fn wheel(&self, cx: &mut EventCx<'_, Msg>, delta: lintel_core::geometry::Vec2) {
		let rtl = cx.direction() == Direction::RightToLeft;
		let frame = self.frame_of(cx);
		let moved = if self.strip() {
			// As the scroll view does: Shift turns the wheel sideways, adding the two deltas, and
			// a plain wheel is left to what is around the strip.
			let dx = if cx.modifiers().shift {
				delta.y + delta.x
			} else {
				delta.x
			};
			let next = (frame.off_x + if rtl { -dx } else { dx }).clamp(0.0, frame.max_x);
			let moved = dx != 0.0 && next != frame.off_x;
			cx.state_mut::<TileState>().offset_x = next;
			moved
		} else {
			let next = (frame.off_y + delta.y).clamp(0.0, frame.max_y);
			let moved = delta.y != 0.0 && next != frame.off_y;
			cx.state_mut::<TileState>().offset_y = next;
			moved
		};
		if moved {
			cx.request_layout();
			cx.request_repaint();
			cx.consume();
		}
	}

	fn key(&self, cx: &mut EventCx<'_, Msg>, key: &KeyEvent) {
		let modifiers = key.modifiers;
		if modifiers.alt || modifiers.logo {
			return;
		}
		let frame = self.frame_of(cx);
		let rtl = frame.rtl;
		let count = self.count();
		let active = self.active_index(cx.state_mut::<TileState>());
		let cols = frame.m.cols;
		let strip = self.strip();
		// Where a movement key takes the highlight.
		let screen = if strip {
			(((frame.rect.width() + frame.m.gap) / (frame.m.tile_w + frame.m.gap)).floor() as usize)
				.saturating_sub(1)
				.max(1)
		} else {
			cols * ((((frame.rect.height() + frame.m.gap) / (frame.m.tile_h + frame.m.gap)).floor()
				as usize)
				.saturating_sub(1)
				.max(1))
		};
		let last = count.saturating_sub(1);
		let target: Option<usize> = match key.key {
			Key::ArrowLeft | Key::ArrowRight if count > 0 => {
				let forward = matches!(key.key, Key::ArrowRight) != rtl;
				Some(match (active, forward) {
					(None, true) => 0,
					(None, false) => last,
					(Some(at), true) => (at + 1).min(last),
					(Some(at), false) => at.saturating_sub(1),
				})
			}
			Key::ArrowDown | Key::ArrowUp if !strip && count > 0 => {
				let down = matches!(key.key, Key::ArrowDown);
				Some(match (active, down) {
					(None, true) => 0,
					(None, false) => last,
					(Some(at), true) if at + cols <= last => at + cols,
					// Below a short last row: the last tile, unless already in the last row.
					(Some(at), true) if at / cols < last / cols => last,
					(Some(at), true) => at,
					(Some(at), false) if at >= cols => at - cols,
					(Some(at), false) => at,
				})
			}
			Key::Home if count > 0 => Some(0),
			Key::End if count > 0 => Some(last),
			Key::PageDown if count > 0 => Some(active.map_or(0, |at| (at + screen).min(last))),
			Key::PageUp if count > 0 => Some(active.map_or(last, |at| at.saturating_sub(screen))),
			_ => None,
		};
		if let Some(target) = target {
			let moves_tile = modifiers.ctrl
				&& matches!(
					key.key,
					Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown
				);
			if moves_tile {
				if self.reorderable
					&& let (Some(from), Some(on_move)) = (active, &self.on_move)
					&& target != from
				{
					let id = self.tiles[from].id;
					cx.emit(on_move(id, target));
					cx.state_mut::<TileState>().active = Some((target, id));
					self.reveal(cx, target);
				}
				cx.consume();
				return;
			}
			if modifiers.ctrl {
				return;
			}
			self.highlight(cx, target);
			self.select(cx, Gesture::Move(target, modifiers));
			cx.consume();
			return;
		}
		match &key.key {
			Key::Space if !modifiers.shift && !modifiers.ctrl && !key.repeat => {
				if let Some(index) = active {
					if self.tiles[index].checked.is_some() {
						self.toggle_tick(cx, index);
					} else {
						self.select(cx, Gesture::Toggle(index));
					}
					cx.consume();
				}
			}
			Key::Enter if !key.repeat => {
				if let (Some(index), Some(on_activate)) = (active, &self.on_activate) {
					cx.emit(on_activate(self.tiles[index].id));
					cx.consume();
				}
			}
			Key::Delete if self.offers(TileAction::Remove) => {
				if let Some(index) = active {
					self.act(cx, index, TileAction::Remove);
					cx.consume();
				}
			}
			Key::Escape => {
				let state = cx.state_mut::<TileState>();
				if state.drag.take().is_some() {
					cx.request_repaint();
					cx.consume();
				}
			}
			Key::Character(letter)
				if letter.eq_ignore_ascii_case("a")
					&& modifiers.ctrl
					&& !modifiers.shift
					&& self.mode == SelectMode::Multi =>
			{
				self.select(cx, Gesture::SelectAll);
				cx.consume();
			}
			_ => {}
		}
	}
}

/// The id a grid gives the accessibility node of the tile at `index`, for tests that look tiles
/// up. `actions` is how many action buttons the grid offers.
pub fn tile_node_id(grid: lintel_core::id::WidgetId, index: usize, actions: usize) -> NodeId {
	node_id(grid.part(index as u64 * (1 + actions as u64) + 1))
}
