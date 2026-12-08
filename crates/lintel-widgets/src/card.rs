// The card: a padded surface with a hairline border.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The card: a padded surface with a hairline border.
//!
//! A card is a `stack` of its own surface (drawn first) and a `column` of its content on top, so
//! the content lays out and receives events as ordinary children. The surface is the Studio's:
//! the card colour, the 16 px card radius and the card border.
//!
//! A card in a row, or in a [`wrap_grid`](lintel_core::layout::wrap_grid), is as tall as the tallest
//! card beside it (the default cross-axis alignment, `Align::Stretch`; `Align::Start` on the row
//! turns that off). [`card_with_footer`] pins a footer, such as the action button, to the card's
//! bottom edge, so the footers line up across the row whatever the length of the text above.

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::geometry::Size;
use lintel_core::layout::{Padding, Space, column, stack};
use lintel_core::widget::{Access, AccessCx, Bounds, MeasureCx, PaintCx, Widget};
use lintel_scene::Shape;

use crate::control::HAIRLINE;

/// The surface drawn behind a card's content.
struct Surface;

impl<Msg: 'static> Widget<Msg> for Surface {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::ZERO
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let theme = cx.theme();
		let radius = f64::from(theme.radius.card);
		let (fill, border) = (theme.surface.card, theme.border.card);
		cx.fill(Shape::rounded(rect, radius), fill);
		cx.stroke(
			Shape::rounded(rect.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0), radius - 0.5),
			HAIRLINE,
			border,
		);
	}

	fn hit_testable(&self) -> bool {
		false
	}

	/// An unnamed group with the card's box, so the card has a place in the tree: a query can read
	/// its size and position, as it can any other widget's. Screen readers skip an unnamed group.
	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		Some(Access::new(Node::new(Role::Group)))
	}
}

/// A card holding `children` in a column, padded by `space-4` with `space-3` between them.
pub fn card<Msg: 'static>(children: impl IntoIterator<Item = Element<Msg>>) -> Element<Msg> {
	card_with(Space::S4, Space::S3, children)
}

/// A card with its own padding and gap.
pub fn card_with<Msg: 'static>(
	padding: Space,
	gap: Space,
	children: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
	stack([
		Element::new(Surface),
		column(children).padding(Padding::all(padding)).gap(gap),
	])
}

/// A card with a footer pinned to its bottom edge: `children` are the body, in a column that takes
/// the card's spare height, and `footer` sits under it. Padded by `space-4` with `space-3` between
/// the body and the footer.
///
/// The footer is as wide as the card. Put a button in a `row` to keep it its own width.
pub fn card_footer<Msg: 'static>(
	children: impl IntoIterator<Item = Element<Msg>>,
	footer: Element<Msg>,
) -> Element<Msg> {
	card_with_footer(Space::S4, Space::S3, children, footer)
}

/// A card with a footer, with its own padding and gap (see [`card_footer`]).
pub fn card_with_footer<Msg: 'static>(
	padding: Space,
	gap: Space,
	children: impl IntoIterator<Item = Element<Msg>>,
	footer: Element<Msg>,
) -> Element<Msg> {
	stack([
		Element::new(Surface),
		column([column(children).gap(gap).grow(1.0), footer])
			.padding(Padding::all(padding))
			.gap(gap),
	])
}
