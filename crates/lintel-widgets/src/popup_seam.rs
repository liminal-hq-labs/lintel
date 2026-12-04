// The seam between widgets and the shell's popup surfaces.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The seam between widgets and the shell's popup surfaces (UIK-210).
//!
//! A widget that floats something reads [`wants_popups`] and takes one of two paths: the drawn
//! path (inside the window, clipped by it) or the popup path (a [`PopupSpec`] and
//! [`PaintCx::popup`]). The drawn path is the fallback for tests, goldens, the web and any shell
//! with no popups, so the goldens stay as they are. The helpers here build the specs the toolkit's
//! own floating things use, mirrored for a right-to-left locale, so a widget does not repeat the
//! corner arithmetic.

use lintel_core::geometry::{Rect, Size};
use lintel_core::id::WidgetId;
use lintel_core::popup::{Adjust, Hook, Placements, PopupKey, PopupKind, PopupSpec};
use lintel_core::widget::{AccessCx, EventCx, PaintCx};

/// The window-sized box popups are laid out in when the shell, not the widget, keeps them on the
/// screen: wide enough that nothing is clamped.
pub const UNBOUNDED: Rect = Rect::new(-1.0e6, -1.0e6, 1.0e6, 1.0e6);

/// Whether the shell shows popups, as a paint, event or access context says.
pub trait PopupAware {
	/// True when floating things should be popups.
	fn wants_popups(&self) -> bool;
}

impl PopupAware for PaintCx<'_> {
	fn wants_popups(&self) -> bool {
		self.popups_supported()
	}
}

impl<Msg> PopupAware for EventCx<'_, Msg> {
	fn wants_popups(&self) -> bool {
		self.window().popups
	}
}

impl PopupAware for AccessCx<'_> {
	fn wants_popups(&self) -> bool {
		self.window().popups
	}
}

/// The popup of `owner` in `slot`.
pub fn key(owner: WidgetId, slot: usize) -> PopupKey {
	PopupKey {
		owner,
		slot: slot as u32,
	}
}

/// A menu panel that opens below `anchor`, its start edge on the anchor's start edge (a menu bar
/// title, the app button).
pub fn below(owner: WidgetId, anchor: Rect, size: Size, rtl: bool) -> PopupSpec {
	let (hook, gravity) = if rtl {
		(Hook::BottomRight, Hook::BottomLeft)
	} else {
		(Hook::BottomLeft, Hook::BottomRight)
	};
	PopupSpec {
		key: key(owner, 0),
		parent: None,
		kind: PopupKind::Menu,
		anchor,
		hook,
		gravity,
		size,
		adjust: Adjust::MENU,
		radius: 0.0,
	}
}

/// A menu panel that opens at a point (a context menu at the pointer), its start corner there.
pub fn at_point(
	owner: WidgetId,
	point: lintel_core::geometry::Point,
	size: Size,
	rtl: bool,
) -> PopupSpec {
	let (hook, gravity) = if rtl {
		(Hook::TopRight, Hook::BottomLeft)
	} else {
		(Hook::TopLeft, Hook::BottomRight)
	};
	PopupSpec {
		key: key(owner, 0),
		parent: None,
		kind: PopupKind::Menu,
		anchor: Rect::new(point.x, point.y, point.x, point.y),
		hook,
		gravity,
		size,
		adjust: Adjust::MENU,
		radius: 0.0,
	}
}

/// A submenu in `slot`, beside the `parent` panel's `anchor` (the parent's width, at the chosen
/// row), opening at the end side and flipping to the start side when it does not fit.
pub fn beside(owner: WidgetId, slot: usize, anchor: Rect, size: Size, rtl: bool) -> PopupSpec {
	let (hook, gravity) = if rtl {
		(Hook::TopLeft, Hook::BottomLeft)
	} else {
		(Hook::TopRight, Hook::BottomRight)
	};
	PopupSpec {
		key: key(owner, slot),
		parent: Some(key(owner, slot - 1)),
		kind: PopupKind::Menu,
		anchor,
		hook,
		gravity,
		size,
		adjust: Adjust::MENU,
		radius: 0.0,
	}
}

/// Where the shell put the popup in `slot`, from the widget's own state.
pub fn placed(placements: Option<&Placements>, slot: usize) -> Option<Rect> {
	placements.and_then(|placements| placements.get(slot as u32))
}
