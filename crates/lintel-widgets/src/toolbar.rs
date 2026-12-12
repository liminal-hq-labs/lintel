// The toolbar: one Tab stop with arrow keys among its controls.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The toolbar: one Tab stop with arrow keys among its controls (UIK-336).
//!
//! A [`toolbar`] is one row of controls in groups, with a hairline between groups. It holds any
//! controls: buttons, a segmented switch, a dropdown. Core treats its controls as a single Tab stop
//! ([`Widget::roving_focus`]): Tab lands on the control that last had the focus, or the first, and
//! the next Tab leaves the toolbar. Left and Right (swapped when reading right to left), Home and
//! End move among the enabled controls; a control that uses an arrow itself, a segmented switch,
//! keeps it until it reaches its end, and then the toolbar moves on. Disabled controls are skipped.
//!
//! Accessibility: a `Toolbar` node named by the label, horizontal, holding its controls.

use accesskit::{Node, Orientation, Role};
use lintel_core::element::Element;
use lintel_core::event::{Key, WidgetEvent};
use lintel_core::layout::{Align, Dim, Padding, Space};
use lintel_core::widget::{Access, AccessCx, EventCx, FocusRequest, Widget};
use lintel_i18n::{Direction, UiText};

use crate::separator::Separator;

/// The height of the hairline between two groups.
const DIVIDER: f32 = 20.0;

struct Toolbar {
	label: UiText,
}

impl<Msg: 'static> Widget<Msg> for Toolbar {
	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let WidgetEvent::Key(key) = event else {
			return;
		};
		if !key.pressed || key.modifiers.ctrl || key.modifiers.alt || key.modifiers.shift {
			return;
		}
		let rtl = cx.direction() == Direction::RightToLeft;
		let (forward, backward) = if rtl {
			(Key::ArrowLeft, Key::ArrowRight)
		} else {
			(Key::ArrowRight, Key::ArrowLeft)
		};
		let stops = cx.stops();
		let at = stops.iter().position(|id| Some(*id) == cx.focused());
		let target = if key.key == forward {
			at.and_then(|at| stops.get(at + 1))
		} else if key.key == backward {
			at.and_then(|at| at.checked_sub(1))
				.and_then(|at| stops.get(at))
		} else if key.key == Key::Home {
			stops.first()
		} else if key.key == Key::End {
			stops.last()
		} else {
			return;
		};
		if let Some(target) = target.copied() {
			cx.request_focus(FocusRequest::Widget(target));
		}
		// An arrow at the end of the row is taken too, so it does not scroll the page behind.
		cx.consume();
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Toolbar);
		node.set_label(self.label.resolve());
		node.set_orientation(Orientation::Horizontal);
		Some(Access::new(node))
	}

	fn roving_focus(&self) -> bool {
		true
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// A toolbar named `label` holding `groups` of controls, a hairline between groups, as one Tab stop.
pub fn toolbar<Msg: 'static>(label: UiText, groups: Vec<Vec<Element<Msg>>>) -> Element<Msg> {
	let mut bar = Element::new(Toolbar { label })
		.align(Align::Center)
		.gap(Space::S2)
		.padding(Padding::all(Space::None));
	for (position, group) in groups.into_iter().enumerate() {
		if position > 0 {
			bar = bar.child(
				Element::new(Separator::vertical())
					.height(Dim::Px(DIVIDER))
					.shrink(0.0),
			);
		}
		bar = bar.child(
			Element::new(Group)
				.children(group.into_iter().map(|control| control.shrink(0.0)))
				.align(Align::Center)
				.gap(Space::S1)
				.padding(Padding::all(Space::None))
				.shrink(0.0),
		);
	}
	bar
}

/// A run of controls between two hairlines. Layout only.
struct Group;

impl<Msg: 'static> Widget<Msg> for Group {
	fn hit_testable(&self) -> bool {
		false
	}
}
