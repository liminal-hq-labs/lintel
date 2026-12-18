// Tabs with an accent underline.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tabs with an accent underline.
//!
//! [`tabs`] builds a tab strip: a hairline along the bottom, each tab's label, and a 2 px accent
//! underline (and brighter text) under the chosen one. The app owns which tab is chosen and what
//! shows beneath; the strip sends the position of the tab to choose to `on_select`.
//!
//! The strip is one Tab stop, as a tab list is on every platform. Left and Right (swapped when
//! reading right to left), Home and End move to the neighbouring tab that is not disabled, and
//! the tab chosen is the tab shown. A click chooses a tab too. Accessibility: a tab list whose
//! tabs say whether they are selected, with their position and the size of the set.

use std::rc::Rc;

use accesskit::{Action, Node, Role};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Rect, Size};
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::UiText;
use lintel_tokens::Theme;

use crate::control::{self, HAIRLINE};

/// The thickness of the accent underline, in logical pixels.
const UNDERLINE: f64 = 2.0;

/// One tab of a strip.
#[derive(Clone, Debug, PartialEq)]
pub struct TabItem {
	label: UiText,
	disabled: bool,
}

impl TabItem {
	/// A tab labelled `label`.
	pub fn new(label: UiText) -> TabItem {
		TabItem {
			label,
			disabled: false,
		}
	}

	/// Whether the tab cannot be chosen. It stays in the strip, dimmed.
	pub fn disabled(mut self, disabled: bool) -> TabItem {
		self.disabled = disabled;
		self
	}
}

type Select<Msg> = Rc<dyn Fn(usize) -> Msg>;

/// The strip: it paints the baseline, owns the focus and the keyboard, and holds the tabs.
struct TabList<Msg> {
	label: UiText,
	disabled: Vec<bool>,
	selected: usize,
	on_select: Select<Msg>,
}

impl<Msg: 'static> TabList<Msg> {
	fn enabled(&self, position: usize) -> bool {
		self.disabled
			.get(position)
			.is_some_and(|disabled| !disabled)
	}

	/// The enabled tab `step` places from the chosen one (1 or -1), not wrapping.
	fn neighbour(&self, forward: bool) -> Option<usize> {
		if forward {
			(self.selected + 1..self.disabled.len()).find(|position| self.enabled(*position))
		} else {
			(0..self.selected)
				.rev()
				.find(|position| self.enabled(*position))
		}
	}
}

impl<Msg: 'static> Widget<Msg> for TabList<Msg> {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let colour = cx.theme().border.default;
		cx.fill(
			Rect::new(rect.x0, rect.y1 - HAIRLINE, rect.x1, rect.y1),
			colour,
		);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let WidgetEvent::Key(key) = event else {
			return;
		};
		if !key.pressed || key.modifiers.ctrl || key.modifiers.alt {
			return;
		}
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		let target = match key.key {
			Key::ArrowRight => self.neighbour(!rtl),
			Key::ArrowLeft => self.neighbour(rtl),
			Key::Home => (0..self.disabled.len()).find(|position| self.enabled(*position)),
			Key::End => (0..self.disabled.len())
				.rev()
				.find(|position| self.enabled(*position)),
			_ => return,
		};
		if let Some(target) = target.filter(|target| *target != self.selected) {
			cx.emit((self.on_select)(target));
		}
		cx.consume();
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::TabList);
		node.set_label(self.label.resolve());
		node.set_orientation(accesskit::Orientation::Horizontal);
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.sm
	}
}

/// One tab: its label, its underline when chosen, and its click.
struct Tab<Msg> {
	item: TabItem,
	position: usize,
	count: usize,
	selected: bool,
	reselect: bool,
	on_select: Select<Msg>,
}

impl<Msg: 'static> Widget<Msg> for Tab<Msg> {
	fn cursor(
		&self,
		_cx: &lintel_core::cursor::CursorCx<'_>,
		_pos: lintel_core::geometry::Point,
	) -> Option<lintel_core::cursor::CursorShape> {
		use lintel_core::cursor::CursorShape;
		(!self.item.disabled).then_some(CursorShape::Pointer)
	}

	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let theme = cx.theme();
		let style = cx.text_style("ui-base");
		let text = cx.measure_text(&self.item.label.resolve(), &style, None);
		Size::new(
			text.width + f64::from(theme.spacing.s4) * 2.0,
			text.height + f64::from(theme.spacing.s3) * 2.0 + UNDERLINE,
		)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let interaction = cx.interaction();
		let rect = cx.rect();
		let text_area = Rect::new(rect.x0, rect.y0, rect.x1, rect.y1 - UNDERLINE);
		let colour = if self.item.disabled {
			cx.theme().text.muted
		} else if self.selected {
			cx.theme().text.bright
		} else if interaction.hovered {
			cx.theme().text.primary
		} else {
			cx.theme().text.secondary
		};
		let opened = self.item.disabled;
		if opened {
			cx.push_layer(control::DISABLED_OPACITY);
		}
		let style = cx.text_style("ui-base");
		cx.draw_text(
			&self.item.label.resolve(),
			&style,
			text_area,
			colour,
			TextAlign::Center,
		);
		if self.selected {
			let accent = cx.theme().chrome.accent;
			cx.fill(
				Rect::new(rect.x0, rect.y1 - UNDERLINE, rect.x1, rect.y1),
				accent,
			);
		}
		if opened {
			cx.pop_layer();
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => cx.consume(),
			WidgetEvent::Click {
				button: PointerButton::Primary,
				..
			} => {
				if !self.item.disabled && (!self.selected || self.reselect) {
					cx.emit((self.on_select)(self.position));
				}
				cx.consume();
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Tab);
		node.set_label(self.item.label.resolve());
		node.set_selected(self.selected);
		node.set_position_in_set(self.position + 1);
		node.set_size_of_set(self.count);
		if self.item.disabled {
			node.set_disabled();
		}
		node.add_action(Action::Click);
		Some(Access::new(node))
	}
}

/// A tab strip named `label` (what the tabs switch between) holding `items`, with `selected`
/// chosen. `on_select` receives the position of the tab to choose.
pub fn tabs<Msg: 'static>(
	label: UiText,
	items: impl IntoIterator<Item = TabItem>,
	selected: usize,
	on_select: impl Fn(usize) -> Msg + 'static,
) -> Element<Msg> {
	tabs_with(label, items, selected, false, on_select)
}

/// [`tabs`] where a click on the chosen tab is sent too, for a collapsed ribbon whose chosen tab
/// lifts the panel it dropped.
pub fn tabs_reselecting<Msg: 'static>(
	label: UiText,
	items: impl IntoIterator<Item = TabItem>,
	selected: usize,
	on_select: impl Fn(usize) -> Msg + 'static,
) -> Element<Msg> {
	tabs_with(label, items, selected, true, on_select)
}

fn tabs_with<Msg: 'static>(
	label: UiText,
	items: impl IntoIterator<Item = TabItem>,
	selected: usize,
	reselect: bool,
	on_select: impl Fn(usize) -> Msg + 'static,
) -> Element<Msg> {
	let items: Vec<TabItem> = items.into_iter().collect();
	let on_select: Select<Msg> = Rc::new(on_select);
	let count = items.len();
	let list = TabList {
		label,
		disabled: items.iter().map(|item| item.disabled).collect(),
		selected,
		on_select: Rc::clone(&on_select),
	};
	Element::new(list).children(items.into_iter().enumerate().map(|(position, item)| {
		Element::new(Tab {
			item,
			position,
			count,
			selected: position == selected,
			reselect,
			on_select: Rc::clone(&on_select),
		})
		.key(position)
	}))
}
