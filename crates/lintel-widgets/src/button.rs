// The button: primary, secondary, danger and ghost.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The button: primary, secondary, danger and ghost.
//!
//! Core's reference `Button` has three looks and is the pattern widgets copy; this is the
//! toolkit's button, with the fourth. `ButtonKind` from core converts to [`ButtonVariant`], so
//! code written against the reference moves over with a `.into()`.
//!
//! A button sends its message when it is clicked, or when Space or Enter is pressed on it. Pressing
//! Space or Enter on a disabled button does nothing, because core does not deliver events to a
//! disabled element.

use accesskit::{Action, Node, Role};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Rect, Size};
use lintel_core::reference::ButtonKind;
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::{Rgba, Theme};

use crate::control::{self, HAIRLINE};

/// How a button looks.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
	/// Accent fill: the one main action.
	Primary,
	/// An outline: the usual action.
	#[default]
	Secondary,
	/// Danger fill: a destructive action.
	Danger,
	/// No fill and no outline until hovered: a quiet action.
	Ghost,
}

impl From<ButtonKind> for ButtonVariant {
	fn from(kind: ButtonKind) -> Self {
		match kind {
			ButtonKind::Primary => ButtonVariant::Primary,
			ButtonKind::Secondary => ButtonVariant::Secondary,
			ButtonKind::Danger => ButtonVariant::Danger,
		}
	}
}

/// A push button.
#[derive(Clone, Debug, PartialEq)]
pub struct Button<Msg> {
	label: UiText,
	variant: ButtonVariant,
	invalid: bool,
	on_press: Option<Msg>,
}

impl<Msg: Clone> Button<Msg> {
	/// A secondary button named and labelled `label`.
	pub fn new(label: UiText) -> Button<Msg> {
		Button {
			label,
			variant: ButtonVariant::Secondary,
			invalid: false,
			on_press: None,
		}
	}

	/// The button's look.
	pub fn variant(mut self, variant: ButtonVariant) -> Button<Msg> {
		self.variant = variant;
		self
	}

	/// Marks the action as not valid yet (a form that cannot be submitted): the outline turns to
	/// the error colour and the button is announced as invalid. It still presses.
	pub fn invalid(mut self, invalid: bool) -> Button<Msg> {
		self.invalid = invalid;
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

/// What a button paints: its fill, its text and its outline.
struct Look {
	fill: Option<Rgba>,
	text: Rgba,
	outline: Option<Rgba>,
}

impl<Msg> Button<Msg> {
	fn look(&self, theme: &Theme, hovered: bool, pressed: bool, disabled: bool) -> Look {
		let interaction = lintel_core::state::Interaction {
			hovered: hovered && !disabled,
			pressed: pressed && !disabled,
			..Default::default()
		};
		let mut look = match self.variant {
			ButtonVariant::Primary => Look {
				fill: Some(control::lift(theme.chrome.accent, interaction)),
				text: theme.chrome.accent_contrast,
				outline: None,
			},
			ButtonVariant::Danger => Look {
				fill: Some(control::lift(theme.chrome.danger, interaction)),
				text: theme.chrome.danger_fg,
				outline: None,
			},
			ButtonVariant::Secondary => Look {
				fill: if interaction.pressed {
					Some(theme.surface.hover_strong)
				} else {
					interaction.hovered.then_some(theme.chrome.control_bg_hover)
				},
				text: theme.text.primary,
				outline: Some(if interaction.hovered {
					theme.border.strong
				} else {
					theme.border.default
				}),
			},
			ButtonVariant::Ghost => Look {
				fill: if interaction.pressed {
					Some(theme.surface.hover_strong)
				} else {
					interaction.hovered.then_some(theme.surface.hover)
				},
				text: theme.text.secondary,
				outline: None,
			},
		};
		if self.invalid {
			look.outline = Some(theme.status.error);
		}
		look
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
		let opened = control::begin(cx);
		let rect = cx.rect();
		let interaction = cx.interaction();
		let look = self.look(
			cx.theme(),
			interaction.hovered,
			interaction.pressed,
			interaction.disabled,
		);
		let radius = f64::from(cx.theme().radius.md);
		if let Some(fill) = look.fill {
			cx.fill(Shape::rounded(rect, radius), fill);
		}
		if let Some(outline) = look.outline {
			cx.stroke(
				Shape::rounded(
					rect.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0),
					radius - HAIRLINE / 2.0,
				),
				HAIRLINE,
				outline,
			);
		}
		let style = cx.text_style("ui-base");
		let across = f64::from(cx.theme().spacing.s4);
		let inner = Rect::new(rect.x0 + across, rect.y0, rect.x1 - across, rect.y1);
		cx.draw_text(
			&self.label.resolve(),
			&style,
			inner,
			look.text,
			TextAlign::Center,
		);
		control::end(cx, opened);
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
				if key.pressed
					&& !key.repeat && !key.modifiers.ctrl
					&& !key.modifiers.alt
					&& matches!(key.key, Key::Space | Key::Enter) =>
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
		if self.invalid {
			node.set_invalid(accesskit::Invalid::True);
		}
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.md
	}
}
