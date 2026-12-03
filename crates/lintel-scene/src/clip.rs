// Clip regions.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Clip regions.
//!
//! A clip is pushed with [`DisplayList::push_clip`](crate::DisplayList::push_clip) and popped
//! after the items it covers. [`ClipStack`] follows the nesting so core can ask what is visible
//! and so a list that pops too often is caught.

use crate::shape::Rect;

/// The rectangles of the clips currently pushed, to find what remains visible.
#[derive(Clone, Debug, Default)]
pub struct ClipStack {
	stack: Vec<Rect>,
}

impl ClipStack {
	/// Pushes a clip; the visible area is the intersection of every clip pushed.
	pub fn push(&mut self, rect: Rect) {
		let visible = self
			.visible()
			.map_or(rect, |current| current.intersect(rect));
		self.stack.push(visible);
	}

	/// Pops the last clip. Returns `false` when there was none.
	pub fn pop(&mut self) -> bool {
		self.stack.pop().is_some()
	}

	/// The intersection of every clip pushed, or `None` when nothing is clipped.
	pub fn visible(&self) -> Option<Rect> {
		self.stack.last().copied()
	}

	/// How many clips are pushed.
	pub fn depth(&self) -> usize {
		self.stack.len()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn clips_intersect_as_they_nest() {
		let mut clips = ClipStack::default();
		assert_eq!(clips.visible(), None);
		clips.push(Rect::new(0.0, 0.0, 100.0, 100.0));
		clips.push(Rect::new(50.0, 50.0, 150.0, 150.0));
		assert_eq!(clips.visible(), Some(Rect::new(50.0, 50.0, 100.0, 100.0)));
		assert!(clips.pop());
		assert_eq!(clips.visible(), Some(Rect::new(0.0, 0.0, 100.0, 100.0)));
		assert!(clips.pop());
		assert!(!clips.pop());
	}
}
