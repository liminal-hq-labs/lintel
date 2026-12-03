// Focus order and the focus ring.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Focus order and the focus ring.
//!
//! Tab order is the order of the tree, which is reading order: it follows `Row` children from
//! the leading edge in either direction, even though a right-to-left `Row` is laid out mirrored.
//! Disabled widgets, and everything inside a disabled element, are skipped. Focus wraps.
//!
//! Focus is always visible after the keyboard moved it: a 2 px accent ring, 2 px outside the
//! widget. A click focuses without the ring.

use lintel_scene::{DisplayList, Shape};
use lintel_tokens::Theme;

use crate::geometry::Rect;
use crate::widget::brush;

/// The ring's stroke width in logical pixels.
pub const RING_WIDTH: f64 = 2.0;
/// The gap between the widget and the ring's inner edge, in logical pixels.
pub const RING_OFFSET: f64 = 2.0;

/// Paints the focus ring around `rect`, whose own corners have `radius`.
pub fn paint_ring(list: &mut DisplayList, rect: Rect, radius: f64, theme: &Theme) {
	// The stroke is centred on its path, so the path sits half a stroke past the offset.
	let grow = RING_OFFSET + RING_WIDTH / 2.0;
	let ring = Shape::rounded(rect.inflate(grow, grow), radius + grow);
	list.stroke(ring, RING_WIDTH, brush(theme.chrome.focus_ring));
}

/// The widget to focus when Tab (`forward`) or Shift+Tab is pressed with `current` focused,
/// among `order` (the focusable nodes in tree order). With nothing focused, forward gives the
/// first and backward the last. Returns `None` when nothing is focusable.
pub fn step(order: &[usize], current: Option<usize>, forward: bool) -> Option<usize> {
	if order.is_empty() {
		return None;
	}
	let position = current.and_then(|node| order.iter().position(|candidate| *candidate == node));
	Some(match (position, forward) {
		(Some(at), true) => order[(at + 1) % order.len()],
		(Some(at), false) => order[(at + order.len() - 1) % order.len()],
		(None, true) => order[0],
		(None, false) => order[order.len() - 1],
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn tab_moves_forward_and_wraps() {
		let order = [3, 5, 8];
		assert_eq!(step(&order, None, true), Some(3));
		assert_eq!(step(&order, Some(3), true), Some(5));
		assert_eq!(step(&order, Some(8), true), Some(3));
	}

	#[test]
	fn shift_tab_moves_back_and_wraps() {
		let order = [3, 5, 8];
		assert_eq!(step(&order, None, false), Some(8));
		assert_eq!(step(&order, Some(5), false), Some(3));
		assert_eq!(step(&order, Some(3), false), Some(8));
	}

	#[test]
	fn a_current_widget_that_left_the_order_starts_over() {
		let order = [3, 5];
		assert_eq!(step(&order, Some(4), true), Some(3));
		assert_eq!(step(&[], Some(4), true), None);
	}

	#[test]
	fn the_ring_is_two_pixels_two_outside() {
		let theme = Theme::load(lintel_tokens::ThemeId::Afterglow).expect("theme");
		let mut list = DisplayList::new();
		paint_ring(&mut list, Rect::new(10.0, 10.0, 50.0, 30.0), 6.0, &theme);
		assert_eq!(
			list.describe(),
			"stroke rrect (7,7 46x26) r=9 w=2 #ffaa40ff\n"
		);
	}
}
