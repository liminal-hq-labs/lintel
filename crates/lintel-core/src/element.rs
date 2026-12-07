// The element tree a view builds.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The element tree a view builds.
//!
//! An [`Element`] is a widget, its layout style and its children. `view` builds one from the
//! model after every message; core flattens it into the retained tree and drops it.

use std::hash::Hash;

use crate::id::key_of;
use crate::layout::LayoutStyle;
use crate::overlay::Overlay;
use crate::region::Region;
use crate::widget::Widget;

/// One node of the tree a view returns.
pub struct Element<Msg> {
	pub(crate) widget: Box<dyn Widget<Msg>>,
	pub(crate) style: LayoutStyle,
	pub(crate) key: Option<u64>,
	pub(crate) disabled: bool,
	pub(crate) overlay: Option<Box<Overlay<Msg>>>,
	pub(crate) region: Option<Region>,
	pub(crate) children: Vec<Element<Msg>>,
}

impl<Msg: 'static> Element<Msg> {
	/// An element holding `widget`, with default layout and no children.
	pub fn new(widget: impl Widget<Msg>) -> Element<Msg> {
		Element {
			widget: Box::new(widget),
			style: LayoutStyle::default(),
			key: None,
			disabled: false,
			overlay: None,
			region: None,
			children: Vec::new(),
		}
	}

	/// Gives the element an identity that follows it among its siblings, so its state is not
	/// handed to a different widget when siblings are inserted, removed or reordered.
	pub fn key(mut self, key: impl Hash) -> Self {
		self.key = Some(key_of(key));
		self
	}

	/// Disables the element and everything inside it: it is skipped by Tab, receives no events
	/// and is reported as disabled.
	pub fn disabled(mut self, disabled: bool) -> Self {
		self.disabled = disabled;
		self
	}

	/// Floats the element above the window's content (see [`crate::overlay`]): it leaves its
	/// parent's layout, is placed by `overlay`'s anchor, painted after the whole tree and hit first,
	/// and stays the parent's child for identity, events and the accessibility tree.
	pub fn overlay(mut self, overlay: Overlay<Msg>) -> Self {
		self.overlay = Some(Box::new(overlay));
		self
	}

	/// Makes the element a focus region: a landmark that F6 and Shift+F6 move the focus to and from,
	/// and that [`Command::FocusRegion`](crate::task::Command::FocusRegion) can name (see
	/// [`crate::region`]).
	pub fn region(mut self, region: Region) -> Self {
		self.region = Some(region);
		self
	}

	/// Adds a child.
	pub fn child(mut self, child: Element<Msg>) -> Self {
		self.children.push(child);
		self
	}

	/// Adds children.
	pub fn children(mut self, children: impl IntoIterator<Item = Element<Msg>>) -> Self {
		self.children.extend(children);
		self
	}

	/// How many elements this one holds, itself included.
	pub fn count(&self) -> usize {
		1 + self.children.iter().map(Element::count).sum::<usize>()
	}
}
