// The switch: an on and off control that acts at once.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The switch: an on and off control that acts at once.
//!
//! A 40 by 22 track with a thumb, as the settings shell draws it, and a label beside it. It is
//! operated like a checkbox (a click or Space) and announced as a switch.

use std::rc::Rc;

use accesskit::{Action, Node, Role, Toggled};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Rect, Size};
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::checkbox::label_rect;
use crate::control::{self, HAIRLINE};

/// The track's length: `space-10`.
fn track_width(theme: &Theme) -> f64 {
	f64::from(theme.spacing.s10)
}

/// The track's height: `space-5` and a hairline above and below.
fn track_height(theme: &Theme) -> f64 {
	f64::from(theme.spacing.s5) + 2.0 * HAIRLINE
}

/// A switch with a label.
pub struct Switch<Msg> {
	label: UiText,
	on: bool,
	mnemonic: Option<char>,
	on_change: Option<Rc<dyn Fn(bool) -> Msg>>,
}

impl<Msg: 'static> Switch<Msg> {
	/// A switch that is `on` or off.
	pub fn new(label: UiText, on: bool) -> Switch<Msg> {
		Switch {
			label,
			on,
			mnemonic: None,
			on_change: None,
		}
	}

	/// The letter that, with Alt, flips the switch and moves the focus to it: underlined in the
	/// label while Alt is held.
	pub fn mnemonic(mut self, letter: char) -> Switch<Msg> {
		self.mnemonic = Some(letter);
		self
	}

	/// What the app receives when the switch is flipped: the value it should now hold.
	pub fn on_change(mut self, message: impl Fn(bool) -> Msg + 'static) -> Switch<Msg> {
		self.on_change = Some(Rc::new(message));
		self
	}

	fn flip(&self, cx: &mut EventCx<'_, Msg>) {
		if let Some(on_change) = &self.on_change {
			cx.emit(on_change(!self.on));
		}
		cx.consume();
	}
}

impl<Msg: 'static> From<Switch<Msg>> for Element<Msg> {
	fn from(switch: Switch<Msg>) -> Self {
		Element::new(switch)
	}
}

impl<Msg: 'static> Widget<Msg> for Switch<Msg> {
	fn cursor(
		&self,
		_cx: &lintel_core::cursor::CursorCx<'_>,
		_pos: lintel_core::geometry::Point,
	) -> Option<lintel_core::cursor::CursorShape> {
		use lintel_core::cursor::CursorShape;
		Some(CursorShape::Pointer)
	}

	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let track = track_width(theme);
		let gap = f64::from(theme.spacing.s2);
		let style = cx.text_style("ui-base");
		let max = bounds
			.max_width
			.map(|width| (width - (track + gap) as f32).max(0.0));
		let text = cx.measure_text(&self.label.resolve(), &style, max);
		Size::new(
			track + gap + text.width,
			text.height.max(track_height(theme)),
		)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let opened = control::begin(cx);
		let interaction = cx.interaction();
		let rtl = cx.is_rtl();
		let theme = cx.theme();
		let (width, height) = (track_width(theme), track_height(theme));
		let row = cx.rect();
		let top = row.y0 + (row.height() - height) / 2.0;
		let left = if rtl { row.x1 - width } else { row.x0 };
		let track = Rect::new(left, top, left + width, top + height);
		let fill = if self.on {
			control::lift(theme.chrome.accent, interaction)
		} else {
			control::lift(theme.chrome.switch_off, interaction)
		};
		let thumb_colour = theme.chrome.switch_thumb;
		let gap = f64::from(theme.spacing.s2);
		let pad = 2.0 * HAIRLINE;
		let diameter = height - 2.0 * pad;
		// On is toward the end of the reading direction.
		let at_end = self.on != rtl;
		let thumb_x = if at_end {
			track.x1 - pad - diameter
		} else {
			track.x0 + pad
		};
		let thumb = Rect::new(
			thumb_x,
			track.y0 + pad,
			thumb_x + diameter,
			track.y0 + pad + diameter,
		);
		cx.fill(Shape::rounded(track, height / 2.0), fill);
		cx.fill(Shape::rounded(thumb, diameter / 2.0), thumb_colour);
		let area = label_rect(cx.rect(), width, gap, rtl);
		let style = cx.text_style("ui-base");
		let colour = cx.theme().text.primary;
		cx.draw_text(
			&self.label.resolve(),
			&style,
			area,
			colour,
			TextAlign::Start,
		);
		if let Some(letter) = self.mnemonic {
			cx.draw_mnemonic(
				&self.label.resolve(),
				&style,
				area,
				colour,
				TextAlign::Start,
				letter,
			);
		}
		control::end(cx, opened);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => cx.consume(),
			WidgetEvent::Click {
				button: PointerButton::Primary,
				..
			} => self.flip(cx),
			WidgetEvent::Key(key)
				if key.pressed
					&& !key.repeat && !key.modifiers.ctrl
					&& !key.modifiers.alt
					&& key.key == Key::Space =>
			{
				self.flip(cx);
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Switch);
		node.set_label(self.label.resolve());
		node.set_toggled(if self.on {
			Toggled::True
		} else {
			Toggled::False
		});
		node.add_action(Action::Click);
		if let Some(letter) = self.mnemonic {
			node.set_access_key(control::access_key(letter));
		}
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn mnemonic(&self) -> Option<char> {
		self.mnemonic
	}

	fn mnemonic_focuses(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.pill.min(track_height(theme) as f32 / 2.0)
	}
}
