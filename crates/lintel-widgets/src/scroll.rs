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
use lintel_core::event::{Key, WidgetEvent};
use lintel_core::layout::{Align, Dim, Padding, Space};
use lintel_core::state::ScrollState;
use lintel_core::widget::{Access, AccessCx, EventCx, PaintCx, Widget};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::list::row_height;

/// The shortest thumb, in logical pixels.
const MIN_THUMB: f64 = 24.0;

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
		let content = f64::from(info.content);
		let length = (track * track / content).clamp(MIN_THUMB.min(track), track);
		let offset = cx
			.state::<ScrollState>()
			.map_or(0.0, |state| f64::from(state.offset))
			.clamp(0.0, f64::from(info.max_offset()));
		let at = offset / f64::from(info.max_offset()) * (track - length);
		let width = f64::from(cx.theme().spacing.s1);
		let margin = f64::from(cx.theme().spacing.s1);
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
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn scrolls(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.sm
	}
}

/// `child` in a viewport named `label` that scrolls it vertically. Give the view a height (a
/// fixed one, or `grow` inside a column) so there is something to scroll.
pub fn scroll_view<Msg: 'static>(label: UiText, child: Element<Msg>) -> Element<Msg> {
	Element::new(ScrollView { label })
		.align(Align::Start)
		.min_height(Dim::Px(0.0))
		.padding(Padding {
			end: Space::S3,
			..Padding::default()
		})
		.child(child.grow(1.0).shrink(0.0))
}
