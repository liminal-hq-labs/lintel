// The menu bar: one title per menu, opening each menu's panel.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The menu bar: one title per menu, opening each menu's panel.
//!
//! The bar is a focusable strip. A click opens a menu; while it is focused, Left and Right (swapped
//! in a right-to-left locale) move between titles, Enter, Space and Down open the current menu with
//! its first entry highlighted, Up opens it with the last, and a letter that is a title's mnemonic
//! opens that menu. Once a menu is open the layer in `menu_popup.rs` has the keyboard.

use accesskit::{Action, HasPopup, Node, Role};
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Rect, Size};
use lintel_core::text_measure::TextStyle;
use lintel_core::widget::{Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, Widget};
use lintel_i18n::{msg, t};
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::menu_model::{Menus, Mnemonic, Session, Source, first_selectable, last_selectable};
use crate::menu_popup::{Metrics, draw_label, plain, text_width};

/// What the bar remembers between rebuilds.
#[derive(Default)]
struct BarState {
	/// The title the keyboard is on.
	current: usize,
	/// The title under the pointer.
	hover: Option<usize>,
}

/// The menu bar.
pub struct MenuBar<Msg> {
	menus: Menus<Msg>,
}

impl<Msg: Clone + 'static> MenuBar<Msg> {
	pub(crate) fn new(menus: Menus<Msg>) -> MenuBar<Msg> {
		MenuBar { menus }
	}

	fn labels(&self) -> Vec<Mnemonic> {
		self.menus
			.model()
			.menus
			.iter()
			.map(|menu| Mnemonic::parse(&menu.label.resolve()))
			.collect()
	}

	fn enabled(&self, index: usize) -> bool {
		self.menus
			.model()
			.menus
			.get(index)
			.is_some_and(|menu| menu.enabled)
	}

	/// The box of every title inside `rect`.
	fn titles(&self, rect: Rect, theme: &Theme, rtl: bool) -> Vec<Rect> {
		let metrics = Metrics::new(theme, rtl);
		let pad = f64::from(theme.spacing.s3);
		let mut offset = 0.0;
		self.labels()
			.iter()
			.enumerate()
			.map(|(index, label)| {
				let width =
					text_width(&label.text, &self.style_of(index, &metrics.style)) + pad * 2.0;
				let title = if rtl {
					Rect::new(rect.x1 - offset - width, rect.y0, rect.x1 - offset, rect.y1)
				} else {
					Rect::new(rect.x0 + offset, rect.y0, rect.x0 + offset + width, rect.y1)
				};
				offset += width;
				title
			})
			.collect()
	}

	/// The text style of title `index`: the bar's, or bold for a strong menu.
	fn style_of(&self, index: usize, base: &TextStyle) -> TextStyle {
		let mut style = *base;
		if self
			.menus
			.model()
			.menus
			.get(index)
			.is_some_and(|menu| menu.strong)
		{
			style.weight = 700;
		}
		style
	}

	fn height(theme: &Theme, rtl: bool) -> f64 {
		f64::from(Metrics::new(theme, rtl).style.line_height) + f64::from(theme.spacing.s2) * 2.0
	}

	fn open(&self, cx: &mut EventCx<'_, Msg>, menu: usize, keyboard: Option<bool>) {
		if !self.enabled(menu) {
			return;
		}
		let source = Source::Bar { menu };
		let entries = self.menus.root_entries(&source);
		let highlight = keyboard.and_then(|first| {
			if first {
				first_selectable(entries)
			} else {
				last_selectable(entries)
			}
		});
		let session = Session::new(source, Some(cx.id()))
			.highlighted(highlight)
			.keyboard(keyboard.is_some());
		self.menus.open(cx, session);
	}

	fn step(&self, from: usize, forward: bool) -> usize {
		let count = self.menus.model().menus.len();
		let mut at = from;
		for _ in 0..count {
			at = if forward {
				(at + 1) % count
			} else {
				(at + count - 1) % count
			};
			if self.enabled(at) {
				return at;
			}
		}
		from
	}
}

impl<Msg: Clone + 'static> Widget<Msg> for MenuBar<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		let theme = cx.theme();
		let titles = self.titles(Rect::new(0.0, 0.0, 0.0, 0.0), theme, rtl);
		let width: f64 = titles.iter().map(Rect::width).sum();
		Size::new(width, Self::height(theme, rtl))
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rtl = cx.is_rtl();
		let titles = self.titles(cx.rect(), cx.theme(), rtl);
		{
			let mut anchors = self.menus.state().anchors_mut();
			anchors.bar = Some(cx.id());
			anchors.titles.clone_from(&titles);
		}
		let metrics = Metrics::new(cx.theme(), rtl);
		let state = cx.state::<BarState>();
		let (current, hover) = state.map_or((0, None), |state| (state.current, state.hover));
		let open = match self.menus.state().session().map(|session| session.source) {
			Some(Source::Bar { menu }) => Some(menu),
			_ => None,
		};
		let keyboard = cx.interaction().focus_visible;
		for (index, (title, label)) in titles.iter().zip(self.labels()).enumerate() {
			let enabled = self.enabled(index);
			let lit = open == Some(index);
			if lit {
				cx.fill(
					Shape::rounded(*title, metrics.radius),
					cx.theme().chrome.accent_soft,
				);
			} else if enabled && (hover == Some(index) || (keyboard && current == index)) {
				cx.fill(
					Shape::rounded(*title, metrics.radius),
					cx.theme().chrome.control_bg_hover,
				);
			}
			let colour = if enabled {
				cx.theme().text.primary
			} else {
				cx.theme().text.muted
			};
			let area = Rect::new(
				title.x0 + f64::from(cx.theme().spacing.s1),
				title.y0,
				title.x1 - f64::from(cx.theme().spacing.s1),
				title.y1,
			);
			draw_label(
				cx,
				&label,
				&self.style_of(index, &metrics.style),
				area,
				colour,
				self.menus.mnemonics_visible(self.menus.state().session()),
			);
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		let titles = self.titles(cx.rect(), cx.theme(), rtl);
		match event {
			WidgetEvent::PointerMove { pos } => {
				let over = titles.iter().position(|title| title.contains(*pos));
				let state = cx.state_mut::<BarState>();
				if state.hover != over {
					state.hover = over;
					cx.request_repaint();
				}
			}
			WidgetEvent::PointerLeave => {
				let state = cx.state_mut::<BarState>();
				if state.hover.take().is_some() {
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
				if let Some(index) = titles.iter().position(|title| title.contains(*pos)) {
					cx.state_mut::<BarState>().current = index;
					self.open(cx, index, None);
				}
				cx.consume();
			}
			WidgetEvent::Key(key) if key.pressed => {
				if key.modifiers.ctrl || key.modifiers.logo {
					return;
				}
				let current = cx.state_mut::<BarState>().current;
				let (forward, back) = if rtl {
					(Key::ArrowLeft, Key::ArrowRight)
				} else {
					(Key::ArrowRight, Key::ArrowLeft)
				};
				if key.key == forward || key.key == back {
					let next = self.step(current, key.key == forward);
					cx.state_mut::<BarState>().current = next;
					cx.request_repaint();
					cx.consume();
				} else if matches!(key.key, Key::Enter | Key::Space | Key::ArrowDown) {
					self.open(cx, current, Some(true));
					cx.consume();
				} else if key.key == Key::ArrowUp {
					self.open(cx, current, Some(false));
					cx.consume();
				} else if let Key::Character(typed) = &key.key
					&& let Some(letter) = typed.chars().next()
				{
					let wanted = letter.to_lowercase().next().unwrap_or(letter);
					let found = self
						.labels()
						.iter()
						.position(|label| label.letter() == Some(wanted));
					if let Some(index) = found.filter(|index| self.enabled(*index)) {
						cx.state_mut::<BarState>().current = index;
						self.open(cx, index, Some(true));
						cx.consume();
					}
				}
			}
			_ => {}
		}
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		let titles = self.titles(cx.rect(), cx.theme(), rtl);
		let mut bar = Node::new(Role::MenuBar);
		bar.set_label(t(msg::MENU_BAR).resolve());
		let open = match self.menus.state().session().map(|session| session.source) {
			Some(Source::Bar { menu }) => Some(menu),
			_ => None,
		};
		let count = titles.len();
		let mut access = Access::new(bar);
		let scale = cx.scale();
		for (index, (title, menu)) in titles
			.iter()
			.zip(self.menus.model().menus.iter())
			.enumerate()
		{
			let mut node = Node::new(Role::MenuItem);
			node.set_label(plain(&menu.label));
			node.set_has_popup(HasPopup::Menu);
			node.set_expanded(open == Some(index));
			node.set_position_in_set(index + 1);
			node.set_size_of_set(count);
			node.add_action(Action::Click);
			if !menu.enabled {
				node.set_disabled();
			}
			node.set_bounds(accesskit::Rect {
				x0: title.x0 * scale,
				y0: title.y0 * scale,
				x1: title.x1 * scale,
				y1: title.y1 * scale,
			});
			access.parts.push((cx.id().part(index as u64 + 1), node));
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
