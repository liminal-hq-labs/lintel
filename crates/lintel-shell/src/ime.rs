// Input method events.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Input method events.
//!
//! winit reports the input method (IBus, Fcitx, the compositor's text-input protocol) as
//! [`winit::event::Ime`]. [`translate`] turns it into core's [`ImeEvent`]. [`ImeState`] decides when
//! the window should ask the input method to be active and where its candidate window goes, from
//! what core says about the focused widget, so the shell calls winit only when something changed.

use lintel_core::event::ImeEvent;
use lintel_core::geometry::Rect;
use winit::event::Ime;

/// winit's input method event as core's.
pub fn translate(event: Ime) -> ImeEvent {
	match event {
		Ime::Enabled => ImeEvent::Enabled,
		Ime::Preedit(text, cursor) => ImeEvent::Preedit { text, cursor },
		Ime::Commit(text) => ImeEvent::Commit(text),
		Ime::Disabled => ImeEvent::Disabled,
	}
}

/// What the window must tell winit after a change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImeChange {
	/// `Some(allowed)` when `set_ime_allowed` must be called.
	pub allowed: Option<bool>,
	/// `Some(area)` when `set_ime_cursor_area` must be called, in logical window coordinates.
	pub area: Option<Rect>,
}

/// Remembers what winit was last told, so repeated frames call nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImeState {
	allowed: bool,
	area: Option<Rect>,
}

impl ImeState {
	/// The calls to make now that the focused widget's text area is `focused` (`None` when the
	/// focus is not on a widget that takes text). `margin` is the shadow margin, because core's
	/// coordinates start inside it.
	pub fn update(&mut self, focused: Option<Rect>, margin: f64) -> ImeChange {
		let allowed = focused.is_some();
		let allowed_change = (allowed != self.allowed).then_some(allowed);
		self.allowed = allowed;
		let area = focused.map(|rect| {
			Rect::new(
				rect.x0 + margin,
				rect.y0 + margin,
				rect.x1 + margin,
				rect.y1 + margin,
			)
		});
		let area_change = match area {
			Some(area) if self.area != Some(area) => Some(area),
			_ => None,
		};
		self.area = area;
		ImeChange {
			allowed: allowed_change,
			area: area_change,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn winit_events_map_one_to_one() {
		assert_eq!(translate(Ime::Enabled), ImeEvent::Enabled);
		assert_eq!(translate(Ime::Disabled), ImeEvent::Disabled);
		assert_eq!(
			translate(Ime::Commit("日本".into())),
			ImeEvent::Commit("日本".into())
		);
		assert_eq!(
			translate(Ime::Preedit("に".into(), Some((0, 3)))),
			ImeEvent::Preedit {
				text: "に".into(),
				cursor: Some((0, 3))
			}
		);
		assert_eq!(
			translate(Ime::Preedit(String::new(), None)),
			ImeEvent::Preedit {
				text: String::new(),
				cursor: None
			}
		);
	}

	#[test]
	fn the_input_method_follows_the_focused_text_widget() {
		let mut state = ImeState::default();
		let field = Rect::new(10.0, 20.0, 110.0, 44.0);
		let first = state.update(Some(field), 8.0);
		assert_eq!(first.allowed, Some(true));
		assert_eq!(first.area, Some(Rect::new(18.0, 28.0, 118.0, 52.0)));
		// The same frame again calls nothing.
		let again = state.update(Some(field), 8.0);
		assert_eq!(again.allowed, None);
		assert_eq!(again.area, None);
		// The field moves: only the area is sent.
		let moved = state.update(Some(Rect::new(10.0, 60.0, 110.0, 84.0)), 8.0);
		assert_eq!(moved.allowed, None);
		assert!(moved.area.is_some());
		// Focus leaves the field.
		let gone = state.update(None, 8.0);
		assert_eq!(gone.allowed, Some(false));
		assert_eq!(gone.area, None);
	}
}
