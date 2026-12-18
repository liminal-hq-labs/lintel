// The collapsible section.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The collapsible section.
//!
//! [`section`] builds a heading row over a body that shows only while the section is open. The
//! app owns the open state and sends it back through `on_toggle`; the section keeps nothing.
//!
//! - **Heading:** 32 px at least. A 12 px chevron at the start (it points to the end while
//!   closed, down while open, and mirrors in a right to left locale), an optional
//!   [`leading`](Section::leading) element, then the title in the bright text colour with the
//!   [`summary`](Section::summary) under it while the section is closed. Long titles and
//!   summaries wrap.
//! - **Trailing element:** a switch or a reset button in the row, after the heading. It is a
//!   Tab stop of its own, and a click on it does not toggle.
//! - **Keys:** the heading is a Tab stop; Enter and Space toggle. A click anywhere else on the
//!   heading row toggles too.
//! - **Motion:** none. The body appears and goes at once, whatever the reduced-motion setting.
//! - **Accessibility:** the heading is a button named by the title that says whether it is
//!   expanded; the body is a group named by the title.

use std::rc::Rc;

use accesskit::{Action, Node, Role};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{BezPath, Size};
use lintel_core::layout::{Align, Dim, Padding, Space, column, row};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::Theme;

/// The least height of the heading row, in logical pixels.
const HEADING_HEIGHT: f32 = 32.0;

/// The chevron's box, in logical pixels.
const CHEVRON: f64 = 12.0;

type Toggle<Msg> = Rc<dyn Fn(bool) -> Msg>;

/// The heading: a button that holds the chevron, the leading element and the text.
struct Heading<Msg> {
	title: UiText,
	description: Option<UiText>,
	open: bool,
	on_toggle: Toggle<Msg>,
}

impl<Msg: 'static> Heading<Msg> {
	fn toggle(&self, cx: &mut EventCx<'_, Msg>) {
		cx.emit((self.on_toggle)(!self.open));
		cx.consume();
	}
}

impl<Msg: 'static> Widget<Msg> for Heading<Msg> {
	fn cursor(
		&self,
		_cx: &lintel_core::cursor::CursorCx<'_>,
		_pos: lintel_core::geometry::Point,
	) -> Option<lintel_core::cursor::CursorShape> {
		use lintel_core::cursor::CursorShape;
		Some(CursorShape::Pointer)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let interaction = cx.interaction();
		if interaction.hovered && !interaction.disabled {
			let wash = if interaction.pressed {
				cx.theme().surface.hover_strong
			} else {
				cx.theme().surface.hover
			};
			let radius = f64::from(cx.theme().radius.sm);
			let rect = cx.rect();
			cx.fill(Shape::rounded(rect, radius), wash);
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			// Taking the press is what earns the click.
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => cx.consume(),
			WidgetEvent::Click {
				button: PointerButton::Primary,
				..
			} => self.toggle(cx),
			WidgetEvent::Key(key)
				if key.pressed
					&& !key.repeat && !key.modifiers.ctrl
					&& !key.modifiers.alt
					&& matches!(key.key, Key::Space | Key::Enter) =>
			{
				self.toggle(cx);
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Button);
		node.set_label(self.title.resolve());
		node.set_expanded(self.open);
		if let Some(description) = &self.description {
			node.set_description(description.resolve());
		}
		node.add_action(Action::Click);
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.sm
	}
}

/// The chevron: 12 px, drawn at the start of the heading.
struct Chevron {
	open: bool,
}

impl<Msg: 'static> Widget<Msg> for Chevron {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(CHEVRON, CHEVRON)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let (x, y) = (
			rect.x0 + (rect.width() - CHEVRON) / 2.0,
			rect.y0 + (rect.height() - CHEVRON) / 2.0,
		);
		let (arm, depth) = (CHEVRON / 4.0, CHEVRON / 4.0);
		let mut path = BezPath::new();
		if self.open {
			path.move_to((x + CHEVRON / 2.0 - arm, y + CHEVRON / 2.0 - depth / 2.0));
			path.line_to((x + CHEVRON / 2.0, y + CHEVRON / 2.0 + depth / 2.0));
			path.line_to((x + CHEVRON / 2.0 + arm, y + CHEVRON / 2.0 - depth / 2.0));
		} else {
			// Pointing to the end of the reading direction.
			let (tail, tip) = if cx.is_rtl() {
				(
					x + CHEVRON / 2.0 + depth / 2.0,
					x + CHEVRON / 2.0 - depth / 2.0,
				)
			} else {
				(
					x + CHEVRON / 2.0 - depth / 2.0,
					x + CHEVRON / 2.0 + depth / 2.0,
				)
			};
			path.move_to((tail, y + CHEVRON / 2.0 - arm));
			path.line_to((tip, y + CHEVRON / 2.0));
			path.line_to((tail, y + CHEVRON / 2.0 + arm));
		}
		let colour = cx.theme().text.secondary;
		cx.stroke(path, 1.5, colour);
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// The title: bright text that wraps at the width layout gives it. It carries no node of its own:
/// the heading is named by it.
struct Title {
	text: UiText,
}

impl<Msg: 'static> Widget<Msg> for Title {
	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let style = cx.text_style("ui-base");
		if bounds.min_content {
			// Breaking at every opportunity leaves the longest unbreakable run as the width.
			return cx.measure_text(&self.text.resolve(), &style, Some(0.0));
		}
		cx.measure_text(&self.text.resolve(), &style, bounds.max_width)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let style = cx.text_style("ui-base");
		let colour = cx.theme().text.bright;
		cx.draw_text(
			&self.text.resolve(),
			&style,
			cx.rect(),
			colour,
			TextAlign::Start,
		);
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// The body: a group named by the section's title.
struct Body {
	title: UiText,
}

impl<Msg: 'static> Widget<Msg> for Body {
	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Group);
		node.set_label(self.title.resolve());
		Some(Access::new(node))
	}
}

/// A collapsible section; build it with [`section`] and turn it into an element.
pub struct Section<Msg> {
	title: UiText,
	open: bool,
	on_toggle: Toggle<Msg>,
	body: Element<Msg>,
	trailing: Option<Element<Msg>>,
	leading: Option<Element<Msg>>,
	summary: Option<UiText>,
	description: Option<UiText>,
}

/// A section titled `title`, showing `body` while `open`. `on_toggle` receives the open state the
/// person asked for.
pub fn section<Msg: 'static>(
	title: UiText,
	open: bool,
	on_toggle: impl Fn(bool) -> Msg + 'static,
	body: Element<Msg>,
) -> Section<Msg> {
	Section {
		title,
		open,
		on_toggle: Rc::new(on_toggle),
		body,
		trailing: None,
		leading: None,
		summary: None,
		description: None,
	}
}

impl<Msg: 'static> Section<Msg> {
	/// An element at the end of the heading row: a switch or a reset button. It is its own Tab
	/// stop after the heading, and a click on it does not toggle the section.
	pub fn trailing(mut self, element: Element<Msg>) -> Self {
		self.trailing = Some(element);
		self
	}

	/// An element after the chevron and before the title, such as a selection chip.
	pub fn leading(mut self, element: Element<Msg>) -> Self {
		self.leading = Some(element);
		self
	}

	/// One muted line under the title while the section is closed.
	pub fn summary(mut self, text: UiText) -> Self {
		self.summary = Some(text);
		self
	}

	/// What assistive technology reads after the title. Nothing is drawn.
	pub fn description(mut self, text: UiText) -> Self {
		self.description = Some(text);
		self
	}
}

impl<Msg: 'static> From<Section<Msg>> for Element<Msg> {
	fn from(section: Section<Msg>) -> Self {
		let Section {
			title,
			open,
			on_toggle,
			body,
			trailing,
			leading,
			summary,
			description,
		} = section;
		let mut text = vec![
			Element::new(Title {
				text: title.clone(),
			})
			.key("title"),
		];
		if let Some(summary) = summary.filter(|_| !open) {
			text.push(
				Element::from(
					Label::new(summary)
						.style("ui-sm")
						.tone(LabelTone::Muted)
						.wrap(true),
				)
				.key("summary"),
			);
		}
		let mut parts = vec![Element::new(Chevron { open }).key("chevron")];
		if let Some(leading) = leading {
			parts.push(leading.align_self(Align::Center).shrink(0.0).key("leading"));
		}
		parts.push(
			column(text)
				.grow(1.0)
				.min_width(Dim::Px(0.0))
				.align(Align::Stretch)
				.key("text"),
		);
		let heading = Element::new(Heading {
			title: title.clone(),
			description,
			open,
			on_toggle,
		})
		.children(parts)
		.align(Align::Center)
		.gap(Space::S2)
		.padding(Padding {
			start: Space::S1,
			end: Space::S2,
			top: Space::S1,
			bottom: Space::S1,
		})
		.min_height(Dim::Px(HEADING_HEIGHT))
		.min_width(Dim::Px(0.0))
		.grow(1.0)
		.key("heading");
		let mut heading_row = vec![heading];
		if let Some(trailing) = trailing {
			heading_row.push(
				trailing
					.align_self(Align::Center)
					.shrink(0.0)
					.key("trailing"),
			);
		}
		let mut parts = vec![row(heading_row).key("row")];
		if open {
			parts.push(
				Element::new(Body { title })
					.child(body.grow(1.0).min_width(Dim::Px(0.0)))
					.padding(Padding {
						start: Space::S6,
						end: Space::S2,
						top: Space::S1,
						bottom: Space::S3,
					})
					.key("body"),
			);
		}
		column(parts)
	}
}
