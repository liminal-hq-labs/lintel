// The virtualised list: single, multi and check-list modes, and the tree that shares its rows.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The virtualised list: single, multi and check-list modes, and the tree that shares its rows.
//!
//! One widget draws, scrolls and answers for every row, instead of one widget per row, so a list
//! of 10,000 costs what a screenful costs: only the rows in view are asked for, painted and
//! described to assistive technology. Rows are fixed in height (a line of text and `space-2` above
//! and below), so the visible window is arithmetic.
//!
//! - **Data.** [`List::new`] takes the rows; [`List::virtual_rows`] takes a count and a function
//!   that builds one row on demand, for lists too long to build up front. A row has a stable
//!   [`ItemId`], a label, an optional detail (the muted text at the end) and may be disabled.
//! - **Selection.** The app owns a [`Selection`] and gets a new one in `on_change`; the rules
//!   (Shift and Ctrl ranges, Space, Ctrl+A, ticks in a check list) are in [`crate::selection`].
//!   Enter sends the active row to `on_activate`.
//! - **Keyboard.** Up and Down, Home and End, Page Up and Page Down move the active row; a typed
//!   letter finds the next row that starts with it, and the letters typed together find longer
//!   prefixes. The active row stays in view.
//! - **Tree.** [`List::tree`] shows rows that carry a depth and can be expanded. The app owns what
//!   is expanded and passes the visible rows; the widget draws the indent and chevron, sends
//!   `on_toggle` for a click on the chevron or for Right and Left (swapped when reading right to
//!   left), and moves between parent and child as the platforms do.
//! - **Scrolling.** The wheel, a draggable thumb and the keyboard. The offset is kept by the
//!   widget, so it survives a rebuild.
//! - **Accessibility.** A list, or a tree, whose items are the visible rows, each with its
//!   position and the size of the set, its selected or ticked state and, in a tree, its level and
//!   whether it is expanded. The active row is the list's active descendant.

use std::rc::Rc;
use std::time::Instant;

use accesskit::{Action, Node, NodeId, Orientation, Role, Toggled};
use lintel_core::a11y::node_id;
use lintel_core::element::Element;
use lintel_core::event::{Key, KeyEvent, Modifiers, PointerButton, WidgetEvent};
use lintel_core::geometry::{BezPath, Point, Rect, Size};
use lintel_core::id::WidgetId;
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::control::{self, HAIRLINE};
pub use crate::selection::{Gesture, ItemId, Movement, SelectMode, Selection};
use crate::selection::{TypeAhead, move_active};

/// How many rows a list is tall by default when its height is left to its content.
const DEFAULT_VISIBLE_ROWS: usize = 8;

/// The width of a list left to its content, in multiples of the row height.
const DEFAULT_WIDTH_ROWS: f64 = 7.0;

/// The shortest scrollbar thumb, in logical pixels.
const MIN_THUMB: f64 = 24.0;

/// One row of a list.
#[derive(Clone, Debug, PartialEq)]
pub struct ListItem {
	id: ItemId,
	label: UiText,
	detail: Option<UiText>,
	disabled: bool,
	level: u16,
	expanded: Option<bool>,
}

impl ListItem {
	/// A row named `id` that shows `label`.
	pub fn new(id: ItemId, label: UiText) -> ListItem {
		ListItem {
			id,
			label,
			detail: None,
			disabled: false,
			level: 0,
			expanded: None,
		}
	}

	/// Muted text at the end of the row: a licence identifier, a size, a shortcut.
	pub fn detail(mut self, detail: UiText) -> ListItem {
		self.detail = Some(detail);
		self
	}

	/// Whether the row cannot be selected. It stays in the list.
	pub fn disabled(mut self, disabled: bool) -> ListItem {
		self.disabled = disabled;
		self
	}

	/// How deep the row is in a tree: 0 for the top.
	pub fn level(mut self, level: u16) -> ListItem {
		self.level = level;
		self
	}

	/// Marks the row as one that opens and closes, and whether it is open now.
	pub fn expandable(mut self, expanded: bool) -> ListItem {
		self.expanded = Some(expanded);
		self
	}

	/// The row's id.
	pub fn id(&self) -> ItemId {
		self.id
	}
}

enum Source {
	Items(Vec<ListItem>),
	Lazy {
		count: usize,
		row: Rc<dyn Fn(usize) -> ListItem>,
	},
}

impl Source {
	fn count(&self) -> usize {
		match self {
			Source::Items(items) => items.len(),
			Source::Lazy { count, .. } => *count,
		}
	}

	fn item(&self, index: usize) -> Option<ListItem> {
		match self {
			Source::Items(items) => items.get(index).cloned(),
			Source::Lazy { count, row } => (index < *count).then(|| row(index)),
		}
	}
}

/// What a list remembers between rebuilds.
#[derive(Default)]
struct ListState {
	/// How far the rows are scrolled, in logical pixels.
	offset: f64,
	/// The row the keyboard is on, with the position it was last seen at.
	active: Option<(usize, ItemId)>,
	/// The row the pointer is over.
	hover: Option<usize>,
	/// Where inside the thumb it was grabbed, while it is dragged.
	drag: Option<f64>,
	/// What has been typed to find a row.
	find: TypeAhead,
}

type Change<T, Msg> = Rc<dyn Fn(T) -> Msg>;

/// A list or tree of rows.
pub struct List<Msg> {
	label: UiText,
	mode: SelectMode,
	tree: bool,
	source: Source,
	selection: Selection,
	empty: Option<UiText>,
	bordered: bool,
	visible_rows: usize,
	on_change: Option<Change<Selection, Msg>>,
	on_activate: Option<Change<ItemId, Msg>>,
	on_toggle: Option<Rc<dyn Fn(ItemId, bool) -> Msg>>,
}

impl<Msg: 'static> List<Msg> {
	/// A list named `label` (what it lists, for assistive technology) holding `items`.
	pub fn new(label: UiText, mode: SelectMode, items: impl IntoIterator<Item = ListItem>) -> Self {
		List::with_source(
			label,
			mode,
			false,
			Source::Items(items.into_iter().collect()),
		)
	}

	/// A list of `count` rows that builds a row only when it is shown or asked about. The ids
	/// `row` returns must be the same each time it is called with the same index.
	pub fn virtual_rows(
		label: UiText,
		mode: SelectMode,
		count: usize,
		row: impl Fn(usize) -> ListItem + 'static,
	) -> Self {
		List::with_source(
			label,
			mode,
			false,
			Source::Lazy {
				count,
				row: Rc::new(row),
			},
		)
	}

	/// A tree named `label`. `items` are the rows that are visible now, in order, each with its
	/// [`level`](ListItem::level) and, when it can open, [`expandable`](ListItem::expandable).
	pub fn tree(label: UiText, items: impl IntoIterator<Item = ListItem>) -> Self {
		List::with_source(
			label,
			SelectMode::Single,
			true,
			Source::Items(items.into_iter().collect()),
		)
	}

	fn with_source(label: UiText, mode: SelectMode, tree: bool, source: Source) -> Self {
		List {
			label,
			mode,
			tree,
			source,
			selection: Selection::new(),
			empty: None,
			bordered: true,
			visible_rows: DEFAULT_VISIBLE_ROWS,
			on_change: None,
			on_activate: None,
			on_toggle: None,
		}
	}

	/// The selected (or, in a check list, ticked) rows.
	pub fn selection(mut self, selection: &Selection) -> Self {
		self.selection = selection.clone();
		self
	}

	/// How the list selects. A tree defaults to one row at a time.
	pub fn mode(mut self, mode: SelectMode) -> Self {
		self.mode = mode;
		self
	}

	/// What shows while there are no rows.
	pub fn empty_text(mut self, text: UiText) -> Self {
		self.empty = Some(text);
		self
	}

	/// Whether the list has its own field and border. Turn it off inside a card.
	pub fn bordered(mut self, bordered: bool) -> Self {
		self.bordered = bordered;
		self
	}

	/// How many rows tall the list is when its height is left to its content.
	pub fn visible_rows(mut self, rows: usize) -> Self {
		self.visible_rows = rows.max(1);
		self
	}

	/// What the app receives when the selection changes: the selection it should now hold.
	pub fn on_change(mut self, message: impl Fn(Selection) -> Msg + 'static) -> Self {
		self.on_change = Some(Rc::new(message));
		self
	}

	/// What the app receives when Enter is pressed on a row: its id.
	pub fn on_activate(mut self, message: impl Fn(ItemId) -> Msg + 'static) -> Self {
		self.on_activate = Some(Rc::new(message));
		self
	}

	/// What the app receives when a tree row should open or close: its id and whether it should
	/// now be open.
	pub fn on_toggle(mut self, message: impl Fn(ItemId, bool) -> Msg + 'static) -> Self {
		self.on_toggle = Some(Rc::new(message));
		self
	}

	// --- The rows --------------------------------------------------------------------------

	fn count(&self) -> usize {
		self.source.count()
	}

	fn enabled(&self, index: usize) -> bool {
		self.source.item(index).is_some_and(|item| !item.disabled)
	}

	fn ids(&self) -> Vec<ItemId> {
		(0..self.count())
			.filter_map(|index| self.source.item(index))
			.map(|item| item.id)
			.collect()
	}

	/// The position of the row named `id`, looking at `hint` first.
	fn index_of(&self, id: ItemId, hint: Option<usize>) -> Option<usize> {
		if let Some(hint) = hint
			&& self.source.item(hint).is_some_and(|item| item.id == id)
		{
			return Some(hint);
		}
		(0..self.count()).find(|index| self.source.item(*index).is_some_and(|item| item.id == id))
	}

	fn active_index(&self, state: &ListState) -> Option<usize> {
		let (hint, id) = state.active?;
		self.index_of(id, Some(hint))
	}

	fn first_enabled(&self) -> Option<usize> {
		(0..self.count()).find(|index| self.enabled(*index))
	}

	/// Where the keyboard starts on a list it has just reached: the first selected row, else the
	/// first row that can be chosen.
	fn starting_row(&self) -> Option<usize> {
		(0..self.count())
			.find(|index| {
				self.source
					.item(*index)
					.is_some_and(|item| self.selection.contains(item.id))
			})
			.or_else(|| self.first_enabled())
	}

	fn emit_selection(&self, cx: &mut EventCx<'_, Msg>, next: Selection) {
		if next != self.selection
			&& let Some(on_change) = &self.on_change
		{
			cx.emit(on_change(next));
		}
	}

	/// Applies a selection gesture and tells the app if the selection changed.
	fn select(&self, cx: &mut EventCx<'_, Msg>, gesture: Gesture) {
		let ids = self.ids();
		let next = self
			.selection
			.apply(self.mode, &ids, &|index| self.enabled(index), gesture);
		self.emit_selection(cx, next);
	}

	/// Makes `index` the active row and scrolls it into view.
	fn activate_row(&self, cx: &mut EventCx<'_, Msg>, index: usize) {
		let Some(item) = self.source.item(index) else {
			return;
		};
		let geometry = Geometry::new(cx.theme(), cx.rect(), self.count(), self.bordered);
		let state = cx.state_mut::<ListState>();
		state.active = Some((index, item.id));
		geometry.reveal(state, index);
		cx.request_repaint();
	}

	fn toggle_row(&self, cx: &mut EventCx<'_, Msg>, id: ItemId, open: bool) {
		if let Some(on_toggle) = &self.on_toggle {
			cx.emit(on_toggle(id, open));
		}
	}
}

impl<Msg: 'static> From<List<Msg>> for Element<Msg> {
	fn from(list: List<Msg>) -> Self {
		Element::new(list)
	}
}

// --- Geometry -------------------------------------------------------------------------------

/// The height of one row under `theme`: a line of the base UI style with `space-2` above and
/// below.
pub fn row_height(theme: &Theme) -> f64 {
	let text = theme
		.type_style("ui-base")
		.map_or(theme.font_size.base * 1.45, |style| {
			style.size * style.line_height
		});
	(f64::from(text) + f64::from(theme.spacing.s2) * 2.0).ceil()
}

/// Where the rows are, for one list at one size.
struct Geometry {
	/// The area rows are drawn and scrolled in.
	inner: Rect,
	row: f64,
	count: usize,
	scrollbar: f64,
}

impl Geometry {
	fn new(theme: &Theme, rect: Rect, count: usize, bordered: bool) -> Geometry {
		let inset = if bordered {
			HAIRLINE + f64::from(theme.spacing.s1)
		} else {
			0.0
		};
		Geometry {
			inner: rect.inflate(-inset, -inset),
			row: row_height(theme),
			count,
			scrollbar: f64::from(theme.spacing.s1),
		}
	}

	fn content(&self) -> f64 {
		self.row * self.count as f64
	}

	fn max_offset(&self) -> f64 {
		(self.content() - self.inner.height()).max(0.0)
	}

	fn overflows(&self) -> bool {
		self.max_offset() > 0.0
	}

	fn clamp(&self, offset: f64) -> f64 {
		offset.clamp(0.0, self.max_offset())
	}

	/// The rows that show at `offset`, as a range.
	fn window(&self, offset: f64) -> std::ops::Range<usize> {
		let offset = self.clamp(offset);
		let first = (offset / self.row).floor() as usize;
		let last = ((offset + self.inner.height()) / self.row).ceil() as usize;
		first.min(self.count)..last.min(self.count)
	}

	/// The rows a page moves: what shows, less one for context.
	fn page(&self) -> usize {
		((self.inner.height() / self.row).floor() as usize)
			.saturating_sub(1)
			.max(1)
	}

	/// The box of row `index` at `offset`, spanning the list's width less the scrollbar.
	fn row_rect(&self, index: usize, offset: f64, rtl: bool) -> Rect {
		let top = self.inner.y0 + self.row * index as f64 - self.clamp(offset);
		let room = if self.overflows() {
			self.scrollbar * 3.0
		} else {
			0.0
		};
		let (x0, x1) = if rtl {
			(self.inner.x0 + room, self.inner.x1)
		} else {
			(self.inner.x0, self.inner.x1 - room)
		};
		Rect::new(x0, top, x1, top + self.row)
	}

	fn row_at(&self, point: Point, offset: f64, rtl: bool) -> Option<usize> {
		if !self.inner.contains(point) {
			return None;
		}
		let y = point.y - self.inner.y0 + self.clamp(offset);
		let index = (y / self.row).floor();
		if index < 0.0 || index as usize >= self.count {
			return None;
		}
		let row = self.row_rect(index as usize, offset, rtl);
		(point.x >= row.x0 && point.x <= row.x1).then_some(index as usize)
	}

	/// Scrolls `state` so that row `index` is wholly in view.
	fn reveal(&self, state: &mut ListState, index: usize) {
		let top = self.row * index as f64;
		let bottom = top + self.row;
		let offset = self.clamp(state.offset);
		state.offset = if top < offset {
			top
		} else if bottom > offset + self.inner.height() {
			bottom - self.inner.height()
		} else {
			offset
		};
		state.offset = self.clamp(state.offset);
	}

	/// The scrollbar thumb at `offset`, when the rows overflow.
	fn thumb(&self, offset: f64, rtl: bool) -> Option<Rect> {
		if !self.overflows() {
			return None;
		}
		let track = self.inner.height();
		let length = (track * track / self.content()).clamp(MIN_THUMB.min(track), track);
		let travel = track - length;
		let at = self.clamp(offset) / self.max_offset() * travel;
		let edge = if rtl {
			self.inner.x0 + self.scrollbar / 2.0
		} else {
			self.inner.x1 - self.scrollbar * 1.5
		};
		Some(Rect::new(
			edge,
			self.inner.y0 + at,
			edge + self.scrollbar,
			self.inner.y0 + at + length,
		))
	}
}

/// Where a span `from` to `to` away from the start edge of `rect` lies, as left and right.
fn span(rect: Rect, rtl: bool, from: f64, to: f64) -> (f64, f64) {
	if rtl {
		(rect.x1 - to, rect.x1 - from)
	} else {
		(rect.x0 + from, rect.x0 + to)
	}
}

/// Draws one line of text in `area`, clipped to it and never wrapped. Text that does not fit is
/// cut off at the edge.
fn line(
	cx: &mut PaintCx<'_>,
	text: &str,
	area: Rect,
	colour: lintel_tokens::Rgba,
	align: TextAlign,
	token: &str,
) {
	const WIDE: f64 = 4096.0;
	if area.width() <= 0.0 {
		return;
	}
	let style = cx.text_style(token);
	let at_left = matches!(
		(align, cx.is_rtl()),
		(TextAlign::Start, false) | (TextAlign::End, true)
	);
	let wide = if at_left {
		Rect::new(area.x0, area.y0, area.x0 + WIDE, area.y1)
	} else {
		Rect::new(area.x1 - WIDE, area.y0, area.x1, area.y1)
	};
	cx.push_clip(area);
	cx.draw_text(text, &style, wide, colour, align);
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

/// A chevron in `slot`: pointing to the end of reading when closed, down when open.
fn chevron(slot: Rect, open: bool, rtl: bool) -> BezPath {
	let (cx, cy) = ((slot.x0 + slot.x1) / 2.0, (slot.y0 + slot.y1) / 2.0);
	let arm = slot.width().min(slot.height()) / 4.0;
	let mut path = BezPath::new();
	if open {
		path.move_to((cx - arm, cy - arm / 2.0));
		path.line_to((cx, cy + arm / 2.0));
		path.line_to((cx + arm, cy - arm / 2.0));
	} else {
		let lean = if rtl { -1.0 } else { 1.0 };
		path.move_to((cx - lean * arm / 2.0, cy - arm));
		path.line_to((cx + lean * arm / 2.0, cy));
		path.line_to((cx - lean * arm / 2.0, cy + arm));
	}
	path
}

/// The pieces of a row, as offsets from the start edge.
struct RowParts {
	/// The tick box, in a check list.
	check: Option<(f64, f64)>,
	/// The chevron slot, in a tree.
	chevron: Option<(f64, f64)>,
	/// Where the label starts.
	label_from: f64,
}

fn row_parts(theme: &Theme, mode: SelectMode, tree: bool, level: u16, width: f64) -> RowParts {
	let pad = f64::from(theme.spacing.s3);
	let gap = f64::from(theme.spacing.s2);
	let mut at = pad;
	let mut parts = RowParts {
		check: None,
		chevron: None,
		label_from: 0.0,
	};
	if tree {
		at += f64::from(level) * f64::from(theme.spacing.s5);
		let slot = f64::from(theme.spacing.s5);
		parts.chevron = Some((at, (at + slot).min(width)));
		at += slot;
	}
	if mode == SelectMode::Check {
		let side = control::indicator(theme);
		parts.check = Some((at, at + side));
		at += side + gap;
	}
	parts.label_from = at;
	parts
}

impl<Msg: 'static> Widget<Msg> for List<Msg> {
	fn keeps_enter(&self) -> bool {
		true
	}

	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let row = row_height(theme);
		let inset = if self.bordered {
			(HAIRLINE + f64::from(theme.spacing.s1)) * 2.0
		} else {
			0.0
		};
		let rows = self.count().clamp(1, self.visible_rows);
		let width = bounds
			.known_width
			.map_or_else(
				|| bounds.max_width.map_or(row * DEFAULT_WIDTH_ROWS, f64::from),
				f64::from,
			)
			.max(0.0);
		let height = bounds
			.known_height
			.map_or(row * rows as f64 + inset, f64::from);
		Size::new(width, height)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let opened = control::begin(cx);
		let interaction = cx.interaction();
		let rtl = cx.is_rtl();
		let rect = cx.rect();
		let theme_radius = f64::from(cx.theme().radius.md);
		if self.bordered {
			let fill = cx.theme().chrome.field_bg;
			cx.fill(Shape::rounded(rect, theme_radius), fill);
			let border = control::outline(
				cx.theme(),
				lintel_core::state::Interaction {
					focused: false,
					..interaction
				},
				false,
			);
			cx.stroke(
				Shape::rounded(
					rect.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0),
					theme_radius - HAIRLINE / 2.0,
				),
				HAIRLINE,
				border,
			);
		}
		let geometry = Geometry::new(cx.theme(), rect, self.count(), self.bordered);
		let (offset, hover, active) = cx.state::<ListState>().map_or((0.0, None, None), |state| {
			(state.offset, state.hover, state.active.map(|(_, id)| id))
		});
		let offset = geometry.clamp(offset);

		if self.count() == 0 {
			if let Some(empty) = &self.empty {
				let colour = cx.theme().text.muted;
				let area = geometry.inner;
				let style = cx.text_style("ui-base");
				cx.draw_text(&empty.resolve(), &style, area, colour, TextAlign::Center);
			}
			control::end(cx, opened);
			return;
		}

		cx.push_clip(geometry.inner);
		let radius = f64::from(cx.theme().radius.sm);
		let row_inset = f64::from(cx.theme().spacing.s1) / 2.0;
		for index in geometry.window(offset) {
			let Some(item) = self.source.item(index) else {
				continue;
			};
			let row = geometry.row_rect(index, offset, rtl);
			let body = row.inflate(-row_inset, -row_inset / 2.0);
			let selected = self.selection.contains(item.id);
			let washed = selected && self.mode != SelectMode::Check;
			if washed {
				let wash = cx.theme().chrome.accent_soft;
				cx.fill(Shape::rounded(body, radius), wash);
			} else if hover == Some(index) && interaction.hovered && !item.disabled {
				let wash = cx.theme().surface.hover;
				cx.fill(Shape::rounded(body, radius), wash);
			}
			if active == Some(item.id) && interaction.focus_visible {
				let ring = cx.theme().chrome.focus_ring;
				cx.stroke(
					Shape::rounded(body.inflate(-1.0, -1.0), radius - 1.0),
					2.0,
					ring,
				);
			}
			if washed {
				// The accent bar at the start edge marks the selection without relying on a wash.
				let bar = f64::from(cx.theme().spacing.s1) / 2.0 + 1.0;
				let (x0, x1) = span(body, rtl, 0.0, bar);
				let accent = cx.theme().chrome.accent;
				cx.fill(
					Shape::rounded(
						Rect::new(
							x0,
							body.y0 + body.height() * 0.2,
							x1,
							body.y1 - body.height() * 0.2,
						),
						bar / 2.0,
					),
					accent,
				);
			}
			self.paint_row(cx, &item, row, selected);
		}
		cx.pop_clip();

		if let Some(thumb) = geometry.thumb(offset, rtl) {
			let colour = if interaction.hovered
				|| cx.state::<ListState>().is_some_and(|s| s.drag.is_some())
			{
				cx.theme().text.muted
			} else {
				cx.theme().border.strong
			};
			cx.fill(Shape::rounded(thumb, thumb.width() / 2.0), colour);
		}
		control::end(cx, opened);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		let geometry = Geometry::new(cx.theme(), cx.rect(), self.count(), self.bordered);
		match event {
			WidgetEvent::PointerMove { pos } => {
				let offset = cx.state_mut::<ListState>().offset;
				if let Some(grab) = cx.state_mut::<ListState>().drag {
					self.drag_to(cx, &geometry, pos.y - grab);
					return;
				}
				let row = geometry.row_at(*pos, offset, rtl);
				let state = cx.state_mut::<ListState>();
				if state.hover != row {
					state.hover = row;
					cx.request_repaint();
				}
			}
			WidgetEvent::PointerLeave => {
				let state = cx.state_mut::<ListState>();
				if state.hover.take().is_some() {
					cx.request_repaint();
				}
			}
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				pos,
			} => {
				let offset = cx.state_mut::<ListState>().offset;
				if let Some(thumb) = geometry.thumb(offset, rtl)
					&& thumb.inflate(self.grab_slop(cx), 0.0).contains(*pos)
				{
					cx.state_mut::<ListState>().drag = Some(pos.y - thumb.y0);
					cx.request_repaint();
				}
				cx.consume();
			}
			WidgetEvent::PointerUp { .. } => {
				if cx.state_mut::<ListState>().drag.take().is_some() {
					cx.request_repaint();
				}
			}
			WidgetEvent::Click {
				button: PointerButton::Primary,
				pos,
			} => self.click(cx, &geometry, *pos, rtl),
			WidgetEvent::Wheel { delta } => {
				let state = cx.state_mut::<ListState>();
				let before = geometry.clamp(state.offset);
				let after = geometry.clamp(before + delta.y);
				if (after - before).abs() > f64::EPSILON {
					state.offset = after;
					cx.request_repaint();
					cx.consume();
				}
			}
			WidgetEvent::FocusGained { .. } => {
				let known = self.active_index(cx.state_mut::<ListState>());
				if known.is_none()
					&& let Some(start) = self.starting_row()
				{
					self.activate_row(cx, start);
				}
				cx.request_repaint();
			}
			WidgetEvent::FocusLost => {
				cx.state_mut::<ListState>().find.clear();
				cx.request_repaint();
			}
			WidgetEvent::Key(key) if key.pressed => self.key(cx, &geometry, key, rtl),
			_ => {}
		}
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let role = if self.tree { Role::Tree } else { Role::List };
		let mut node = Node::new(role);
		node.set_label(self.label.resolve());
		node.set_clips_children();
		node.set_orientation(Orientation::Vertical);
		if self.mode == SelectMode::Multi {
			node.set_multiselectable();
		}
		let count = self.count();
		let geometry = Geometry::new(cx.theme(), cx.rect(), count, self.bordered);
		let state = cx.state::<ListState>();
		let offset = state.map_or(0.0, |state| state.offset);
		let active = state.and_then(|state| state.active.map(|(_, id)| id));
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		let mut access = Access::new(node);
		let mut active_node: Option<NodeId> = None;
		if count > 0 {
			for index in geometry.window(offset) {
				let Some(item) = self.source.item(index) else {
					continue;
				};
				let part = cx.id().part(index as u64 + 1);
				let row = geometry.row_rect(index, offset, rtl);
				let visible = row.intersect(geometry.inner);
				let mut node = self.row_node(&item, index, count);
				let scale = cx.scale();
				node.set_bounds(accesskit::Rect {
					x0: visible.x0 * scale,
					y0: visible.y0 * scale,
					x1: visible.x1.max(visible.x0) * scale,
					y1: visible.y1.max(visible.y0) * scale,
				});
				if active == Some(item.id) {
					active_node = Some(node_id(part));
				}
				access.parts.push((part, node));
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

// --- Painting and describing a row ----------------------------------------------------------

impl<Msg: 'static> List<Msg> {
	fn paint_row(&self, cx: &mut PaintCx<'_>, item: &ListItem, row: Rect, selected: bool) {
		let rtl = cx.is_rtl();
		let parts = row_parts(cx.theme(), self.mode, self.tree, item.level, row.width());
		let gap = f64::from(cx.theme().spacing.s2);
		let pad = f64::from(cx.theme().spacing.s3);
		let colour = if item.disabled {
			cx.theme().text.muted
		} else {
			cx.theme().text.primary
		};
		let opened = item.disabled;
		if opened {
			cx.push_layer(control::DISABLED_OPACITY);
		}
		if let Some((from, to)) = parts.chevron
			&& let Some(open) = item.expanded
		{
			let (x0, x1) = span(row, rtl, from, to);
			let slot = Rect::new(x0, row.y0, x1, row.y1);
			let stroke = cx.theme().text.secondary;
			cx.stroke(chevron(slot, open, rtl), 1.5, stroke);
		}
		if let Some((from, to)) = parts.check {
			let (x0, x1) = span(row, rtl, from, to);
			let side = to - from;
			let top = row.y0 + (row.height() - side) / 2.0;
			let boxed = Rect::new(x0, top, x1, top + side);
			let radius = f64::from(cx.theme().radius.sm);
			if selected {
				let accent = cx.theme().chrome.accent;
				cx.fill(Shape::rounded(boxed, radius), accent);
				let contrast = cx.theme().chrome.accent_contrast;
				cx.stroke(tick(boxed), 2.0, contrast);
			} else {
				let field = cx.theme().chrome.field_bg;
				cx.fill(Shape::rounded(boxed, radius), field);
				let border = cx.theme().border.default;
				cx.stroke(
					Shape::rounded(
						boxed.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0),
						radius - HAIRLINE / 2.0,
					),
					HAIRLINE,
					border,
				);
			}
		}
		// The detail takes the end of the row, up to two fifths of it; the label gets the rest.
		let detail_from = if item.detail.is_some() {
			row.width() * 0.6
		} else {
			row.width() - pad
		};
		let label_to = if item.detail.is_some() {
			detail_from - gap
		} else {
			row.width() - pad
		};
		let (lx0, lx1) = span(row, rtl, parts.label_from, label_to.max(parts.label_from));
		let label_colour = if selected && self.mode != SelectMode::Check {
			cx.theme().text.bright
		} else {
			colour
		};
		line(
			cx,
			&item.label.resolve(),
			Rect::new(lx0, row.y0, lx1, row.y1),
			label_colour,
			TextAlign::Start,
			"ui-base",
		);
		if let Some(detail) = &item.detail {
			let (dx0, dx1) = span(row, rtl, detail_from, row.width() - pad);
			let muted = cx.theme().text.muted;
			line(
				cx,
				&detail.resolve(),
				Rect::new(dx0, row.y0, dx1, row.y1),
				muted,
				TextAlign::End,
				"ui-sm",
			);
		}
		if opened {
			cx.pop_layer();
		}
	}

	fn level_of(&self, index: usize) -> u16 {
		self.source.item(index).map_or(0, |item| item.level)
	}

	/// Where row `index` sits among the rows that share its parent, and how many there are.
	fn sibling_set(&self, index: usize) -> (usize, usize) {
		let level = self.level_of(index);
		let mut position = 1;
		let mut before = index;
		while before > 0 {
			let candidate = self.level_of(before - 1);
			if candidate < level {
				break;
			}
			if candidate == level {
				position += 1;
			}
			before -= 1;
		}
		let mut size = position;
		let mut after = index + 1;
		while after < self.count() {
			let candidate = self.level_of(after);
			if candidate < level {
				break;
			}
			if candidate == level {
				size += 1;
			}
			after += 1;
		}
		(position, size)
	}

	fn row_node(&self, item: &ListItem, index: usize, count: usize) -> Node {
		let mut node = Node::new(if self.tree {
			Role::TreeItem
		} else {
			Role::ListItem
		});
		node.set_label(item.label.resolve());
		if let Some(detail) = &item.detail {
			node.set_description(detail.resolve());
		}
		let selected = self.selection.contains(item.id);
		if self.mode == SelectMode::Check {
			node.set_toggled(if selected {
				Toggled::True
			} else {
				Toggled::False
			});
		} else {
			node.set_selected(selected);
		}
		if item.disabled {
			node.set_disabled();
		}
		if self.tree {
			let (position, size) = self.sibling_set(index);
			node.set_position_in_set(position);
			node.set_size_of_set(size);
			node.set_level(usize::from(item.level) + 1);
			if let Some(open) = item.expanded {
				node.set_expanded(open);
			}
		} else {
			node.set_position_in_set(index + 1);
			node.set_size_of_set(count);
		}
		node.add_action(Action::Click);
		node
	}
}

// --- Events ---------------------------------------------------------------------------------

impl<Msg: 'static> List<Msg> {
	fn grab_slop(&self, cx: &EventCx<'_, Msg>) -> f64 {
		f64::from(cx.theme().spacing.s1)
	}

	fn drag_to(&self, cx: &mut EventCx<'_, Msg>, geometry: &Geometry, thumb_top: f64) {
		let track = geometry.inner.height();
		let length = (track * track / geometry.content()).clamp(MIN_THUMB.min(track), track);
		let travel = (track - length).max(1.0);
		let share = ((thumb_top - geometry.inner.y0) / travel).clamp(0.0, 1.0);
		cx.state_mut::<ListState>().offset = share * geometry.max_offset();
		cx.request_repaint();
	}

	fn click(&self, cx: &mut EventCx<'_, Msg>, geometry: &Geometry, pos: Point, rtl: bool) {
		let offset = cx.state_mut::<ListState>().offset;
		cx.consume();
		let Some(index) = geometry.row_at(pos, offset, rtl) else {
			return;
		};
		let Some(item) = self.source.item(index) else {
			return;
		};
		if item.disabled {
			return;
		}
		// A click on a tree row's chevron opens or closes it and does nothing else.
		if self.tree && item.expanded.is_some() {
			let row = geometry.row_rect(index, offset, rtl);
			let parts = row_parts(cx.theme(), self.mode, true, item.level, row.width());
			if let Some((from, to)) = parts.chevron {
				let (x0, x1) = span(row, rtl, from, to);
				if pos.x >= x0 && pos.x <= x1 {
					self.toggle_row(cx, item.id, !item.expanded.unwrap_or(false));
					self.activate_row(cx, index);
					return;
				}
			}
		}
		self.activate_row(cx, index);
		let modifiers = cx.modifiers();
		self.select(cx, Gesture::Click(index, modifiers));
	}

	fn key(&self, cx: &mut EventCx<'_, Msg>, geometry: &Geometry, key: &KeyEvent, rtl: bool) {
		let modifiers = key.modifiers;
		if modifiers.alt || modifiers.logo {
			return;
		}
		let active = self.active_index(cx.state_mut::<ListState>());
		let movement = match key.key {
			Key::ArrowDown => Some(Movement::Down),
			Key::ArrowUp => Some(Movement::Up),
			Key::Home => Some(Movement::First),
			Key::End => Some(Movement::Last),
			Key::PageDown => Some(Movement::PageDown),
			Key::PageUp => Some(Movement::PageUp),
			_ => None,
		};
		if let Some(movement) = movement {
			self.move_to(
				cx,
				geometry,
				move_active(self.count(), active, movement, geometry.page(), &|index| {
					self.enabled(index)
				}),
				modifiers,
			);
			cx.consume();
			return;
		}
		match &key.key {
			Key::Space
				if !modifiers.shift
					&& !key.repeat && !cx
					.state_mut::<ListState>()
					.find
					.is_active(Instant::now()) =>
			{
				if let Some(index) = active {
					self.select(cx, Gesture::Toggle(index));
				}
				cx.consume();
			}
			Key::Enter if !key.repeat => {
				if let (Some(index), Some(on_activate)) = (active, &self.on_activate)
					&& let Some(item) = self.source.item(index).filter(|item| !item.disabled)
				{
					cx.emit(on_activate(item.id));
					cx.consume();
				}
			}
			Key::ArrowRight | Key::ArrowLeft if self.tree && !modifiers.ctrl => {
				let towards_end = matches!(key.key, Key::ArrowRight) != rtl;
				self.tree_key(cx, geometry, active, towards_end);
				cx.consume();
			}
			Key::Character(letter)
				if letter.eq_ignore_ascii_case("a") && modifiers.ctrl && !modifiers.shift =>
			{
				self.select(cx, Gesture::SelectAll);
				cx.consume();
			}
			Key::Character(_) | Key::Space if !modifiers.ctrl => {
				let continuing = cx.state_mut::<ListState>().find.is_active(Instant::now());
				let typed = key
					.text
					.as_deref()
					.or((key.key == Key::Space).then_some(" "))
					.filter(|text| continuing || !text.trim().is_empty());
				if let Some(typed) = typed {
					let mut find = std::mem::take(&mut cx.state_mut::<ListState>().find);
					let found = find.find(
						typed,
						Instant::now(),
						self.count(),
						active,
						&|index| {
							self.source
								.item(index)
								.map_or_else(String::new, |item| item.label.resolve())
						},
						&|index| self.enabled(index),
					);
					cx.state_mut::<ListState>().find = find;
					self.move_to(cx, geometry, found, Modifiers::NONE);
					cx.consume();
				}
			}
			_ => {}
		}
	}

	/// Moves the active row to `target`, scrolls it into view and applies the selection the move
	/// brings.
	fn move_to(
		&self,
		cx: &mut EventCx<'_, Msg>,
		_geometry: &Geometry,
		target: Option<usize>,
		modifiers: Modifiers,
	) {
		let Some(target) = target else {
			return;
		};
		self.activate_row(cx, target);
		self.select(cx, Gesture::Move(target, modifiers));
	}

	/// Right (or Left, reading right to left) in a tree: open a closed row, else step into its
	/// first child. The other way: close an open row, else step up to its parent.
	fn tree_key(
		&self,
		cx: &mut EventCx<'_, Msg>,
		geometry: &Geometry,
		active: Option<usize>,
		towards_end: bool,
	) {
		let Some(index) = active else {
			return;
		};
		let Some(item) = self.source.item(index) else {
			return;
		};
		if towards_end {
			match item.expanded {
				Some(false) => self.toggle_row(cx, item.id, true),
				Some(true) if index + 1 < self.count() && self.level_of(index + 1) > item.level => {
					self.move_to(cx, geometry, Some(index + 1), Modifiers::NONE);
				}
				_ => {}
			}
		} else if item.expanded == Some(true) {
			self.toggle_row(cx, item.id, false);
		} else if item.level > 0
			&& let Some(parent) = (0..index)
				.rev()
				.find(|candidate| self.level_of(*candidate) < item.level)
		{
			self.move_to(cx, geometry, Some(parent), Modifiers::NONE);
		}
	}
}

/// The id a list gives the accessibility node of its row at `index`, for tests that look rows up.
pub fn row_node_id(list: WidgetId, index: usize) -> NodeId {
	node_id(list.part(index as u64 + 1))
}
