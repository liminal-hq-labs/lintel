// The scroll view with keyboard scrolling.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The scroll view with keyboard scrolling.
//!
//! [`scroll_view`] puts one child in a viewport that scrolls it vertically. Core's own `scroll`
//! container answers the wheel, Page Up, Page Down, Home and End when something inside it has the
//! focus; this one is also a Tab stop of its own, so a person who has nothing focusable inside
//! (a page of text) can still reach it and scroll with the arrow keys. It also draws a scrollbar
//! thumb in a gutter beside the content, and tells assistive technology it is a scrollable region.
//!
//! - **Keys:** Up and Down scroll a line; Page Up and Page Down a page less a line; Home and End
//!   go to the ends. Keys a focused child does not use reach the view the same way.
//! - **Wheel:** scrolls, as in core's container.
//! - **Offset:** kept by the view, so it survives a rebuild.

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::layout::{Align, Dim, Padding, Space};
use lintel_core::state::ScrollState;
use lintel_core::widget::ScrollInfo;
use lintel_core::widget::{Access, AccessCx, EventCx, PaintCx, Widget};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::list::row_height;

/// The shortest thumb, in logical pixels.
const MIN_THUMB: f64 = 24.0;

/// How wide the strip along the end edge is that takes a press as a scrollbar's: the view's own
/// end padding (`Space::S4`, 16 px), so it never overlaps the content. The thumb sits 10 px in
/// from the edge, clear of the window's 6 px resize band, which would take a press on it.
const GUTTER: f64 = 16.0;

/// How far the thumb's outer edge is from the view's end edge.
const THUMB_INSET: f64 = 10.0;

/// Where the thumb is: its top and its length, for a view `track` px tall with `content` px of
/// content scrolled by `offset`. `None` when everything fits.
fn thumb(track: f64, info: ScrollInfo, offset: f64) -> Option<(f64, f64)> {
	let max = f64::from(info.max_offset());
	if max <= 0.0 {
		return None;
	}
	let content = f64::from(info.content);
	let length = (track * track / content).clamp(MIN_THUMB.min(track), track);
	let at = offset.clamp(0.0, max) / max * (track - length);
	Some((at, length))
}

struct ScrollView {
	label: UiText,
}

impl<Msg: 'static> Widget<Msg> for ScrollView {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		let Some(info) = cx.scroll_info() else {
			return;
		};
		if info.max_offset() <= 0.0 {
			return;
		}
		let rect = cx.rect();
		let track = rect.height();
		let offset = cx
			.state::<ScrollState>()
			.map_or(0.0, |state| f64::from(state.offset));
		let Some((at, length)) = thumb(track, info, offset) else {
			return;
		};
		let width = f64::from(cx.theme().spacing.s1);
		let margin = THUMB_INSET;
		let x = if cx.is_rtl() {
			rect.x0 + margin
		} else {
			rect.x1 - margin - width
		};
		let thumb =
			lintel_core::geometry::Rect::new(x, rect.y0 + at, x + width, rect.y0 + at + length);
		let colour = if cx.interaction().hovered {
			cx.theme().text.muted
		} else {
			cx.theme().border.strong
		};
		cx.fill(Shape::rounded(thumb, width / 2.0), colour);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown {
				pos,
				button: PointerButton::Primary,
			} => {
				let rect = cx.rect();
				let in_gutter = if cx.direction() == lintel_i18n::Direction::RightToLeft {
					pos.x <= rect.x0 + GUTTER
				} else {
					pos.x >= rect.x1 - GUTTER
				};
				let Some(info) = cx.scroll_info() else {
					return;
				};
				if !in_gutter || info.max_offset() <= 0.0 {
					return;
				}
				let track = rect.height();
				let offset = f64::from(cx.state_mut::<ScrollState>().offset);
				let Some((at, length)) = thumb(track, info, offset) else {
					return;
				};
				let top = rect.y0 + at;
				// A press on the thumb takes hold where it is; one on the track puts the thumb's
				// middle under the pointer, then carries on as a drag.
				let grab = if pos.y >= top && pos.y <= top + length {
					pos.y - top
				} else {
					length / 2.0
				};
				cx.state_mut::<ScrollState>().thumb_grab = Some(grab as f32);
				drag_to(cx, pos.y, grab, info);
				cx.consume();
			}
			WidgetEvent::PointerMove { pos } => {
				let Some(grab) = cx.state_mut::<ScrollState>().thumb_grab else {
					return;
				};
				let grab = f64::from(grab);
				if !cx.interaction().pressed {
					cx.state_mut::<ScrollState>().thumb_grab = None;
					return;
				}
				if let Some(info) = cx.scroll_info() {
					drag_to(cx, pos.y, grab, info);
					cx.consume();
				}
			}
			WidgetEvent::PointerUp { .. } => {
				cx.state_mut::<ScrollState>().thumb_grab = None;
			}
			WidgetEvent::Wheel { delta } => {
				if cx.scroll_by(delta.y as f32) {
					cx.consume();
				}
			}
			WidgetEvent::Key(key) if key.pressed && !key.modifiers.ctrl && !key.modifiers.alt => {
				let line = row_height(cx.theme()) as f32;
				let page = (cx.rect().height() as f32 - line).max(line);
				let step = match key.key {
					Key::ArrowDown => line,
					Key::ArrowUp => -line,
					Key::PageDown => page,
					Key::PageUp => -page,
					Key::Home => f32::MIN,
					Key::End => f32::MAX,
					_ => return,
				};
				cx.scroll_by(step);
				cx.consume();
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::ScrollView);
		node.set_label(self.label.resolve());
		// What scrolls out of the box is clipped, so it is not visible (the drive interface reads this).
		node.set_clips_children();
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_fallback(&self) -> bool {
		true
	}

	fn scrolls(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.sm
	}
}

/// Scrolls so the thumb's grab point is under the pointer at `y`.
fn drag_to<Msg>(cx: &mut EventCx<'_, Msg>, y: f64, grab: f64, info: ScrollInfo) {
	let rect = cx.rect();
	let track = rect.height();
	let Some((_, length)) = thumb(track, info, 0.0) else {
		return;
	};
	let room = (track - length).max(1.0);
	let wanted = ((y - grab - rect.y0) / room).clamp(0.0, 1.0) * f64::from(info.max_offset());
	let current = f64::from(cx.state_mut::<ScrollState>().offset);
	cx.scroll_by((wanted - current) as f32);
}

/// `child` in a viewport named `label` that scrolls it vertically. Give the view a height (a
/// fixed one, or `grow` inside a column) so there is something to scroll.
pub fn scroll_view<Msg: 'static>(label: UiText, child: Element<Msg>) -> Element<Msg> {
	Element::new(ScrollView { label })
		.align(Align::Start)
		.min_height(Dim::Px(0.0))
		.padding(Padding {
			end: Space::S4,
			..Padding::default()
		})
		.child(child.grow(1.0).shrink(0.0))
}
