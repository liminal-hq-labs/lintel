// The filter field above a list, and the matching rule it filters by.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The filter field above a list, and the matching rule it filters by.
//!
//! The app owns the text and the data: the field sends each change to `on_change`, the app keeps
//! the rows [`matches`] accepts, and passes those to the [`List`](crate::list::List). So a filter
//! works the same over a list of ten rows and a virtual one of ten thousand, and the selection
//! (which names rows by id) survives rows hiding and returning.
//!
//! - **Matching:** case-insensitive, every word the person types must appear somewhere in the
//!   text, in any order, so "gpl 3" finds "GPL-3.0-only".
//! - **Keyboard:** Escape clears the field; Down moves on to the list below it.

use std::rc::Rc;

use lintel_core::element::Element;
use lintel_core::event::{Key, WidgetEvent};
use lintel_core::layout::Align;
use lintel_core::widget::{EventCx, FocusRequest, Widget};
use lintel_i18n::{msg, t};

use crate::text_field::TextField;

/// Whether `text` passes the filter `query`: every whitespace-separated word of the query is in
/// the text, ignoring case. An empty query passes everything.
pub fn matches(query: &str, text: &str) -> bool {
	let text = text.to_lowercase();
	query
		.to_lowercase()
		.split_whitespace()
		.all(|word| text.contains(word))
}

/// The positions of the items whose text passes `query`, in order. `text_of` gives an item's text.
pub fn filter_positions<T>(items: &[T], query: &str, text_of: impl Fn(&T) -> String) -> Vec<usize> {
	items
		.iter()
		.enumerate()
		.filter(|(_, item)| matches(query, &text_of(item)))
		.map(|(position, _)| position)
		.collect()
}

/// The shell around the text field that adds Escape and Down.
struct FilterShell<Msg> {
	value: String,
	on_change: Rc<dyn Fn(String) -> Msg>,
}

impl<Msg: 'static> Widget<Msg> for FilterShell<Msg> {
	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let WidgetEvent::Key(key) = event else {
			return;
		};
		if !key.pressed || key.modifiers.ctrl || key.modifiers.alt {
			return;
		}
		match key.key {
			Key::Escape if !self.value.is_empty() => {
				cx.emit((self.on_change)(String::new()));
				cx.consume();
			}
			Key::ArrowDown => {
				cx.request_focus(FocusRequest::Next);
				cx.consume();
			}
			_ => {}
		}
	}
}

/// A filter field showing `value`, which sends every change to `on_change`.
pub fn filter_field<Msg: Clone + 'static>(
	value: &str,
	on_change: impl Fn(String) -> Msg + 'static,
) -> Element<Msg> {
	let on_change: Rc<dyn Fn(String) -> Msg> = Rc::new(on_change);
	let field = TextField::new(t(msg::LISTS_FILTER), value)
		.placeholder(t(msg::LISTS_FILTER_PLACEHOLDER))
		.on_change({
			let on_change = Rc::clone(&on_change);
			move |text| on_change(text)
		});
	Element::new(FilterShell {
		value: value.to_string(),
		on_change,
	})
	.align(Align::Start)
	.child(Element::from(field).grow(1.0))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_empty_query_passes_everything() {
		assert!(matches("", "anything"));
		assert!(matches("   ", "anything"));
	}

	#[test]
	fn matching_ignores_case_and_wants_every_word() {
		assert!(matches("gpl", "GPL-3.0-only"));
		assert!(matches("3.0 GPL", "GPL-3.0-only"));
		assert!(!matches("gpl mit", "GPL-3.0-only"));
		assert!(matches("ÉCOLE", "école"));
	}

	#[test]
	fn positions_name_the_rows_that_pass() {
		let items = ["MIT", "Apache-2.0", "GPL-3.0-only", "BSD-3-Clause"];
		let found = filter_positions(&items, "3", |item| (*item).to_string());
		assert_eq!(found, vec![2, 3]);
	}
}
