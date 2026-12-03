// The dropdown: a closed field that opens a list of choices inside the window.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The dropdown: a closed field that opens a list of choices inside the window.
//!
//! The app owns two things, the chosen option and whether the list is open, so the widget can
//! size itself: open, it is the field and the list stacked, and what lies below moves down. That
//! is the in-window popup the toolkit uses until core has an overlay layer (UIK-115); the field,
//! the keyboard and the accessibility tree are the ones a floating list would have.
//!
//! - **Closed:** Space, Enter or the arrow keys open it; a typed letter picks the next option that
//!   starts with it.
//! - **Open:** the arrow keys, Home and End move the highlight over enabled options; typing finds
//!   by prefix; Enter or Space chooses and closes; Escape closes; Tab and a click elsewhere close
//!   it. A click on an option chooses it.

use std::rc::Rc;

use accesskit::{Action, HasPopup, Node, Role};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{BezPath, Point, Rect, Size};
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

type Change<T, Msg> = Rc<dyn Fn(T) -> Msg>;

/// A select field.
pub struct Dropdown<Msg> {
	label: UiText,
	options: Vec<DropdownOption>,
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
			options: options.into_iter().collect(),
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
		Element::new(dropdown)
	}
}

/// Where the field and the list sit inside the widget's box.
struct Parts {
	field: Rect,
	list: Option<Rect>,
	row_height: f64,
	list_padding: f64,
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

fn parts(theme: &Theme, rect: Rect, text_height: f64, open: bool, count: usize) -> Parts {
	let field_h = field_height(theme, text_height);
	let row_height = text_height + f64::from(theme.spacing.s1) * 2.0;
	let list_padding = f64::from(theme.spacing.s1);
	let field = Rect::new(rect.x0, rect.y0, rect.x1, rect.y0 + field_h);
	let list = open.then(|| {
		let top = field.y1 + f64::from(theme.spacing.s1);
		Rect::new(
			rect.x0,
			top,
			rect.x1,
			top + row_height * count as f64 + list_padding * 2.0,
		)
	});
	Parts {
		field,
		list,
		row_height,
		list_padding,
	}
}

impl Parts {
	/// The option under `point`, if the point is on a row of the list.
	fn row_at(&self, point: Point, count: usize) -> Option<usize> {
		let list = self.list?;
		if !list.contains(point) {
			return None;
		}
		let index = ((point.y - list.y0 - self.list_padding) / self.row_height).floor();
		(index >= 0.0 && (index as usize) < count).then_some(index as usize)
	}

	fn row(&self, index: usize) -> Option<Rect> {
		let list = self.list?;
		let top = list.y0 + self.list_padding + self.row_height * index as f64;
		Some(Rect::new(
			list.x0 + self.list_padding,
			top,
			list.x1 - self.list_padding,
			top + self.row_height,
		))
	}
}

impl<Msg: 'static> Widget<Msg> for Dropdown<Msg> {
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
		let height = parts(
			theme,
			Rect::new(0.0, 0.0, width, 0.0),
			text_height,
			self.open,
			self.options.len(),
		);
		let bottom = height.list.map_or(height.field.y1, |list| list.y1);
		Size::new(width, bottom)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let opened = control::begin(cx);
		let interaction = cx.interaction();
		let style = cx.text_style("ui-base");
		let text_height = line_height(cx.theme());
		let layout = parts(
			cx.theme(),
			cx.rect(),
			text_height,
			self.open,
			self.options.len(),
		);
		let radius = f64::from(cx.theme().radius.sm);
		let field = layout.field;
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

		if let Some(list) = layout.list {
			let highlight = cx
				.state::<DropdownState>()
				.and_then(|state| state.highlight);
			let menu = cx.theme().chrome.bg_menu;
			cx.fill(Shape::rounded(list, radius), menu);
			cx.stroke(
				Shape::rounded(
					list.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0),
					radius - HAIRLINE / 2.0,
				),
				HAIRLINE,
				cx.theme().border.default,
			);
			for (index, option) in self.options.iter().enumerate() {
				let Some(row) = layout.row(index) else {
					continue;
				};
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
		control::end(cx, opened);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let style = line_height(cx.theme());
		let layout = parts(cx.theme(), cx.rect(), style, self.open, self.options.len());
		match event {
			WidgetEvent::PointerMove { pos } if self.open => {
				let row = layout.row_at(*pos, self.options.len());
				let state = cx.state_mut::<DropdownState>();
				if let Some(row) = row.filter(|row| self.enabled(*row))
					&& state.highlight != Some(row)
				{
					state.highlight = Some(row);
					cx.request_repaint();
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
					if let Some(row) = layout.row_at(*pos, self.options.len()) {
						if self.enabled(row) {
							self.choose(cx, row);
						}
					} else {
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
		let mut access = Access::new(node);
		if self.open {
			let text_height = line_height(cx.theme());
			let layout = parts(cx.theme(), cx.rect(), text_height, true, self.options.len());
			for (index, option) in self.options.iter().enumerate() {
				let mut item = Node::new(Role::ListBoxOption);
				item.set_label(option.label.resolve());
				item.set_selected(self.selected == Some(index));
				item.set_position_in_set(index + 1);
				item.set_size_of_set(self.options.len());
				if option.disabled {
					item.set_disabled();
				}
				if let Some(row) = layout.row(index) {
					let scale = cx.scale();
					item.set_bounds(accesskit::Rect {
						x0: row.x0 * scale,
						y0: row.y0 * scale,
						x1: row.x1 * scale,
						y1: row.y1 * scale,
					});
				}
				access.parts.push((cx.id().part(index as u64 + 1), item));
			}
		}
		Some(access)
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
		let state = cx.state_mut::<DropdownState>();
		state.highlight = start;
		state.find.clear();
		self.set_open(cx, true);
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
			cx.state_mut::<DropdownState>().highlight = Some(index);
			cx.request_repaint();
			cx.consume();
		}
	}
}
