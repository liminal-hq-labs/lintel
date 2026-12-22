// The radio group: one choice from a few, with arrow-key movement.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The radio group: one choice from a few, with arrow-key movement.
//!
//! A group is a widget holding a column (or row) of radio buttons. Tab reaches the group once, on
//! the selected radio (the first one when nothing is selected); the arrow keys move the choice and
//! the focus together and wrap at the ends, skipping disabled options. In a right-to-left locale
//! the left arrow moves forward. The app owns the choice: the group sends the index the choice
//! should take to `on_select`.

use std::rc::Rc;

use accesskit::{Action, Node, Role, Toggled};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Rect, Size};
use lintel_core::layout::{Dim, Space, column, row};
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, FocusRequest, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::checkbox::{box_rect, label_rect, row_size};
use crate::control::{self, HAIRLINE};

/// One choice in a group.
#[derive(Clone, Debug, PartialEq)]
pub struct RadioOption {
	label: UiText,
	disabled: bool,
	mnemonic: Option<char>,
	automation_id: Option<String>,
}

impl RadioOption {
	/// An option labelled `label`.
	pub fn new(label: UiText) -> RadioOption {
		RadioOption {
			label,
			disabled: false,
			mnemonic: None,
			automation_id: None,
		}
	}

	/// The letter that, with Alt, chooses the option and moves the focus to it: underlined in
	/// the label while Alt is held.
	pub fn mnemonic(mut self, letter: char) -> RadioOption {
		self.mnemonic = Some(letter);
		self
	}

	/// The option's stable identifier (see
	/// [`Element::automation_id`]).
	pub fn automation_id(mut self, id: impl Into<String>) -> RadioOption {
		self.automation_id = Some(id.into());
		self
	}

	/// Whether the option cannot be chosen.
	pub fn disabled(mut self, disabled: bool) -> RadioOption {
		self.disabled = disabled;
		self
	}
}

type OnSelect<Msg> = Rc<dyn Fn(usize) -> Msg>;

/// A group of radio buttons.
pub struct RadioGroup<Msg> {
	label: UiText,
	options: Vec<RadioOption>,
	selected: Option<usize>,
	horizontal: bool,
	invalid: bool,
	on_select: Option<OnSelect<Msg>>,
}

impl<Msg: 'static> RadioGroup<Msg> {
	/// A group named `label` (what the question is) holding `options`.
	pub fn new(label: UiText, options: impl IntoIterator<Item = RadioOption>) -> RadioGroup<Msg> {
		RadioGroup {
			label,
			options: options.into_iter().collect(),
			selected: None,
			horizontal: false,
			invalid: false,
			on_select: None,
		}
	}

	/// The chosen option, by index.
	pub fn selected(mut self, selected: Option<usize>) -> RadioGroup<Msg> {
		self.selected = selected;
		self
	}

	/// Lays the options out in a row instead of a column.
	pub fn horizontal(mut self, horizontal: bool) -> RadioGroup<Msg> {
		self.horizontal = horizontal;
		self
	}

	/// Marks the group as not valid (an answer is required): each unchosen circle's border is the
	/// error colour.
	pub fn invalid(mut self, invalid: bool) -> RadioGroup<Msg> {
		self.invalid = invalid;
		self
	}

	/// What the app receives when a choice is made: the option's index.
	pub fn on_select(mut self, message: impl Fn(usize) -> Msg + 'static) -> RadioGroup<Msg> {
		self.on_select = Some(Rc::new(message));
		self
	}
}

impl<Msg: 'static> From<RadioGroup<Msg>> for Element<Msg> {
	fn from(group: RadioGroup<Msg>) -> Self {
		let stop = group
			.selected
			.filter(|index| group.options.get(*index).is_some_and(|o| !o.disabled))
			.or_else(|| group.options.iter().position(|option| !option.disabled));
		let count = group.options.len();
		let radios: Vec<Element<Msg>> = group
			.options
			.iter()
			.enumerate()
			.map(|(index, option)| {
				let radio = Element::new(Radio {
					label: option.label.clone(),
					mnemonic: option.mnemonic,
					index,
					count,
					selected: group.selected == Some(index),
					tab_stop: stop == Some(index),
					invalid: group.invalid,
					on_select: group.on_select.clone(),
				})
				// A label wraps in a narrow window, so an option may be squeezed to what its row or column has.
				.min_width(Dim::Px(0.0))
				.disabled(option.disabled);
				match &option.automation_id {
					Some(id) => radio.automation_id(id.clone()),
					None => radio,
				}
			})
			.collect();
		let layout = if group.horizontal {
			row(radios).gap(Space::S4)
		} else {
			column(radios).gap(Space::S2)
		}
		.min_width(Dim::Px(0.0));
		let arrows = Arrows {
			label: group.label,
			selected: group.selected,
			enabled: group
				.options
				.iter()
				.map(|option| !option.disabled)
				.collect(),
			on_select: group.on_select,
		};
		Element::new(arrows).child(layout)
	}
}

/// The group itself: it names the group and turns arrow keys bubbling up from a radio into a
/// choice and a focus move.
struct Arrows<Msg> {
	label: UiText,
	selected: Option<usize>,
	enabled: Vec<bool>,
	on_select: Option<OnSelect<Msg>>,
}

impl<Msg> Arrows<Msg> {
	/// The option `step` enabled options away from `from`, wrapping.
	fn step(&self, from: usize, forward: bool) -> Option<usize> {
		let count = self.enabled.len();
		(1..count)
			.map(|distance| {
				if forward {
					(from + distance) % count
				} else {
					(from + count - distance) % count
				}
			})
			.find(|index| self.enabled[*index])
	}
}

impl<Msg: 'static> Widget<Msg> for Arrows<Msg> {
	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let WidgetEvent::Key(key) = event else {
			return;
		};
		if !key.pressed || key.modifiers.ctrl || key.modifiers.alt {
			return;
		}
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		let forward = match (&key.key, rtl) {
			(Key::ArrowDown, _) | (Key::ArrowRight, false) | (Key::ArrowLeft, true) => true,
			(Key::ArrowUp, _) | (Key::ArrowLeft, false) | (Key::ArrowRight, true) => false,
			_ => return,
		};
		let current = self
			.selected
			.or_else(|| self.enabled.iter().position(|enabled| *enabled));
		let Some(target) = current.and_then(|from| self.step(from, forward)) else {
			return;
		};
		if let Some(on_select) = &self.on_select {
			cx.emit(on_select(target));
		}
		if let Some(layout) = cx.children().first().copied() {
			cx.request_focus(FocusRequest::Widget(layout.child(target)));
		}
		cx.consume();
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::RadioGroup);
		node.set_label(self.label.resolve());
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// One radio button.
struct Radio<Msg> {
	label: UiText,
	mnemonic: Option<char>,
	index: usize,
	count: usize,
	selected: bool,
	tab_stop: bool,
	invalid: bool,
	on_select: Option<OnSelect<Msg>>,
}

impl<Msg> Radio<Msg> {
	fn choose(&self, cx: &mut EventCx<'_, Msg>) {
		if let Some(on_select) = &self.on_select {
			cx.emit(on_select(self.index));
		}
		// A click lands on a radio that is not a tab stop yet; it becomes one when the choice is
		// rebuilt, and the focus waits there.
		cx.request_focus(FocusRequest::Widget(cx.id()));
		cx.consume();
	}
}

impl<Msg: 'static> Widget<Msg> for Radio<Msg> {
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
		let circle = box_rect(cx.rect(), side, rtl);
		let radius = side / 2.0;
		if self.selected {
			let fill = control::lift(cx.theme().chrome.accent, interaction);
			cx.fill(Shape::rounded(circle, radius), fill);
			let dot = circle.inflate(-side * 0.3, -side * 0.3);
			let contrast = cx.theme().chrome.accent_contrast;
			cx.fill(Shape::rounded(dot, dot.width() / 2.0), contrast);
		} else {
			let fill = control::lift(cx.theme().chrome.field_bg, interaction);
			cx.fill(Shape::rounded(circle, radius), fill);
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
					circle.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0),
					radius - HAIRLINE / 2.0,
				),
				HAIRLINE,
				border,
			);
		}
		let gap = f64::from(cx.theme().spacing.s2);
		let area: Rect = label_rect(cx.rect(), side, gap, rtl);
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
			} => self.choose(cx),
			WidgetEvent::Key(key)
				if key.pressed
					&& !key.repeat && !key.modifiers.ctrl
					&& !key.modifiers.alt
					&& key.key == Key::Space =>
			{
				self.choose(cx);
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::RadioButton);
		node.set_label(self.label.resolve());
		node.set_toggled(if self.selected {
			Toggled::True
		} else {
			Toggled::False
		});
		node.set_position_in_set(self.index + 1);
		node.set_size_of_set(self.count);
		node.add_action(Action::Click);
		if let Some(letter) = self.mnemonic {
			node.set_access_key(control::access_key(letter));
		}
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		self.tab_stop
	}

	fn mnemonic(&self) -> Option<char> {
		self.mnemonic
	}

	fn mnemonic_focuses(&self) -> bool {
		true
	}

	fn focus_radius(&self, _theme: &Theme) -> f32 {
		control::indicator(_theme) as f32
	}
}
