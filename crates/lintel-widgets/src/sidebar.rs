// The sidebar with step states.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The sidebar with step states.
//!
//! A column of rows 220 px wide (the settings shell's width): an optional icon or step marker and
//! a label, with the chosen row filled with the accent wash. A row can carry a [`StepState`], so
//! the same sidebar is a settings menu (no states) or a wizard's list of steps:
//!
//! - **Done:** a green disc with a tick.
//! - **Current:** an accent ring with a dot.
//! - **Blocked:** a muted ring with a dash; the row is dimmed, cannot be chosen and is skipped by
//!   the keyboard.
//!
//! The app owns which row is chosen. The sidebar is one Tab stop; Up, Down, Home and End choose the
//! previous, next, first and last row that is not blocked (the choice follows the keyboard, as in a
//! settings list), and a click chooses a row. Accessibility: a list whose items are the rows, each
//! with its position and the size of the set, whether it is chosen, and its step state as the
//! description.

use std::rc::Rc;

use accesskit::{Action, Node, Role};
use lintel_core::a11y::node_id;
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{BezPath, Point, Rect, Size};
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::{UiText, msg, t};
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::control::{self, HAIRLINE};
use crate::list::row_height;

/// Where a row stands in a sequence of steps.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum StepState {
	/// Not a step: an ordinary row.
	#[default]
	Plain,
	/// Finished.
	Done,
	/// The step the person is on.
	Current,
	/// Cannot be reached until an earlier step is finished.
	Blocked,
}

/// One row of a sidebar.
#[derive(Clone, Debug)]
pub struct SidebarItem {
	label: UiText,
	state: StepState,
	icon: Option<BezPath>,
}

impl SidebarItem {
	/// A row labelled `label`.
	pub fn new(label: UiText) -> SidebarItem {
		SidebarItem {
			label,
			state: StepState::Plain,
			icon: None,
		}
	}

	/// The row's step state.
	pub fn state(mut self, state: StepState) -> SidebarItem {
		self.state = state;
		self
	}

	/// An icon drawn in the row's marker slot, as a stroked path on a 16 by 16 grid. A step state
	/// other than plain draws its marker instead.
	pub fn icon(mut self, icon: BezPath) -> SidebarItem {
		self.icon = Some(icon);
		self
	}

	fn blocked(&self) -> bool {
		self.state == StepState::Blocked
	}

	fn describes(&self) -> Option<UiText> {
		match self.state {
			StepState::Plain => None,
			StepState::Done => Some(t(msg::SIDEBAR_STEP_DONE)),
			StepState::Current => Some(t(msg::SIDEBAR_STEP_CURRENT)),
			StepState::Blocked => Some(t(msg::SIDEBAR_STEP_BLOCKED)),
		}
	}
}

#[derive(Default)]
struct SidebarState {
	hover: Option<usize>,
}

struct Sidebar<Msg> {
	label: UiText,
	items: Vec<SidebarItem>,
	selected: usize,
	on_select: Rc<dyn Fn(usize) -> Msg>,
}

/// The side of the marker slot: the 16 px icon grid.
fn marker_side(theme: &Theme) -> f64 {
	f64::from(theme.spacing.s4)
}

struct Layout {
	inner: Rect,
	row: f64,
	gap: f64,
}

impl Layout {
	fn new(theme: &Theme, rect: Rect) -> Layout {
		let pad = f64::from(theme.spacing.s2);
		Layout {
			inner: rect.inflate(-pad, -pad),
			row: row_height(theme) + f64::from(theme.spacing.s1),
			gap: f64::from(theme.spacing.s1),
		}
	}

	fn row(&self, index: usize) -> Rect {
		let top = self.inner.y0 + (self.row + self.gap) * index as f64;
		Rect::new(self.inner.x0, top, self.inner.x1, top + self.row)
	}

	fn row_at(&self, point: Point, count: usize) -> Option<usize> {
		if !self.inner.contains(point) {
			return None;
		}
		let index = ((point.y - self.inner.y0) / (self.row + self.gap)).floor();
		let index = index as usize;
		(index < count && self.row(index).contains(point)).then_some(index)
	}
}

impl<Msg: 'static> Sidebar<Msg> {
	fn selectable(&self, index: usize) -> bool {
		self.items.get(index).is_some_and(|item| !item.blocked())
	}

	fn step(&self, forward: bool) -> Option<usize> {
		if forward {
			(self.selected + 1..self.items.len()).find(|index| self.selectable(*index))
		} else {
			(0..self.selected)
				.rev()
				.find(|index| self.selectable(*index))
		}
	}

	fn has_markers(&self) -> bool {
		self.items
			.iter()
			.any(|item| item.state != StepState::Plain || item.icon.is_some())
	}

	fn paint_marker(&self, cx: &mut PaintCx<'_>, item: &SidebarItem, slot: Rect) {
		let (x, y) = ((slot.x0 + slot.x1) / 2.0, (slot.y0 + slot.y1) / 2.0);
		let radius = slot.width() / 2.0 - 1.0;
		let circle = Shape::rounded(
			Rect::new(x - radius, y - radius, x + radius, y + radius),
			radius,
		);
		match item.state {
			StepState::Done => {
				let success = cx.theme().status.success;
				cx.fill(circle, success);
				let mut tick = BezPath::new();
				tick.move_to((x - radius * 0.45, y + radius * 0.02));
				tick.line_to((x - radius * 0.1, y + radius * 0.38));
				tick.line_to((x + radius * 0.5, y - radius * 0.32));
				let ink = cx.theme().text.inverse;
				cx.stroke(tick, 1.5, ink);
			}
			StepState::Current => {
				let accent = cx.theme().chrome.accent;
				cx.stroke(circle, 1.5, accent);
				let dot = radius * 0.45;
				cx.fill(
					Shape::rounded(Rect::new(x - dot, y - dot, x + dot, y + dot), dot),
					accent,
				);
			}
			StepState::Blocked => {
				let muted = cx.theme().text.muted;
				cx.stroke(circle, 1.5, muted);
				let mut dash = BezPath::new();
				dash.move_to((x - radius * 0.4, y));
				dash.line_to((x + radius * 0.4, y));
				cx.stroke(dash, 1.5, muted);
			}
			StepState::Plain => {
				if let Some(icon) = &item.icon {
					let mut path = icon.clone();
					let scale = slot.width() / 16.0;
					path.apply_affine(
						peniko::kurbo::Affine::translate((slot.x0, slot.y0))
							* peniko::kurbo::Affine::scale(scale),
					);
					let ink = cx.theme().text.secondary;
					cx.stroke(path, 1.5, ink);
				}
			}
		}
	}
}

impl<Msg: 'static> From<Sidebar<Msg>> for Element<Msg> {
	fn from(sidebar: Sidebar<Msg>) -> Self {
		Element::new(sidebar)
	}
}

impl<Msg: 'static> Widget<Msg> for Sidebar<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let layout = Layout::new(theme, Rect::new(0.0, 0.0, 0.0, 0.0));
		let pad = f64::from(theme.spacing.s2);
		let rows = self.items.len() as f64;
		let height = bounds.known_height.map_or_else(
			|| rows * layout.row + (rows - 1.0).max(0.0) * layout.gap + pad * 2.0,
			f64::from,
		);
		let width = bounds
			.known_width
			.map_or(f64::from(theme.window.settings_nav_width), f64::from);
		Size::new(width, height)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let rtl = cx.is_rtl();
		let panel = cx.theme().chrome.bg_settings_nav;
		cx.fill(rect, panel);
		// A hairline on the edge that faces the content.
		let edge = cx.theme().border.subtle;
		let line = if rtl {
			Rect::new(rect.x0, rect.y0, rect.x0 + HAIRLINE, rect.y1)
		} else {
			Rect::new(rect.x1 - HAIRLINE, rect.y0, rect.x1, rect.y1)
		};
		cx.fill(line, edge);

		let layout = Layout::new(cx.theme(), rect);
		let hover = cx.state::<SidebarState>().and_then(|state| state.hover);
		let interaction = cx.interaction();
		let radius = f64::from(cx.theme().radius.sm);
		let pad = f64::from(cx.theme().spacing.s3);
		let gap = f64::from(cx.theme().spacing.s2);
		let side = marker_side(cx.theme());
		let markers = self.has_markers();
		for (index, item) in self.items.iter().enumerate() {
			let row = layout.row(index);
			let chosen = index == self.selected;
			if chosen {
				let wash = cx.theme().chrome.accent_soft;
				cx.fill(Shape::rounded(row, radius), wash);
			} else if hover == Some(index) && interaction.hovered && !item.blocked() {
				let wash = cx.theme().surface.hover;
				cx.fill(Shape::rounded(row, radius), wash);
			}
			if chosen && interaction.focus_visible {
				let ring = cx.theme().chrome.focus_ring;
				cx.stroke(
					Shape::rounded(row.inflate(-1.0, -1.0), radius - 1.0),
					2.0,
					ring,
				);
			}
			let dim = item.blocked();
			if dim {
				cx.push_layer(control::DISABLED_OPACITY);
			}
			let mut at = pad;
			if markers {
				let (x0, x1) = if rtl {
					(row.x1 - at - side, row.x1 - at)
				} else {
					(row.x0 + at, row.x0 + at + side)
				};
				let top = row.y0 + (row.height() - side) / 2.0;
				self.paint_marker(cx, item, Rect::new(x0, top, x1, top + side));
				at += side + gap;
			}
			let (x0, x1) = if rtl {
				(row.x0 + pad, row.x1 - at)
			} else {
				(row.x0 + at, row.x1 - pad)
			};
			let colour = if chosen {
				cx.theme().text.bright
			} else {
				cx.theme().nav_text()
			};
			let style = cx.text_style("ui-base");
			cx.push_clip(Rect::new(x0, row.y0, x1, row.y1));
			cx.draw_text(
				&item.label.resolve(),
				&style,
				Rect::new(x0, row.y0, x1.max(x0), row.y1),
				colour,
				TextAlign::Start,
			);
			cx.pop_clip();
			if dim {
				cx.pop_layer();
			}
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let layout = Layout::new(cx.theme(), cx.rect());
		match event {
			WidgetEvent::PointerMove { pos } => {
				let row = layout.row_at(*pos, self.items.len());
				let state = cx.state_mut::<SidebarState>();
				if state.hover != row {
					state.hover = row;
					cx.request_repaint();
				}
			}
			WidgetEvent::PointerLeave => {
				if cx.state_mut::<SidebarState>().hover.take().is_some() {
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
				if let Some(index) = layout.row_at(*pos, self.items.len())
					&& self.selectable(index)
					&& index != self.selected
				{
					cx.emit((self.on_select)(index));
				}
				cx.consume();
			}
			WidgetEvent::Key(key) if key.pressed && !key.modifiers.ctrl && !key.modifiers.alt => {
				let target = match key.key {
					Key::ArrowDown => self.step(true),
					Key::ArrowUp => self.step(false),
					Key::Home => (0..self.items.len()).find(|index| self.selectable(*index)),
					Key::End => (0..self.items.len())
						.rev()
						.find(|index| self.selectable(*index)),
					_ => return,
				};
				if let Some(target) = target.filter(|target| *target != self.selected) {
					cx.emit((self.on_select)(target));
				}
				cx.consume();
			}
			_ => {}
		}
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::List);
		node.set_label(self.label.resolve());
		node.set_orientation(accesskit::Orientation::Vertical);
		let layout = Layout::new(cx.theme(), cx.rect());
		let scale = cx.scale();
		let mut access = Access::new(node);
		for (index, item) in self.items.iter().enumerate() {
			let mut row_node = Node::new(Role::ListItem);
			row_node.set_label(item.label.resolve());
			if let Some(state) = item.describes() {
				row_node.set_description(state.resolve());
			}
			row_node.set_selected(index == self.selected);
			row_node.set_position_in_set(index + 1);
			row_node.set_size_of_set(self.items.len());
			if item.blocked() {
				row_node.set_disabled();
			}
			row_node.add_action(Action::Click);
			let row = layout.row(index);
			row_node.set_bounds(accesskit::Rect {
				x0: row.x0 * scale,
				y0: row.y0 * scale,
				x1: row.x1 * scale,
				y1: row.y1 * scale,
			});
			let part = cx.id().part(index as u64 + 1);
			if index == self.selected {
				access.node.set_active_descendant(node_id(part));
			}
			access.parts.push((part, row_node));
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
		theme.radius.sm
	}
}

/// A sidebar named `label` holding `items`, with row `selected` chosen. `on_select` receives the
/// position of the row to choose.
pub fn sidebar<Msg: 'static>(
	label: UiText,
	items: impl IntoIterator<Item = SidebarItem>,
	selected: usize,
	on_select: impl Fn(usize) -> Msg + 'static,
) -> Element<Msg> {
	Sidebar {
		label,
		items: items.into_iter().collect(),
		selected,
		on_select: Rc::new(on_select),
	}
	.into()
}
