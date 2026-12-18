// The quick actions: a strip of icon buttons for the title bar's start group.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The quick actions: a strip of icon buttons for the title bar's start group (UIK-401).
//!
//! The model is the strip in the Liminal Installer and in Folio: a few commands people use all the
//! time (Save, New, Open, Undo), one click from the window's top edge, right of the app menu button.
//!
//! - **One table.** The app builds one ordered list of [`QuickAction`]s, so a later setting can let
//!   people choose their own. Each runs the message the matching menu entry sends:
//!   [`QuickAction::from_item`] copies a [`MenuItem`]'s label, glyph, shortcut, availability and
//!   message, so the two cannot drift.
//! - **Keyboard.** The strip is one Tab stop ([`Widget::roving_focus`]): Tab lands on the button that
//!   last had the focus, or the first. Left and Right (swapped when reading right to left) and Up
//!   and Down move among the buttons and wrap, Home and End jump to the ends, and Escape gives the
//!   focus back to where it came from (or clears it when it did not come from a widget). Space and
//!   Enter select.
//! - **Disabled.** A disabled action is dimmed and does nothing, but stays a Tab stop and keeps its
//!   tooltip, so a person using the keyboard or a screen reader can find it. Core's own disabled
//!   state would drop it from the tab order, so the button handles it itself.
//! - **Tooltip.** The name, the shortcut as the usual chip and, when the action has a badge, the
//!   badge's words ([`QuickAction::tooltip_text`] spells the whole as "Label, badge (Ctrl+S)", which
//!   is also what assistive technology is given as the button's name).
//! - **Toggle and badge.** `pressed` makes a button a toggle, drawn as the ribbon's active
//!   buttons are. A badge is a dot at the glyph's top end corner, with its own words for the
//!   tooltip and the accessible name ("unsaved changes").
//! - **Collapsing.** [`QuickActions::collapsed`] leaves the strip out. The title bar sets it when its
//!   width has no room ([`TitleBar::available_width`](crate::title_bar::TitleBar::available_width)).
//!
//! Accessibility: a horizontal `Toolbar` node holding `Button` nodes, a toggle announcing its state.

use accesskit::{Action, Node, Orientation, Role, Toggled};
use lintel_core::cursor::{CursorCx, CursorShape};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Rect, Size};
use lintel_core::layout::{Align, Padding, Space};
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, FocusRequest, MeasureCx, PaintCx, Widget,
};
use lintel_i18n::{Direction, UiText};
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::button::paint_glyph;
use crate::menu_model::MenuItem;
use crate::ribbon::RibbonIcon;
use crate::shortcuts::Shortcut;
use crate::tooltip::{Hover, TooltipContent, bubble};

/// The side of one button, in logical pixels. The same as an icon-only [`Button`](crate::button::Button).
pub const SIDE: f64 = 28.0;
/// The space between two buttons.
pub const GAP: f64 = 2.0;
/// The glyph's side.
const GLYPH: f64 = 16.0;
/// The most the buttons grow with the text scale: the title bar's height does not, so past this
/// the glyph and the button stay put.
const MAX_GROWTH: f64 = 1.3;

/// How much the buttons grow at the appearance's text scale.
fn growth(appearance: &lintel_core::appearance::Appearance) -> f64 {
	f64::from(appearance.clamped_text_scale()).clamp(1.0, MAX_GROWTH)
}
/// The badge dot's diameter, and the ring of the bar's colour around it.
const DOT: f64 = 7.0;
const RING: f64 = 1.5;
/// How much of a disabled button shows.
const DISABLED: f32 = 0.45;

/// One button of the strip.
#[derive(Clone, Debug)]
pub struct QuickAction<Msg> {
	/// A stable name for the drive interface and for the app's own table.
	pub id: &'static str,
	/// The button's name, and the first words of its tooltip.
	pub label: UiText,
	/// The glyph.
	pub icon: RibbonIcon,
	/// The shortcut, shown in the tooltip.
	pub shortcut: Option<Shortcut>,
	/// Dimmed and inert, but still reachable by the keyboard.
	pub disabled: bool,
	/// `Some` makes the button a toggle: whether it is on.
	pub pressed: Option<bool>,
	/// The words of the badge dot, when the action has one ("Unsaved changes").
	pub badge: Option<UiText>,
	/// What the button sends when it is selected. The same message the menu entry sends.
	pub on_select: Msg,
}

impl<Msg> QuickAction<Msg> {
	/// An action that sends `on_select`.
	pub fn new(
		id: &'static str,
		label: UiText,
		icon: RibbonIcon,
		on_select: Msg,
	) -> QuickAction<Msg> {
		QuickAction {
			id,
			label,
			icon,
			shortcut: None,
			disabled: false,
			pressed: None,
			badge: None,
			on_select,
		}
	}

	/// The action for a menu entry: its label, shortcut and message are the entry's, and so is
	/// whether it is available and, for a tick item, whether it is on (the action is then a
	/// toggle). The glyph is the entry's own when it has one, else `icon`.
	pub fn from_item(id: &'static str, item: &MenuItem<Msg>, icon: RibbonIcon) -> QuickAction<Msg>
	where
		Msg: Clone,
	{
		QuickAction {
			shortcut: item.shortcut,
			disabled: !item.enabled,
			pressed: match item.kind {
				crate::menu_model::ItemKind::Check(on) => Some(on),
				_ => None,
			},
			..QuickAction::new(
				id,
				item.label.clone(),
				item.icon.unwrap_or(icon),
				item.message.clone(),
			)
		}
	}

	/// The shortcut shown in the tooltip.
	pub fn shortcut(mut self, shortcut: Shortcut) -> QuickAction<Msg> {
		self.shortcut = Some(shortcut);
		self
	}

	/// Dims the action and makes it do nothing, as the menu entry is when it is not available.
	pub fn disabled(mut self, disabled: bool) -> QuickAction<Msg> {
		self.disabled = disabled;
		self
	}

	/// Makes the action a toggle, `on` being its state.
	pub fn pressed(mut self, on: bool) -> QuickAction<Msg> {
		self.pressed = Some(on);
		self
	}

	/// Draws a dot on the glyph, and says `words` after the name in the tooltip and to assistive
	/// technology.
	pub fn badge(mut self, words: UiText) -> QuickAction<Msg> {
		self.badge = Some(words);
		self
	}

	/// What the tooltip and assistive technology call the button: the label, the badge's words
	/// after a comma, and the shortcut in brackets, as in "Save, unsaved changes (Ctrl+S)".
	pub fn tooltip_text(&self) -> String {
		let mut text = self.label.resolve().to_string();
		if let Some(badge) = &self.badge {
			text.push_str(", ");
			text.push_str(&badge.resolve());
		}
		if let Some(shortcut) = &self.shortcut {
			text.push_str(" (");
			text.push_str(&shortcut.label());
			text.push(')');
		}
		text
	}

	/// The tooltip's content: the name, the shortcut chip and the badge's words.
	pub fn tooltip(&self) -> TooltipContent {
		let mut content = TooltipContent::new(self.label.clone());
		if let Some(shortcut) = &self.shortcut {
			content = content.shortcut(UiText::data(shortcut.label()));
		}
		if let Some(badge) = &self.badge {
			content = content.description(badge.clone());
		}
		content
	}
}

/// The strip: an ordered table of actions and the name of the toolbar.
#[derive(Clone, Debug)]
pub struct QuickActions<Msg> {
	label: UiText,
	actions: Vec<QuickAction<Msg>>,
	collapsed: bool,
}

impl<Msg: Clone + 'static> QuickActions<Msg> {
	/// A strip named `label` (the toolbar's accessible name) holding `actions` in order.
	pub fn new(label: UiText, actions: Vec<QuickAction<Msg>>) -> QuickActions<Msg> {
		QuickActions {
			label,
			actions,
			collapsed: false,
		}
	}

	/// Leaves the strip out because there is no room for it. The title bar decides this from its
	/// width; an app may also decide it.
	pub fn collapsed(mut self, collapsed: bool) -> QuickActions<Msg> {
		self.collapsed = collapsed;
		self
	}

	/// The actions, in order.
	pub fn actions(&self) -> &[QuickAction<Msg>] {
		&self.actions
	}

	/// How wide the strip is, in logical pixels.
	pub fn width(&self) -> f64 {
		let count = self.actions.len() as f64;
		if count == 0.0 {
			0.0
		} else {
			count * SIDE + (count - 1.0) * GAP
		}
	}

	/// Whether the strip draws anything: it has actions and is not collapsed.
	pub fn is_shown(&self) -> bool {
		!self.collapsed && !self.actions.is_empty()
	}

	/// The strip as an element, or `None` when it is collapsed or empty.
	pub fn element(self) -> Option<Element<Msg>> {
		if !self.is_shown() {
			return None;
		}
		let buttons = self.actions.into_iter().map(|action| {
			let tip = action.tooltip();
			Element::new(QuickButton {
				action,
				tip: tip.clone(),
			})
			.child(bubble(tip))
			.shrink(0.0)
		});
		Some(
			Element::new(Strip { label: self.label })
				.children(buttons)
				.align(Align::Center)
				.gap(Space::None)
				.padding(Padding::all(Space::None))
				.shrink(0.0),
		)
	}
}

// --- The pieces -----------------------------------------------------------------------------

/// The strip itself: the keyboard, and the toolbar's node.
struct Strip {
	label: UiText,
}

impl<Msg: 'static> Widget<Msg> for Strip {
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
		let stops = cx.stops().to_vec();
		let at = stops.iter().position(|id| Some(*id) == cx.focused());
		let target = match &key.key {
			k if *k == forward || *k == Key::ArrowDown => {
				at.map(|at| stops[(at + 1) % stops.len()])
			}
			k if *k == backward || *k == Key::ArrowUp => {
				at.map(|at| stops[(at + stops.len() - 1) % stops.len()])
			}
			Key::Home => stops.first().copied(),
			Key::End => stops.last().copied(),
			Key::Escape => {
				match cx.roving_origin() {
					Some(origin) => cx.request_focus(FocusRequest::Widget(origin)),
					None => cx.request_focus(FocusRequest::Clear),
				}
				cx.consume();
				return;
			}
			_ => return,
		};
		if let Some(target) = target {
			cx.request_focus(FocusRequest::Widget(target));
		}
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
		// The gaps between buttons are passive space, so they still drag the window.
		false
	}
}

/// One button. It owns its tooltip as its last child.
struct QuickButton<Msg> {
	action: QuickAction<Msg>,
	tip: TooltipContent,
}

impl<Msg: Clone + 'static> Widget<Msg> for QuickButton<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let side = (SIDE * growth(cx.appearance())).round();
		Size::new(side, side)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let interaction = cx.interaction();
		let disabled = self.action.disabled;
		let on = self.action.pressed == Some(true);
		let (fill, ink, ring, accent, radius) = {
			let theme = cx.theme();
			let chrome = &theme.chrome;
			let lit = (interaction.hovered || interaction.pressed) && !disabled;
			let (fill, ink) = if on {
				let wash = chrome.accent.with_opacity(0.22);
				if interaction.pressed && !disabled {
					(Some(theme.surface.hover_strong), chrome.accent)
				} else {
					(Some(wash), chrome.accent)
				}
			} else if interaction.pressed && !disabled {
				(Some(theme.surface.hover_strong), chrome.text_primary)
			} else if lit {
				(Some(chrome.control_bg_hover), chrome.text_primary)
			} else {
				(None, chrome.text_primary)
			};
			let ring = if cx.window().focused {
				chrome.bg_chrome
			} else {
				chrome.bg_chrome_unfocused
			};
			(fill, ink, ring, chrome.accent, f64::from(theme.radius.sm))
		};
		if disabled {
			cx.push_layer(DISABLED);
		}
		if let Some(fill) = fill {
			cx.fill(Shape::rounded(rect, radius), fill);
		}
		let glyph = (GLYPH * growth(cx.appearance())).round();
		let at = (
			(rect.x0 + rect.x1) / 2.0 - glyph / 2.0,
			(rect.y0 + rect.y1) / 2.0 - glyph / 2.0,
		);
		paint_glyph(cx, self.action.icon, at, glyph, ink);
		if disabled {
			cx.pop_layer();
		}
		if self.action.badge.is_some() {
			// At the glyph's end corner (the left one in right to left), on a ring of the bar's colour.
			let x = if cx.is_rtl() {
				at.0 - 1.0
			} else {
				at.0 + glyph + 1.0
			};
			let y = at.1 - 1.0;
			let outer = DOT + RING * 2.0;
			let dot = Rect::new(
				x - outer / 2.0,
				y - outer / 2.0,
				x + outer / 2.0,
				y + outer / 2.0,
			);
			cx.fill(Shape::rounded(dot, outer / 2.0), ring);
			let dot = dot.inflate(-RING, -RING);
			cx.fill(Shape::rounded(dot, DOT / 2.0), accent);
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		Hover::handle(cx, event);
		let activate = match event {
			// A press is taken so the title bar does not start dragging the window from here.
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => {
				cx.consume();
				false
			}
			WidgetEvent::Click {
				button: PointerButton::Primary,
				..
			} => true,
			WidgetEvent::Key(key)
				if key.pressed
					&& !key.repeat && !key.modifiers.alt
					&& !key.modifiers.ctrl
					&& matches!(key.key, Key::Space | Key::Enter) =>
			{
				true
			}
			_ => false,
		};
		if activate {
			cx.consume();
			if !self.action.disabled {
				cx.emit(self.action.on_select.clone());
			}
		}
	}

	fn cursor(&self, _cx: &CursorCx<'_>, _pos: Point) -> Option<CursorShape> {
		(!self.action.disabled).then_some(CursorShape::Pointer)
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Button);
		node.set_label(self.action.tooltip_text());
		node.add_action(Action::Click);
		if let Some(on) = self.action.pressed {
			node.set_toggled(if on { Toggled::True } else { Toggled::False });
		}
		let spoken = self.tip.spoken();
		if !spoken.is_empty() {
			node.set_description(spoken);
		}
		if let Some(shortcut) = &self.action.shortcut {
			node.set_keyboard_shortcut(shortcut.label());
		}
		if self.action.disabled {
			node.set_disabled();
		}
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.sm
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use lintel_i18n::{msg, t};

	#[test]
	fn the_tooltip_text_joins_label_badge_and_shortcut() {
		let action = QuickAction::new("save", t(msg::COMMON_OK), RibbonIcon::Page, ())
			.badge(t(msg::COMMON_CANCEL))
			.shortcut(Shortcut::ctrl('s'));
		assert_eq!(action.tooltip_text(), "OK, Cancel (Ctrl+S)");
		let plain = QuickAction::new("save", t(msg::COMMON_OK), RibbonIcon::Page, ());
		assert_eq!(plain.tooltip_text(), "OK");
	}

	#[test]
	fn the_strip_is_as_wide_as_its_buttons() {
		let actions = (0..3)
			.map(|_| QuickAction::new("a", t(msg::COMMON_OK), RibbonIcon::Page, ()))
			.collect();
		let strip = QuickActions::new(t(msg::COMMON_OK), actions);
		assert_eq!(strip.width(), 3.0 * SIDE + 2.0 * GAP);
		assert!(strip.is_shown());
		assert!(!strip.clone().collapsed(true).is_shown());
	}
}
