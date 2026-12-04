// Popups: surfaces of their own that a menu, dropdown or tooltip asks the shell for.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Popups: surfaces of their own that a menu, dropdown or tooltip asks the shell for.
//!
//! A widget that floats something (a menu panel, a dropdown's list, a tooltip) can draw it inside
//! the window, clipped by the window's frame, or ask the shell for a popup surface that may reach
//! beyond the frame. The shell says which it supports ([`Runtime::set_popups`]); a widget reads it
//! as [`PaintCx::popups_supported`] and takes one path:
//!
//! - **Drawn.** No popups: the widget paints inside the window, as it always has. Tests, goldens,
//!   the web and any shell without popups are on this path.
//! - **Popup.** The widget describes the popup with a [`PopupSpec`] (an anchor rectangle, which
//!   corner of it, which way the popup grows, how the compositor may adjust it, the content's size)
//!   and paints the content with [`PaintCx::popup`], still in window coordinates. The shell owns
//!   the surface, positions it, draws a shadow of its own around it and presents the list.
//!
//! The shell decides where the popup really lands (a Wayland compositor flips and slides it
//! against the screen, which a client cannot see) and says so with [`Event::PopupPlaced`]; the
//! widget reads it back from [`Placements`]. Pointer events over a popup arrive as
//! [`Event::PopupPointer`] in window coordinates, which may lie outside the window.

use std::collections::HashMap;

use lintel_scene::DisplayList;

use crate::geometry::{Point, Rect, Size};
use crate::id::WidgetId;

/// Names one popup: the widget that owns it and a number that tells its popups apart (a menu's
/// level, say).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct PopupKey {
	/// The widget that asked for it.
	pub owner: WidgetId,
	/// Which of the owner's popups.
	pub slot: u32,
}

/// A point on a rectangle or a direction a popup grows in: the nine of `xdg_positioner`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Hook {
	/// The middle.
	Centre,
	/// The middle of the top edge, or growing up.
	Top,
	/// The middle of the bottom edge, or growing down.
	Bottom,
	/// The middle of the left edge, or growing left.
	Left,
	/// The middle of the right edge, or growing right.
	Right,
	/// The top left corner.
	TopLeft,
	/// The bottom left corner.
	BottomLeft,
	/// The top right corner.
	TopRight,
	/// The bottom right corner.
	BottomRight,
}

impl Hook {
	/// Which way along each axis: `-1`, `0` or `1` for the left or top, middle and right or bottom.
	pub fn axes(self) -> (i8, i8) {
		match self {
			Hook::Centre => (0, 0),
			Hook::Top => (0, -1),
			Hook::Bottom => (0, 1),
			Hook::Left => (-1, 0),
			Hook::Right => (1, 0),
			Hook::TopLeft => (-1, -1),
			Hook::BottomLeft => (-1, 1),
			Hook::TopRight => (1, -1),
			Hook::BottomRight => (1, 1),
		}
	}

	/// The hook with these axes.
	pub fn from_axes(x: i8, y: i8) -> Hook {
		match (x.signum(), y.signum()) {
			(0, 0) => Hook::Centre,
			(0, -1) => Hook::Top,
			(0, 1) => Hook::Bottom,
			(-1, 0) => Hook::Left,
			(1, 0) => Hook::Right,
			(-1, -1) => Hook::TopLeft,
			(-1, 1) => Hook::BottomLeft,
			(1, -1) => Hook::TopRight,
			_ => Hook::BottomRight,
		}
	}

	/// The hook on the other side along the x axis.
	pub fn flipped_x(self) -> Hook {
		let (x, y) = self.axes();
		Hook::from_axes(-x, y)
	}

	/// The hook on the other side along the y axis.
	pub fn flipped_y(self) -> Hook {
		let (x, y) = self.axes();
		Hook::from_axes(x, -y)
	}

	fn point_on(self, rect: Rect) -> Point {
		let (x, y) = self.axes();
		Point::new(
			match x {
				-1 => rect.x0,
				1 => rect.x1,
				_ => (rect.x0 + rect.x1) / 2.0,
			},
			match y {
				-1 => rect.y0,
				1 => rect.y1,
				_ => (rect.y0 + rect.y1) / 2.0,
			},
		)
	}
}

/// What the compositor (or the shell, on a system without a positioner) may do when a popup would
/// leave the screen. The flags are `xdg_positioner`'s constraint adjustment.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Adjust {
	/// Slide along x until it fits.
	pub slide_x: bool,
	/// Slide along y until it fits.
	pub slide_y: bool,
	/// Open on the opposite side along x when it does not fit.
	pub flip_x: bool,
	/// Open on the opposite side along y when it does not fit.
	pub flip_y: bool,
}

impl Adjust {
	/// Flip first, then slide, on both axes: what a menu wants.
	pub const MENU: Adjust = Adjust {
		slide_x: true,
		slide_y: true,
		flip_x: true,
		flip_y: true,
	};
}

/// What kind of thing floats, which sets how the shell treats input and dismissal.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PopupKind {
	/// A menu panel: takes the pointer, grabs it, closes on a click outside.
	Menu,
	/// A dropdown's list: as a menu.
	Dropdown,
	/// A tooltip: takes no input and no grab.
	Tooltip,
}

/// What a widget asks of the shell for one popup.
#[derive(Clone, Debug, PartialEq)]
pub struct PopupSpec {
	/// Which popup.
	pub key: PopupKey,
	/// The popup it opens from, for a submenu. Its anchor is then in window coordinates too; the
	/// shell works out the parent's own coordinates from where the parent really landed.
	pub parent: Option<PopupKey>,
	/// What kind of popup.
	pub kind: PopupKind,
	/// The rectangle it opens from, in window coordinates (a title, a row, a point as an empty
	/// rectangle).
	pub anchor: Rect,
	/// The point on `anchor` the popup is attached to.
	pub hook: Hook,
	/// The way the popup grows from that point.
	pub gravity: Hook,
	/// The content's size in logical pixels, without the shell's shadow margin.
	pub size: Size,
	/// How the compositor may move it to keep it on the screen.
	pub adjust: Adjust,
	/// The corner radius of the content, in logical pixels, which the shell's shadow follows.
	pub radius: f64,
}

impl PopupSpec {
	/// Where the popup goes before any adjustment, in window coordinates.
	pub fn preferred(&self) -> Rect {
		let at = self.hook.point_on(self.anchor);
		let (gx, gy) = self.gravity.axes();
		// Growing right puts the popup's left edge at the point; growing left, its right edge.
		let x0 = match gx {
			1 => at.x,
			-1 => at.x - self.size.width,
			_ => at.x - self.size.width / 2.0,
		};
		let y0 = match gy {
			1 => at.y,
			-1 => at.y - self.size.height,
			_ => at.y - self.size.height / 2.0,
		};
		Rect::new(x0, y0, x0 + self.size.width, y0 + self.size.height)
	}

	/// Where the popup goes once adjusted to stay inside `bounds` (the screen, in window
	/// coordinates): flipped to the other side when it does not fit and flipping helps, then slid.
	/// A shell with no positioner of its own (X11, Windows) uses this; Wayland leaves it to the
	/// compositor and reads the answer back.
	pub fn resolve(&self, bounds: Rect) -> Rect {
		let fits_x = |rect: Rect| rect.x0 >= bounds.x0 && rect.x1 <= bounds.x1;
		let fits_y = |rect: Rect| rect.y0 >= bounds.y0 && rect.y1 <= bounds.y1;
		let mut spec = self.clone();
		let mut rect = spec.preferred();
		if !fits_x(rect) && self.adjust.flip_x {
			spec.hook = spec.hook.flipped_x();
			spec.gravity = spec.gravity.flipped_x();
			let flipped = spec.preferred();
			if fits_x(flipped) {
				rect = Rect::new(flipped.x0, rect.y0, flipped.x1, rect.y1);
			}
		}
		if !fits_y(rect) && self.adjust.flip_y {
			let mut flipped_spec = self.clone();
			flipped_spec.hook = flipped_spec.hook.flipped_y();
			flipped_spec.gravity = flipped_spec.gravity.flipped_y();
			let flipped = flipped_spec.preferred();
			if fits_y(flipped) {
				rect = Rect::new(rect.x0, flipped.y0, rect.x1, flipped.y1);
			}
		}
		let mut dx = 0.0;
		let mut dy = 0.0;
		if self.adjust.slide_x && !fits_x(rect) {
			dx = if rect.x1 > bounds.x1 {
				bounds.x1 - rect.x1
			} else {
				0.0
			};
			if rect.x0 + dx < bounds.x0 {
				dx = bounds.x0 - rect.x0;
			}
		}
		if self.adjust.slide_y && !fits_y(rect) {
			dy = if rect.y1 > bounds.y1 {
				bounds.y1 - rect.y1
			} else {
				0.0
			};
			if rect.y0 + dy < bounds.y0 {
				dy = bounds.y0 - rect.y0;
			}
		}
		rect + crate::geometry::Vec2::new(dx, dy)
	}
}

/// A popup as a frame: its spec and what to draw. The list is in window coordinates; the content
/// is the spec's `preferred()` rectangle until the shell says where it really is, and the shell
/// shifts the list to the surface's origin when it draws.
#[derive(Clone, Debug)]
pub struct PopupFrame {
	/// What was asked for.
	pub spec: PopupSpec,
	/// The rectangle the list's content occupies, in window coordinates: where the widget painted
	/// it. The shell draws this part of the list into the popup's surface.
	pub content: Rect,
	/// The content.
	pub list: DisplayList,
}

/// Where the shell put each popup of a widget, in window coordinates. Kept in the owner's state.
#[derive(Clone, Debug, Default)]
pub struct Placements {
	placed: HashMap<u32, Rect>,
}

impl Placements {
	/// Where the popup in `slot` landed, if the shell has said.
	pub fn get(&self, slot: u32) -> Option<Rect> {
		self.placed.get(&slot).copied()
	}

	/// Records where a popup landed.
	pub fn set(&mut self, slot: u32, rect: Rect) {
		self.placed.insert(slot, rect);
	}

	/// Forgets a popup.
	pub fn clear(&mut self, slot: u32) {
		self.placed.remove(&slot);
	}

	/// Forgets every popup.
	pub fn clear_all(&mut self) {
		self.placed.clear();
	}

	/// Forgets the popups from `slot` up (a submenu chain that was cut short).
	pub fn truncate(&mut self, slot: u32) {
		self.placed.retain(|kept, _| *kept < slot);
	}

	/// Whether nothing is placed.
	pub fn is_empty(&self) -> bool {
		self.placed.is_empty()
	}
}

/// What the pointer did over a popup.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum PopupPointer {
	/// Moved to a position.
	Moved,
	/// The pointer left the popup.
	Left,
	/// A button went down.
	Pressed(crate::event::PointerButton),
	/// A button came up.
	Released(crate::event::PointerButton),
}

#[cfg(test)]
mod tests {
	use super::*;

	fn spec(anchor: Rect, hook: Hook, gravity: Hook, size: Size) -> PopupSpec {
		PopupSpec {
			key: PopupKey {
				owner: WidgetId::ROOT,
				slot: 0,
			},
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

	#[test]
	fn a_menu_below_a_title_starts_at_its_left_corner() {
		let s = spec(
			Rect::new(10.0, 0.0, 50.0, 20.0),
			Hook::BottomLeft,
			Hook::BottomRight,
			Size::new(100.0, 80.0),
		);
		assert_eq!(s.preferred(), Rect::new(10.0, 20.0, 110.0, 100.0));
	}

	#[test]
	fn growing_left_ends_at_the_point() {
		let s = spec(
			Rect::new(200.0, 40.0, 200.0, 40.0),
			Hook::TopLeft,
			Hook::BottomLeft,
			Size::new(100.0, 80.0),
		);
		assert_eq!(s.preferred(), Rect::new(100.0, 40.0, 200.0, 120.0));
	}

	#[test]
	fn a_popup_that_does_not_fit_below_flips_above() {
		let s = spec(
			Rect::new(10.0, 90.0, 50.0, 110.0),
			Hook::BottomLeft,
			Hook::BottomRight,
			Size::new(100.0, 80.0),
		);
		let placed = s.resolve(Rect::new(0.0, 0.0, 400.0, 150.0));
		assert_eq!(placed, Rect::new(10.0, 10.0, 110.0, 90.0));
	}

	#[test]
	fn a_submenu_that_does_not_fit_to_the_right_flips_to_the_left() {
		let s = spec(
			Rect::new(300.0, 40.0, 400.0, 60.0),
			Hook::TopRight,
			Hook::BottomRight,
			Size::new(120.0, 50.0),
		);
		let placed = s.resolve(Rect::new(0.0, 0.0, 450.0, 400.0));
		assert_eq!(placed, Rect::new(180.0, 40.0, 300.0, 90.0));
	}

	#[test]
	fn a_popup_that_fits_neither_way_slides() {
		let s = spec(
			Rect::new(10.0, 40.0, 50.0, 60.0),
			Hook::BottomLeft,
			Hook::BottomRight,
			Size::new(100.0, 300.0),
		);
		let placed = s.resolve(Rect::new(0.0, 0.0, 400.0, 200.0));
		assert_eq!(placed.y0, 0.0);
	}

	#[test]
	fn placements_truncate_to_a_shorter_chain() {
		let mut placements = Placements::default();
		placements.set(0, Rect::new(0.0, 0.0, 1.0, 1.0));
		placements.set(1, Rect::new(0.0, 0.0, 1.0, 1.0));
		placements.truncate(1);
		assert!(placements.get(0).is_some() && placements.get(1).is_none());
	}
}
