// The heading: a title with a level.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The heading: a title with a level.
//!
//! Levels 1 to 4 take the design system's `app-title`, `app-heading`, `app-subheading` and
//! `app-card-title` text styles in the brightest text colour, and are announced as headings of
//! that level.

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::geometry::Size;
use lintel_core::widget::{Access, AccessCx, Bounds, MeasureCx, PaintCx, TextAlign, Widget};
use lintel_i18n::UiText;
use lintel_tokens::Rgba;

/// A heading of level 1 (the page title) to 4 (a card's title).
#[derive(Clone, Debug, PartialEq)]
pub struct Heading {
	text: UiText,
	level: u8,
	muted: bool,
}

impl Heading {
	/// A heading of `level`, clamped to 1 to 4.
	pub fn new(level: u8, text: UiText) -> Heading {
		Heading {
			text,
			level: level.clamp(1, 4),
			muted: false,
		}
	}

	/// A page title.
	pub fn title(text: UiText) -> Heading {
		Heading::new(1, text)
	}

	/// A section heading.
	pub fn section(text: UiText) -> Heading {
		Heading::new(2, text)
	}

	/// A subsection heading.
	pub fn subsection(text: UiText) -> Heading {
		Heading::new(3, text)
	}

	/// A card's title.
	pub fn card_title(text: UiText) -> Heading {
		Heading::new(4, text)
	}

	/// Draws the heading in secondary text, for a heading that should recede.
	pub fn muted(mut self, muted: bool) -> Heading {
		self.muted = muted;
		self
	}

	/// The heading's level.
	pub fn level(&self) -> u8 {
		self.level
	}

	fn token(&self) -> &'static str {
		match self.level {
			1 => "app-title",
			2 => "app-heading",
			3 => "app-subheading",
			_ => "app-card-title",
		}
	}
}

impl<Msg: 'static> From<Heading> for Element<Msg> {
	fn from(heading: Heading) -> Self {
		Element::new(heading)
	}
}

impl<Msg: 'static> Widget<Msg> for Heading {
	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let style = cx.text_style(self.token());
		cx.measure_text(&self.text.resolve(), &style, bounds.max_width)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let style = cx.text_style(self.token());
		let colour: Rgba = if self.muted {
			cx.theme().text.secondary
		} else {
			cx.theme().text.bright
		};
		cx.draw_text(
			&self.text.resolve(),
			&style,
			cx.rect(),
			colour,
			TextAlign::Start,
		);
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Heading);
		node.set_label(self.text.resolve());
		node.set_level(usize::from(self.level));
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn levels_are_clamped_and_pick_their_styles() {
		assert_eq!(Heading::new(0, UiText::data(String::new())).level(), 1);
		assert_eq!(Heading::new(9, UiText::data(String::new())).level(), 4);
		let styles: Vec<&str> = (1..=4)
			.map(|level| Heading::new(level, UiText::data(String::new())).token())
			.collect();
		assert_eq!(
			styles,
			[
				"app-title",
				"app-heading",
				"app-subheading",
				"app-card-title"
			]
		);
	}
}
