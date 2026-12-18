// The two reference widgets, `Label` and `Button`, that core's tests and the widget packages copy.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The two reference widgets, `Label` and `Button`.
//!
//! They show the pattern every widget follows: take [`UiText`] only, read colours and metrics from
//! the theme's roles, measure through the context, paint through the context, send a message from
//! an event, and describe themselves to assistive technology. `lintel-widgets` builds the real
//! set the same way.

use accesskit::{Action, Node, Role};
use lintel_i18n::UiText;
use lintel_tokens::{Rgba, Theme};

use crate::element::Element;
use crate::event::{Key, PointerButton, WidgetEvent};
use crate::geometry::{Rect, Size};
use crate::widget::{Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget};

/// Which text colour a label uses.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum LabelTone {
	/// Primary text.
	#[default]
	Primary,
	/// Secondary text.
	Secondary,
	/// Muted text.
	Muted,
	/// The brightest text: headings.
	Bright,
	/// Error text: the theme's error status colour, which reads at 4.5:1 on every surface text sits on.
	Error,
}

/// Static text.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
	text: UiText,
	token: &'static str,
	tone: LabelTone,
	heading: Option<u32>,
	wrap: bool,
	align: TextAlign,
}

impl Label {
	/// A label in the base UI style.
	pub fn new(text: UiText) -> Label {
		Label {
			text,
			token: "ui-base",
			tone: LabelTone::Primary,
			heading: None,
			wrap: false,
			align: TextAlign::Start,
		}
	}

	/// A top-level heading in the app heading style.
	pub fn heading(text: UiText) -> Label {
		Label {
			text,
			token: "app-heading",
			tone: LabelTone::Bright,
			heading: Some(1),
			wrap: false,
			align: TextAlign::Start,
		}
	}

	/// The text style token to use (`ui-sm`, `app-subheading`, ...).
	pub fn style(mut self, token: &'static str) -> Label {
		self.token = token;
		self
	}

	/// The text colour.
	pub fn tone(mut self, tone: LabelTone) -> Label {
		self.tone = tone;
		self
	}

	/// Whether the label wraps at the width layout gives it. A wrapping label tells layout its
	/// least width is its longest unbreakable run, so in a column or a `minmax(0, 1fr)` cell it
	/// takes the container's width and grows downward instead of widening the window. Off by
	/// default: a label measures as one line unless something gives it a width.
	pub fn wrap(mut self, wrap: bool) -> Label {
		self.wrap = wrap;
		self
	}

	/// Where the text sits in the label's box: every line of a wrapped paragraph is placed, not only
	/// the block, so [`TextAlign::Center`] centres each line. Start by default.
	pub fn align(mut self, align: TextAlign) -> Label {
		self.align = align;
		self
	}

	fn colour(&self, theme: &Theme) -> Rgba {
		match self.tone {
			LabelTone::Primary => theme.text.primary,
			LabelTone::Secondary => theme.text.secondary,
			LabelTone::Muted => theme.text.muted,
			LabelTone::Bright => theme.text.bright,
			LabelTone::Error => theme.status.error,
		}
	}
}

impl<Msg: 'static> From<Label> for Element<Msg> {
	fn from(label: Label) -> Self {
		Element::new(label)
	}
}

impl<Msg: 'static> Widget<Msg> for Label {
	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let style = cx.text_style(self.token);
		if self.wrap && bounds.min_content {
			// Breaking at every opportunity leaves the longest unbreakable run as the width.
			return cx.measure_text(&self.text.resolve(), &style, Some(0.0));
		}
		cx.measure_text(&self.text.resolve(), &style, bounds.max_width)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let style = cx.text_style(self.token);
		let colour = self.colour(cx.theme());
		cx.draw_text(&self.text.resolve(), &style, cx.rect(), colour, self.align);
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		Some(Access::new(match self.heading {
			Some(level) => {
				let mut node = Node::new(Role::Heading);
				node.set_label(self.text.resolve());
				node.set_level(level as usize);
				node
			}
			None => {
				let mut node = Node::new(Role::Label);
				node.set_value(self.text.resolve());
				node
			}
		}))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// How a button looks.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ButtonKind {
	/// Accent fill: the one main action.
	Primary,
	/// An outline.
	#[default]
	Secondary,
	/// Danger fill: a destructive action.
	Danger,
}

/// A push button that sends one message when it is pressed, clicked, or activated with Space or
/// Enter.
#[derive(Clone, Debug, PartialEq)]
pub struct Button<Msg> {
	label: UiText,
	kind: ButtonKind,
	on_press: Option<Msg>,
}

impl<Msg: Clone> Button<Msg> {
	/// A secondary button.
	pub fn new(label: UiText) -> Button<Msg> {
		Button {
			label,
			kind: ButtonKind::Secondary,
			on_press: None,
		}
	}

	/// The button's look.
	pub fn kind(mut self, kind: ButtonKind) -> Button<Msg> {
		self.kind = kind;
		self
	}

	/// The message sent when the button is pressed.
	pub fn on_press(mut self, message: Msg) -> Button<Msg> {
		self.on_press = Some(message);
		self
	}
}

impl<Msg: Clone + 'static> From<Button<Msg>> for Element<Msg> {
	fn from(button: Button<Msg>) -> Self {
		Element::new(button)
	}
}

impl<Msg: Clone + 'static> Widget<Msg> for Button<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let style = cx.text_style("ui-base");
		let across = f64::from(theme.spacing.s4) * 2.0;
		let text_width = bounds
			.max_width
			.map(|width| (width - across as f32).max(0.0));
		let text = cx.measure_text(&self.label.resolve(), &style, text_width);
		Size::new(
			text.width + across,
			text.height + f64::from(theme.spacing.s2) * 2.0,
		)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let interaction = cx.interaction();
		let theme = cx.theme();
		let radius = f64::from(theme.radius.md);
		let (fill, text, outline) = if interaction.disabled {
			(Some(theme.chrome.control_bg), theme.text.muted, None)
		} else {
			let lift = |base: Rgba| {
				if interaction.pressed && interaction.hovered {
					base.mix(88.0, Rgba::rgb(0, 0, 0))
				} else if interaction.hovered {
					base.mix(88.0, Rgba::rgb(255, 255, 255))
				} else {
					base
				}
			};
			match self.kind {
				ButtonKind::Primary => (
					Some(lift(theme.chrome.accent)),
					theme.chrome.accent_contrast,
					None,
				),
				ButtonKind::Danger => (
					Some(lift(theme.chrome.danger)),
					theme.chrome.danger_fg,
					None,
				),
				ButtonKind::Secondary => (
					(interaction.hovered).then_some(theme.chrome.control_bg_hover),
					theme.text.primary,
					Some(theme.border.default),
				),
			}
		};
		let shape = lintel_scene::Shape::rounded(rect, radius);
		if let Some(fill) = fill {
			cx.fill(shape.clone(), fill);
		}
		if let Some(outline) = outline {
			cx.stroke(
				lintel_scene::Shape::rounded(rect.inset(-0.5), radius - 0.5),
				1.0,
				outline,
			);
		}
		let style = cx.text_style("ui-base");
		let inner: Rect = rect.inset(-f64::from(cx.theme().spacing.s4));
		let inner = Rect::new(inner.x0, rect.y0, inner.x1, rect.y1);
		cx.draw_text(
			&self.label.resolve(),
			&style,
			inner,
			text,
			TextAlign::Center,
		);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let press = match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => {
				// Taking the press is what earns the release and the click.
				cx.consume();
				false
			}
			WidgetEvent::Click {
				button: PointerButton::Primary,
				..
			} => true,
			WidgetEvent::Key(key)
				if key.pressed && !key.repeat && matches!(key.key, Key::Space | Key::Enter) =>
			{
				true
			}
			_ => false,
		};
		if press {
			if let Some(message) = &self.on_press {
				cx.emit(message.clone());
			}
			cx.consume();
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Button);
		node.set_label(self.label.resolve());
		node.add_action(Action::Click);
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.md
	}
}

#[cfg(test)]
mod tests {
	use lintel_tokens::{ThemeId, contrast};

	use super::*;

	#[test]
	fn the_error_tone_is_the_error_status_and_reads_on_the_panel_in_every_theme() {
		for id in ThemeId::ALL {
			let theme = Theme::load(id).expect("a shipped theme");
			let label =
				Label::new(lintel_i18n::t(lintel_i18n::msg::COMMON_OK)).tone(LabelTone::Error);
			let colour = label.colour(&theme);
			assert_eq!(colour, theme.status.error);
			let ratio = contrast(theme.flatten(colour), theme.flatten(theme.surface.panel));
			assert!(ratio >= 4.5, "{}: {ratio:.2}", id.as_str());
		}
	}
}
