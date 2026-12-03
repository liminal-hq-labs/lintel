// The append-only log view.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The append-only log view: the output of a process, many thousands of lines, in a monospace
//! view that is cheap to append to and cheap to draw.
//!
//! **The data is the app's, shared with the view.** A [`LogBuffer`] is a cheap-to-clone handle on
//! the lines. The app keeps one in its model, appends to it in `update` (lines arrive as messages
//! from a background task through a `Proxy`, in batches), and hands a clone to the [`LogView`] in
//! `view`. Rebuilding the view therefore copies a pointer, never the lines. The buffer keeps all
//! text in one string with a small record per line, so appending is an amortised copy of the
//! line's bytes and 100,000 lines are a few megabytes.
//!
//! **Virtualised.** Paint, hit testing and the accessibility tree touch only the lines in the
//! viewport. A line is one row: nothing wraps, and a line wider than the view ends in an ellipsis.
//! A line's colour follows its [`Severity`]: warnings and errors stand out.
//!
//! **Following the tail.** The view starts following: it shows the newest line as lines arrive.
//! Scrolling up (wheel, arrows, Page Up, Home) stops following and a "Jump to latest" pill shows;
//! scrolling back to the bottom, End, or the pill resumes it. `on_follow_change` tells the app, so
//! it can show the state elsewhere.
//!
//! **Select and copy.** Selection is by whole lines: a press selects a line, dragging extends it,
//! Ctrl+A selects all, Escape clears it, and Ctrl+C puts the selected lines on the clipboard
//! through core's `Command::SetClipboard`.
//!
//! **Accessibility.** The view is a `Log` named by the app, with the line count as its value and
//! one `Label` per line in view. Core's announcements are the live region: after a batch the app
//! announces [`BatchSummary::announcement`] ("3 new errors") instead of every line.

use std::cell::RefCell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Rect, Size};
use lintel_core::task::Command;
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::{UiText, msg, t, tn};
use lintel_scene::Shape;
use lintel_tokens::{Rgba, Theme, contrast};

use crate::control::HAIRLINE;

/// How loud a line is. The colour follows it.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Severity {
	/// Detail most people skip: muted.
	Debug,
	/// An ordinary line.
	#[default]
	Info,
	/// Something to look at: the warning colour.
	Warning,
	/// Something failed: the error colour.
	Error,
}

impl Severity {
	/// A guess from the text of a line of command-line output: a leading or embedded `error`,
	/// `fatal` or `panic` is an error; `warning` or `warn` a warning; `debug` or `trace` debug.
	/// The app can do better when it knows which stream a line came from.
	pub fn classify(line: &str) -> Severity {
		let head: String = line.chars().take(40).collect::<String>().to_lowercase();
		if head.contains("error") || head.contains("fatal") || head.contains("panic") {
			Severity::Error
		} else if head.contains("warn") {
			Severity::Warning
		} else if head.contains("debug") || head.contains("trace") {
			Severity::Debug
		} else {
			Severity::Info
		}
	}

	/// The line's colour on the log's surface, `bg-code`, which is dark in every theme: the code
	/// block's own text and comment colours, and a status colour lightened until it reads there.
	fn colour(self, theme: &Theme) -> Rgba {
		let ground = theme.surface.code.over(theme.surface.app);
		match self {
			Severity::Debug => theme.syntax.comment,
			Severity::Info => theme.syntax.text,
			Severity::Warning => legible(theme.status.warning, ground),
			Severity::Error => legible(theme.status.error, ground),
		}
	}
}

/// What a batch of appended lines held: enough to announce them without reading them out.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct BatchSummary {
	/// How many lines were appended.
	pub lines: usize,
	/// How many of them were warnings.
	pub warnings: usize,
	/// How many of them were errors.
	pub errors: usize,
}

impl BatchSummary {
	/// The announcement for a polite live region (`Command::Announce`), or `None` when the batch
	/// held no error. Warnings are not announced: a noisy build would drown the errors.
	pub fn announcement(&self) -> Option<UiText> {
		(self.errors > 0).then(|| tn(msg::LOG_NEW_ERRORS, self.errors as u64))
	}
}

/// `colour` lightened until it has a contrast of 4.5 against `ground`, as WCAG asks of text.
fn legible(colour: Rgba, ground: Rgba) -> Rgba {
	let mut out = colour;
	for _ in 0..10 {
		if contrast(out, ground) >= 4.5 {
			break;
		}
		out = out.mix(80.0, Rgba::rgb(255, 255, 255));
	}
	out
}

#[derive(Copy, Clone)]
struct Record {
	start: usize,
	len: u32,
	severity: Severity,
}

#[derive(Default)]
struct Inner {
	text: String,
	lines: Vec<Record>,
}

/// The lines of a log, shared between the app's model and the view.
#[derive(Clone, Default)]
pub struct LogBuffer(Rc<RefCell<Inner>>);

impl std::fmt::Debug for LogBuffer {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "LogBuffer({} lines)", self.len())
	}
}

impl PartialEq for LogBuffer {
	fn eq(&self, other: &LogBuffer) -> bool {
		Rc::ptr_eq(&self.0, &other.0)
	}
}

/// A line as stored: tabs become four spaces, escape sequences are dropped, and of a line that
/// rewrites itself with carriage returns only the last version stays.
fn clean(line: &str) -> std::borrow::Cow<'_, str> {
	let line = line.trim_end_matches(['\n', '\r']);
	if !line.contains(['\t', '\r', '\u{1b}']) {
		return std::borrow::Cow::Borrowed(line);
	}
	let line = line
		.rsplit('\r')
		.find(|part| !part.is_empty())
		.unwrap_or("");
	let mut out = String::with_capacity(line.len());
	let mut chars = line.chars().peekable();
	while let Some(c) = chars.next() {
		match c {
			'\t' => out.push_str("    "),
			'\u{1b}' => {
				// A CSI sequence: `ESC [`, parameters, one final byte in `@` to `~`.
				if chars.peek() == Some(&'[') {
					chars.next();
					for next in chars.by_ref() {
						if ('@'..='~').contains(&next) {
							break;
						}
					}
				}
			}
			c => out.push(c),
		}
	}
	std::borrow::Cow::Owned(out)
}

impl LogBuffer {
	/// An empty log.
	pub fn new() -> LogBuffer {
		LogBuffer::default()
	}

	/// How many lines there are.
	pub fn len(&self) -> usize {
		self.0.borrow().lines.len()
	}

	/// Whether there are no lines.
	pub fn is_empty(&self) -> bool {
		self.len() == 0
	}

	/// Appends one line.
	pub fn push(&self, severity: Severity, line: &str) {
		let mut inner = self.0.borrow_mut();
		let line = clean(line);
		let start = inner.text.len();
		inner.text.push_str(&line);
		inner.lines.push(Record {
			start,
			len: line.len() as u32,
			severity,
		});
	}

	/// Appends a batch of lines and says what it held.
	pub fn extend<S: AsRef<str>>(
		&self,
		lines: impl IntoIterator<Item = (Severity, S)>,
	) -> BatchSummary {
		let mut summary = BatchSummary::default();
		for (severity, line) in lines {
			self.push(severity, line.as_ref());
			summary.lines += 1;
			match severity {
				Severity::Warning => summary.warnings += 1,
				Severity::Error => summary.errors += 1,
				_ => {}
			}
		}
		summary
	}

	/// Removes every line.
	pub fn clear(&self) {
		let mut inner = self.0.borrow_mut();
		inner.text.clear();
		inner.lines.clear();
	}

	/// Line `index`, as stored.
	pub fn line(&self, index: usize) -> Option<(Severity, String)> {
		let inner = self.0.borrow();
		let record = inner.lines.get(index)?;
		Some((
			record.severity,
			inner.text[record.start..record.start + record.len as usize].to_string(),
		))
	}

	/// The lines in `range`, joined with newlines.
	pub fn text_of(&self, range: RangeInclusive<usize>) -> String {
		let inner = self.0.borrow();
		let mut out = String::new();
		for index in range {
			let Some(record) = inner.lines.get(index) else {
				break;
			};
			if !out.is_empty() {
				out.push('\n');
			}
			out.push_str(&inner.text[record.start..record.start + record.len as usize]);
		}
		out
	}
}

// --- The widget ---------------------------------------------------------------------------------

/// What the view remembers: where it is scrolled, whether it follows the tail, the selection.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LogState {
	/// How far down it is scrolled, in logical pixels, while not following.
	top: f32,
	follow: bool,
	anchor: Option<usize>,
	head: Option<usize>,
}

impl Default for LogState {
	fn default() -> LogState {
		LogState {
			top: 0.0,
			follow: true,
			anchor: None,
			head: None,
		}
	}
}

impl LogState {
	fn selection(&self) -> Option<RangeInclusive<usize>> {
		let (anchor, head) = (self.anchor?, self.head?);
		Some(anchor.min(head)..=anchor.max(head))
	}
}

/// The log view.
pub struct LogView<Msg> {
	label: UiText,
	buffer: LogBuffer,
	on_follow_change: Option<Rc<dyn Fn(bool) -> Msg>>,
}

impl<Msg: 'static> LogView<Msg> {
	/// A view of `buffer`, named `label`. Give it `grow` or a height: on its own it is eight
	/// lines tall.
	pub fn new(label: UiText, buffer: &LogBuffer) -> LogView<Msg> {
		LogView {
			label,
			buffer: buffer.clone(),
			on_follow_change: None,
		}
	}

	/// What the app receives when the view starts or stops following the tail.
	pub fn on_follow_change(mut self, message: impl Fn(bool) -> Msg + 'static) -> LogView<Msg> {
		self.on_follow_change = Some(Rc::new(message));
		self
	}
}

impl<Msg: 'static> From<LogView<Msg>> for Element<Msg> {
	fn from(view: LogView<Msg>) -> Self {
		Element::new(view)
	}
}

/// A mono advance in ems for the bundled monospace font (JetBrains Mono): how many characters fit
/// in a width without measuring each line.
const MONO_ADVANCE_EM: f32 = 0.6;

/// The log's text style token.
const STYLE: &str = "code-inline";

/// How the view lays out its rows.
#[derive(Copy, Clone)]
struct Geometry {
	line: f64,
	pad: f64,
	view: Rect,
	rows: Rect,
	size: f32,
}

impl Geometry {
	fn new(theme: &Theme, rect: Rect) -> Geometry {
		let (line, size) = match theme.type_style(STYLE) {
			Some(style) => (f64::from(style.size * style.line_height), style.size),
			None => (f64::from(theme.font_size.sm * 1.5), theme.font_size.sm),
		};
		let pad = f64::from(theme.spacing.s2);
		Geometry {
			line,
			pad,
			view: rect,
			rows: Rect::new(rect.x0, rect.y0 + pad, rect.x1, rect.y1 - pad),
			size,
		}
	}

	fn content(&self, lines: usize) -> f64 {
		lines as f64 * self.line
	}

	fn max_top(&self, lines: usize) -> f64 {
		(self.content(lines) - self.rows.height()).max(0.0)
	}

	fn top(&self, state: &LogState, lines: usize) -> f64 {
		let max = self.max_top(lines);
		if state.follow {
			max
		} else {
			f64::from(state.top).clamp(0.0, max)
		}
	}

	/// The line under window y `y`.
	fn line_at(&self, state: &LogState, lines: usize, y: f64) -> Option<usize> {
		if lines == 0 {
			return None;
		}
		let along = y - self.rows.y0 + self.top(state, lines);
		Some(((along / self.line).floor().max(0.0) as usize).min(lines - 1))
	}

	/// The lines that show, as an index range.
	fn visible(&self, state: &LogState, lines: usize) -> std::ops::Range<usize> {
		let top = self.top(state, lines);
		let first = (top / self.line).floor() as usize;
		let last = (((top + self.rows.height()) / self.line).ceil() as usize).min(lines);
		first.min(lines)..last
	}

	/// The "jump to latest" pill, at the end of the bottom edge.
	fn pill(&self, theme: &Theme, rtl: bool) -> Rect {
		let width = f64::from(theme.spacing.s14) * 3.0;
		let height = f64::from(theme.spacing.s6);
		let gap = f64::from(theme.spacing.s2);
		let y1 = self.view.y1 - gap;
		if rtl {
			Rect::new(
				self.view.x0 + gap,
				y1 - height,
				self.view.x0 + gap + width,
				y1,
			)
		} else {
			Rect::new(
				self.view.x1 - gap - width,
				y1 - height,
				self.view.x1 - gap,
				y1,
			)
		}
	}

	/// How many characters fit in a row.
	fn columns(&self) -> usize {
		let width = self.rows.width() - 2.0 * self.pad;
		(width / f64::from(self.size * MONO_ADVANCE_EM))
			.floor()
			.max(1.0) as usize
	}
}

/// `text` cut to `columns` characters, with an ellipsis when it was longer.
fn fit(text: &str, columns: usize) -> std::borrow::Cow<'_, str> {
	match text.char_indices().nth(columns) {
		None => std::borrow::Cow::Borrowed(text),
		Some(_) => {
			let end = text
				.char_indices()
				.nth(columns.saturating_sub(1))
				.map_or(text.len(), |(index, _)| index);
			std::borrow::Cow::Owned(format!("{}…", &text[..end]))
		}
	}
}

impl<Msg: 'static> LogView<Msg> {
	fn scroll_to(&self, cx: &mut EventCx<'_, Msg>, top: f64) {
		let lines = self.buffer.len();
		let geometry = Geometry::new(cx.theme(), cx.rect());
		let max = geometry.max_top(lines);
		let follow = top >= max - 0.5;
		let was = cx.state_mut::<LogState>().follow;
		let state = cx.state_mut::<LogState>();
		state.follow = follow;
		state.top = top.clamp(0.0, max) as f32;
		if was != follow
			&& let Some(on_follow_change) = &self.on_follow_change
		{
			cx.emit(on_follow_change(follow));
		}
		cx.request_repaint();
	}

	fn current_top(&self, cx: &mut EventCx<'_, Msg>) -> (Geometry, f64) {
		let geometry = Geometry::new(cx.theme(), cx.rect());
		let state = *cx.state_mut::<LogState>();
		let top = geometry.top(&state, self.buffer.len());
		(geometry, top)
	}

	fn select(&self, cx: &mut EventCx<'_, Msg>, y: f64, extend: bool) {
		let lines = self.buffer.len();
		let geometry = Geometry::new(cx.theme(), cx.rect());
		let state = cx.state_mut::<LogState>();
		let Some(line) = geometry.line_at(state, lines, y) else {
			return;
		};
		if !extend || state.anchor.is_none() {
			state.anchor = Some(line);
		}
		state.head = Some(line);
		cx.request_repaint();
	}

	fn key(&self, cx: &mut EventCx<'_, Msg>, key: &lintel_core::event::KeyEvent) {
		let lines = self.buffer.len();
		let (geometry, top) = self.current_top(cx);
		let page = geometry.rows.height() * 0.9;
		let ctrl = key.modifiers.ctrl && !key.modifiers.alt;
		match &key.key {
			Key::ArrowUp => self.scroll_to(cx, top - geometry.line),
			Key::ArrowDown => self.scroll_to(cx, top + geometry.line),
			Key::PageUp => self.scroll_to(cx, top - page),
			Key::PageDown => self.scroll_to(cx, top + page),
			Key::Home => self.scroll_to(cx, 0.0),
			Key::End => self.scroll_to(cx, geometry.max_top(lines)),
			Key::Escape => {
				let state = cx.state_mut::<LogState>();
				if state.anchor.is_none() {
					return;
				}
				state.anchor = None;
				state.head = None;
				cx.request_repaint();
			}
			Key::Character(text) if ctrl && text.eq_ignore_ascii_case("a") => {
				if lines > 0 {
					let state = cx.state_mut::<LogState>();
					state.anchor = Some(0);
					state.head = Some(lines - 1);
				}
				cx.request_repaint();
			}
			Key::Character(text) if ctrl && text.eq_ignore_ascii_case("c") => {
				if let Some(range) = cx.state_mut::<LogState>().selection() {
					cx.command(Command::SetClipboard(self.buffer.text_of(range)));
				}
			}
			_ => return,
		}
		cx.consume();
	}
}

impl<Msg: 'static> Widget<Msg> for LogView<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let geometry = Geometry::new(theme, Rect::new(0.0, 0.0, 0.0, 0.0));
		let width = bounds
			.known_width
			.or(bounds.max_width)
			.map_or(f64::from(theme.spacing.s14) * 6.0, f64::from);
		Size::new(width, geometry.line * 8.0 + 2.0 * geometry.pad)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rtl = cx.is_rtl();
		let state = cx.state::<LogState>().copied().unwrap_or_default();
		let style = cx.text_style(STYLE);
		let theme = cx.theme();
		let geometry = Geometry::new(theme, cx.rect());
		let radius = f64::from(theme.radius.md);
		let background = theme.surface.code;
		let border = if cx.interaction().focus_visible {
			theme.chrome.accent
		} else {
			theme.border.default
		};
		let selected = theme.chrome.accent_soft;
		let track = theme.border.subtle;
		let thumb = theme.border.strong;
		let pill_fill = theme.chrome.accent;
		let pill_text = theme.chrome.accent_contrast;
		let colours = [
			Severity::Debug.colour(theme),
			Severity::Info.colour(theme),
			Severity::Warning.colour(theme),
			Severity::Error.colour(theme),
		];
		let pill = geometry.pill(theme, rtl);
		let pad = geometry.pad;
		let lines = self.buffer.len();
		let columns = geometry.columns();
		let top = geometry.top(&state, lines);
		let selection = state.selection();
		let view = geometry.view;

		cx.fill(Shape::rounded(view, radius), background);
		cx.push_clip(Shape::rounded(view, radius));
		for index in geometry.visible(&state, lines) {
			let y = geometry.rows.y0 + index as f64 * geometry.line - top;
			let row = Rect::new(view.x0, y, view.x1, y + geometry.line);
			if selection
				.as_ref()
				.is_some_and(|range| range.contains(&index))
			{
				cx.fill(row, selected);
			}
			let Some((severity, text)) = self.buffer.line(index) else {
				continue;
			};
			if text.is_empty() {
				continue;
			}
			let colour = colours[match severity {
				Severity::Debug => 0,
				Severity::Info => 1,
				Severity::Warning => 2,
				Severity::Error => 3,
			}];
			cx.draw_text(
				&fit(&text, columns),
				&style,
				Rect::new(view.x0 + pad, y, view.x1 - pad, y + geometry.line),
				colour,
				TextAlign::Start,
			);
		}
		// A thin scroll thumb at the end edge.
		let max = geometry.max_top(lines);
		if max > 0.0 {
			let height = geometry.rows.height();
			let thumb_h = (height * height / geometry.content(lines)).max(height / 12.0);
			let thumb_y = geometry.rows.y0 + (height - thumb_h) * (top / max);
			let width = f64::from(2.0_f32);
			let edge = f64::from(2.0_f32);
			let x0 = if rtl {
				view.x0 + edge
			} else {
				view.x1 - edge - width
			};
			cx.fill(
				Shape::rounded(
					Rect::new(x0, geometry.rows.y0, x0 + width, geometry.rows.y1),
					width / 2.0,
				),
				track,
			);
			cx.fill(
				Shape::rounded(
					Rect::new(x0, thumb_y, x0 + width, thumb_y + thumb_h),
					width / 2.0,
				),
				thumb,
			);
		}
		cx.pop_clip();
		cx.stroke(
			Shape::rounded(view.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0), radius - 0.5),
			HAIRLINE,
			border,
		);
		if !state.follow {
			cx.fill(Shape::rounded(pill, pill.height() / 2.0), pill_fill);
			let small = cx.text_style("ui-xs");
			cx.draw_text(
				&t(msg::LOG_JUMP).resolve(),
				&small,
				pill,
				pill_text,
				TextAlign::Center,
			);
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::Wheel { delta } => {
				let (_, top) = self.current_top(cx);
				self.scroll_to(cx, top + delta.y);
				cx.consume();
			}
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				pos,
			} => {
				let (geometry, _) = self.current_top(cx);
				let following = cx.state_mut::<LogState>().follow;
				let pill = geometry.pill(
					cx.theme(),
					cx.direction() == lintel_i18n::Direction::RightToLeft,
				);
				if !following && pill.contains(*pos) {
					let max = geometry.max_top(self.buffer.len());
					self.scroll_to(cx, max);
				} else {
					self.select(cx, pos.y, false);
				}
				cx.consume();
			}
			WidgetEvent::PointerMove { pos } if cx.interaction().pressed => {
				self.select(cx, pos.y, true);
			}
			WidgetEvent::Key(key) if key.pressed => self.key(cx, key),
			_ => {}
		}
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let state = cx.state::<LogState>().copied().unwrap_or_default();
		let geometry = Geometry::new(cx.theme(), cx.rect());
		let lines = self.buffer.len();
		let top = geometry.top(&state, lines);
		let scale = cx.scale();
		let mut node = Node::new(Role::Log);
		node.set_label(self.label.resolve());
		node.set_value(tn(msg::LOG_LINES, lines as u64).resolve());
		node.set_scroll_y(top * scale);
		node.set_scroll_y_min(0.0);
		node.set_scroll_y_max(geometry.max_top(lines) * scale);
		let mut parts = Vec::new();
		for index in geometry.visible(&state, lines) {
			let Some((_, text)) = self.buffer.line(index) else {
				continue;
			};
			let y = geometry.rows.y0 + index as f64 * geometry.line - top;
			let mut line = Node::new(Role::Label);
			line.set_value(text);
			line.set_bounds(accesskit::Rect {
				x0: geometry.view.x0 * scale,
				y0: y.max(geometry.view.y0) * scale,
				x1: geometry.view.x1 * scale,
				y1: (y + geometry.line).min(geometry.view.y1) * scale,
			});
			parts.push((cx.id().part(1 + index as u64), line));
		}
		Some(Access { node, parts })
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.md
	}
}
