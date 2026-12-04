// The app menu button's flat list.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The app menu button's flat list.
//!
//! The button is a small square with three lines. It opens every menu of the model as one list,
//! menus separated by a single line, in the layer `menu_popup.rs` draws. The title bar puts it in
//! its `start` slot with `Menus::app_button`.
//!
//! A click, Enter, Space or Down opens the list; the keyboard ones highlight the first entry.

use accesskit::{Action, HasPopup, Node, Role};
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{BezPath, Size};
use lintel_core::widget::{Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, Widget};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::menu_model::{Menus, Session, Source, first_selectable};

/// The button that opens the app menu.
pub struct AppMenuButton<Msg> {
	menus: Menus<Msg>,
	label: UiText,
}

impl<Msg: Clone + 'static> AppMenuButton<Msg> {
	pub(crate) fn new(menus: Menus<Msg>, label: UiText) -> AppMenuButton<Msg> {
		AppMenuButton { menus, label }
	}

	fn side(theme: &Theme) -> f64 {
		f64::from(theme.spacing.s8)
	}

	fn is_open(&self) -> bool {
		matches!(
			self.menus.state().session().map(|session| session.source),
			Some(Source::App)
		)
	}

	fn open(&self, cx: &mut EventCx<'_, Msg>, keyboard: bool) {
		let entries = self.menus.root_entries(&Source::App);
		let first = first_selectable(entries).filter(|_| keyboard);
		let session = Session::new(Source::App, Some(cx.id()))
			.highlighted(first)
			.keyboard(keyboard);
		self.menus.open(cx, session);
	}
}

impl<Msg: Clone + 'static> Widget<Msg> for AppMenuButton<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let side = Self::side(cx.theme());
		Size::new(side, side)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		self.menus.state().anchors_mut().app_button = Some((cx.id(), rect));
		let interaction = cx.interaction();
		let radius = f64::from(cx.theme().radius.sm);
		if self.is_open() {
			cx.fill(Shape::rounded(rect, radius), cx.theme().chrome.accent_soft);
		} else if interaction.hovered {
			cx.fill(
				Shape::rounded(rect, radius),
				cx.theme().chrome.control_bg_hover,
			);
		}
		let colour = if interaction.hovered || self.is_open() {
			cx.theme().text.primary
		} else {
			cx.theme().text.secondary
		};
		let centre = ((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0);
		let half = f64::from(cx.theme().spacing.s2);
		let gap = f64::from(cx.theme().spacing.s1) + 1.0;
		for line in [-1.0, 0.0, 1.0] {
			let y = centre.1 + line * gap;
			let mut path = BezPath::new();
			path.move_to((centre.0 - half, y));
			path.line_to((centre.0 + half, y));
			cx.stroke(path, 1.5, colour);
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
				self.open(cx, false);
				cx.consume();
			}
			WidgetEvent::Key(key)
				if key.pressed
					&& !key.repeat && !key.modifiers.ctrl
					&& !key.modifiers.alt
					&& matches!(key.key, Key::Enter | Key::Space | Key::ArrowDown) =>
			{
				self.open(cx, true);
				cx.consume();
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Button);
		node.set_label(self.label.resolve());
		node.set_has_popup(HasPopup::Menu);
		node.set_expanded(self.is_open());
		node.add_action(Action::Click);
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.sm
	}
}
