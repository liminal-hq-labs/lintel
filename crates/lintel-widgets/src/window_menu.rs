// The window menu: Restore, Minimise, Move, Always on top, More options and Close, drawn in the window.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The window menu, ported from the shared chrome's `WindowMenu` and shaped like the system menu
//! of a window: Restore, Move, Size, Minimise and Maximise, then Always on top (ticked while it is
//! on) and Move to workspace, then More options… (the desktop's own menu, which the shell shows
//! only where it can) and Close. An item the shell cannot do yet stays in the menu, disabled.
//!
//! [`window_menu_model`] builds the entries from what the window is doing, so it is tested without
//! drawing anything. [`WindowMenu`] turns them into an overlay [`Element`] on core's overlay stack,
//! opening from a point (flipped to stay inside the window), modal, taking the focus, and closed by
//! Escape or a press outside. The app includes it anywhere in its view while its model says the
//! menu is open, and clears the flag on the message the menu sends to close.
//!
//! Menus draw inside the window, never as a separate popup (UIK-10). The menu has no drop shadow:
//! the display list has no shadow item, so the renderer's shadow cache is for the window itself.
//!
//! The keyboard: Up, Down, Home and End move between the items, Enter and Space choose one, and
//! Escape closes the menu. Opening the menu moves the focus to its first enabled item.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use accesskit::{Action, Node, Role, Toggled};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Rect, Size};
use lintel_core::id::WidgetId;
use lintel_core::layout::{Dim, Padding, Space, column};
use lintel_core::overlay::{Anchor, Overlay};
use lintel_core::task::Command;
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, FocusRequest, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::{UiText, msg, t};
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::window_buttons::{ICON_SIZE, Icon, icon};

/// The menu's width, in logical pixels.
pub const MENU_WIDTH: f64 = 220.0;

/// One item's height.
pub const ITEM_HEIGHT: f64 = 28.0;

/// A separator's height: a hairline with 4 px above and below.
pub const SEPARATOR_HEIGHT: f64 = 9.0;

/// The space between the menu and the window's edge when it is moved to fit.
const EDGE: f64 = 4.0;

/// What choosing an item does.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum WindowMenuAction {
	/// Return a maximised window to its earlier size.
	Restore,
	/// Resize the window with the pointer or the arrow keys. The shell has no action for it yet.
	Size,
	/// Send the window to another workspace. The shell has no action for it yet.
	MoveToWorkspace,
	/// Make the window fill the screen.
	Maximise,
	/// Minimise the window.
	Minimise,
	/// Move the window by the pointer.
	Move,
	/// Keep the window above the others, or stop.
	AlwaysOnTop,
	/// Hand over to the desktop's own window menu.
	SystemMenu,
	/// Close the window.
	Close,
}

/// One item of the menu.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowMenuItem {
	/// What it does.
	pub action: WindowMenuAction,
	/// Its label.
	pub label: UiText,
	/// Its icon, if it has one.
	pub icon: Option<Icon>,
	/// `Some` for an item that is on or off.
	pub checked: Option<bool>,
	/// Whether it can be chosen. A disabled item stays in the menu, dimmed.
	pub enabled: bool,
}

/// An entry of the menu.
#[derive(Clone, Debug, PartialEq)]
pub enum WindowMenuEntry {
	/// An item.
	Item(WindowMenuItem),
	/// A line between sections.
	Separator,
}

/// What the menu is built from.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct WindowMenuOptions {
	/// The window is maximised, so the first item is Restore, not Maximise.
	pub maximised: bool,
	/// The window is kept above the others.
	pub always_on_top: bool,
	/// Include the Always on top item.
	pub show_always_on_top: bool,
	/// Include Move, which needs a shell that can start a drag.
	pub can_move: bool,
	/// Include More options…, which the shell can answer only on Windows.
	pub can_show_system_menu: bool,
	/// The shell can start a resize from the menu: Size is enabled. Windows can (`SC_SIZE`).
	pub can_size: bool,
	/// The shell can move the window to another workspace: Move to workspace is enabled. No
	/// shell can yet.
	pub can_move_to_workspace: bool,
}

impl Default for WindowMenuOptions {
	fn default() -> Self {
		WindowMenuOptions {
			maximised: false,
			always_on_top: false,
			show_always_on_top: true,
			can_move: true,
			can_show_system_menu: false,
			can_size: false,
			can_move_to_workspace: false,
		}
	}
}

/// The menu's entries: Restore, Move, Size, Minimise and Maximise; then Always on top and Move to
/// workspace; then More options…; then Close, each group after a separator. Restore is enabled
/// only for a maximised window and Maximise only for one that is not.
pub fn window_menu_model(options: WindowMenuOptions) -> Vec<WindowMenuEntry> {
	let item = |action, label, icon, checked, enabled| {
		WindowMenuEntry::Item(WindowMenuItem {
			action,
			label,
			icon,
			checked,
			enabled,
		})
	};
	let mut entries = vec![item(
		WindowMenuAction::Restore,
		t(msg::WINDOW_RESTORE),
		Some(Icon::Restore),
		None,
		options.maximised,
	)];
	if options.can_move {
		entries.push(item(
			WindowMenuAction::Move,
			t(msg::WINDOW_MOVE),
			Some(Icon::Move),
			None,
			!options.maximised,
		));
	}
	entries.push(item(
		WindowMenuAction::Size,
		t(msg::WINDOW_SIZE),
		None,
		None,
		options.can_size && !options.maximised,
	));
	entries.push(item(
		WindowMenuAction::Minimise,
		t(msg::WINDOW_MINIMISE),
		Some(Icon::Minimise),
		None,
		true,
	));
	entries.push(item(
		WindowMenuAction::Maximise,
		t(msg::WINDOW_MAXIMISE),
		Some(Icon::Maximise),
		None,
		!options.maximised,
	));
	entries.push(WindowMenuEntry::Separator);
	if options.show_always_on_top {
		entries.push(item(
			WindowMenuAction::AlwaysOnTop,
			t(msg::WINDOW_ALWAYS_ON_TOP),
			Some(Icon::Pin),
			Some(options.always_on_top),
			true,
		));
	}
	entries.push(item(
		WindowMenuAction::MoveToWorkspace,
		t(msg::WINDOW_MOVE_TO_WORKSPACE),
		None,
		None,
		options.can_move_to_workspace,
	));
	entries.push(WindowMenuEntry::Separator);
	entries.push(item(
		WindowMenuAction::SystemMenu,
		t(msg::WINDOW_MORE_OPTIONS),
		None,
		None,
		options.can_show_system_menu,
	));
	entries.push(WindowMenuEntry::Separator);
	entries.push(item(
		WindowMenuAction::Close,
		t(msg::COMMON_CLOSE),
		Some(Icon::Close),
		None,
		true,
	));
	entries
}

/// The height the menu will be, so it can be moved to fit before it is laid out.
pub fn window_menu_height(entries: &[WindowMenuEntry], theme_padding: f64) -> f64 {
	let rows: f64 = entries
		.iter()
		.map(|entry| match entry {
			WindowMenuEntry::Item(_) => ITEM_HEIGHT,
			WindowMenuEntry::Separator => SEPARATOR_HEIGHT,
		})
		.sum();
	rows + 2.0 * theme_padding
}

/// Where the menu's top left goes: at `at`, moved up and left until it fits inside `window`.
pub fn place_menu(at: Point, menu: Size, window: Size) -> Point {
	let x = at.x.min(window.width - menu.width - EDGE).max(EDGE);
	let y = at.y.min(window.height - menu.height - EDGE).max(EDGE);
	Point::new(x, y)
}

// --- The widgets ----------------------------------------------------------------------------

/// The menu's frame.
struct Panel {
	/// Which positions among the column's children are items.
	items: Vec<usize>,
	/// The position of the item the last arrow key was pressed on.
	current: Arc<AtomicUsize>,
}

impl<Msg: 'static> Widget<Msg> for Panel {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let (ground, border, radius) = {
			let theme = cx.theme();
			(
				theme.chrome.bg_menu,
				theme.border.default,
				f64::from(theme.radius.md),
			)
		};
		cx.fill(Shape::rounded(rect, radius), ground);
		cx.stroke(
			Shape::rounded(rect.inflate(-0.5, -0.5), radius - 0.5),
			1.0,
			border,
		);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			// A press on the frame is not outside the menu.
			WidgetEvent::PointerDown { .. } => cx.consume(),
			WidgetEvent::Key(key) if key.pressed => {
				let Some(column) = cx.children().first().copied() else {
					return;
				};
				let here = self.current.load(Ordering::Relaxed);
				let at = self.items.iter().position(|position| *position == here);
				let target = match (&key.key, at) {
					(Key::ArrowDown, Some(at)) => (at + 1) % self.items.len(),
					(Key::ArrowDown, None) | (Key::Home, _) => 0,
					(Key::ArrowUp, Some(at)) => (at + self.items.len() - 1) % self.items.len(),
					(Key::ArrowUp, None) | (Key::End, _) => self.items.len().saturating_sub(1),
					_ => return,
				};
				if let Some(position) = self.items.get(target) {
					cx.request_focus(FocusRequest::Widget(column.child(*position)));
					cx.consume();
				}
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Menu);
		node.set_label(t(msg::WINDOW_MENU).resolve());
		Some(Access::new(node))
	}
}

/// A line between sections.
struct Separator;

impl<Msg: 'static> Widget<Msg> for Separator {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(0.0, SEPARATOR_HEIGHT)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let colour = cx.theme().chrome.border_subtle;
		let middle = (rect.y0 + rect.y1) / 2.0;
		cx.fill(
			Shape::Rect(Rect::new(
				rect.x0 + 8.0,
				middle - 0.5,
				rect.x1 - 8.0,
				middle + 0.5,
			)),
			colour,
		);
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// One choosable item.
struct ItemRow<Msg> {
	item: WindowMenuItem,
	/// Its position among the column's children.
	position: usize,
	current: Arc<AtomicUsize>,
	on_close: Msg,
	on_always_on_top: Option<fn(bool) -> Msg>,
}

impl<Msg> ItemRow<Msg> {
	/// Whether the item can be chosen now. The model's answer comes from what the app knows of
	/// the window; the window's own maximised state, which core tracks, corrects it, so Restore
	/// and Maximise swap as the window changes.
	fn live(&self, maximised: bool, resizable: bool) -> bool {
		if !resizable
			&& matches!(
				self.item.action,
				WindowMenuAction::Maximise | WindowMenuAction::Size
			) {
			return false;
		}
		match self.item.action {
			WindowMenuAction::Restore => self.item.enabled || maximised,
			WindowMenuAction::Maximise | WindowMenuAction::Move | WindowMenuAction::Size => {
				self.item.enabled && !maximised
			}
			_ => self.item.enabled,
		}
	}
}

impl<Msg: Clone + 'static> Widget<Msg> for ItemRow<Msg> {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(0.0, ITEM_HEIGHT)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let interaction = cx.interaction();
		let rtl = cx.is_rtl();
		let enabled = self.live(cx.window().maximised, cx.window().resizable);
		let (hover, text, muted, accent, radius, style) = {
			let theme = cx.theme();
			(
				if interaction.pressed {
					theme.surface.hover_strong
				} else {
					theme.chrome.control_bg_hover
				},
				if enabled {
					theme.chrome.text_primary
				} else {
					theme.chrome.text_muted
				},
				theme.chrome.text_muted,
				theme.chrome.accent,
				f64::from(theme.radius.sm),
				cx.text_style("ui-base"),
			)
		};
		let row = rect.inflate(-4.0, 0.0);
		if enabled && (interaction.hovered || interaction.focused) {
			cx.fill(Shape::rounded(row, radius), hover);
		}
		// Distances in from the leading edge: the icon, the label, and the tick at the far end.
		let place = |offset: f64, width: f64| -> Rect {
			if rtl {
				Rect::new(row.x1 - offset - width, row.y0, row.x1 - offset, row.y1)
			} else {
				Rect::new(row.x0 + offset, row.y0, row.x0 + offset + width, row.y1)
			}
		};
		let top = (row.y0 + row.y1) / 2.0 - ICON_SIZE / 2.0;
		if let Some(which) = self.item.icon {
			let area = place(8.0, ICON_SIZE);
			icon(cx, which, Point::new(area.x0, top), muted);
		}
		let label_width = row.width() - 8.0 - ICON_SIZE - 8.0 - 8.0 - ICON_SIZE - 8.0;
		cx.draw_text(
			&self.item.label.resolve(),
			&style,
			place(8.0 + ICON_SIZE + 8.0, label_width),
			text,
			TextAlign::Start,
		);
		if self.item.checked == Some(true) {
			let area = place(row.width() - 8.0 - ICON_SIZE, ICON_SIZE);
			icon(cx, Icon::Check, Point::new(area.x0, top), accent);
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		if !self.live(cx.window().maximised, cx.window().resizable) {
			// A press on a disabled item is not outside the menu, and does nothing.
			if matches!(event, WidgetEvent::PointerDown { .. }) {
				cx.consume();
			}
			return;
		}
		let choose = match event {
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
			WidgetEvent::Key(key) if key.pressed => match key.key {
				Key::Enter | Key::Space
					if !key.repeat && !key.modifiers.alt && !key.modifiers.ctrl =>
				{
					true
				}
				// The frame moves the focus; it needs to know which item the key came from.
				Key::ArrowDown | Key::ArrowUp | Key::Home | Key::End => {
					self.current.store(self.position, Ordering::Relaxed);
					false
				}
				_ => false,
			},
			_ => false,
		};
		if !choose {
			return;
		}
		cx.consume();
		let rect = cx.rect();
		match self.item.action {
			WindowMenuAction::Restore | WindowMenuAction::Maximise => {
				cx.command(Command::Window(WindowAction::ToggleMaximise));
			}
			WindowMenuAction::Minimise => cx.command(Command::Window(WindowAction::Minimise)),
			WindowMenuAction::Size => cx.command(Command::Window(WindowAction::StartResizing)),
			// Never enabled: no shell has an action for it (UIK-217).
			WindowMenuAction::MoveToWorkspace => {}
			WindowMenuAction::Move => cx.command(Command::Window(WindowAction::StartDragging)),
			WindowMenuAction::AlwaysOnTop => {
				let next = !self.item.checked.unwrap_or(false);
				cx.command(Command::Window(WindowAction::SetAlwaysOnTop(next)));
				if let Some(make) = self.on_always_on_top {
					cx.emit(make(next));
				}
			}
			WindowMenuAction::SystemMenu => cx.command(Command::Window(
				WindowAction::ShowSystemMenu(Point::new(rect.x0, rect.y0)),
			)),
			WindowMenuAction::Close => cx.command(Command::Window(WindowAction::Close)),
		}
		cx.emit(self.on_close.clone());
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let role = if self.item.checked.is_some() {
			Role::MenuItemCheckBox
		} else {
			Role::MenuItem
		};
		let mut node = Node::new(role);
		node.set_label(self.item.label.resolve());
		if self.item.enabled {
			node.add_action(Action::Click);
		} else {
			node.set_disabled();
		}
		if let Some(checked) = self.item.checked {
			node.set_toggled(if checked {
				Toggled::True
			} else {
				Toggled::False
			});
		}
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		self.item.enabled
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.sm
	}
}

// --- The overlay ----------------------------------------------------------------------------

/// The window menu as an overlay: put it last in a `stack` over the window's content while the
/// app's model says the menu is open.
pub struct WindowMenu<Msg> {
	options: WindowMenuOptions,
	at: Point,
	on_close: Msg,
	on_always_on_top: Option<fn(bool) -> Msg>,
}

impl<Msg: Clone + 'static> WindowMenu<Msg> {
	/// A menu opening at `at` (window coordinates). Every choice, and a press outside or Escape,
	/// sends `on_close`.
	pub fn new(options: WindowMenuOptions, at: Point, on_close: Msg) -> WindowMenu<Msg> {
		WindowMenu {
			options,
			at,
			on_close,
			on_always_on_top: None,
		}
	}

	/// The window's size. Kept for callers that gave it before the menu became an overlay, which
	/// places itself inside the window; it changes nothing.
	pub fn within(self, _window: Size) -> WindowMenu<Msg> {
		self
	}

	/// The message sent, with the new value, when Always on top is chosen.
	pub fn on_always_on_top(mut self, make: fn(bool) -> Msg) -> WindowMenu<Msg> {
		self.on_always_on_top = Some(make);
		self
	}
}

impl<Msg: Clone + 'static> From<WindowMenu<Msg>> for Element<Msg> {
	fn from(menu: WindowMenu<Msg>) -> Self {
		let entries = window_menu_model(menu.options);
		let current = Arc::new(AtomicUsize::new(usize::MAX));
		let mut items = Vec::new();
		let rows: Vec<Element<Msg>> = entries
			.into_iter()
			.enumerate()
			.map(|(position, entry)| match entry {
				WindowMenuEntry::Separator => Element::new(Separator),
				WindowMenuEntry::Item(item) => {
					if item.enabled {
						items.push(position);
					}
					Element::new(ItemRow {
						item,
						position,
						current: Arc::clone(&current),
						on_close: menu.on_close.clone(),
						on_always_on_top: menu.on_always_on_top,
					})
				}
			})
			.collect();
		let on_close = menu.on_close;
		// An overlay at the point: core flips it to the other side of the point when it would run
		// out of the window, moves the focus to its first item, and sends `on_close` for Escape
		// or a press outside, which it also swallows.
		Element::new(Panel { items, current })
			.child(column(rows).padding(Padding::all(Space::S1)).grow(1.0))
			.width(Dim::Px(MENU_WIDTH as f32))
			.overlay(
				Overlay::new(Anchor::Point(menu.at))
					.take_focus(true)
					.modal(true)
					.dismiss(move || on_close.clone()),
			)
	}
}

/// The id of the item at `position` among the menu's column, for a test that wants to focus it.
pub fn item_id(column: WidgetId, position: usize) -> WidgetId {
	column.child(position)
}

// --- Tests ----------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
	use super::*;

	fn labels(entries: &[WindowMenuEntry]) -> Vec<String> {
		entries
			.iter()
			.map(|entry| match entry {
				WindowMenuEntry::Item(item) => item.label.resolve(),
				WindowMenuEntry::Separator => "-".to_string(),
			})
			.collect()
	}

	fn enabled(entries: &[WindowMenuEntry]) -> Vec<(String, bool)> {
		entries
			.iter()
			.filter_map(|entry| match entry {
				WindowMenuEntry::Item(item) => Some((item.label.resolve(), item.enabled)),
				WindowMenuEntry::Separator => None,
			})
			.collect()
	}

	#[test]
	fn a_restored_window_offers_the_system_menu_with_maximise_enabled() {
		let entries = window_menu_model(WindowMenuOptions::default());
		assert_eq!(
			labels(&entries),
			[
				"Restore",
				"Move",
				"Size",
				"Minimise",
				"Maximise",
				"-",
				"Always on top",
				"Move to workspace",
				"-",
				"More options…",
				"-",
				"Close"
			]
		);
		let state = enabled(&entries);
		let off: Vec<&str> = state
			.iter()
			.filter(|(_, on)| !on)
			.map(|(label, _)| label.as_str())
			.collect();
		assert_eq!(
			off,
			["Restore", "Size", "Move to workspace", "More options…"],
			"what the shell cannot do yet is disabled, and so is Restore"
		);
	}

	#[test]
	fn a_maximised_window_enables_restore_and_the_shell_can_enable_the_rest() {
		let entries = window_menu_model(WindowMenuOptions {
			maximised: true,
			always_on_top: true,
			can_show_system_menu: true,
			can_size: true,
			can_move_to_workspace: true,
			..WindowMenuOptions::default()
		});
		let state = enabled(&entries);
		let on = |name: &str| state.iter().find(|(label, _)| label == name).unwrap().1;
		assert!(on("Restore"));
		assert!(!on("Maximise"));
		assert!(!on("Move"), "a maximised window is not moved by hand");
		assert!(!on("Size"), "nor sized");
		assert!(on("Move to workspace"));
		assert!(on("More options…"));
		let pin = entries
			.iter()
			.find_map(|entry| match entry {
				WindowMenuEntry::Item(item) if item.action == WindowMenuAction::AlwaysOnTop => {
					Some(item)
				}
				_ => None,
			})
			.expect("the pin");
		assert_eq!(pin.checked, Some(true));
	}

	#[test]
	fn items_can_be_left_out() {
		let entries = window_menu_model(WindowMenuOptions {
			show_always_on_top: false,
			can_move: false,
			..WindowMenuOptions::default()
		});
		let names = labels(&entries);
		assert!(!names.contains(&"Move".to_string()));
		assert!(!names.contains(&"Always on top".to_string()));
	}

	#[test]
	fn the_menu_is_moved_to_fit_inside_the_window() {
		let menu = Size::new(220.0, 100.0);
		let window = Size::new(400.0, 300.0);
		assert_eq!(
			place_menu(Point::new(50.0, 60.0), menu, window),
			Point::new(50.0, 60.0)
		);
		assert_eq!(
			place_menu(Point::new(390.0, 290.0), menu, window),
			Point::new(176.0, 196.0)
		);
		assert_eq!(
			place_menu(Point::new(-10.0, -10.0), menu, window),
			Point::new(4.0, 4.0)
		);
	}

	#[test]
	fn the_height_counts_items_separators_and_padding() {
		let entries = window_menu_model(WindowMenuOptions::default());
		// Nine items and three separators, with 4 px above and below.
		assert_eq!(
			window_menu_height(&entries, 4.0),
			9.0 * ITEM_HEIGHT + 3.0 * SEPARATOR_HEIGHT + 8.0
		);
	}
}
