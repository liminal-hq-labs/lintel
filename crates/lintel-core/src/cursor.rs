// Cursor shapes a widget can ask for, and what it may read while choosing one.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Cursor shapes a widget can ask for, and what it may read while choosing one.
//!
//! A widget answers [`Widget::cursor`](crate::widget::Widget::cursor) with the shape it wants for
//! the pointer's position. Core asks the widget holding a pressed pointer first, otherwise the
//! innermost widget under the pointer and then its ancestors; the first answer wins, and the
//! default arrow is the fallback. The shell applies the result to the window.

use lintel_i18n::Direction;
use lintel_tokens::Theme;

use crate::appearance::Appearance;
use crate::event::Modifiers;
use crate::geometry::Rect;
use crate::id::WidgetId;
use crate::state::{Interaction, StateMap};

/// The pointer shape a widget asks for.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum CursorShape {
	/// The platform's arrow.
	#[default]
	Default,
	/// A pointing hand, over something that acts when clicked.
	Pointer,
	/// An I-beam, over text that can be selected or edited.
	Text,
	/// A cross hair, for drawing a rectangle.
	Crosshair,
	/// Four arrows, for moving something.
	Move,
	/// An open hand, over something that can be dragged.
	Grab,
	/// A closed hand, while dragging it.
	Grabbing,
	/// A slashed circle, over something that cannot take the action.
	NotAllowed,
	/// A horizontal double arrow.
	ResizeEw,
	/// A vertical double arrow.
	ResizeNs,
	/// A diagonal double arrow from top left to bottom right.
	ResizeNwse,
	/// A diagonal double arrow from top right to bottom left.
	ResizeNesw,
	/// A column divider that moves sideways.
	ResizeColumn,
	/// A row divider that moves up and down.
	ResizeRow,
}

/// What a widget can read while it chooses its cursor.
pub struct CursorCx<'a> {
	pub(crate) id: WidgetId,
	pub(crate) rect: Rect,
	pub(crate) interaction: Interaction,
	pub(crate) modifiers: Modifiers,
	pub(crate) direction: Direction,
	pub(crate) theme: &'a Theme,
	pub(crate) appearance: &'a Appearance,
	pub(crate) state: &'a StateMap,
}

impl CursorCx<'_> {
	/// This widget's id.
	pub fn id(&self) -> WidgetId {
		self.id
	}

	/// The widget's box in window coordinates.
	pub fn rect(&self) -> Rect {
		self.rect
	}

	/// How the pointer and keyboard are interacting with this widget.
	pub fn interaction(&self) -> Interaction {
		self.interaction
	}

	/// The modifier keys held now.
	pub fn modifiers(&self) -> Modifiers {
		self.modifiers
	}

	/// The reading direction.
	pub fn direction(&self) -> Direction {
		self.direction
	}

	/// The active theme.
	pub fn theme(&self) -> &Theme {
		self.theme
	}

	/// The system's appearance.
	pub fn appearance(&self) -> &Appearance {
		self.appearance
	}

	/// This widget's remembered state of type `T`, if it has any yet.
	pub fn state<T: 'static>(&self) -> Option<&T> {
		self.state.get::<T>(self.id)
	}
}
