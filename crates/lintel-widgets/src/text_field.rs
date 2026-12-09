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
//! Caret, selection and hit geometry come from `lintel-text`, shaped on the widget's own
//! thread-local system holding the bundled fonts, because core's `TextMeasure` answers sizes and
//! glyphs but not carets (UIK-114).

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use accesskit::{Action, Node, Role};
use lintel_core::element::Element;
use lintel_core::event::{ImeEvent, Key, KeyEvent, PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Rect, Size};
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

fn block(theme: &Theme, rect: Rect, shaped: &ShapedText, scroll: f32, rtl: bool) -> Block {
	let inner = inner_rect(theme, rect);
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
	fn selection(&self, state: &FieldState) -> Range<usize> {
		let caret = snap(&self.value, state.caret);
		let anchor = snap(&self.value, state.anchor);
		caret.min(anchor)..caret.max(anchor)
	}

	/// Replaces `range` of the value with `insert`, and puts the caret after it.
	fn edit(&self, cx: &mut EventCx<'_, Msg>, range: Range<usize>, insert: &str) {
		if self.read_only {
			return;
		}
		let mut value = String::with_capacity(self.value.len() + insert.len());
		value.push_str(&self.value[..range.start]);
		value.push_str(insert);
		value.push_str(&self.value[range.end..]);
		let caret = range.start + insert.len();
		let rtl = cx.direction() == Direction::RightToLeft;
		let style = base_style(cx.theme(), rtl);
		let shaped = shape(&value, &style);
		let inner = inner_rect(cx.theme(), cx.rect());
		let state = cx.state_mut::<FieldState>();
		state.caret = caret;
		state.anchor = caret;
		state.preedit = None;
		state.scroll = scroll_to_show(&shaped, caret, inner.width(), rtl, state.scroll);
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
		let shaped = shape(&self.value, &style);
		let inner = inner_rect(cx.theme(), cx.rect());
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

	fn key(&self, cx: &mut EventCx<'_, Msg>, key: &KeyEvent) {
		let rtl = cx.direction() == Direction::RightToLeft;
		let style = base_style(cx.theme(), rtl);
		let shaped = shape(&self.value, &style);
		let (caret, selection) = {
			let state = cx.state_mut::<FieldState>();
			(snap(&self.value, state.caret), self.selection(state))
		};
		let shift = key.modifiers.shift;
		let ctrl = key.modifiers.ctrl;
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
				.unwrap_or(self.value.len())
		};
		let letter = match &key.key {
			Key::Character(text) if ctrl && !key.modifiers.alt => Some(text.to_lowercase()),
			_ => None,
		};
		match (&key.key, letter.as_deref()) {
			(_, Some("a")) => {
				let end = self.value.len();
				let state = cx.state_mut::<FieldState>();
				state.anchor = 0;
				state.caret = end;
				cx.request_repaint();
				cx.consume();
			}
			(_, Some("c")) => {
				if !selection.is_empty() {
					cx.command(Command::SetClipboard(
						self.value[selection.clone()].to_string(),
					));
				}
				cx.consume();
			}
			(_, Some("x")) => {
				if !selection.is_empty() {
					cx.command(Command::SetClipboard(
						self.value[selection.clone()].to_string(),
					));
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
						word_before(&self.value, caret)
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
				} else if caret < self.value.len() {
					let to = if ctrl {
						word_after(&self.value, caret)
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
			(Key::End, _) => self.go_to(cx, self.value.len(), shift),
			(Key::Enter, _) => {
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
		let (text, preedit) = {
			let state = cx.state_mut::<FieldState>();
			display(&self.value, state)
		};
		if preedit.is_some() {
			return;
		}
		let shaped = shape(&text, &style);
		let scroll = cx.state_mut::<FieldState>().scroll;
		let place = block(cx.theme(), cx.rect(), &shaped, scroll, rtl);
		let hit = shaped.caret_at_point((pos.x - place.left) as f32, (pos.y - place.top) as f32);
		self.go_to(cx, hit.index(), extend);
	}
}

impl<Msg: Clone + 'static> Widget<Msg> for TextField<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let style = cx.text_style("ui-base");
		let line = f64::from(style.line_height);
		let height = line + f64::from(theme.spacing.s2) * 2.0 + HAIRLINE * 2.0;
		let intrinsic = f64::from(theme.spacing.s12) * 5.0;
		let width = match (bounds.known_width, bounds.max_width) {
			(Some(known), _) => f64::from(known),
			(None, Some(max)) => f64::from(max).min(intrinsic),
			(None, None) => intrinsic,
		};
		Size::new(width, height)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let opened = control::begin(cx);
		let interaction = cx.interaction();
		let rtl = cx.is_rtl();
		let rect = cx.rect();
		let radius = f64::from(cx.theme().radius.sm);
		let fill = cx.theme().chrome.field_bg;
		cx.fill(Shape::rounded(rect, radius), fill);
		let border = control::outline(cx.theme(), interaction, self.invalid);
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
		let (text, preedit) = display(&self.value, &state);
		let shaped = shape(&text, &style);
		let place = block(cx.theme(), rect, &shaped, state.scroll, rtl);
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
		control::end(cx, opened);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				pos,
			} => {
				let extend = false;
				self.pointer(cx, *pos, extend);
				cx.consume();
			}
			WidgetEvent::PointerMove { pos } if cx.interaction().pressed => {
				self.pointer(cx, *pos, true);
			}
			WidgetEvent::FocusGained { visible } => {
				let end = self.value.len();
				let state = cx.state_mut::<FieldState>();
				state.preedit = None;
				if *visible {
					// Arriving by Tab selects everything, so typing replaces it.
					state.anchor = 0;
					state.caret = end;
				}
				cx.request_repaint();
			}
			WidgetEvent::FocusLost => {
				cx.state_mut::<FieldState>().preedit = None;
				if let Some(message) = &self.on_blur {
					cx.emit(message.clone());
				}
				cx.request_repaint();
			}
			WidgetEvent::Key(key) if key.pressed => self.key(cx, key),
			WidgetEvent::Paste(text) => {
				let text = sanitise(text);
				let selection = {
					let state = cx.state_mut::<FieldState>();
					self.selection(state)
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
				if let Some(on_change) = &self.on_change
					&& !self.read_only
				{
					cx.emit(on_change(value));
				}
				cx.request_repaint();
			}
			WidgetEvent::Ime(ime) => self.ime(cx, ime),
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::TextInput);
		node.set_label(self.label.resolve());
		node.set_value(self.value.clone());
		if let Some(placeholder) = &self.placeholder {
			node.set_placeholder(placeholder.resolve());
		}
		if let Some(description) = &self.description {
			node.set_description(description.resolve());
		}
		if self.invalid {
			node.set_invalid(accesskit::Invalid::True);
		}
		if self.read_only {
			node.set_read_only();
		} else {
			node.add_action(Action::SetValue);
		}
		Some(Access::new(node))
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
	fn ime(&self, cx: &mut EventCx<'_, Msg>, ime: &ImeEvent) {
		match ime {
			ImeEvent::Preedit { text, cursor } => {
				let selection = {
					let state = cx.state_mut::<FieldState>();
					self.selection(state)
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
				let selection = {
					let state = cx.state_mut::<FieldState>();
					state.preedit = None;
					self.selection(state)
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
