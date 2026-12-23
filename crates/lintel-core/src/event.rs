// Pointer, keyboard, IME and focus events.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Pointer, keyboard, IME and focus events.
//!
//! [`Event`] is what the shell feeds the runtime, already translated from winit so core has no
//! platform dependency. [`WidgetEvent`] is what a widget receives after core has routed it:
//! pointer events to the widget under the pointer, keys and IME to the focused widget, and a click
//! once a press and a release land on the same widget.

use std::time::Duration;

use crate::appearance::Appearance;
use crate::geometry::{Point, Vec2};
use crate::id::WidgetId;

/// The longest gap between two presses that still count as a double click.
pub const DOUBLE_CLICK: Duration = Duration::from_millis(500);

/// How far, in logical pixels on each axis, a press may land from the last one and still count as
/// the same click.
pub const DOUBLE_CLICK_SLOP: f64 = 6.0;

/// Counts successive presses of one button on one widget: what
/// [`EventCx::click_count`](crate::widget::EventCx::click_count) reports.
#[derive(Debug, Default)]
pub(crate) struct ClickTracker {
	last: Option<LastPress>,
	/// The count of the press whose release has not come yet; 0 when none is down.
	active: u8,
}

#[derive(Debug)]
struct LastPress {
	widget: WidgetId,
	button: PointerButton,
	at: Duration,
	pos: Point,
	count: u8,
}

impl ClickTracker {
	/// Records a press on `widget` at `now` and returns its count, which stays current until
	/// [`release`](ClickTracker::release).
	pub(crate) fn press(
		&mut self,
		widget: WidgetId,
		button: PointerButton,
		pos: Point,
		now: Duration,
	) -> u8 {
		let count = match &self.last {
			Some(last)
				if last.widget == widget
					&& last.button == button
					&& now.saturating_sub(last.at) <= DOUBLE_CLICK
					&& (last.pos.x - pos.x).abs() <= DOUBLE_CLICK_SLOP
					&& (last.pos.y - pos.y).abs() <= DOUBLE_CLICK_SLOP =>
			{
				last.count.saturating_add(1)
			}
			_ => 1,
		};
		self.last = Some(LastPress {
			widget,
			button,
			at: now,
			pos,
			count,
		});
		self.active = count;
		count
	}

	/// The count of the press that is down, or 0.
	pub(crate) fn active(&self) -> u8 {
		self.active
	}

	/// The button came up (or the press was abandoned).
	pub(crate) fn release(&mut self) {
		self.active = 0;
	}
}

/// A pointer button.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum PointerButton {
	/// The primary button.
	Primary,
	/// The secondary button (context menu).
	Secondary,
	/// The middle button.
	Middle,
}

/// Modifier keys held down.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
	/// Shift.
	pub shift: bool,
	/// Control.
	pub ctrl: bool,
	/// Alt.
	pub alt: bool,
	/// The logo key (Windows, Super).
	pub logo: bool,
}

impl Modifiers {
	/// No modifier held.
	pub const NONE: Modifiers = Modifiers {
		shift: false,
		ctrl: false,
		alt: false,
		logo: false,
	};

	/// Only shift held.
	pub const SHIFT: Modifiers = Modifiers {
		shift: true,
		..Modifiers::NONE
	};

	/// Only control held.
	pub const CTRL: Modifiers = Modifiers {
		ctrl: true,
		..Modifiers::NONE
	};
}

/// A key, by what it does rather than by scancode.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
	/// Tab.
	Tab,
	/// Enter or Return.
	Enter,
	/// The space bar.
	Space,
	/// Escape.
	Escape,
	/// Backspace.
	Backspace,
	/// Delete.
	Delete,
	/// Arrow up.
	ArrowUp,
	/// Arrow down.
	ArrowDown,
	/// Arrow left.
	ArrowLeft,
	/// Arrow right.
	ArrowRight,
	/// Home.
	Home,
	/// End.
	End,
	/// Page up.
	PageUp,
	/// Page down.
	PageDown,
	/// A function key, F1 to F24.
	Function(u8),
	/// Alt on its own, for the menu bar.
	Alt,
	/// Shift on its own, either side. The event's own `modifiers` may not count it yet; the same
	/// goes for `Control` and `Logo`.
	Shift,
	/// Control on its own, either side.
	Control,
	/// The logo key (Windows, Super) on its own, either side.
	Logo,
	/// A character key, as the layout produces it with the modifiers applied.
	Character(String),
}

impl Key {
	/// Shift, Control or the logo key on its own. They change what other keys and clicks do and do
	/// nothing by themselves, so pressing one shows no focus ring and closes no tooltip.
	pub fn is_quiet_modifier(&self) -> bool {
		matches!(self, Key::Shift | Key::Control | Key::Logo)
	}
}

/// A key press or release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEvent {
	/// Which key.
	pub key: Key,
	/// Pressed, or released.
	pub pressed: bool,
	/// The press is an auto-repeat.
	pub repeat: bool,
	/// The modifiers held.
	pub modifiers: Modifiers,
	/// The text the press types, if any (not for shortcuts or while composing).
	pub text: Option<String>,
}

impl KeyEvent {
	/// A press of `key` with no modifiers and no text.
	pub fn press(key: Key) -> KeyEvent {
		KeyEvent {
			key,
			pressed: true,
			repeat: false,
			modifiers: Modifiers::NONE,
			text: None,
		}
	}

	/// The same press with `modifiers` held.
	pub fn with(mut self, modifiers: Modifiers) -> KeyEvent {
		self.modifiers = modifiers;
		self
	}

	/// A press of a character key that types `text`.
	pub fn typed(text: &str) -> KeyEvent {
		KeyEvent {
			key: Key::Character(text.to_string()),
			pressed: true,
			repeat: false,
			modifiers: Modifiers::NONE,
			text: Some(text.to_string()),
		}
	}
}

/// Input method editor events, as winit's `Ime` reports them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImeEvent {
	/// The input method became active for the focused widget.
	Enabled,
	/// Text being composed, not yet committed. `cursor` is a byte range inside `text`.
	Preedit {
		/// The composing text. Empty when composition was cancelled.
		text: String,
		/// The caret or selection inside `text`, as byte offsets.
		cursor: Option<(usize, usize)>,
	},
	/// Finished text to insert.
	Commit(String),
	/// The input method became inactive.
	Disabled,
}

/// What the shell feeds the runtime.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
	/// The pointer moved to `pos`, in logical window coordinates.
	PointerMoved {
		/// Where.
		pos: Point,
	},
	/// The pointer left the window.
	PointerLeft,
	/// A button went down.
	PointerPressed {
		/// Where.
		pos: Point,
		/// Which button.
		button: PointerButton,
	},
	/// A button came up.
	PointerReleased {
		/// Where.
		pos: Point,
		/// Which button.
		button: PointerButton,
	},
	/// The wheel or touchpad scrolled, in logical pixels; positive `y` scrolls the content up
	/// (reveals what is below).
	Wheel {
		/// Where the pointer is.
		pos: Point,
		/// How far.
		delta: Vec2,
	},
	/// A key went down or up.
	Key(KeyEvent),
	/// The modifier keys held changed. The shell sends this when a modifier goes down or up on
	/// its own, so the pointer events that follow can be read as Shift-clicks and Ctrl-clicks
	/// ([`EventCx::modifiers`](crate::widget::EventCx::modifiers)).
	ModifiersChanged(Modifiers),
	/// An input method event.
	Ime(ImeEvent),
	/// Text from the clipboard, answering [`Command::RequestClipboard`](crate::task::Command).
	Paste(String),
	/// The window gained or lost the keyboard focus. Losing it also interrupts input (see
	/// [`Event::InputInterrupted`]).
	WindowFocused(bool),
	/// Something took the input away from the window while a key or a pointer button may have been
	/// down: it lost the focus, or a modal dialog opened over it, so the releases will never
	/// arrive. Core ends every hold at once: each key it delivered a press for gets a release,
	/// bubbling from the focused widget, and the widget holding the pressed pointer gets a
	/// `PointerUp` at the last position with the held button, and no `Click`. A widget needs no
	/// code of its own beyond ending a drag or a hold on those two events. Does nothing when
	/// nothing is held.
	InputInterrupted,
	/// The window was maximised or restored.
	WindowMaximised(bool),
	/// The system's appearance, when the window opens and whenever it changes.
	Appearance(Appearance),
	/// The shell put a popup somewhere (see [`crate::popup`]): its rectangle in window
	/// coordinates, which may reach outside the window.
	PopupPlaced {
		/// Which popup.
		key: crate::popup::PopupKey,
		/// Where it is.
		rect: crate::geometry::Rect,
	},
	/// The pointer did something over a popup, at `pos` in window coordinates (which may lie
	/// outside the window).
	PopupPointer {
		/// Which popup.
		key: crate::popup::PopupKey,
		/// What happened.
		what: crate::popup::PopupPointer,
		/// Where, in window coordinates.
		pos: Point,
	},
	/// The popup is gone (the compositor dismissed it, or the shell closed it), not by the app.
	PopupClosed {
		/// Which popup.
		key: crate::popup::PopupKey,
	},
	/// The shell took the popup down because the app no longer asks for it: forget where it was.
	PopupRetired {
		/// Which popup.
		key: crate::popup::PopupKey,
	},
	/// The window moved, was resized, minimised or lost the focus: every open popup closes.
	WindowDisturbed,
}

/// What a widget receives.
#[derive(Clone, Debug, PartialEq)]
pub enum WidgetEvent {
	/// The pointer entered the widget or one of its children.
	PointerEnter,
	/// The pointer left the widget and all its children.
	PointerLeave,
	/// The pointer moved over the widget.
	PointerMove {
		/// Where, in window coordinates.
		pos: Point,
	},
	/// A button went down on the widget. Consume it to receive the matching
	/// [`PointerUp`](WidgetEvent::PointerUp) and [`Click`](WidgetEvent::Click).
	PointerDown {
		/// Where, in window coordinates.
		pos: Point,
		/// Which button.
		button: PointerButton,
	},
	/// A button came up, wherever the pointer is, after this widget consumed the press.
	PointerUp {
		/// Where, in window coordinates.
		pos: Point,
		/// Which button.
		button: PointerButton,
	},
	/// A press and release both landed on this widget.
	Click {
		/// Where the button came up.
		pos: Point,
		/// Which button.
		button: PointerButton,
	},
	/// The wheel scrolled over the widget.
	Wheel {
		/// How far.
		delta: Vec2,
	},
	/// A key, for the focused widget and then its ancestors until one consumes it.
	Key(KeyEvent),
	/// An input method event, for the focused widget.
	Ime(ImeEvent),
	/// Clipboard text, for the focused widget.
	Paste(String),
	/// The widget gained the keyboard focus. `visible` is true when it came by the keyboard.
	FocusGained {
		/// Whether the focus ring shows.
		visible: bool,
	},
	/// The widget lost the keyboard focus.
	FocusLost,
	/// An assistive technology set the widget's value.
	SetValue(String),
	/// A popup this widget owns is gone (the compositor dismissed it, or the window moved, was
	/// resized, minimised or lost the focus). Close what the popup belonged to.
	PopupClosed,
}
