// The context menu: a menu opened where the pointer is, or from the keyboard.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The context menu: a menu opened where the pointer is, or from the keyboard.
//!
//! [`Menus::context`] wraps some content. A secondary click on it opens the context menu with the
//! top corner at the pointer, and Shift+F10 opens it at the content's top corner. A context menu is
//! an ordinary [`Menu`](crate::menu_model::Menu) added with [`Menus::with_context_menu`], so it
//! has the same items, ticks, separators, submenus, mnemonics and keyboard as the others.
//! It draws in the same layer, and a menu that would run off the window is pulled back inside it.

use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::Point;
use lintel_core::widget::{EventCx, Widget};

use crate::menu_model::{Menus, Session, Source, first_selectable};

/// The wrapper that opens a context menu.
pub struct ContextMenu<Msg> {
	menus: Menus<Msg>,
	id: usize,
}

impl<Msg: Clone + 'static> ContextMenu<Msg> {
	pub(crate) fn new(menus: Menus<Msg>, id: usize) -> ContextMenu<Msg> {
		ContextMenu { menus, id }
	}

	fn open(&self, cx: &mut EventCx<'_, Msg>, at: Point, keyboard: bool) {
		if self.menus.context_menu(self.id).is_none() {
			return;
		}
		let source = Source::Context { id: self.id, at };
		let first = first_selectable(self.menus.root_entries(&source)).filter(|_| keyboard);
		self.menus.open(
			cx,
			Session::new(source, None)
				.highlighted(first)
				.keyboard(keyboard),
		);
	}
}

impl<Msg: Clone + 'static> Widget<Msg> for ContextMenu<Msg> {
	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Secondary,
				..
			} => cx.consume(),
			WidgetEvent::Click {
				button: PointerButton::Secondary,
				pos,
			} => {
				self.open(cx, *pos, false);
				cx.consume();
			}
			WidgetEvent::Key(key)
				if key.pressed
					&& key.key == Key::Function(10)
					&& key.modifiers.shift
					&& !key.modifiers.ctrl
					&& !key.modifiers.alt =>
			{
				let rect = cx.rect();
				let corner = Point::new(rect.x0, rect.y0);
				self.open(cx, corner, true);
				cx.consume();
			}
			_ => {}
		}
	}
}
