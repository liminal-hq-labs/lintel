// Widget state kept across view rebuilds: focus, caret, scroll, open menus.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Widget state kept across view rebuilds: focus, caret, scroll, open menus.
//!
//! The view is rebuilt after every message and its widgets are thrown away, so anything a widget
//! must remember (a caret, a scroll offset, which menu is open) lives here, in a map from
//! [`WidgetId`] to a value of the widget's own type. State for a widget that is no longer in the
//! tree is dropped at the next rebuild.

use std::any::Any;

use crate::id::{IdMap, WidgetId};

struct Entry {
	value: Box<dyn Any>,
	seen: u64,
}

/// The state of every widget that has any, keyed by id.
#[derive(Default)]
pub struct StateMap {
	entries: IdMap<Entry>,
	generation: u64,
}

impl StateMap {
	/// An empty map.
	pub fn new() -> StateMap {
		StateMap::default()
	}

	/// The state of `id` when it holds a `T`.
	pub fn get<T: 'static>(&self, id: WidgetId) -> Option<&T> {
		self.entries.get(&id)?.value.downcast_ref::<T>()
	}

	/// The state of `id` as a `T`, created with `T::default()` the first time. State of another
	/// type under the same id (the widget at that path changed kind) is replaced.
	pub fn get_mut<T: Default + 'static>(&mut self, id: WidgetId) -> &mut T {
		let generation = self.generation;
		let entry = self.entries.entry(id).or_insert_with(|| Entry {
			value: Box::new(T::default()),
			seen: generation,
		});
		if !entry.value.is::<T>() {
			entry.value = Box::new(T::default());
		}
		entry
			.value
			.downcast_mut::<T>()
			.expect("the entry holds a T")
	}

	/// Sets the state of `id`.
	pub fn set<T: 'static>(&mut self, id: WidgetId, value: T) {
		self.entries.insert(
			id,
			Entry {
				value: Box::new(value),
				seen: self.generation,
			},
		);
	}

	/// Drops the state of `id`.
	pub fn remove(&mut self, id: WidgetId) {
		self.entries.remove(&id);
	}

	/// Whether `id` has any state.
	pub fn contains(&self, id: WidgetId) -> bool {
		self.entries.contains_key(&id)
	}

	/// How many widgets have state.
	pub fn len(&self) -> usize {
		self.entries.len()
	}

	/// Whether no widget has state.
	pub fn is_empty(&self) -> bool {
		self.entries.is_empty()
	}

	/// Starts a rebuild: every widget in the new tree must be [`touch`](StateMap::touch)ed.
	pub(crate) fn begin_rebuild(&mut self) {
		self.generation += 1;
	}

	/// Marks `id` as present in the new tree.
	pub(crate) fn touch(&mut self, id: WidgetId) {
		if let Some(entry) = self.entries.get_mut(&id) {
			entry.seen = self.generation;
		}
	}

	/// Ends a rebuild: state of widgets that did not return is dropped.
	pub(crate) fn finish_rebuild(&mut self) {
		let generation = self.generation;
		self.entries.retain(|_, entry| entry.seen == generation);
	}
}

/// How a widget is being interacted with, as core tracks it.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Interaction {
	/// The pointer is over the widget or one of its children.
	pub hovered: bool,
	/// A pointer button went down on the widget and has not been released.
	pub pressed: bool,
	/// The widget has the keyboard focus.
	pub focused: bool,
	/// Focus arrived by the keyboard, so the ring is shown. A click focuses without the ring.
	pub focus_visible: bool,
	/// The widget, or an ancestor, is disabled.
	pub disabled: bool,
}

/// What the window reports about itself.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct WindowState {
	/// The window has the keyboard focus. Unfocused chrome is muted.
	pub focused: bool,
	/// The window is maximised.
	pub maximised: bool,
	/// The shell can show popup surfaces, so a menu draws its panels as popups and not inside
	/// the window.
	pub popups: bool,
	/// The window can be resized and maximised. A fixed-size window has no maximise button.
	pub resizable: bool,
}

impl Default for WindowState {
	fn default() -> Self {
		WindowState {
			focused: true,
			maximised: false,
			popups: false,
			resizable: true,
		}
	}
}

/// Core's own record of focus, hover and the pressed widget.
#[derive(Clone, Debug, Default)]
pub struct UiState {
	/// The widget with the keyboard focus.
	pub focus: Option<WidgetId>,
	/// Whether the focus ring shows.
	pub focus_visible: bool,
	/// The deepest widget under the pointer.
	pub hover: Option<WidgetId>,
	/// The widget a pointer button went down on.
	pub pressed: Option<WidgetId>,
	/// The window's own state.
	pub window: WindowState,
	/// The modifier keys held, as the shell last reported them or a key press carried them, so a
	/// pointer click can be a Shift-click or a Ctrl-click.
	pub modifiers: crate::event::Modifiers,
}

/// The scroll offsets of a `Scroll` container, kept in the state map.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct ScrollState {
	/// How far the content is scrolled up, in logical pixels. Core clamps it to the content.
	pub offset: f32,
	/// How far the content is scrolled along the reading direction, in logical pixels: zero is
	/// the start edge in either direction, and a positive value reveals what lies toward the end
	/// (to the right in left to right, to the left in right to left). Core clamps it to the
	/// content, and only a container that scrolls sideways reads it.
	pub offset_x: f32,
	/// How far below the top of its thumb the pointer took hold of a scroll view's scrollbar,
	/// while the primary button is down on it. A widget has one kind of state, so this lives here
	/// beside the offset.
	pub thumb_grab: Option<f32>,
	/// The same for the sideways scrollbar: how far along the reading direction from the thumb's
	/// start the pointer took hold of it.
	pub thumb_grab_x: Option<f32>,
}

#[cfg(test)]
mod tests {
	use super::*;

	#[derive(Default, Debug, PartialEq)]
	struct Caret(usize);

	#[test]
	fn state_is_created_on_first_use_and_read_back() {
		let mut map = StateMap::new();
		let id = WidgetId::ROOT.child(0);
		assert!(map.get::<Caret>(id).is_none());
		map.get_mut::<Caret>(id).0 = 4;
		assert_eq!(map.get::<Caret>(id), Some(&Caret(4)));
	}

	#[test]
	fn state_of_another_type_is_replaced_not_misread() {
		let mut map = StateMap::new();
		let id = WidgetId::ROOT.child(0);
		map.get_mut::<Caret>(id).0 = 4;
		assert_eq!(map.get_mut::<ScrollState>(id).offset, 0.0);
		assert!(map.get::<Caret>(id).is_none());
	}

	#[test]
	fn a_rebuild_keeps_state_of_widgets_that_return_and_drops_the_rest() {
		let mut map = StateMap::new();
		let kept = WidgetId::ROOT.child(0);
		let gone = WidgetId::ROOT.child(1);
		map.get_mut::<Caret>(kept).0 = 1;
		map.get_mut::<Caret>(gone).0 = 2;
		map.begin_rebuild();
		map.touch(kept);
		map.finish_rebuild();
		assert_eq!(map.get::<Caret>(kept), Some(&Caret(1)));
		assert!(!map.contains(gone));
	}
}
