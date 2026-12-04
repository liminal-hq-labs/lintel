// Shared paint helpers for the form controls: the states every control draws the same way.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Shared paint helpers for the form controls: the states every control draws the same way.
//!
//! A control's look is a function of its theme and its [`Interaction`]: rest, hover, pressed,
//! focused and disabled come from core, and `invalid` is the control's own flag. Nothing here
//! holds a colour or a size of its own; each comes from the theme's roles and scales.

use lintel_core::state::Interaction;
use lintel_core::widget::PaintCx;
use lintel_tokens::{Rgba, Theme};

/// The width of a hairline border, in logical pixels.
pub(crate) const HAIRLINE: f64 = 1.0;

/// How much of a control shows while it is disabled.
pub(crate) const DISABLED_OPACITY: f32 = 0.5;

/// Starts the layer a disabled control draws inside, so the whole control fades together.
/// Returns whether a layer was opened; pass it to [`end`].
pub(crate) fn begin(cx: &mut PaintCx<'_>) -> bool {
	let disabled = cx.interaction().disabled;
	if disabled {
		cx.push_layer(DISABLED_OPACITY);
	}
	disabled
}

/// Closes the layer [`begin`] opened.
pub(crate) fn end(cx: &mut PaintCx<'_>, opened: bool) {
	if opened {
		cx.pop_layer();
	}
}

/// A fill lightened when hovered and darkened while pressed over.
pub(crate) fn lift(base: Rgba, interaction: Interaction) -> Rgba {
	if interaction.pressed && interaction.hovered {
		base.mix(88.0, Rgba::rgb(0, 0, 0))
	} else if interaction.hovered {
		base.mix(88.0, Rgba::rgb(255, 255, 255))
	} else {
		base
	}
}

/// The border of an outlined control: error when invalid, accent while focused, strong when
/// hovered, default at rest.
pub(crate) fn outline(theme: &Theme, interaction: Interaction, invalid: bool) -> Rgba {
	if invalid {
		theme.status.error
	} else if interaction.focused {
		theme.chrome.accent
	} else if interaction.hovered && !interaction.disabled {
		theme.border.strong
	} else {
		theme.border.default
	}
}

/// The side of a checkbox, a radio button or a switch's thumb track: the large font size.
pub(crate) fn indicator(theme: &Theme) -> f64 {
	f64::from(theme.font_size.lg)
}

/// Paints a floating panel (a tooltip, a drop-down, the folded ribbon's panel): the panel shadow
/// as three growing faint rounded rectangles, the menu fill and a hairline border.
pub(crate) fn paint_float(cx: &mut PaintCx<'_>, rect: lintel_core::geometry::Rect, radius: f64) {
	use lintel_scene::Shape;
	let shadow = cx.theme().shadow.panel;
	for step in 1..=3_u32 {
		let grow = f64::from(step) * (f64::from(shadow.blur.max(6.0)) / 6.0);
		let shape = Shape::rounded(
			lintel_core::geometry::Rect::new(
				rect.x0 - grow + f64::from(shadow.offset_x),
				rect.y0 - grow + f64::from(shadow.offset_y),
				rect.x1 + grow + f64::from(shadow.offset_x),
				rect.y1 + grow + f64::from(shadow.offset_y),
			),
			radius + grow,
		);
		cx.fill(shape, shadow.colour.with_opacity(0.12 / step as f32));
	}
	let fill = cx.theme().chrome.bg_menu;
	cx.fill(Shape::rounded(rect, radius), fill);
	let border = cx.theme().border.default;
	cx.stroke(
		Shape::rounded(
			rect.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0),
			radius - HAIRLINE / 2.0,
		),
		HAIRLINE,
		border,
	);
}
