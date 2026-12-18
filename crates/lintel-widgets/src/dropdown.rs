// The dropdown: a closed field that opens a list of choices inside the window.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The dropdown: a closed field that opens a list of choices over the page.
//!
//! The field is the widget: it takes the focus, owns the keyboard and is all that takes room in
//! the layout. While the list is open it is the field's child, floating on core's overlay layer
//! (UIK-173), so it is placed under the field (or over it when there is more room above), is at
//! least as wide as the field, is no taller than twelve rows or the room there is, and scrolls
//! inside that. It draws over, and is not clipped by, what lies around the field, and the page does
//! not move. The wheel turns the list, not the page; scrolling the page, a press elsewhere or the
//! window going inactive closes it. The focus stays on the field, which tells assistive technology
//! the list it controls and the option the highlight is on (`active_descendant`).
//!
//! The closed field shows the chosen option on one line, whatever the field's width: a label that does
//! not fit ends in an ellipsis and the field keeps its height. The accessibility tree carries the full
//! label as the field's value (UIK-392).
//!
//! The app owns two things, the chosen option and whether the list is open (`open`, with
//! `on_open_change` asking for it to change).
//!
//! - **Closed:** Space, Enter or the arrow keys open it; a typed letter picks the next option that
//!   starts with it.
//! - **Open:** the arrow keys, Home and End move the highlight over enabled options (and scroll it
//!   into view); typing finds by prefix; Enter or Space chooses and closes; Escape closes; Tab and a
//!   click elsewhere close it. A click on an option chooses it.

use std::rc::Rc;

use accesskit::{Action, HasPopup, Node, Role};
use lintel_core::a11y::node_id;
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{BezPath, Point, Rect, Size};
use lintel_core::id::{WidgetId, key_of};
use lintel_core::layout::{Dim, Padding, Space, column, scroll, stack};
use lintel_core::overlay::{Anchor, Overlay, Place, Side};
use lintel_core::state::ScrollState;
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::control::{self, HAIRLINE};

/// One choice in a dropdown.
#[derive(Clone, Debug, PartialEq)]
pub struct DropdownOption {
	label: UiText,
	disabled: bool,
}

impl DropdownOption {
	/// An option labelled `label`.
	pub fn new(label: UiText) -> DropdownOption {
		DropdownOption {
			label,
			disabled: false,
		}
	}

	/// Whether the option cannot be chosen. It stays in the list.
	pub fn disabled(mut self, disabled: bool) -> DropdownOption {
		self.disabled = disabled;
		self
	}
}

/// What a dropdown remembers between rebuilds.
#[derive(Default)]
struct DropdownState {
	/// The option the keyboard or pointer is on while the list is open.
	highlight: Option<usize>,
	/// What has been typed, for find-by-prefix.
	find: String,
}

/// What the open list remembers: the row the highlight is on. The field writes it (it has the
/// keyboard and sees the pointer through the events that bubble up from the list) and the list
/// reads it to draw.
#[derive(Default)]
struct ListState {
	highlight: Option<usize>,
}

type Change<T, Msg> = Rc<dyn Fn(T) -> Msg>;

/// The key the list's overlay carries, so its id (and that of what is inside it) follows from the
/// field's.
const LIST_KEY: &str = "dropdown-list";

/// The most rows the list shows before it scrolls.
const MAX_ROWS: f32 = 12.0;

/// The list's tallest height: [`MAX_ROWS`] rows of the base text (13 px at 1.5) and `space-1` above
/// and below each, with `space-1` of padding around them. The theme's `space-1` and base size are
/// the design system's, so the number stays in step with them.
const LIST_MAX_HEIGHT: f32 = MAX_ROWS * (13.0 * 1.5 + 2.0 * 4.0) + 2.0 * 4.0;

/// The gap between the field and its list, `space-1`.
const LIST_GAP: f64 = 4.0;

/// The ids of the parts of an open list, from the field's.
struct ListIds {
	scroll: WidgetId,
	body: WidgetId,
}

fn list_ids(field: WidgetId) -> ListIds {
	// The overlay is a stack of its surface and a padded column holding the scroll container, which
	// holds the rows.
	let scroll = field.keyed(key_of(LIST_KEY)).child(1).child(0);
	ListIds {
		scroll,
		body: scroll.child(0),
	}
}

/// A select field.
pub struct Dropdown<Msg> {
	label: UiText,
	options: Rc<Vec<DropdownOption>>,
	selected: Option<usize>,
	placeholder: Option<UiText>,
	open: bool,
	invalid: bool,
	on_open_change: Option<Change<bool, Msg>>,
	on_select: Option<Change<usize, Msg>>,
}

impl<Msg: 'static> Dropdown<Msg> {
	/// A dropdown named `label` (what is being chosen) holding `options`.
	pub fn new(label: UiText, options: impl IntoIterator<Item = DropdownOption>) -> Dropdown<Msg> {
		Dropdown {
			label,
			options: Rc::new(options.into_iter().collect()),
			selected: None,
			placeholder: None,
			open: false,
			invalid: false,
			on_open_change: None,
			on_select: None,
		}
	}

	/// The chosen option, by index.
	pub fn selected(mut self, selected: Option<usize>) -> Dropdown<Msg> {
		self.selected = selected;
		self
	}

	/// What the closed field says while nothing is chosen.
	pub fn placeholder(mut self, placeholder: UiText) -> Dropdown<Msg> {
		self.placeholder = Some(placeholder);
		self
	}

	/// Whether the list is open.
	pub fn open(mut self, open: bool) -> Dropdown<Msg> {
		self.open = open;
		self
	}

	/// Marks the choice as not valid (a required choice left empty): the border is the error colour.
	pub fn invalid(mut self, invalid: bool) -> Dropdown<Msg> {
		self.invalid = invalid;
		self
	}

	/// What the app receives when the list should open or close.
	pub fn on_open_change(mut self, message: impl Fn(bool) -> Msg + 'static) -> Dropdown<Msg> {
		self.on_open_change = Some(Rc::new(message));
		self
	}

	/// What the app receives when an option is chosen: its index. The list should close too.
	pub fn on_select(mut self, message: impl Fn(usize) -> Msg + 'static) -> Dropdown<Msg> {
		self.on_select = Some(Rc::new(message));
		self
	}

	fn set_open(&self, cx: &mut EventCx<'_, Msg>, open: bool) {
		if self.open != open
			&& let Some(on_open_change) = &self.on_open_change
		{
			cx.emit(on_open_change(open));
		}
	}

	fn choose(&self, cx: &mut EventCx<'_, Msg>, index: usize) {
		if let Some(on_select) = &self.on_select {
			cx.emit(on_select(index));
		}
		self.set_open(cx, false);
	}

	fn enabled(&self, index: usize) -> bool {
		self.options
			.get(index)
			.is_some_and(|option| !option.disabled)
	}

	/// The enabled option `step` places from `from`, not wrapping.
	fn walk(&self, from: Option<usize>, forward: bool) -> Option<usize> {
		let mut at = from;
		loop {
			at = match (at, forward) {
				(None, true) => Some(0),
				(None, false) => self.options.len().checked_sub(1),
				(Some(index), true) => Some(index + 1),
				(Some(0), false) => return from,
				(Some(index), false) => Some(index - 1),
			};
			match at {
				Some(index) if index >= self.options.len() => return from,
				Some(index) if self.enabled(index) => return Some(index),
				Some(_) => {}
				None => return from,
			}
		}
	}

	fn first_enabled(&self) -> Option<usize> {
		(0..self.options.len()).find(|index| self.enabled(*index))
	}

	fn last_enabled(&self) -> Option<usize> {
		(0..self.options.len())
			.rev()
			.find(|index| self.enabled(*index))
	}

	/// The first enabled option whose label starts with `prefix`, looking from `after` on and
	/// then from the top.
	fn find(&self, prefix: &str, after: Option<usize>) -> Option<usize> {
		let prefix = prefix.to_lowercase();
		let start = after.map_or(0, |index| index + 1);
		let order = (start..self.options.len()).chain(0..start.min(self.options.len()));
		order.into_iter().find(|index| {
			self.enabled(*index)
				&& self.options[*index]
					.label
					.resolve()
					.to_lowercase()
					.starts_with(&prefix)
		})
	}

	/// Extends the typed prefix with `typed` and finds the option it names.
	fn type_to_find(
		&self,
		state: &mut DropdownState,
		typed: &str,
		current: Option<usize>,
	) -> Option<usize> {
		let extended = format!("{}{typed}", state.find);
		// A prefix that was already the start of the current option keeps it; a repeat of one
		// letter walks on to the next option with that letter.
		if let Some(found) = self.find(&extended, current.map(|index| index.wrapping_sub(1)))
			&& Some(found) == current
		{
			state.find = extended;
			return Some(found);
		}
		if let Some(found) = self.find(&extended, None) {
			state.find = extended;
			return Some(found);
		}
		state.find = typed.to_string();
		self.find(typed, current)
	}
}

impl<Msg: 'static> From<Dropdown<Msg>> for Element<Msg> {
	fn from(dropdown: Dropdown<Msg>) -> Self {
		let list = dropdown.list();
		let field = Element::new(dropdown);
		match list {
			Some(list) => field.child(list),
			None => field,
		}
	}
}

impl<Msg: 'static> Dropdown<Msg> {
	/// The open list: a surface under a padded, scrolling column of rows, floating under the field.
	fn list(&self) -> Option<Element<Msg>> {
		if !self.open {
			return None;
		}
		let rows = ListBody {
			label: self.label.clone(),
			options: self.options.clone(),
			selected: self.selected,
		};
		let mut overlay = Overlay::new(Anchor::Parent {
			side: Side::Below,
			align: Place::Start,
		})
		.gap(LIST_GAP)
		.match_target_width(true)
		.max_height(Dim::Px(LIST_MAX_HEIGHT))
		.fit_to_room(true)
		.opener_toggles(true)
		.close_on_target_hidden(true);
		if let Some(on_open_change) = self.on_open_change.clone() {
			overlay = overlay.dismiss(move || on_open_change(false));
		}
		Some(
			stack([
				Element::new(ListSurface),
				column([scroll(Element::new(rows))]).padding(Padding::all(Space::S1)),
			])
			.key(LIST_KEY)
			.overlay(overlay),
		)
	}
}

/// The height of one line of the base UI style.
fn line_height(theme: &Theme) -> f64 {
	f64::from(
		theme
			.type_style("ui-base")
			.map_or(theme.font_size.base * 1.45, |style| {
				style.size * style.line_height
			}),
	)
}

fn field_height(theme: &Theme, text_height: f64) -> f64 {
	text_height + f64::from(theme.spacing.s2) * 2.0 + HAIRLINE * 2.0
}

/// The height of one row of the list.
fn row_height(theme: &Theme) -> f64 {
	line_height(theme) + f64::from(theme.spacing.s1) * 2.0
}

/// The surface of the open list: the menu colour and a hairline border.
struct ListSurface;

impl<Msg: 'static> Widget<Msg> for ListSurface {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let radius = f64::from(cx.theme().radius.sm);
		let menu = cx.theme().chrome.bg_menu;
		cx.fill(Shape::rounded(rect, radius), menu);
		let border = cx.theme().border.default;
		cx.stroke(
			Shape::rounded(
				rect.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0),
				radius - HAIRLINE / 2.0,
			),
			HAIRLINE,
			border,
		);
	}
}

/// The rows of the open list, one after another. It is as tall as all of them; the scroll container
/// around it shows part when there are more than fit.
struct ListBody {
	label: UiText,
	options: Rc<Vec<DropdownOption>>,
	selected: Option<usize>,
}

impl<Msg: 'static> Widget<Msg> for ListBody {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let theme = cx.theme();
		let style = cx.text_style("ui-base");
		let widest = self
			.options
			.iter()
			.map(|option| cx.measure_text(&option.label.resolve(), &style, None).width)
			.fold(0.0_f64, f64::max);
		Size::new(
			widest + f64::from(theme.spacing.s3) * 2.0,
			row_height(theme) * self.options.len() as f64,
		)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let style = cx.text_style("ui-base");
		let rect = cx.rect();
		let row_h = row_height(cx.theme());
		let radius = f64::from(cx.theme().radius.sm);
		let pad = f64::from(cx.theme().spacing.s3);
		let highlight = cx.state::<ListState>().and_then(|state| state.highlight);
		for (index, option) in self.options.iter().enumerate() {
			let top = rect.y0 + row_h * index as f64;
			let row = Rect::new(rect.x0, top, rect.x1, top + row_h);
			if highlight == Some(index) && !option.disabled {
				let wash = cx.theme().chrome.accent_soft;
				cx.fill(Shape::rounded(row, radius), wash);
			}
			let colour = if option.disabled {
				cx.theme().text.muted
			} else if self.selected == Some(index) {
				cx.theme().chrome.accent
			} else {
				cx.theme().text.primary
			};
			let area = Rect::new(row.x0 + pad / 2.0, row.y0, row.x1 - pad / 2.0, row.y1);
			cx.draw_text(
				&option.label.resolve(),
				&style,
				area,
				colour,
				TextAlign::Start,
			);
		}
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::ListBox);
		node.set_label(self.label.resolve());
		let mut access = Access::new(node);
		let rect = cx.rect();
		let row_h = row_height(cx.theme());
		let scale = cx.scale();
		for (index, option) in self.options.iter().enumerate() {
			let mut item = Node::new(Role::ListBoxOption);
			item.set_label(option.label.resolve());
			item.set_selected(self.selected == Some(index));
			item.set_position_in_set(index + 1);
			item.set_size_of_set(self.options.len());
			if option.disabled {
				item.set_disabled();
			}
			let top = rect.y0 + row_h * index as f64;
			item.set_bounds(accesskit::Rect {
				x0: rect.x0 * scale,
				y0: top * scale,
				x1: rect.x1 * scale,
				y1: (top + row_h) * scale,
			});
			access.parts.push((cx.id().part(index as u64 + 1), item));
		}
		Some(access)
	}
}

impl<Msg: 'static> Widget<Msg> for Dropdown<Msg> {
	fn cursor(
		&self,
		_cx: &lintel_core::cursor::CursorCx<'_>,
		_pos: lintel_core::geometry::Point,
	) -> Option<lintel_core::cursor::CursorShape> {
		use lintel_core::cursor::CursorShape;
		Some(CursorShape::Pointer)
	}

	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let style = cx.text_style("ui-base");
		let widest = self
			.options
			.iter()
			.map(|option| option.label.resolve())
			.chain(self.placeholder.iter().map(UiText::resolve))
			.map(|text| cx.measure_text(&text, &style, None).width)
			.fold(0.0_f64, f64::max);
		let text_height = line_height(theme);
		let chevron = f64::from(theme.spacing.s4) + f64::from(theme.spacing.s2);
		let inner = f64::from(theme.spacing.s3) * 2.0 + HAIRLINE * 2.0;
		let width = bounds.max_width.map_or(widest + chevron + inner, |max| {
			f64::from(max).min(widest + chevron + inner)
		});
		Size::new(width, field_height(theme, text_height))
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let opened = control::begin(cx);
		let interaction = cx.interaction();
		let style = cx.text_style("ui-base");
		let radius = f64::from(cx.theme().radius.sm);
		let field = cx.rect();
		let fill = control::lift(cx.theme().chrome.field_bg, interaction);
		cx.fill(Shape::rounded(field, radius), fill);
		let border = control::outline(cx.theme(), interaction, self.invalid);
		cx.stroke(
			Shape::rounded(
				field.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0),
				radius - HAIRLINE / 2.0,
			),
			HAIRLINE,
			border,
		);
		let pad = f64::from(cx.theme().spacing.s3);
		let chevron_room = f64::from(cx.theme().spacing.s4) + f64::from(cx.theme().spacing.s2);
		let rtl = cx.is_rtl();
		let text_area = if rtl {
			Rect::new(field.x0 + chevron_room, field.y0, field.x1 - pad, field.y1)
		} else {
			Rect::new(field.x0 + pad, field.y0, field.x1 - chevron_room, field.y1)
		};
		let chosen = self
			.selected
			.and_then(|index| self.options.get(index))
			.map(|option| option.label.resolve());
		let (text, colour) = match (&chosen, &self.placeholder) {
			(Some(text), _) => (text.clone(), cx.theme().text.primary),
			(None, Some(placeholder)) => (placeholder.resolve(), cx.theme().text.muted),
			(None, None) => (String::new(), cx.theme().text.muted),
		};
		// One line: a label too long for the field ends in an ellipsis. The full text stays in the
		// accessibility tree as the field's value.
		let (text, _) = control::ellipsise(cx, &text, &style, text_area.width().max(0.0));
		cx.draw_text(&text, &style, text_area, colour, TextAlign::Start);
		// The chevron sits at the end of the reading direction.
		let side = f64::from(cx.theme().spacing.s2);
		let middle = field.y0 + field.height() / 2.0;
		let edge = if rtl {
			field.x0 + pad + side
		} else {
			field.x1 - pad - side
		};
		let mut chevron = BezPath::new();
		let tip = if self.open { -side / 4.0 } else { side / 4.0 };
		chevron.move_to((edge - side / 2.0, middle - tip));
		chevron.line_to((edge, middle + tip));
		chevron.line_to((edge + side / 2.0, middle - tip));
		let chevron_colour = cx.theme().text.secondary;
		cx.stroke(chevron, 1.5, chevron_colour);

		control::end(cx, opened);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			// The list is this widget's child, so the pointer over it reaches the field: it is the
			// field that tracks the highlight and chooses.
			WidgetEvent::PointerMove { pos } if self.open => {
				if let Some(row) = self.row_at(cx, *pos)
					&& self.enabled(row)
					&& cx.state_mut::<DropdownState>().highlight != Some(row)
				{
					self.set_highlight(cx, Some(row));
				}
			}
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => cx.consume(),
			WidgetEvent::Click {
				button: PointerButton::Primary,
				pos,
			} => {
				if self.open {
					if let Some(row) = self.row_at(cx, *pos) {
						if self.enabled(row) {
							self.choose(cx, row);
						}
					} else if cx.rect().contains(*pos) {
						self.set_open(cx, false);
					}
				} else {
					self.begin(cx);
				}
				cx.consume();
			}
			WidgetEvent::FocusLost => {
				cx.state_mut::<DropdownState>().find.clear();
				self.set_open(cx, false);
			}
			WidgetEvent::Key(key) if key.pressed => {
				if key.modifiers.ctrl || key.modifiers.alt {
					return;
				}
				let highlight = cx.state_mut::<DropdownState>().highlight;
				if self.open {
					self.key_open(cx, key, highlight);
				} else {
					self.key_closed(cx, key);
				}
			}
			_ => {}
		}
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::ComboBox);
		node.set_label(self.label.resolve());
		if let Some(chosen) = self.selected.and_then(|index| self.options.get(index)) {
			node.set_value(chosen.label.resolve());
		}
		if let Some(placeholder) = &self.placeholder {
			node.set_placeholder(placeholder.resolve());
		}
		node.set_expanded(self.open);
		node.set_has_popup(HasPopup::Listbox);
		node.add_action(Action::Click);
		if self.invalid {
			node.set_invalid(accesskit::Invalid::True);
		}
		if self.open {
			let ids = list_ids(cx.id());
			node.push_controlled(node_id(ids.body));
			if let Some(highlight) = cx
				.state::<DropdownState>()
				.and_then(|state| state.highlight)
				.filter(|index| *index < self.options.len())
			{
				node.set_active_descendant(node_id(ids.body.part(highlight as u64 + 1)));
			}
		}
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.sm
	}
}

impl<Msg: 'static> Dropdown<Msg> {
	/// Opens the list with the highlight on the chosen option, or the first enabled one.
	fn begin(&self, cx: &mut EventCx<'_, Msg>) {
		let start = self
			.selected
			.filter(|index| self.enabled(*index))
			.or_else(|| self.first_enabled());
		cx.state_mut::<DropdownState>().find.clear();
		self.set_highlight(cx, start);
		// The list is not laid out yet, so its height is not known: put the chosen row a couple of
		// rows from the top, and core keeps the offset inside the content.
		if let Some(start) = start {
			let row_h = row_height(cx.theme());
			let offset = (start as f64 * row_h - 2.0 * row_h).max(0.0);
			cx.state_of::<ScrollState>(list_ids(cx.id()).scroll).offset = offset as f32;
		}
		self.set_open(cx, true);
	}

	/// The option under `point`, if it is on a row of the open list.
	fn row_at(&self, cx: &EventCx<'_, Msg>, point: Point) -> Option<usize> {
		let body = cx.rect_of(list_ids(cx.id()).body)?;
		if !body.contains(point) {
			return None;
		}
		let index = ((point.y - body.y0) / row_height(cx.theme())).floor();
		(index >= 0.0 && (index as usize) < self.options.len()).then_some(index as usize)
	}

	/// Moves the highlight, in the field's memory (for the accessibility tree) and in the list's
	/// (for drawing).
	fn set_highlight(&self, cx: &mut EventCx<'_, Msg>, highlight: Option<usize>) {
		cx.state_mut::<DropdownState>().highlight = highlight;
		let body = list_ids(cx.id()).body;
		cx.state_of::<ListState>(body).highlight = highlight;
		cx.request_repaint();
	}

	/// Scrolls the list so that the row at `index` is in view.
	fn reveal(&self, cx: &mut EventCx<'_, Msg>, index: usize) {
		let scroll = list_ids(cx.id()).scroll;
		let Some(view) = cx.rect_of(scroll) else {
			return;
		};
		let row_h = row_height(cx.theme());
		let (top, bottom) = (index as f64 * row_h, (index as f64 + 1.0) * row_h);
		let state = cx.state_of::<ScrollState>(scroll);
		let offset = f64::from(state.offset);
		let next = if top < offset {
			top
		} else if bottom > offset + view.height() {
			bottom - view.height()
		} else {
			return;
		};
		state.offset = next as f32;
		cx.request_layout();
	}

	fn key_closed(&self, cx: &mut EventCx<'_, Msg>, key: &lintel_core::event::KeyEvent) {
		match &key.key {
			Key::Space | Key::Enter | Key::ArrowDown | Key::ArrowUp if !key.repeat => {
				self.begin(cx);
				cx.consume();
			}
			Key::Character(_) => {
				if let Some(typed) = key.text.as_deref().filter(|text| !text.trim().is_empty()) {
					let mut state = DropdownState {
						find: std::mem::take(&mut cx.state_mut::<DropdownState>().find),
						highlight: None,
					};
					let found = self.type_to_find(&mut state, typed, self.selected);
					cx.state_mut::<DropdownState>().find = state.find;
					if let (Some(found), Some(on_select)) = (found, &self.on_select) {
						cx.emit(on_select(found));
					}
					cx.consume();
				}
			}
			_ => {}
		}
	}

	fn key_open(
		&self,
		cx: &mut EventCx<'_, Msg>,
		key: &lintel_core::event::KeyEvent,
		highlight: Option<usize>,
	) {
		let moved = match &key.key {
			Key::ArrowDown => Some(self.walk(highlight, true)),
			Key::ArrowUp => Some(self.walk(highlight, false)),
			Key::Home => Some(self.first_enabled()),
			Key::End => Some(self.last_enabled()),
			Key::Enter | Key::Space if !key.repeat => {
				if let Some(index) = highlight.filter(|index| self.enabled(*index)) {
					self.choose(cx, index);
				}
				cx.consume();
				return;
			}
			Key::Escape => {
				self.set_open(cx, false);
				cx.consume();
				return;
			}
			Key::Tab => {
				self.set_open(cx, false);
				return;
			}
			Key::Character(_) => {
				if let Some(typed) = key.text.as_deref().filter(|text| !text.trim().is_empty()) {
					let mut state = DropdownState {
						find: std::mem::take(&mut cx.state_mut::<DropdownState>().find),
						highlight: None,
					};
					let found = self.type_to_find(&mut state, typed, highlight);
					cx.state_mut::<DropdownState>().find = state.find;
					cx.consume();
					found.map(Some)
				} else {
					None
				}
			}
			_ => None,
		};
		if let Some(Some(index)) = moved {
			self.set_highlight(cx, Some(index));
			self.reveal(cx, index);
			cx.consume();
		}
	}
}
