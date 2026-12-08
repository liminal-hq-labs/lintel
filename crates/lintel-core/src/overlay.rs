// The overlay layer: elements that float above the window's content.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The overlay layer: elements that float above the window's content.
//!
//! Core owns one stack of overlays. An element becomes an overlay with
//! [`Element::overlay`](crate::element::Element::overlay), wherever it sits in the tree, and then:
//!
//! - it takes no part in its parent's layout and is sized by its own content (or fills the window),
//!   then placed by its [`Anchor`], flipped to the other side and clamped so it stays inside the
//!   window;
//! - it is painted after the whole tree, in tree order (a later overlay is above an earlier one),
//!   and hit-tested before it;
//! - it stays a child of its parent for identity, state, events (they bubble to the parent) and the
//!   accessibility tree, so a widget can float its own popup;
//! - an outside press, or Escape when nothing else takes it, can ask for it to be closed with the
//!   message from [`Overlay::dismiss`]; a [modal](Overlay::modal) overlay also swallows the press
//!   and keeps Tab inside it;
//! - one that [takes the focus](Overlay::take_focus) moves it to its first focusable widget when
//!   it appears, and gives it back to what had it when it goes.
//!
//! An overlay can also be asked to fit what a pop-up list needs:
//!
//! - [`match_target_width`](Overlay::match_target_width): at least as wide as the element it is
//!   anchored to;
//! - [`max_height`](Overlay::max_height) and [`fit_to_room`](Overlay::fit_to_room): no taller than
//!   a limit and no taller than the room on the side it opens on, so that content that scrolls
//!   (a [`scroll`](crate::layout::scroll)) scrolls instead of running off the window;
//! - [`close_on_target_hidden`](Overlay::close_on_target_hidden): closed when the page under its
//!   target scrolls or the target is no longer in view;
//! - [`close_on_window_inactive`](Overlay::close_on_window_inactive): closed when the window loses
//!   the focus, is resized or is disturbed (on for any overlay with a dismiss message that is not
//!   modal).
//!
//! A wheel turn over an overlay, and a key from inside one, stop at the overlay's root: what the
//! overlay does not take does not reach the page beneath it. Clicks and presses still bubble to
//! the parent, so a widget's own popup works.
//!
//! The app owns whether an overlay exists: it is in the view while it is open, and gone from it
//! when it is not.

use crate::geometry::{Point, Rect, Size};
use crate::id::WidgetId;
use crate::layout::Dim;
use lintel_i18n::Direction;

/// Which side of its target an overlay opens on. `Start` and `End` follow the reading direction.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Side {
	/// Under the target.
	Below,
	/// Over the target.
	Above,
	/// Before the target: the left in a left-to-right locale.
	Start,
	/// After the target: the right in a left-to-right locale.
	End,
}

/// Where an overlay sits along the target's edge, or in the window.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Place {
	/// At the start of the reading direction (top, for the vertical axis).
	#[default]
	Start,
	/// In the middle.
	Center,
	/// At the end of the reading direction (bottom, for the vertical axis).
	End,
}

/// What places an overlay.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Anchor {
	/// The whole window: a scrim, or a layer that arranges its own children.
	Fill,
	/// Inside the window, at an alignment on each axis (toasts: end and end).
	Window {
		/// Along the width.
		horizontal: Place,
		/// Along the height.
		vertical: Place,
	},
	/// Opening from a point, such as a context menu at the pointer: its corner is at the point
	/// (the top start corner, or the top end corner in a right-to-left locale), flipping to the
	/// other side of the point when it would run out of the window.
	Point(Point),
	/// Beside a rectangle in window coordinates.
	Rect {
		/// The rectangle.
		rect: Rect,
		/// Which side of it.
		side: Side,
		/// Along that side.
		align: Place,
	},
	/// Beside the box of the element the overlay belongs to (a dropdown's list).
	Parent {
		/// Which side of it.
		side: Side,
		/// Along that side.
		align: Place,
	},
	/// Beside another widget's box, which must be earlier in the tree than the overlay.
	Widget {
		/// The widget.
		id: WidgetId,
		/// Which side of it.
		side: Side,
		/// Along that side.
		align: Place,
	},
}

/// An overlay's settings. Build one and give it to
/// [`Element::overlay`](crate::element::Element::overlay).
pub struct Overlay<Msg> {
	pub(crate) anchor: Anchor,
	pub(crate) gap: f64,
	pub(crate) modal: bool,
	pub(crate) take_focus: bool,
	pub(crate) opener_toggles: bool,
	pub(crate) dismiss: Option<Box<dyn Fn() -> Msg>>,
	pub(crate) match_target_width: bool,
	pub(crate) max_height: Dim,
	pub(crate) fit_to_room: bool,
	pub(crate) close_on_target_hidden: bool,
	pub(crate) close_on_window_inactive: Option<bool>,
}

impl<Msg> Overlay<Msg> {
	/// An overlay placed by `anchor`, with no gap, not modal, not taking the focus and with no
	/// dismiss message.
	pub fn new(anchor: Anchor) -> Overlay<Msg> {
		Overlay {
			anchor,
			gap: 0.0,
			modal: false,
			take_focus: false,
			opener_toggles: false,
			dismiss: None,
			match_target_width: false,
			max_height: Dim::Auto,
			fit_to_room: false,
			close_on_target_hidden: false,
			close_on_window_inactive: None,
		}
	}

	/// The space between the overlay and its target, in logical pixels.
	pub fn gap(mut self, gap: f64) -> Self {
		self.gap = gap;
		self
	}

	/// Blocks what is beneath: presses outside it do not reach the content, the content does not
	/// hover, and Tab stays inside the overlay.
	pub fn modal(mut self, modal: bool) -> Self {
		self.modal = modal;
		self
	}

	/// Moves the keyboard focus into the overlay when it appears (to its first focusable widget)
	/// and gives it back to what had it when it goes.
	pub fn take_focus(mut self, take: bool) -> Self {
		self.take_focus = take;
		self
	}

	/// A press on the element the overlay belongs to is not an outside press: that element
	/// handles it itself (a dropdown's button closes its own list), so it does not close the
	/// overlay a moment before it toggles it open again.
	pub fn opener_toggles(mut self, toggles: bool) -> Self {
		self.opener_toggles = toggles;
		self
	}

	/// The message to send when the user asks to close the overlay: a press outside it, or Escape
	/// that nothing inside it took. Without one, neither does anything.
	pub fn dismiss(mut self, message: impl Fn() -> Msg + 'static) -> Self {
		self.dismiss = Some(Box::new(message));
		self
	}

	/// Makes the overlay at least as wide as the element it is anchored to (`Parent` and `Widget`
	/// anchors), so a list is never narrower than its field. An element's own minimum width wins.
	pub fn match_target_width(mut self, matches: bool) -> Self {
		self.match_target_width = matches;
		self
	}

	/// The tallest the overlay may be: logical pixels, or a share of the window's height. Content
	/// that scrolls then scrolls. An element's own maximum height wins.
	pub fn max_height(mut self, height: Dim) -> Self {
		self.max_height = height;
		self
	}

	/// Keeps the overlay no taller than the room on the side it opens on, or the larger room above
	/// and below its target, so a long list scrolls instead of running off the window. Content that
	/// does not scroll is squeezed, so ask for this only for an overlay whose content scrolls.
	pub fn fit_to_room(mut self, fit: bool) -> Self {
		self.fit_to_room = fit;
		self
	}

	/// Asks to be closed (with the [`dismiss`](Overlay::dismiss) message) when the page scrolls
	/// under the target, or when the target is no longer in view (`Parent` and `Widget` anchors).
	pub fn close_on_target_hidden(mut self, close: bool) -> Self {
		self.close_on_target_hidden = close;
		self
	}

	/// Whether the overlay asks to be closed when the window loses the focus, is resized or is
	/// disturbed. By default it does when it has a dismiss message and is not modal.
	pub fn close_on_window_inactive(mut self, close: bool) -> Self {
		self.close_on_window_inactive = Some(close);
		self
	}

	/// Whether a window that goes inactive, or is resized, asks this overlay to close.
	pub(crate) fn closes_when_window_inactive(&self) -> bool {
		self.dismiss.is_some() && self.close_on_window_inactive.unwrap_or(!self.modal)
	}
}

/// The height an overlay may take at most, in logical pixels, given the room around it. A
/// rectangle or widget target on the `Below` or `Above` side gives the larger of the room above
/// and below it, and a point does the same around the point; any other anchor gets the window's
/// height (a side-by-side overlay is limited by the window's height, not by its target's).
pub(crate) fn room_height(anchor: &Anchor, gap: f64, window: Rect, target: Option<Rect>) -> f64 {
	let around = |top: f64, bottom: f64| {
		let below = window.y1 - bottom - gap;
		let above = top - gap - window.y0;
		below.max(above).max(0.0)
	};
	match *anchor {
		Anchor::Rect {
			rect,
			side: Side::Below | Side::Above,
			..
		} => around(rect.y0, rect.y1),
		Anchor::Parent {
			side: Side::Below | Side::Above,
			..
		}
		| Anchor::Widget {
			side: Side::Below | Side::Above,
			..
		} => {
			let target = target.unwrap_or(window);
			around(target.y0, target.y1)
		}
		Anchor::Point(point) => around(point.y, point.y),
		_ => window.height(),
	}
}

/// Where an overlay of `size` goes: beside `target` (its box, when the anchor has one), flipped if
/// it does not fit and clamped inside `window`.
pub(crate) fn place(
	anchor: &Anchor,
	gap: f64,
	size: Size,
	window: Rect,
	target: Option<Rect>,
	direction: Direction,
) -> Rect {
	let rtl = direction == Direction::RightToLeft;
	let rect = match *anchor {
		Anchor::Fill => window,
		Anchor::Window {
			horizontal,
			vertical,
		} => {
			let x = along(window.x0, window.x1, size.width, horizontal, rtl);
			let y = along(window.y0, window.y1, size.height, vertical, false);
			Rect::from_origin_size(Point::new(x, y), size)
		}
		Anchor::Point(point) => beside(
			Rect::new(point.x, point.y, point.x, point.y),
			Side::Below,
			Place::Start,
			0.0,
			size,
			window,
			rtl,
		),
		Anchor::Rect { rect, side, align } => beside(rect, side, align, gap, size, window, rtl),
		Anchor::Parent { side, align } | Anchor::Widget { side, align, .. } => {
			let target = target.unwrap_or(window);
			beside(target, side, align, gap, size, window, rtl)
		}
	};
	clamp_inside(rect, window)
}

/// The start of a span of `length` along `[from, to]` at `place`.
fn along(from: f64, to: f64, length: f64, place: Place, rtl: bool) -> f64 {
	let place = match (place, rtl) {
		(Place::Start, true) => Place::End,
		(Place::End, true) => Place::Start,
		(other, _) => other,
	};
	match place {
		Place::Start => from,
		Place::Center => from + (to - from - length) / 2.0,
		Place::End => to - length,
	}
}

fn beside(
	target: Rect,
	side: Side,
	align: Place,
	gap: f64,
	size: Size,
	window: Rect,
	rtl: bool,
) -> Rect {
	// The side in screen terms: start and end follow the reading direction.
	let left = |side: Side| match (side, rtl) {
		(Side::Start, false) | (Side::End, true) => Some(true),
		(Side::End, false) | (Side::Start, true) => Some(false),
		_ => None,
	};
	let flip = |side: Side| match side {
		Side::Below => Side::Above,
		Side::Above => Side::Below,
		Side::Start => Side::End,
		Side::End => Side::Start,
	};
	let room = |side: Side| match (side, left(side)) {
		(Side::Below, _) => window.y1 - target.y1 - gap,
		(Side::Above, _) => target.y0 - gap - window.y0,
		(_, Some(true)) => target.x0 - gap - window.x0,
		_ => window.x1 - target.x1 - gap,
	};
	let need = |side: Side| match side {
		Side::Below | Side::Above => size.height,
		_ => size.width,
	};
	// Flip to the other side when this one is too small and the other is bigger.
	let side = if room(side) < need(side) && room(flip(side)) > room(side) {
		flip(side)
	} else {
		side
	};
	match side {
		Side::Below | Side::Above => {
			let y = if side == Side::Below {
				target.y1 + gap
			} else {
				target.y0 - gap - size.height
			};
			let x = along(target.x0, target.x1, size.width, align, rtl);
			Rect::from_origin_size(Point::new(x, y), size)
		}
		Side::Start | Side::End => {
			let x = if left(side) == Some(true) {
				target.x0 - gap - size.width
			} else {
				target.x1 + gap
			};
			let y = along(target.y0, target.y1, size.height, align, false);
			Rect::from_origin_size(Point::new(x, y), size)
		}
	}
}

/// `rect` moved so it lies inside `window`; one bigger than the window sits at its start.
fn clamp_inside(rect: Rect, window: Rect) -> Rect {
	let x0 = rect.x0.min(window.x1 - rect.width()).max(window.x0);
	let y0 = rect.y0.min(window.y1 - rect.height()).max(window.y0);
	Rect::from_origin_size(Point::new(x0, y0), Size::new(rect.width(), rect.height()))
}

#[cfg(test)]
mod tests {
	use super::*;

	const WINDOW: Rect = Rect::new(0.0, 0.0, 400.0, 300.0);
	const LTR: Direction = Direction::LeftToRight;

	fn size(width: f64, height: f64) -> Size {
		Size::new(width, height)
	}

	#[test]
	fn below_a_rectangle_at_its_start_edge() {
		let anchor = Anchor::Rect {
			rect: Rect::new(20.0, 20.0, 120.0, 40.0),
			side: Side::Below,
			align: Place::Start,
		};
		let placed = place(&anchor, 4.0, size(80.0, 60.0), WINDOW, None, LTR);
		assert_eq!(placed, Rect::new(20.0, 44.0, 100.0, 104.0));
	}

	#[test]
	fn it_flips_above_when_there_is_no_room_below() {
		let anchor = Anchor::Rect {
			rect: Rect::new(20.0, 260.0, 120.0, 280.0),
			side: Side::Below,
			align: Place::Start,
		};
		let placed = place(&anchor, 0.0, size(80.0, 100.0), WINDOW, None, LTR);
		assert_eq!(placed.y1, 260.0, "it sits over the target");
	}

	#[test]
	fn it_stays_where_it_was_asked_when_neither_side_has_room() {
		let anchor = Anchor::Rect {
			rect: Rect::new(20.0, 10.0, 120.0, 30.0),
			side: Side::Below,
			align: Place::Start,
		};
		let placed = place(&anchor, 0.0, size(80.0, 400.0), WINDOW, None, LTR);
		assert_eq!(placed.y0, 0.0, "clamped to the top of the window");
	}

	#[test]
	fn it_is_pulled_back_inside_the_window_sideways() {
		let anchor = Anchor::Rect {
			rect: Rect::new(350.0, 20.0, 390.0, 40.0),
			side: Side::Below,
			align: Place::Start,
		};
		let placed = place(&anchor, 0.0, size(120.0, 50.0), WINDOW, None, LTR);
		assert_eq!(placed.x1, 400.0);
		assert_eq!(placed.width(), 120.0);
	}

	#[test]
	fn start_and_end_follow_the_reading_direction() {
		let anchor = Anchor::Rect {
			rect: Rect::new(150.0, 100.0, 250.0, 120.0),
			side: Side::End,
			align: Place::Start,
		};
		let ltr = place(&anchor, 0.0, size(60.0, 40.0), WINDOW, None, LTR);
		assert_eq!(ltr.x0, 250.0);
		let rtl = place(
			&anchor,
			0.0,
			size(60.0, 40.0),
			WINDOW,
			None,
			Direction::RightToLeft,
		);
		assert_eq!(rtl.x1, 150.0, "the end side is the left");
	}

	#[test]
	fn a_point_opens_down_and_towards_the_reading_direction() {
		let anchor = Anchor::Point(Point::new(100.0, 50.0));
		let ltr = place(&anchor, 0.0, size(80.0, 60.0), WINDOW, None, LTR);
		assert_eq!((ltr.x0, ltr.y0), (100.0, 50.0));
		let rtl = place(
			&anchor,
			0.0,
			size(80.0, 60.0),
			WINDOW,
			None,
			Direction::RightToLeft,
		);
		assert_eq!((rtl.x1, rtl.y0), (100.0, 50.0));
		let low = place(
			&Anchor::Point(Point::new(100.0, 280.0)),
			0.0,
			size(80.0, 60.0),
			WINDOW,
			None,
			LTR,
		);
		assert_eq!(low.y1, 280.0, "it flips above a point near the bottom");
	}

	#[test]
	fn a_window_anchor_aligns_on_each_axis() {
		let anchor = Anchor::Window {
			horizontal: Place::End,
			vertical: Place::End,
		};
		let ltr = place(&anchor, 0.0, size(100.0, 40.0), WINDOW, None, LTR);
		assert_eq!((ltr.x1, ltr.y1), (400.0, 300.0));
		let rtl = place(
			&anchor,
			0.0,
			size(100.0, 40.0),
			WINDOW,
			None,
			Direction::RightToLeft,
		);
		assert_eq!(
			(rtl.x0, rtl.y1),
			(0.0, 300.0),
			"the end is the left when mirrored"
		);
	}

	#[test]
	fn fill_is_the_window() {
		assert_eq!(
			place(&Anchor::Fill, 0.0, size(1.0, 1.0), WINDOW, None, LTR),
			WINDOW
		);
	}

	#[test]
	fn the_parent_is_the_target_when_it_is_given() {
		let anchor = Anchor::Parent {
			side: Side::Below,
			align: Place::Center,
		};
		let parent = Rect::new(100.0, 20.0, 200.0, 40.0);
		let placed = place(&anchor, 0.0, size(60.0, 30.0), WINDOW, Some(parent), LTR);
		assert_eq!(placed, Rect::new(120.0, 40.0, 180.0, 70.0));
	}

	#[test]
	fn the_room_is_the_larger_side_around_a_target() {
		let below = Anchor::Parent {
			side: Side::Below,
			align: Place::Start,
		};
		let high = Rect::new(20.0, 20.0, 120.0, 40.0);
		assert_eq!(room_height(&below, 4.0, WINDOW, Some(high)), 256.0);
		let low = Rect::new(20.0, 250.0, 120.0, 270.0);
		assert_eq!(room_height(&below, 0.0, WINDOW, Some(low)), 250.0);
		let at = Anchor::Point(Point::new(10.0, 100.0));
		assert_eq!(room_height(&at, 0.0, WINDOW, None), 200.0);
	}

	#[test]
	fn a_side_by_side_or_window_anchor_has_the_windows_height() {
		let beside = Anchor::Rect {
			rect: Rect::new(20.0, 20.0, 120.0, 40.0),
			side: Side::End,
			align: Place::Start,
		};
		assert_eq!(room_height(&beside, 0.0, WINDOW, None), 300.0);
		assert_eq!(room_height(&Anchor::Fill, 0.0, WINDOW, None), 300.0);
	}

	#[test]
	fn a_target_outside_the_window_leaves_no_negative_room() {
		let below = Anchor::Rect {
			rect: Rect::new(0.0, 500.0, 10.0, 520.0),
			side: Side::Below,
			align: Place::Start,
		};
		assert_eq!(room_height(&below, 0.0, WINDOW, None), 500.0);
		let far = Anchor::Rect {
			rect: Rect::new(0.0, -50.0, 10.0, 350.0),
			side: Side::Below,
			align: Place::Start,
		};
		assert_eq!(room_height(&far, 0.0, WINDOW, None), 0.0);
	}

	#[test]
	fn a_window_that_goes_inactive_closes_a_dismissable_overlay_that_is_not_modal() {
		let plain: Overlay<()> = Overlay::new(Anchor::Fill);
		assert!(!plain.closes_when_window_inactive(), "no dismiss message");
		let closable = Overlay::new(Anchor::Fill).dismiss(|| ());
		assert!(closable.closes_when_window_inactive());
		assert!(!closable.modal(true).closes_when_window_inactive());
		let kept = Overlay::new(Anchor::Fill)
			.dismiss(|| ())
			.close_on_window_inactive(false);
		assert!(!kept.closes_when_window_inactive());
		let forced = Overlay::new(Anchor::Fill)
			.modal(true)
			.dismiss(|| ())
			.close_on_window_inactive(true);
		assert!(forced.closes_when_window_inactive());
	}
}
