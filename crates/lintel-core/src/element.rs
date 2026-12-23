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

/// What an element says about itself to the runtime, beyond its widget and layout.
#[derive(Clone, Debug, Default)]
pub(crate) struct Marks {
	/// The view this element starts the focus in, by its key (see [`Element::initial_focus`]).
	pub initial_focus: Option<u64>,
	/// This element and everything in it is visited last by Tab.
	pub tab_last: bool,
	/// The identifier assistive technology and UI tests find the element by.
	pub automation_id: Option<String>,
	/// The element is left out of a window that cannot be resized.
	pub needs_resizable: bool,
}

/// One node of the tree a view returns.
pub struct Element<Msg> {
	pub(crate) widget: Box<dyn Widget<Msg>>,
	pub(crate) style: LayoutStyle,
	pub(crate) key: Option<u64>,
	pub(crate) disabled: bool,
	pub(crate) overlay: Option<Box<Overlay<Msg>>>,
	pub(crate) region: Option<Region>,
	pub(crate) marks: Marks,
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
			marks: Marks::default(),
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

	/// Says where the focus starts in a view. `view` names the view (a page, a step): when it
	/// differs from the name the last tree carried, the focus moves to this element if Tab can
	/// reach it, else to the first element inside it that Tab can reach, else to the window's
	/// default button. A rebuild of the same view leaves the focus where it is. Only the first
	/// marked element of a tree counts.
	pub fn initial_focus(mut self, view: impl Hash) -> Self {
		self.marks.initial_focus = Some(key_of(view));
		self
	}

	/// Puts the element, and everything inside it, at the end of the Tab order, wherever it sits
	/// in the tree. The title bar does this for its window buttons, so Tab starts in the content.
	pub fn tab_last(mut self) -> Self {
		self.marks.tab_last = true;
		self
	}

	/// The stable identifier of this element, for assistive technology and UI tests: UI
	/// Automation's `AutomationId` on Windows and the accessible id over AT-SPI. It is never
	/// shown or read aloud. It only reaches the tree when the widget has an accessibility node.
	pub fn automation_id(mut self, id: impl Into<String>) -> Self {
		self.marks.automation_id = Some(id.into());
		self
	}

	/// Leaves the element, and everything inside it, out of the tree while the window is of a
	/// fixed size. The maximise button does this.
	pub fn needs_resizable(mut self) -> Self {
		self.marks.needs_resizable = true;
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
