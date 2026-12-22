// The checkbox: on, off or mixed.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The checkbox: on, off or mixed.
//!
//! The app owns the value. A click, Space or an assistive technology's Click sends the value the
//! box would take next to `on_change`; a mixed box next becomes checked. The whole row, label
//! included, is the target.

use std::rc::Rc;

use accesskit::{Action, Node, Role, Toggled};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{BezPath, Rect, Size};
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::control::{self, HAIRLINE};

/// What a checkbox shows.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum CheckState {
	/// Off.
	#[default]
	Unchecked,
	/// On.
	Checked,
	/// Some of what it stands for is on.
	Mixed,
}

impl From<bool> for CheckState {
	fn from(checked: bool) -> Self {
		if checked {
			CheckState::Checked
		} else {
			CheckState::Unchecked
		}
	}
}

impl CheckState {
	/// What a click turns this state into.
	pub fn toggled(self) -> bool {
		self != CheckState::Checked
	}
}

/// A checkbox with a label.
pub struct Checkbox<Msg> {
	label: UiText,
	state: CheckState,
	invalid: bool,
	mnemonic: Option<char>,
	on_change: Option<Rc<dyn Fn(bool) -> Msg>>,
}

impl<Msg: 'static> Checkbox<Msg> {
	/// A checkbox that shows `state`.
	pub fn new(label: UiText, state: impl Into<CheckState>) -> Checkbox<Msg> {
		Checkbox {
			label,
			state: state.into(),
			invalid: false,
			mnemonic: None,
			on_change: None,
		}
	}

	/// Marks the choice as not valid (a required box left off): the border is the error colour.
	pub fn invalid(mut self, invalid: bool) -> Checkbox<Msg> {
		self.invalid = invalid;
		self
	}

	/// The letter that, with Alt, toggles the box and moves the focus to it: underlined in the
	/// label while Alt is held.
	pub fn mnemonic(mut self, letter: char) -> Checkbox<Msg> {
		self.mnemonic = Some(letter);
		self
	}

	/// What the app receives when the box is toggled: the value it should now hold.
	pub fn on_change(mut self, message: impl Fn(bool) -> Msg + 'static) -> Checkbox<Msg> {
		self.on_change = Some(Rc::new(message));
		self
	}

	fn toggle(&self, cx: &mut EventCx<'_, Msg>) {
		if let Some(on_change) = &self.on_change {
			cx.emit(on_change(self.state.toggled()));
		}
		cx.consume();
	}
}

impl<Msg: 'static> From<Checkbox<Msg>> for Element<Msg> {
	fn from(checkbox: Checkbox<Msg>) -> Self {
		Element::new(checkbox)
	}
}

/// A tick or a dash, fitted to the box.
fn mark(state: CheckState, boxed: Rect) -> BezPath {
	let mut path = BezPath::new();
	let (x, y, side) = (boxed.x0, boxed.y0, boxed.width());
	match state {
		CheckState::Checked => {
			path.move_to((x + side * 0.26, y + side * 0.52));
			path.line_to((x + side * 0.43, y + side * 0.69));
			path.line_to((x + side * 0.75, y + side * 0.33));
		}
		CheckState::Mixed => {
			path.move_to((x + side * 0.27, y + side * 0.5));
			path.line_to((x + side * 0.73, y + side * 0.5));
		}
		CheckState::Unchecked => {}
	}
	path
}

/// The box's rectangle inside a row of `rect`, on the reading start side.
pub(crate) fn box_rect(rect: Rect, side: f64, rtl: bool) -> Rect {
	let y = rect.y0 + (rect.height() - side) / 2.0;
	if rtl {
		Rect::new(rect.x1 - side, y, rect.x1, y + side)
	} else {
		Rect::new(rect.x0, y, rect.x0 + side, y + side)
	}
}

/// The area a row's label takes beside its indicator.
pub(crate) fn label_rect(rect: Rect, side: f64, gap: f64, rtl: bool) -> Rect {
	if rtl {
		Rect::new(rect.x0, rect.y0, rect.x1 - side - gap, rect.y1)
	} else {
		Rect::new(rect.x0 + side + gap, rect.y0, rect.x1, rect.y1)
	}
}

/// The size of a row holding an indicator of `side` and a label.
pub(crate) fn row_size(cx: &MeasureCx<'_>, label: &UiText, side: f64, bounds: Bounds) -> Size {
	let gap = f64::from(cx.theme().spacing.s2);
	let style = cx.text_style("ui-base");
	let max = bounds
		.max_width
		.map(|width| (width - (side + gap) as f32).max(0.0));
	let text = cx.measure_text(&label.resolve(), &style, max);
	Size::new(side + gap + text.width, text.height.max(side))
}

impl<Msg: 'static> Widget<Msg> for Checkbox<Msg> {
	fn cursor(
		&self,
		_cx: &lintel_core::cursor::CursorCx<'_>,
		_pos: lintel_core::geometry::Point,
	) -> Option<lintel_core::cursor::CursorShape> {
		use lintel_core::cursor::CursorShape;
		Some(CursorShape::Pointer)
	}

	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		row_size(cx, &self.label, control::indicator(cx.theme()), bounds)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let opened = control::begin(cx);
		let interaction = cx.interaction();
		let rtl = cx.is_rtl();
		let side = control::indicator(cx.theme());
		let boxed = box_rect(cx.rect(), side, rtl);
		let radius = f64::from(cx.theme().radius.sm);
		let on = self.state != CheckState::Unchecked;
		if on {
			let fill = control::lift(cx.theme().chrome.accent, interaction);
			cx.fill(Shape::rounded(boxed, radius), fill);
			let contrast = cx.theme().chrome.accent_contrast;
			cx.stroke(mark(self.state, boxed), 2.0, contrast);
		} else {
			let fill = control::lift(cx.theme().chrome.field_bg, interaction);
			cx.fill(Shape::rounded(boxed, radius), fill);
		}
		if !on || self.invalid {
			let border = control::outline(
				cx.theme(),
				lintel_core::state::Interaction {
					focused: false,
					..interaction
				},
				self.invalid,
			);
			cx.stroke(
				Shape::rounded(
					boxed.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0),
					radius - HAIRLINE / 2.0,
				),
				HAIRLINE,
				border,
			);
		}
		let gap = f64::from(cx.theme().spacing.s2);
		let area = label_rect(cx.rect(), side, gap, rtl);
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
			} => self.toggle(cx),
			WidgetEvent::Key(key)
				if key.pressed
					&& !key.repeat && !key.modifiers.ctrl
					&& !key.modifiers.alt
					&& key.key == Key::Space =>
			{
				self.toggle(cx);
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::CheckBox);
		node.set_label(self.label.resolve());
		node.set_toggled(match self.state {
			CheckState::Unchecked => Toggled::False,
			CheckState::Checked => Toggled::True,
			CheckState::Mixed => Toggled::Mixed,
		});
		node.add_action(Action::Click);
		if let Some(letter) = self.mnemonic {
			node.set_access_key(control::access_key(letter));
		}
		if self.invalid {
			node.set_invalid(accesskit::Invalid::True);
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
		theme.radius.sm
	}
}
