// The badge: a short status tag.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The badge: a short status tag.
//!
//! A 15% tint of the status colour behind the text in the full colour, as the Studio draws its
//! status badges. It is read as a label.

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::geometry::Size;
use lintel_core::widget::{Access, AccessCx, Bounds, MeasureCx, PaintCx, TextAlign, Widget};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::{Rgba, Theme};

/// What a badge says about its subject.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum BadgeTone {
	/// No status: secondary text on a faint wash.
	#[default]
	Neutral,
	/// The accent.
	Accent,
	/// Done, or healthy.
	Success,
	/// Needs attention.
	Warning,
	/// Failed.
	Error,
	/// For information.
	Info,
}

/// How much of the tone's colour the wash behind the text takes.
const WASH: f32 = 0.15;

/// A short status tag.
#[derive(Clone, Debug, PartialEq)]
pub struct Badge {
	text: UiText,
	tone: BadgeTone,
}

impl Badge {
	/// A neutral badge.
	pub fn new(text: UiText) -> Badge {
		Badge {
			text,
			tone: BadgeTone::Neutral,
		}
	}

	/// The badge's tone.
	pub fn tone(mut self, tone: BadgeTone) -> Badge {
		self.tone = tone;
		self
	}

	fn colour(&self, theme: &Theme) -> Rgba {
		match self.tone {
			BadgeTone::Neutral => theme.text.secondary,
			BadgeTone::Accent => theme.chrome.accent,
			BadgeTone::Success => theme.status.success,
			BadgeTone::Warning => theme.status.warning,
			BadgeTone::Error => theme.status.error,
			BadgeTone::Info => theme.status.info,
		}
	}
}

impl<Msg: 'static> From<Badge> for Element<Msg> {
	fn from(badge: Badge) -> Self {
		Element::new(badge)
	}
}

impl<Msg: 'static> Widget<Msg> for Badge {
	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let style = cx.text_style("ui-xs");
		let across = f64::from(theme.spacing.s2) * 2.0;
		let text_width = bounds
			.max_width
			.map(|width| (width - across as f32).max(0.0));
		let text = cx.measure_text(&self.text.resolve(), &style, text_width);
		Size::new(
			text.width + across,
			text.height + f64::from(theme.spacing.s1),
		)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let colour = self.colour(cx.theme());
		let radius = f64::from(cx.theme().radius.pill).min(rect.height() / 2.0);
		cx.fill(Shape::rounded(rect, radius), colour.with_opacity(WASH));
		let style = cx.text_style("ui-xs");
		cx.draw_text(
			&self.text.resolve(),
			&style,
			rect,
			colour,
			TextAlign::Center,
		);
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Label);
		node.set_value(self.text.resolve());
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}
