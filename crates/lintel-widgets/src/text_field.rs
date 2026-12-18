// The text field: a single line of editable text.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The text field: a single line of editable text.
//!
//! The app owns the value; the field sends the whole new value to `on_change` after every edit,
//! and keeps only the caret, the selection, the scroll and any composition in core's state map.
//!
//! - **Editing:** typing, Backspace and Delete (with Ctrl by word), the arrow keys, Home and End
//!   (with Shift to select, Ctrl for words), Ctrl+A, and Enter, which sends `on_submit`.
//! - **Clipboard:** Ctrl+C and Ctrl+X put the selection on the clipboard through core's
//!   `Command::SetClipboard`; Ctrl+V asks for it with `Command::RequestClipboard` and inserts what
//!   arrives as a paste event. Newlines in pasted text become spaces.
//! - **Input methods:** the composing text shows in place with an underline, and committing
//!   replaces it.
//! - **Right to left:** the caret moves by what is on screen (the Left arrow goes left in a run of
//!   Arabic too), the text starts at the right edge, and the field scrolls from that edge.
//!
//! - **Notes:** `hint` (muted) and `error` (error tone, marks the field invalid) are drawn under
//!   the field and read as its description; `suffix` draws a unit inside the field's end.
//! - **Drafts:** with `draft(true)` the typed text lives in the widget while the field is focused
//!   and goes to `on_commit` on Enter or when the focus leaves; Escape and a new app value drop
//!   it. `spin` makes the node a spin button with a numeric value.
//!
//! Caret, selection and hit geometry come from `lintel-text`, shaped on the widget's own
//! thread-local system holding the bundled fonts, because core's `TextMeasure` answers sizes and
//! glyphs but not carets (UIK-114).

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use accesskit::{Action, Node, Role};
use lintel_core::appearance::Appearance;
use lintel_core::element::Element;
use lintel_core::event::{ImeEvent, Key, KeyEvent, PointerButton, WidgetEvent};
use lintel_core::focus::{RING_OFFSET, RING_WIDTH};
use lintel_core::geometry::{BezPath, Point, Rect, Size};
use lintel_core::task::Command;
use lintel_core::text_measure::{TextFamily, TextStyle};
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::{Direction, UiText};
use lintel_scene::Shape;
use lintel_text::{
	Affinity, Direction as TextDirection, Face, FontOptions, ShapedText, TextSystem,
};
use lintel_tokens::Theme;

use crate::control::{self, HAIRLINE};

thread_local! {
	static SYSTEM: TextSystem = TextSystem::new(FontOptions::bundled_only());
}

/// The base UI text style for the theme, as the field's text is set in it.
fn base_style(theme: &Theme, rtl: bool) -> TextStyle {
	match theme.type_style("ui-base") {
		Some(style) => TextStyle::from_token(style, rtl),
		None => TextStyle {
			family: TextFamily::Body,
			size: theme.font_size.base,
			weight: 400,
			line_height: theme.font_size.base * 1.45,
			rtl,
		},
	}
}

fn shape(text: &str, style: &TextStyle) -> Arc<ShapedText> {
	let face = match style.family {
		TextFamily::Body => Face::Body,
		TextFamily::Heading => Face::Heading,
		TextFamily::Mono => Face::Mono,
	};
	let mut shaped_style = lintel_text::TextStyle::new(face, style.size);
	shaped_style.line_height = (style.size > 0.0).then(|| style.line_height / style.size);
	shaped_style.direction = if style.rtl {
		TextDirection::Rtl
	} else {
		TextDirection::Ltr
	};
	SYSTEM.with(|system| system.shape(text, &shaped_style, None))
}

/// The text composing in an input method.
#[derive(Clone, Debug, PartialEq)]
struct Preedit {
	text: String,
	cursor: Option<(usize, usize)>,
}

/// What a field remembers between rebuilds.
#[derive(Clone, Default)]
struct FieldState {
	/// The caret, a byte offset into the value.
	caret: usize,
	/// The other end of the selection; equal to the caret when nothing is selected.
	anchor: usize,
	/// How far the text is scrolled toward its end, in logical pixels.
	scroll: f32,
	/// The composition in progress.
	preedit: Option<Preedit>,
	/// The text typed in a draft field, until it is committed, dropped or the app's value changes.
	draft: Option<String>,
	/// The app's value when the draft began: a different value now means the app has moved on.
	draft_base: String,
	/// The app's value when the field gained the focus.
	at_focus: String,
	/// The stepper under the pointer: `true` for the increase half.
	hover_step: Option<bool>,
	/// A stepper press is in progress, so moving the pointer does not select text.
	stepping: bool,
}

/// How wide the two stacked steppers of a number field are, in logical pixels.
const STEPPER_WIDTH: f64 = 16.0;

/// What a text field reports about a number: the value, its range and its step, for assistive
/// technology.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SpinValue {
	/// The number the field holds.
	pub value: f64,
	/// The least it can be, when it has a floor.
	pub min: Option<f64>,
	/// The most it can be, when it has a ceiling.
	pub max: Option<f64>,
	/// How far one step moves it.
	pub step: f64,
}

/// What the number field asks its text field to do with the keys, the wheel and the steppers.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) enum NumericKey {
	/// One step (or a big one) up or down.
	Step { up: bool, big: bool },
	/// Home: the minimum.
	Min,
	/// End: the maximum.
	Max,
	/// Enter or leaving the field: commit what is typed.
	Commit,
}

/// What the number field answers.
pub(crate) enum NumericReply<Msg> {
	/// Not handled: the text field treats the key as it would in any field.
	Ignore,
	/// Send this message and drop the draft.
	Send(Msg),
	/// Send nothing and drop the draft, so the text goes back to the app's value.
	Restore,
}

/// The number field's answer to a key and the text as it stands.
pub(crate) type NumericAct<Msg> = Rc<dyn Fn(NumericKey, &str) -> NumericReply<Msg>>;

/// The number field's hooks into the text field it wraps.
pub(crate) struct Numeric<Msg> {
	/// Decides what a key, a wheel notch, a stepper press or a commit means, given the typed text.
	pub(crate) act: NumericAct<Msg>,
	/// Whether the field draws its two steppers.
	pub(crate) steppers: bool,
	/// The accessible name of the increase stepper.
	pub(crate) increase: UiText,
	/// The accessible name of the decrease stepper.
	pub(crate) decrease: UiText,
}

/// The nearest character boundary at or before `index`, within `value`.
fn snap(value: &str, index: usize) -> usize {
	let mut index = index.min(value.len());
	while !value.is_char_boundary(index) {
		index -= 1;
	}
	index
}

/// Newlines and tabs become spaces and other control characters go.
fn sanitise(text: &str) -> String {
	text.chars()
		.filter_map(|character| match character {
			'\n' | '\r' | '\t' => Some(' '),
			other if other.is_control() => None,
			other => Some(other),
		})
		.collect()
}

fn is_word(character: char) -> bool {
	character.is_alphanumeric() || character == '_'
}

/// The start of the word before `index`, in logical order.
fn word_before(value: &str, index: usize) -> usize {
	let head = &value[..index];
	let mut at = head.len();
	let mut seen_word = false;
	for (offset, character) in head.char_indices().rev() {
		if is_word(character) {
			seen_word = true;
		} else if seen_word {
			break;
		}
		at = offset;
	}
	at
}

/// The end of the word after `index`, in logical order.
fn word_after(value: &str, index: usize) -> usize {
	let mut at = index;
	let mut seen_word = false;
	for (offset, character) in value[index..].char_indices() {
		if is_word(character) {
			seen_word = true;
		} else if seen_word {
			break;
		}
		at = index + offset + character.len_utf8();
	}
	at
}

/// A single-line text field.
pub struct TextField<Msg> {
	label: UiText,
	value: String,
	placeholder: Option<UiText>,
	description: Option<UiText>,
	invalid: bool,
	read_only: bool,
	on_change: Option<Rc<dyn Fn(String) -> Msg>>,
	on_submit: Option<Msg>,
	on_blur: Option<Msg>,
	hint: Option<UiText>,
	error: Option<UiText>,
	suffix: Option<UiText>,
	on_commit: Option<Rc<dyn Fn(String) -> Msg>>,
	draft: bool,
	spin: Option<SpinValue>,
	numeric: Option<Numeric<Msg>>,
}

impl<Msg: Clone + 'static> TextField<Msg> {
	/// A field named `label` (what is being asked for) holding `value`.
	pub fn new(label: UiText, value: impl Into<String>) -> TextField<Msg> {
		TextField {
			label,
			value: value.into(),
			placeholder: None,
			description: None,
			invalid: false,
			read_only: false,
			on_change: None,
			on_submit: None,
			on_blur: None,
			hint: None,
			error: None,
			suffix: None,
			on_commit: None,
			draft: false,
			spin: None,
			numeric: None,
		}
	}

	/// What shows, muted, while the field is empty.
	pub fn placeholder(mut self, placeholder: UiText) -> TextField<Msg> {
		self.placeholder = Some(placeholder);
		self
	}

	/// Text a screen reader reads after the name: the validation message, or a hint.
	pub fn description(mut self, description: UiText) -> TextField<Msg> {
		self.description = Some(description);
		self
	}

	/// Marks the value as not valid: the border is the error colour and the field is announced as
	/// invalid.
	pub fn invalid(mut self, invalid: bool) -> TextField<Msg> {
		self.invalid = invalid;
		self
	}

	/// A read-only field can be focused, selected and copied from, but not edited.
	pub fn read_only(mut self, read_only: bool) -> TextField<Msg> {
		self.read_only = read_only;
		self
	}

	/// What the app receives after each edit: the whole new value.
	pub fn on_change(mut self, message: impl Fn(String) -> Msg + 'static) -> TextField<Msg> {
		self.on_change = Some(Rc::new(message));
		self
	}

	/// What the app receives when Enter is pressed.
	pub fn on_submit(mut self, message: Msg) -> TextField<Msg> {
		self.on_submit = Some(message);
		self
	}

	/// What the field sends when it loses the keyboard focus (Tab away, or a click elsewhere), so an
	/// app can keep what was typed without waiting for Enter.
	pub fn on_blur(mut self, message: Msg) -> TextField<Msg> {
		self.on_blur = Some(message);
		self
	}

	/// Guidance drawn muted under the field, and read as its description. An error replaces it.
	pub fn hint(mut self, hint: UiText) -> TextField<Msg> {
		self.hint = Some(hint);
		self
	}

	/// What is wrong, drawn in the error tone under the field. It marks the field invalid and is
	/// read as its description.
	pub fn error(mut self, error: UiText) -> TextField<Msg> {
		self.error = Some(error);
		self
	}

	/// A unit drawn inside the end of the field ("dpi", "mm"), not part of the value.
	pub fn suffix(mut self, unit: UiText) -> TextField<Msg> {
		self.suffix = Some(unit);
		self
	}

	/// What the app receives with the text when Enter is pressed or the focus leaves the field
	/// after the text was edited.
	pub fn on_commit(mut self, message: impl Fn(String) -> Msg + 'static) -> TextField<Msg> {
		self.on_commit = Some(Rc::new(message));
		self
	}

	/// While the field has the focus it keeps the typed text itself, and shows the app's value
	/// again after a commit, on Escape, or as soon as the app's value changes.
	pub fn draft(mut self, on: bool) -> TextField<Msg> {
		self.draft = on;
		self
	}

	/// Makes the field a spin button that reports `value`, its range and its step.
	pub fn spin(mut self, value: SpinValue) -> TextField<Msg> {
		self.spin = Some(value);
		self
	}

	/// The number field's hooks.
	pub(crate) fn numeric(mut self, numeric: Numeric<Msg>) -> TextField<Msg> {
		self.numeric = Some(numeric);
		self
	}
}

impl<Msg: Clone + 'static> From<TextField<Msg>> for Element<Msg> {
	fn from(field: TextField<Msg>) -> Self {
		Element::new(field)
	}
}

/// Where the text sits: the area it shows in, and where its ink starts.
struct Block {
	inner: Rect,
	/// The left edge of the text's ink.
	left: f64,
	/// The top edge of the text's ink.
	top: f64,
}

fn inner_rect(theme: &Theme, rect: Rect) -> Rect {
	let across = f64::from(theme.spacing.s3) + HAIRLINE;
	Rect::new(
		rect.x0 + across,
		rect.y0 + HAIRLINE,
		rect.x1 - across,
		rect.y1 - HAIRLINE,
	)
}

fn block(inner: Rect, shaped: &ShapedText, scroll: f32, rtl: bool) -> Block {
	let width = f64::from(shaped.width());
	let scroll = f64::from(scroll);
	let left = if rtl {
		inner.x1 + scroll - width
	} else {
		inner.x0 - scroll
	};
	let top = inner.y0 + (inner.height() - f64::from(shaped.height())) / 2.0;
	Block { inner, left, top }
}

/// The height of the field's box: one line of text, its padding and its border.
fn field_height(theme: &Theme, line: f64) -> f64 {
	line + f64::from(theme.spacing.s2) * 2.0 + HAIRLINE * 2.0
}

/// How far a note under the field is inset, so it lines up with the text above it.
fn note_inset(theme: &Theme) -> f64 {
	f64::from(theme.spacing.s3) + HAIRLINE
}

/// Where the parts of a field sit inside the rectangle layout gave it.
struct Geometry {
	/// The box with the border: all of the widget unless a note sits under it.
	field: Rect,
	/// Where the text shows, after the suffix and the steppers.
	inner: Rect,
	/// Where the suffix is drawn.
	suffix: Option<Rect>,
	/// The increase and decrease steppers, in that order.
	steppers: Option<[Rect; 2]>,
}

/// How far the text must scroll for the caret at `index` to show.
fn scroll_to_show(
	shaped: &ShapedText,
	index: usize,
	inner_width: f64,
	rtl: bool,
	scroll: f32,
) -> f32 {
	let width = shaped.width();
	let room = inner_width as f32;
	if width <= room {
		return 0.0;
	}
	let caret = shaped.caret_rect(shaped.caret_at(index, Affinity::Downstream), 1.0);
	let from_start = if rtl { width - caret.x0 } else { caret.x0 };
	let mut scroll = scroll;
	if from_start - scroll < 0.0 {
		scroll = from_start;
	} else if from_start + 1.0 - scroll > room {
		scroll = from_start + 1.0 - room;
	}
	scroll.clamp(0.0, width - room + 1.0)
}

/// What is shown: the value with any composition in place, and where the composition sits.
fn display(value: &str, state: &FieldState) -> (String, Option<Range<usize>>) {
	match &state.preedit {
		Some(preedit) => {
			let at = snap(value, state.caret);
			let mut text = String::with_capacity(value.len() + preedit.text.len());
			text.push_str(&value[..at]);
			text.push_str(&preedit.text);
			text.push_str(&value[at..]);
			(text, Some(at..at + preedit.text.len()))
		}
		None => (value.to_string(), None),
	}
}

impl<Msg: Clone + 'static> TextField<Msg> {
	/// The note drawn under the field: the error if there is one, else the hint. The flag is true
	/// for an error.
	fn note(&self) -> Option<(&UiText, bool)> {
		match (&self.error, &self.hint) {
			(Some(error), _) => Some((error, true)),
			(None, Some(hint)) => Some((hint, false)),
			(None, None) => None,
		}
	}

	fn is_invalid(&self) -> bool {
		self.invalid || self.error.is_some()
	}

	/// The text the field shows: the draft while it is the app's latest word, else the app's value.
	fn shown<'a>(&'a self, state: &'a FieldState) -> &'a str {
		match &state.draft {
			Some(draft) if self.draft && state.draft_base == self.value => draft,
			_ => &self.value,
		}
	}

	/// Forgets a draft the app has moved past, and returns what the field shows.
	fn text(&self, cx: &mut EventCx<'_, Msg>) -> String {
		let state = cx.state_mut::<FieldState>();
		if state.draft.is_some() && (!self.draft || state.draft_base != self.value) {
			state.draft = None;
		}
		self.shown(state).to_string()
	}

	fn geometry(&self, theme: &Theme, appearance: &Appearance, rect: Rect, rtl: bool) -> Geometry {
		let style = base_style(theme, rtl);
		let field = if self.note().is_some() {
			let line = f64::from(style.line_height * appearance.clamped_text_scale());
			Rect::new(
				rect.x0,
				rect.y0,
				rect.x1,
				rect.y0 + field_height(theme, line),
			)
		} else {
			rect
		};
		let mut inner = inner_rect(theme, field);
		let gap = f64::from(theme.spacing.s2);
		let mut steppers = None;
		if self
			.numeric
			.as_ref()
			.is_some_and(|numeric| numeric.steppers)
		{
			let (top, bottom) = (field.y0 + HAIRLINE, field.y1 - HAIRLINE);
			let middle = (top + bottom) / 2.0;
			let (x0, x1) = if rtl {
				(field.x0 + HAIRLINE, field.x0 + HAIRLINE + STEPPER_WIDTH)
			} else {
				(field.x1 - HAIRLINE - STEPPER_WIDTH, field.x1 - HAIRLINE)
			};
			steppers = Some([
				Rect::new(x0, top, x1, middle),
				Rect::new(x0, middle, x1, bottom),
			]);
			if rtl {
				inner.x0 = x1 + gap;
			} else {
				inner.x1 = x0 - gap;
			}
		}
		let mut suffix = None;
		if let Some(unit) = &self.suffix {
			let width = f64::from(shape(&unit.resolve(), &style).width()).ceil() + 1.0;
			if rtl {
				suffix = Some(Rect::new(inner.x0, inner.y0, inner.x0 + width, inner.y1));
				inner.x0 += width + gap;
			} else {
				suffix = Some(Rect::new(inner.x1 - width, inner.y0, inner.x1, inner.y1));
				inner.x1 -= width + gap;
			}
		}
		Geometry {
			field,
			inner,
			suffix,
			steppers,
		}
	}

	fn selection(&self, state: &FieldState, text: &str) -> Range<usize> {
		let caret = snap(text, state.caret);
		let anchor = snap(text, state.anchor);
		caret.min(anchor)..caret.max(anchor)
	}

	/// Replaces `range` of the text with `insert`, and puts the caret after it.
	fn edit(&self, cx: &mut EventCx<'_, Msg>, range: Range<usize>, insert: &str) {
		if self.read_only {
			return;
		}
		let current = self.text(cx);
		let mut value = String::with_capacity(current.len() + insert.len());
		value.push_str(&current[..range.start]);
		value.push_str(insert);
		value.push_str(&current[range.end..]);
		let caret = range.start + insert.len();
		let rtl = cx.direction() == Direction::RightToLeft;
		let style = base_style(cx.theme(), rtl);
		let shaped = shape(&value, &style);
		let inner = self
			.geometry(cx.theme(), cx.appearance(), cx.rect(), rtl)
			.inner;
		let draft = self.draft;
		let base = self.value.clone();
		let state = cx.state_mut::<FieldState>();
		state.caret = caret;
		state.anchor = caret;
		state.preedit = None;
		state.scroll = scroll_to_show(&shaped, caret, inner.width(), rtl, state.scroll);
		if draft {
			state.draft = Some(value.clone());
			state.draft_base = base;
		}
		if let Some(on_change) = &self.on_change {
			cx.emit(on_change(value));
		}
		cx.request_repaint();
		cx.consume();
	}

	/// Moves the caret to `index`, extending the selection when `extend`.
	fn go_to(&self, cx: &mut EventCx<'_, Msg>, index: usize, extend: bool) {
		let rtl = cx.direction() == Direction::RightToLeft;
		let style = base_style(cx.theme(), rtl);
		let text = self.text(cx);
		let shaped = shape(&text, &style);
		let inner = self
			.geometry(cx.theme(), cx.appearance(), cx.rect(), rtl)
			.inner;
		let state = cx.state_mut::<FieldState>();
		state.caret = index;
		if !extend {
			state.anchor = index;
		}
		state.scroll = scroll_to_show(&shaped, index, inner.width(), rtl, state.scroll);
		cx.request_repaint();
		cx.consume();
	}

	fn caret_x(shaped: &ShapedText, index: usize) -> f32 {
		shaped
			.caret_rect(shaped.caret_at(index, Affinity::Downstream), 1.0)
			.x0
	}

	/// Drops the draft, so the field shows the app's value again.
	fn drop_draft(&self, cx: &mut EventCx<'_, Msg>) {
		cx.state_mut::<FieldState>().draft = None;
		cx.request_repaint();
	}

	/// Sends the text as the committed value and drops the draft.
	fn commit(&self, cx: &mut EventCx<'_, Msg>) {
		let text = self.text(cx);
		if let Some(numeric) = &self.numeric {
			let reply = (numeric.act)(NumericKey::Commit, &text);
			self.apply(cx, reply);
			return;
		}
		if let Some(on_commit) = &self.on_commit {
			cx.emit(on_commit(text));
		}
		self.drop_draft(cx);
	}

	/// Carries out the number field's answer to a key, a wheel notch or a stepper.
	fn apply(&self, cx: &mut EventCx<'_, Msg>, reply: NumericReply<Msg>) -> bool {
		match reply {
			NumericReply::Ignore => false,
			NumericReply::Send(message) => {
				cx.emit(message);
				self.drop_draft(cx);
				cx.consume();
				true
			}
			NumericReply::Restore => {
				self.drop_draft(cx);
				cx.consume();
				true
			}
		}
	}

	/// Asks the number field what `key` means, with the text as it stands.
	fn numeric_key(&self, cx: &mut EventCx<'_, Msg>, key: NumericKey) -> bool {
		let Some(numeric) = &self.numeric else {
			return false;
		};
		let text = self.text(cx);
		let reply = (numeric.act)(key, &text);
		self.apply(cx, reply)
	}

	/// Which stepper, if any, is at `pos`: `true` for the increase half.
	fn stepper_at(&self, cx: &EventCx<'_, Msg>, pos: Point) -> Option<bool> {
		let rtl = cx.direction() == Direction::RightToLeft;
		let [up, down] = self
			.geometry(cx.theme(), cx.appearance(), cx.rect(), rtl)
			.steppers?;
		if up.contains(pos) {
			Some(true)
		} else if down.contains(pos) {
			Some(false)
		} else {
			None
		}
	}

	fn key(&self, cx: &mut EventCx<'_, Msg>, key: &KeyEvent) {
		let rtl = cx.direction() == Direction::RightToLeft;
		let style = base_style(cx.theme(), rtl);
		let value = self.text(cx);
		let shaped = shape(&value, &style);
		let (caret, selection) = {
			let state = cx.state_mut::<FieldState>();
			(snap(&value, state.caret), self.selection(state, &value))
		};
		let shift = key.modifiers.shift;
		let ctrl = key.modifiers.ctrl;
		let alt = key.modifiers.alt;
		if self.numeric.is_some() && !ctrl && !alt {
			let numeric_key = match &key.key {
				Key::ArrowUp => Some(NumericKey::Step {
					up: true,
					big: shift,
				}),
				Key::ArrowDown => Some(NumericKey::Step {
					up: false,
					big: shift,
				}),
				Key::PageUp => Some(NumericKey::Step {
					up: true,
					big: true,
				}),
				Key::PageDown => Some(NumericKey::Step {
					up: false,
					big: true,
				}),
				Key::Home if !shift => Some(NumericKey::Min),
				Key::End if !shift => Some(NumericKey::Max),
				_ => None,
			};
			if let Some(numeric_key) = numeric_key
				&& self.numeric_key(cx, numeric_key)
			{
				return;
			}
		}
		if self.draft && key.key == Key::Escape && !ctrl && !alt {
			if cx.state_mut::<FieldState>().draft.is_some() {
				self.drop_draft(cx);
				cx.consume();
			}
			return;
		}
		let stops = shaped.caret_stops();
		let previous_stop = |index: usize| {
			stops
				.iter()
				.rev()
				.map(|stop| stop.index)
				.find(|stop| *stop < index)
				.unwrap_or(0)
		};
		let next_stop = |index: usize| {
			stops
				.iter()
				.map(|stop| stop.index)
				.find(|stop| *stop > index)
				.unwrap_or(value.len())
		};
		let letter = match &key.key {
			Key::Character(text) if ctrl && !key.modifiers.alt => Some(text.to_lowercase()),
			_ => None,
		};
		match (&key.key, letter.as_deref()) {
			(_, Some("a")) => {
				let end = value.len();
				let state = cx.state_mut::<FieldState>();
				state.anchor = 0;
				state.caret = end;
				cx.request_repaint();
				cx.consume();
			}
			(_, Some("c")) => {
				if !selection.is_empty() {
					cx.command(Command::SetClipboard(value[selection.clone()].to_string()));
				}
				cx.consume();
			}
			(_, Some("x")) => {
				if !selection.is_empty() {
					cx.command(Command::SetClipboard(value[selection.clone()].to_string()));
					self.edit(cx, selection, "");
				}
				cx.consume();
			}
			(_, Some("v")) => {
				if !self.read_only {
					cx.command(Command::RequestClipboard);
				}
				cx.consume();
			}
			(_, Some(_)) => {}
			(Key::Backspace, _) => {
				if !selection.is_empty() {
					self.edit(cx, selection, "");
				} else if caret > 0 {
					let from = if ctrl {
						word_before(&value, caret)
					} else {
						previous_stop(caret)
					};
					self.edit(cx, from..caret, "");
				}
				cx.consume();
			}
			(Key::Delete, _) => {
				if !selection.is_empty() {
					self.edit(cx, selection, "");
				} else if caret < value.len() {
					let to = if ctrl {
						word_after(&value, caret)
					} else {
						next_stop(caret)
					};
					self.edit(cx, caret..to, "");
				}
				cx.consume();
			}
			(Key::ArrowLeft | Key::ArrowRight, _) => {
				let left = key.key == Key::ArrowLeft;
				if !selection.is_empty() && !shift {
					// Collapse to the edge of the selection that lies that way on screen.
					let (a, b) = (selection.start, selection.end);
					let (xa, xb) = (
						TextField::<Msg>::caret_x(&shaped, a),
						TextField::<Msg>::caret_x(&shaped, b),
					);
					let target = if (xa <= xb) == left { a } else { b };
					self.go_to(cx, target, false);
				} else {
					let from = shaped.caret_at(caret, Affinity::Downstream);
					let moved = match (left, ctrl) {
						(true, false) => shaped.caret_left(from),
						(false, false) => shaped.caret_right(from),
						(true, true) => shaped.caret_word_left(from),
						(false, true) => shaped.caret_word_right(from),
					};
					self.go_to(cx, moved.index(), shift);
				}
			}
			(Key::Home, _) => self.go_to(cx, 0, shift),
			(Key::End, _) => self.go_to(cx, value.len(), shift),
			(Key::Enter, _) => {
				if self.numeric.is_some() || self.on_commit.is_some() {
					self.commit(cx);
				}
				if let Some(message) = &self.on_submit {
					cx.emit(message.clone());
				}
				cx.consume();
			}
			_ => {
				if let Some(text) = key.text.as_deref().filter(|_| !ctrl && !key.modifiers.alt) {
					let text = sanitise(text);
					if !text.is_empty() {
						self.edit(cx, selection, &text);
					}
				}
			}
		}
	}

	fn pointer(&self, cx: &mut EventCx<'_, Msg>, pos: Point, extend: bool) {
		let rtl = cx.direction() == Direction::RightToLeft;
		let style = base_style(cx.theme(), rtl);
		let value = self.text(cx);
		let (text, preedit) = {
			let state = cx.state_mut::<FieldState>();
			display(&value, state)
		};
		if preedit.is_some() {
			return;
		}
		let shaped = shape(&text, &style);
		let scroll = cx.state_mut::<FieldState>().scroll;
		let inner = self
			.geometry(cx.theme(), cx.appearance(), cx.rect(), rtl)
			.inner;
		let place = block(inner, &shaped, scroll, rtl);
		let hit = shaped.caret_at_point((pos.x - place.left) as f32, (pos.y - place.top) as f32);
		self.go_to(cx, hit.index(), extend);
	}
}

impl<Msg: Clone + 'static> Widget<Msg> for TextField<Msg> {
	fn cursor(
		&self,
		_cx: &lintel_core::cursor::CursorCx<'_>,
		_pos: lintel_core::geometry::Point,
	) -> Option<lintel_core::cursor::CursorShape> {
		use lintel_core::cursor::CursorShape;
		Some(CursorShape::Text)
	}

	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let style = cx.text_style("ui-base");
		let line = f64::from(style.line_height);
		let mut height = field_height(theme, line);
		let intrinsic = f64::from(theme.spacing.s12) * 5.0;
		let width = match (bounds.known_width, bounds.max_width) {
			(Some(known), _) => f64::from(known),
			(None, Some(max)) => f64::from(max).min(intrinsic),
			(None, None) => intrinsic,
		};
		if let Some((note, _)) = self.note() {
			let style = cx.text_style("ui-sm");
			let room = (width - 2.0 * note_inset(theme)).max(1.0) as f32;
			let text = cx.measure_text(&note.resolve(), &style, Some(room));
			height += f64::from(theme.spacing.s1) + text.height;
		}
		Size::new(width, height)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let opened = control::begin(cx);
		let interaction = cx.interaction();
		let rtl = cx.is_rtl();
		let whole = cx.rect();
		let geometry = self.geometry(cx.theme(), cx.appearance(), whole, rtl);
		let rect = geometry.field;
		let radius = f64::from(cx.theme().radius.sm);
		let fill = cx.theme().chrome.field_bg;
		cx.fill(Shape::rounded(rect, radius), fill);
		let border = control::outline(cx.theme(), interaction, self.is_invalid());
		cx.stroke(
			Shape::rounded(
				rect.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0),
				radius - HAIRLINE / 2.0,
			),
			HAIRLINE,
			border,
		);

		let style = base_style(cx.theme(), rtl);
		let state = cx.state::<FieldState>().cloned().unwrap_or_default();
		let (text, preedit) = display(self.shown(&state), &state);
		let shaped = shape(&text, &style);
		let place = block(geometry.inner, &shaped, state.scroll, rtl);
		cx.push_clip(Shape::Rect(place.inner));

		if text.is_empty() {
			if let Some(placeholder) = &self.placeholder {
				let colour = cx.theme().text.muted;
				cx.draw_text(
					&placeholder.resolve(),
					&style,
					place.inner,
					colour,
					TextAlign::Start,
				);
			}
		} else {
			if interaction.focused && preedit.is_none() {
				let selected = snap(&text, state.caret).min(snap(&text, state.anchor))
					..snap(&text, state.caret).max(snap(&text, state.anchor));
				if !selected.is_empty() {
					let wash = cx.theme().chrome.accent_soft;
					let strong = cx.theme().chrome.accent.with_opacity(0.35).over(wash);
					for part in shaped.selection_rects(selected) {
						cx.fill(
							Rect::new(
								place.left + f64::from(part.x0),
								place.top + f64::from(part.y0),
								place.left + f64::from(part.x1),
								place.top + f64::from(part.y1),
							),
							strong,
						);
					}
				}
			}
			let ink = f64::from(shaped.width()).ceil() + 1.0;
			let area = if rtl {
				Rect::new(
					place.left + f64::from(shaped.width()) - ink,
					place.top,
					place.left + f64::from(shaped.width()),
					place.top + f64::from(shaped.height()),
				)
			} else {
				Rect::new(
					place.left,
					place.top,
					place.left + ink,
					place.top + f64::from(shaped.height()),
				)
			};
			let colour = cx.theme().text.primary;
			cx.draw_text(&text, &style, area, colour, TextAlign::Start);
			if let Some(range) = &preedit {
				let underline = cx.theme().text.secondary;
				for part in shaped.selection_rects(range.clone()) {
					cx.fill(
						Rect::new(
							place.left + f64::from(part.x0),
							place.top + f64::from(part.y1) - HAIRLINE,
							place.left + f64::from(part.x1),
							place.top + f64::from(part.y1),
						),
						underline,
					);
				}
			}
		}

		if interaction.focused {
			let at = match (&preedit, &state.preedit) {
				(Some(range), Some(composing)) => {
					range.start
						+ composing
							.cursor
							.map_or(composing.text.len(), |(_, end)| end)
				}
				_ => snap(&text, state.caret),
			};
			let caret = shaped.caret_rect(shaped.caret_at(at, Affinity::Downstream), 1.0);
			let colour = cx.theme().text.primary;
			cx.fill(
				Rect::new(
					place.left + f64::from(caret.x0),
					place.top + f64::from(caret.y0),
					place.left + f64::from(caret.x0) + HAIRLINE,
					place.top + f64::from(caret.y1),
				),
				colour,
			);
		}
		cx.pop_clip();

		if let (Some(area), Some(unit)) = (geometry.suffix, &self.suffix) {
			let colour = cx.theme().text.muted;
			cx.draw_text(&unit.resolve(), &style, area, colour, TextAlign::Start);
		}
		if let Some(steppers) = geometry.steppers {
			self.paint_steppers(cx, &state, &geometry, steppers, interaction.disabled);
		}
		if let Some((note, is_error)) = self.note() {
			let theme = cx.theme();
			let inset = note_inset(theme);
			let top = rect.y1 + f64::from(theme.spacing.s1);
			let area = Rect::new(whole.x0 + inset, top, whole.x1 - inset, whole.y1);
			let colour = if is_error {
				theme.status.error
			} else {
				theme.text.muted
			};
			let note_style = cx.text_style("ui-sm");
			cx.draw_text(&note.resolve(), &note_style, area, colour, TextAlign::Start);
			if interaction.focus_visible {
				let grow = RING_OFFSET + RING_WIDTH / 2.0;
				let ring = Shape::rounded(rect.inflate(grow, grow), radius + grow);
				let colour = cx.theme().chrome.focus_ring;
				cx.stroke(ring, RING_WIDTH, colour);
			}
		}
		control::end(cx, opened);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				pos,
			} => {
				if let Some(up) = self.stepper_at(cx, *pos) {
					cx.state_mut::<FieldState>().stepping = true;
					self.numeric_key(
						cx,
						NumericKey::Step {
							up,
							big: cx.modifiers().shift,
						},
					);
					cx.request_repaint();
					cx.consume();
					return;
				}
				let extend = false;
				self.pointer(cx, *pos, extend);
				cx.consume();
			}
			WidgetEvent::PointerUp { .. } => {
				cx.state_mut::<FieldState>().stepping = false;
			}
			WidgetEvent::PointerMove { pos } => {
				if self.numeric.is_some() {
					let hover = self.stepper_at(cx, *pos);
					let state = cx.state_mut::<FieldState>();
					if state.hover_step != hover {
						state.hover_step = hover;
						cx.request_repaint();
					}
				}
				if cx.interaction().pressed && !cx.state_mut::<FieldState>().stepping {
					self.pointer(cx, *pos, true);
				}
			}
			WidgetEvent::PointerLeave => {
				let state = cx.state_mut::<FieldState>();
				if state.hover_step.take().is_some() {
					cx.request_repaint();
				}
			}
			WidgetEvent::Wheel { delta } if self.numeric.is_some() && cx.interaction().focused => {
				if delta.y != 0.0 {
					self.numeric_key(
						cx,
						NumericKey::Step {
							up: delta.y < 0.0,
							big: false,
						},
					);
				}
			}
			WidgetEvent::FocusGained { visible } => {
				let value = self.text(cx);
				let end = value.len();
				let at_focus = self.value.clone();
				let state = cx.state_mut::<FieldState>();
				state.preedit = None;
				state.at_focus = at_focus;
				if *visible {
					// Arriving by Tab selects everything, so typing replaces it.
					state.anchor = 0;
					state.caret = end;
				}
				cx.request_repaint();
			}
			WidgetEvent::FocusLost => {
				let edited = {
					let state = cx.state_mut::<FieldState>();
					state.preedit = None;
					state.hover_step = None;
					state.stepping = false;
					state.draft.is_some()
						|| (!self.draft && self.numeric.is_none() && state.at_focus != self.value)
				};
				if edited && (self.numeric.is_some() || self.on_commit.is_some()) {
					self.commit(cx);
				} else if self.draft {
					self.drop_draft(cx);
				}
				if let Some(message) = &self.on_blur {
					cx.emit(message.clone());
				}
				cx.request_repaint();
			}
			WidgetEvent::Key(key) if key.pressed => self.key(cx, key),
			WidgetEvent::Paste(text) => {
				let text = sanitise(text);
				let value = self.text(cx);
				let selection = {
					let state = cx.state_mut::<FieldState>();
					self.selection(state, &value)
				};
				if !text.is_empty() {
					self.edit(cx, selection, &text);
				}
			}
			WidgetEvent::SetValue(text) => {
				let value = sanitise(text);
				let end = value.len();
				let state = cx.state_mut::<FieldState>();
				state.caret = end;
				state.anchor = end;
				state.draft = None;
				if let Some(on_change) = &self.on_change
					&& !self.read_only
				{
					cx.emit(on_change(value.clone()));
				}
				if !self.read_only {
					if let Some(numeric) = &self.numeric {
						let reply = (numeric.act)(NumericKey::Commit, &value);
						self.apply(cx, reply);
					} else if let Some(on_commit) = &self.on_commit {
						cx.emit(on_commit(value));
					}
				}
				cx.request_repaint();
			}
			WidgetEvent::Ime(ime) => self.ime(cx, ime),
			_ => {}
		}
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let state = cx.state::<FieldState>().cloned().unwrap_or_default();
		let shown = self.shown(&state);
		let mut node = Node::new(if self.spin.is_some() {
			Role::SpinButton
		} else {
			Role::TextInput
		});
		node.set_label(self.label.resolve());
		match (&self.spin, &self.suffix) {
			(Some(_), Some(unit)) if !shown.is_empty() => {
				node.set_value(format!("{shown} {}", unit.resolve()));
			}
			_ => node.set_value(shown.to_string()),
		}
		if let Some(spin) = &self.spin {
			node.set_numeric_value(spin.value);
			if let Some(min) = spin.min {
				node.set_min_numeric_value(min);
			}
			if let Some(max) = spin.max {
				node.set_max_numeric_value(max);
			}
			node.set_numeric_value_step(spin.step);
		}
		if let Some(placeholder) = &self.placeholder {
			node.set_placeholder(placeholder.resolve());
		}
		if let Some((note, _)) = self.note() {
			node.set_description(note.resolve());
		} else if let Some(description) = &self.description {
			node.set_description(description.resolve());
		}
		if self.is_invalid() {
			node.set_invalid(accesskit::Invalid::True);
		}
		if self.read_only {
			node.set_read_only();
		} else {
			node.add_action(Action::SetValue);
		}
		let mut access = Access::new(node);
		if let Some(numeric) = self.numeric.as_ref().filter(|numeric| numeric.steppers) {
			let rtl = cx.direction() == Direction::RightToLeft;
			let geometry = self.geometry(cx.theme(), cx.appearance(), cx.rect(), rtl);
			let scale = cx.scale();
			let steppers = geometry.steppers.into_iter().flatten();
			for (index, (name, rect)) in [&numeric.increase, &numeric.decrease]
				.into_iter()
				.zip(steppers)
				.enumerate()
			{
				let mut part = Node::new(Role::Button);
				part.set_label(name.resolve());
				part.set_bounds(accesskit::Rect {
					x0: rect.x0 * scale,
					y0: rect.y0 * scale,
					x1: rect.x1 * scale,
					y1: rect.y1 * scale,
				});
				access.parts.push((cx.id().part(1 + index as u64), part));
			}
		}
		Some(access)
	}

	fn draws_own_focus(&self) -> bool {
		self.note().is_some()
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.sm
	}

	fn wants_ime(&self) -> bool {
		!self.read_only
	}
}

impl<Msg: Clone + 'static> TextField<Msg> {
	/// Draws the two steppers at the end of the field: a hairline between them and the text, a
	/// wash on the one under the pointer, and a chevron on each.
	fn paint_steppers(
		&self,
		cx: &mut PaintCx<'_>,
		state: &FieldState,
		geometry: &Geometry,
		steppers: [Rect; 2],
		disabled: bool,
	) {
		let divider = cx.theme().border.default;
		let top = geometry.field.y0 + HAIRLINE;
		let bottom = geometry.field.y1 - HAIRLINE;
		let rtl = cx.is_rtl();
		let edge = if rtl { steppers[0].x1 } else { steppers[0].x0 };
		cx.fill(
			Rect::new(edge - HAIRLINE / 2.0, top, edge + HAIRLINE / 2.0, bottom),
			divider,
		);
		let wash = cx.theme().chrome.accent_soft;
		let ink = cx.theme().text.secondary;
		let side = f64::from(cx.theme().spacing.s2);
		for (rect, up) in [(steppers[0], true), (steppers[1], false)] {
			if state.hover_step == Some(up) && !disabled {
				cx.fill(rect, wash);
			}
			let (x, y) = ((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0);
			let tip = side / 4.0;
			let lean = if up { tip } else { -tip };
			let mut chevron = BezPath::new();
			chevron.move_to((x - side / 2.0, y + lean));
			chevron.line_to((x, y - lean));
			chevron.line_to((x + side / 2.0, y + lean));
			cx.stroke(chevron, 1.5, ink);
		}
	}
}

impl<Msg: Clone + 'static> TextField<Msg> {
	fn ime(&self, cx: &mut EventCx<'_, Msg>, ime: &ImeEvent) {
		match ime {
			ImeEvent::Preedit { text, cursor } => {
				let value = self.text(cx);
				let selection = {
					let state = cx.state_mut::<FieldState>();
					self.selection(state, &value)
				};
				if text.is_empty() {
					cx.state_mut::<FieldState>().preedit = None;
				} else {
					if !selection.is_empty() {
						// The composition replaces the selection.
						self.edit(cx, selection.clone(), "");
					}
					let state = cx.state_mut::<FieldState>();
					state.caret = selection.start;
					state.anchor = selection.start;
					state.preedit = Some(Preedit {
						text: text.clone(),
						cursor: *cursor,
					});
				}
				cx.request_repaint();
				cx.consume();
			}
			ImeEvent::Commit(text) => {
				let text = sanitise(text);
				let value = self.text(cx);
				let selection = {
					let state = cx.state_mut::<FieldState>();
					state.preedit = None;
					self.selection(state, &value)
				};
				if !text.is_empty() {
					self.edit(cx, selection, &text);
				}
			}
			ImeEvent::Disabled => {
				cx.state_mut::<FieldState>().preedit = None;
				cx.request_repaint();
			}
			ImeEvent::Enabled => {}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn snap_never_lands_inside_a_character() {
		let value = "a\u{e9}b";
		assert_eq!(snap(value, 2), 1);
		assert_eq!(snap(value, 3), 3);
		assert_eq!(snap(value, 99), value.len());
	}

	#[test]
	fn words_are_found_in_logical_order() {
		let value = "one two_three  four";
		assert_eq!(word_before(value, value.len()), 15);
		assert_eq!(word_before(value, 15), 4);
		assert_eq!(word_after(value, 0), 3);
		assert_eq!(word_after(value, 3), 13);
	}

	#[test]
	fn pasted_text_is_one_line() {
		assert_eq!(sanitise("a\nb\tc\u{7}d"), "a b cd");
	}
}
