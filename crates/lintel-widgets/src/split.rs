// The split pane.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The split pane.
//!
//! [`split`] puts two panes side by side with a divider the person can move. The app owns the
//! first pane's width (its `position`, in logical pixels) and the widget sends the width asked
//! for through `on_resize`; the second pane takes what is left. The first pane is at the start
//! side, so it is on the right in a right to left locale.
//!
//! - **Divider:** a 1 px line in a 6 px hit area, with the column-resize cursor. A drag sends the
//!   width under the pointer, clamped to the limits, on every move; a double click sends the
//!   [default position](Split::default_position).
//! - **Keys:** the divider is a Tab stop. Left and Right move it by the step (16 px, 64 with
//!   Shift; swapped in a right to left locale, where the divider moves with the arrow), Home and
//!   End go to the limits, and Enter asks the app to collapse or restore the first pane through
//!   [`on_collapse`](Split::on_collapse).
//! - **Limits:** the first pane keeps between `min_first` and `max_first` pixels and the second
//!   keeps at least `min_second`. In a window too narrow for all three the first pane gives way.
//! - **Accessibility:** the divider is a splitter named by the label, with the first pane's width
//!   as its value between the limits.

use std::rc::Rc;

use accesskit::{Node, Orientation, Role};
use lintel_core::cursor::{CursorCx, CursorShape};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Rect};
use lintel_core::layout::{Align, Dim, row};
use lintel_core::widget::{Access, AccessCx, EventCx, PaintCx, Widget};
use lintel_i18n::UiText;
use lintel_tokens::Theme;

use crate::control::HAIRLINE;

/// The width of the divider's hit area, in logical pixels.
const HIT_AREA: f32 = 6.0;

/// How far an arrow key moves the divider, unless `step` says otherwise.
const STEP: f32 = 16.0;

/// How far an arrow key held with Shift moves the divider.
const BIG_STEP: f32 = 64.0;

type Resize<Msg> = Rc<dyn Fn(f32) -> Msg>;
type Collapse<Msg> = Rc<dyn Fn(bool) -> Msg>;

/// The limits and position the divider works from.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Metrics {
	position: f32,
	min_first: f32,
	max_first: f32,
	step: f32,
	default: Option<f32>,
	collapsed: bool,
}

impl Metrics {
	fn clamp(&self, width: f32) -> f32 {
		width.clamp(self.min_first, self.max_first.max(self.min_first))
	}

	/// The first pane's width as shown: nothing while collapsed.
	fn shown(&self) -> f32 {
		if self.collapsed {
			0.0
		} else {
			self.clamp(self.position)
		}
	}
}

/// What a drag in progress remembers.
#[derive(Default)]
struct DragState {
	dragging: bool,
	start_x: f64,
	start_width: f32,
	last: f32,
}

struct Divider<Msg> {
	label: UiText,
	metrics: Metrics,
	on_resize: Resize<Msg>,
	on_collapse: Option<Collapse<Msg>>,
}

impl<Msg: 'static> Divider<Msg> {
	fn send(&self, cx: &mut EventCx<'_, Msg>, width: f32) {
		let width = self.metrics.clamp(width);
		let state = cx.state_mut::<DragState>();
		if state.dragging && (state.last - width).abs() < f32::EPSILON {
			return;
		}
		state.last = width;
		cx.emit((self.on_resize)(width));
	}
}

impl<Msg: 'static> Widget<Msg> for Divider<Msg> {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		let interaction = cx.interaction();
		let rect = cx.rect();
		let colour = if interaction.pressed {
			cx.theme().chrome.accent
		} else if interaction.hovered {
			cx.theme().border.strong
		} else {
			cx.theme().border.subtle
		};
		let x = (rect.x0 + (rect.width() - HAIRLINE) / 2.0).floor();
		cx.fill(Rect::new(x, rect.y0, x + HAIRLINE, rect.y1), colour);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let metrics = self.metrics;
		match event {
			WidgetEvent::PointerDown {
				pos,
				button: PointerButton::Primary,
			} => {
				cx.consume();
				if cx.click_count() >= 2 {
					if let Some(default) = metrics.default {
						if metrics.collapsed
							&& let Some(on_collapse) = &self.on_collapse
						{
							cx.emit(on_collapse(false));
						}
						self.send(cx, default);
					}
					return;
				}
				*cx.state_mut::<DragState>() = DragState {
					dragging: !metrics.collapsed,
					start_x: pos.x,
					start_width: metrics.shown(),
					last: metrics.shown(),
				};
			}
			WidgetEvent::PointerMove { pos } => {
				let state = cx.state_mut::<DragState>();
				if !state.dragging {
					return;
				}
				if !cx.interaction().pressed {
					cx.state_mut::<DragState>().dragging = false;
					return;
				}
				let (start_x, start_width) = {
					let state = cx.state_mut::<DragState>();
					(state.start_x, state.start_width)
				};
				let moved = pos.x - start_x;
				let moved = if cx.direction() == lintel_i18n::Direction::RightToLeft {
					-moved
				} else {
					moved
				};
				self.send(cx, start_width + moved as f32);
				cx.consume();
			}
			WidgetEvent::PointerUp { .. } => {
				cx.state_mut::<DragState>().dragging = false;
			}
			WidgetEvent::Key(key) if key.pressed && !key.modifiers.ctrl && !key.modifiers.alt => {
				let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
				let amount = if key.modifiers.shift {
					BIG_STEP
				} else {
					metrics.step
				};
				let target = match key.key {
					Key::ArrowRight if !metrics.collapsed => {
						Some(metrics.shown() + if rtl { -amount } else { amount })
					}
					Key::ArrowLeft if !metrics.collapsed => {
						Some(metrics.shown() + if rtl { amount } else { -amount })
					}
					Key::Home if !metrics.collapsed => Some(metrics.min_first),
					Key::End if !metrics.collapsed && metrics.max_first.is_finite() => {
						Some(metrics.max_first)
					}
					Key::Enter if !key.repeat => {
						if let Some(on_collapse) = &self.on_collapse {
							cx.emit(on_collapse(!metrics.collapsed));
							cx.consume();
						}
						return;
					}
					_ => return,
				};
				if let Some(width) = target {
					if (metrics.clamp(width) - metrics.shown()).abs() > f32::EPSILON {
						self.send(cx, width);
					}
					cx.consume();
				}
			}
			_ => {}
		}
	}

	fn cursor(&self, _cx: &CursorCx<'_>, _pos: Point) -> Option<CursorShape> {
		Some(CursorShape::ResizeColumn)
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let metrics = &self.metrics;
		let mut node = Node::new(Role::Splitter);
		node.set_label(self.label.resolve());
		node.set_orientation(Orientation::Vertical);
		node.set_numeric_value(f64::from(metrics.shown()));
		node.set_min_numeric_value(f64::from(metrics.min_first));
		if metrics.max_first.is_finite() {
			node.set_max_numeric_value(f64::from(metrics.max_first));
		}
		node.set_numeric_value_step(f64::from(metrics.step));
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.sm
	}
}

/// A split pane; build it with [`split`] and turn it into an element.
pub struct Split<Msg> {
	label: UiText,
	first: Element<Msg>,
	second: Element<Msg>,
	metrics: Metrics,
	min_second: f32,
	on_resize: Resize<Msg>,
	on_collapse: Option<Collapse<Msg>>,
}

/// Two panes side by side, `first` at the start side `position` logical pixels wide and `second`
/// taking the rest, with a divider named `label` between them. `on_resize` receives the width the
/// person moved the divider to.
pub fn split<Msg: 'static>(
	label: UiText,
	first: Element<Msg>,
	second: Element<Msg>,
	position: f32,
	on_resize: impl Fn(f32) -> Msg + 'static,
) -> Split<Msg> {
	Split {
		label,
		first,
		second,
		metrics: Metrics {
			position,
			min_first: 0.0,
			max_first: f32::INFINITY,
			step: STEP,
			default: None,
			collapsed: false,
		},
		min_second: 0.0,
		on_resize: Rc::new(on_resize),
		on_collapse: None,
	}
}

impl<Msg: 'static> Split<Msg> {
	/// The least and most the first pane may be, and the least the second keeps, in logical
	/// pixels.
	pub fn limits(mut self, min_first: f32, max_first: f32, min_second: f32) -> Self {
		self.metrics.min_first = min_first;
		self.metrics.max_first = max_first;
		self.min_second = min_second;
		self
	}

	/// The width a double click on the divider restores. Without one, a double click does
	/// nothing.
	pub fn default_position(mut self, position: f32) -> Self {
		self.metrics.default = Some(position);
		self
	}

	/// Hides the first pane, leaving the divider at the start edge.
	pub fn collapsed(mut self, first_hidden: bool) -> Self {
		self.metrics.collapsed = first_hidden;
		self
	}

	/// What Enter on the divider asks for: `true` to collapse the first pane, `false` to restore
	/// it. A double click on a collapsed divider asks to restore it too.
	pub fn on_collapse(mut self, f: impl Fn(bool) -> Msg + 'static) -> Self {
		self.on_collapse = Some(Rc::new(f));
		self
	}

	/// How far an arrow key moves the divider (16 px by default; Shift always moves 64).
	pub fn step(mut self, px: f32) -> Self {
		self.metrics.step = px;
		self
	}
}

impl<Msg: 'static> From<Split<Msg>> for Element<Msg> {
	fn from(split: Split<Msg>) -> Self {
		let Split {
			label,
			first,
			second,
			metrics,
			min_second,
			on_resize,
			on_collapse,
		} = split;
		let mut panes = Vec::new();
		if !metrics.collapsed {
			let mut pane = row([first.grow(1.0).min_width(Dim::Px(0.0))])
				.width(Dim::Px(metrics.shown()))
				.min_width(Dim::Px(metrics.min_first))
				.min_height(Dim::Px(0.0))
				.shrink(1.0)
				.key("first");
			if metrics.max_first.is_finite() {
				pane = pane.max_width(Dim::Px(metrics.max_first));
			}
			panes.push(pane);
		}
		panes.push(
			Element::new(Divider {
				label,
				metrics,
				on_resize,
				on_collapse,
			})
			.width(Dim::Px(HIT_AREA))
			.shrink(0.0)
			.key("divider"),
		);
		panes.push(
			// A basis of nothing, so the pane takes what the first leaves whatever its content
			// would like, and the first pane is what gives way in a narrow window.
			row([second.grow(1.0).min_width(Dim::Px(0.0))])
				.width(Dim::Px(0.0))
				.grow(1.0)
				.min_width(Dim::Px(min_second))
				.min_height(Dim::Px(0.0))
				.key("second"),
		);
		row(panes).align(Align::Stretch)
	}
}
