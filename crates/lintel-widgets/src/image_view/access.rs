// The image viewer as assistive technology sees it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The image viewer as assistive technology sees it: a focusable group named by the app, holding
//! the picture as an image (when it is named), and the marquees as a list box with one option for
//! each, in the order given. The active marquee is the group's active descendant.
//!
//! Core puts a widget's extra nodes under the widget, so the options sit beside the list box
//! rather than inside it; each carries its position and the size of the set.

use accesskit::{Action, Node, Role, Toggled};
use lintel_core::a11y::node_id;
use lintel_core::geometry::Rect;
use lintel_core::widget::{Access, AccessCx};
use lintel_i18n::{msg, t};

use super::ImageView;

fn bounds(rect: Rect, scale: f64) -> accesskit::Rect {
	accesskit::Rect {
		x0: rect.x0 * scale,
		y0: rect.y0 * scale,
		x1: rect.x1.max(rect.x0) * scale,
		y1: rect.y1.max(rect.y0) * scale,
	}
}

impl<Msg: 'static> ImageView<Msg> {
	pub(super) fn describe(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let mut root = Node::new(Role::Group);
		root.set_label(self.label.resolve());
		let viewport = cx.rect();
		let layout = self.layout(viewport);
		let scale = cx.scale();
		let mut access = Access::new(root);

		if let (Some(label), Some((_, place))) = (&self.picture_label, &self.picture) {
			let mut picture = Node::new(Role::Image);
			picture.set_label(label.resolve());
			picture.set_bounds(bounds(
				layout.rect_to_window(*place).intersect(viewport),
				scale,
			));
			access.parts.push((cx.id().part(1), picture));
		}

		if self.marquees.is_empty() {
			return Some(access);
		}
		let list_name = self
			.marquee_label
			.as_ref()
			.map_or_else(|| t(msg::IMAGE_VIEW_SELECTIONS), Clone::clone);
		let mut list = Node::new(Role::ListBox);
		list.set_label(list_name.resolve());
		list.set_multiselectable();
		list.set_bounds(bounds(viewport, scale));
		access.parts.push((cx.id().part(2), list));

		let chosen = self.selection();
		let count = self.marquees.len();
		for (index, marquee) in self.marquees.iter().enumerate() {
			let part = cx.id().part(3 + index as u64);
			let mut option = Node::new(Role::ListBoxOption);
			option.set_label(marquee.name.resolve());
			let tip = self.chip_tip.as_ref().and_then(|f| f(marquee));
			if let Some(description) = marquee.description.as_ref().or(tip.as_ref()) {
				option.set_description(description.resolve());
			}
			option.set_position_in_set(index + 1);
			option.set_size_of_set(count);
			option.set_selected(chosen.contains(&marquee.id));
			if let Some(checked) = marquee.checked {
				option.set_toggled(if checked {
					Toggled::True
				} else {
					Toggled::False
				});
			}
			option.add_action(Action::Focus);
			option.add_action(Action::Click);
			let outline = layout
				.rect_to_window(marquee.rect.bounds())
				.intersect(viewport);
			option.set_bounds(bounds(outline, scale));
			if Some(marquee.id) == self.active {
				access.node.set_active_descendant(node_id(part));
			}
			access.parts.push((part, option));
		}
		Some(access)
	}
}
