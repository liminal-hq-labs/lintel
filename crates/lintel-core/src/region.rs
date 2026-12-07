// Focus regions: the landmarks F6 moves between.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Focus regions: the landmarks F6 moves between.
//!
//! An app marks the big parts of its window (a sidebar, the content, a status bar) with
//! [`Element::region`](crate::element::Element::region). F6 moves the focus to the next region in
//! tree order and Shift+F6 to the previous one, wrapping, the way Windows and GNOME apps do. The
//! focus lands on the widget that had it when the region was last left, or else on the region's
//! first focusable widget; a region with nothing focusable is skipped. A modal overlay keeps F6
//! inside it, as it keeps Tab.
//!
//! Each region is also a landmark in the accessibility tree: the widget's own node gains the
//! region's label when it has none, and a widget that has no node gets a landmark node (a
//! [`Landmark::Region`] unless the app chose another kind) that holds its children. [`Command::FocusRegion`](crate::task::Command)
//! moves the focus to a region by name, for an app that wants a shortcut of its own (Ctrl+L to the
//! log, say).

use accesskit::Role;
use lintel_i18n::UiText;

/// What kind of landmark a region is, which is what a screen reader lists it as.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Landmark {
	/// A general region. The default.
	#[default]
	Region,
	/// Navigation: a sidebar or a list of pages.
	Navigation,
	/// The main content.
	Main,
	/// A header with the window's or page's title and tools.
	Banner,
	/// Information about the content, such as a status bar.
	ContentInfo,
	/// Related but secondary content, such as an inspector.
	Complementary,
	/// A search.
	Search,
}

impl Landmark {
	pub(crate) fn role(self) -> Role {
		match self {
			Landmark::Region => Role::Region,
			Landmark::Navigation => Role::Navigation,
			Landmark::Main => Role::Main,
			Landmark::Banner => Role::Banner,
			Landmark::ContentInfo => Role::ContentInfo,
			Landmark::Complementary => Role::Complementary,
			Landmark::Search => Role::Search,
		}
	}
}

/// A named part of the window that F6 visits.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
	pub(crate) name: String,
	pub(crate) label: UiText,
	pub(crate) landmark: Landmark,
}

impl Region {
	/// A region the app knows as `name` and a screen reader announces as `label`. The name is the
	/// app's and is never shown; keep it the same from one view to the next.
	pub fn new(name: impl Into<String>, label: UiText) -> Region {
		Region {
			name: name.into(),
			label,
			landmark: Landmark::Region,
		}
	}

	/// The kind of landmark a widget with no node of its own is given: [`Landmark::Navigation`] for a
	/// sidebar, [`Landmark::Main`] for the content, [`Landmark::ContentInfo`] for a status bar. A
	/// plain [`Landmark::Region`] by default.
	pub fn landmark(mut self, landmark: Landmark) -> Region {
		self.landmark = landmark;
		self
	}

	/// The app's name for the region.
	pub fn name(&self) -> &str {
		&self.name
	}
}

/// The next (or previous) region to visit, among `regions` in tree order, with `current` the
/// region the focus is in (if any). `None` when there is no region to go to. With the focus in no
/// region, forward goes to the first and backward to the last.
pub fn step(count: usize, current: Option<usize>, forward: bool) -> Option<usize> {
	if count == 0 {
		return None;
	}
	Some(match (current, forward) {
		(Some(at), true) => (at + 1) % count,
		(Some(at), false) => (at + count - 1) % count,
		(None, true) => 0,
		(None, false) => count - 1,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn f6_walks_forward_and_back_and_wraps() {
		assert_eq!(step(3, None, true), Some(0));
		assert_eq!(step(3, None, false), Some(2));
		assert_eq!(step(3, Some(2), true), Some(0));
		assert_eq!(step(3, Some(0), false), Some(2));
		assert_eq!(step(0, Some(0), true), None);
	}
}
