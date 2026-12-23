// The `Widget` trait and the contexts widgets measure, paint, handle events and describe themselves in.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The `Widget` trait and the contexts widgets measure, paint, handle events and describe
//! themselves in.
//!
//! A widget is a cheap value a view builds and core throws away at the next rebuild, so it holds
//! no mutable state of its own. It reads the message it should send from itself, and keeps
//! anything it must remember (a caret, an open flag) in the state map through its context.

use accesskit::Node;
use lintel_i18n::Direction;
use lintel_scene::image::{Image, ImageFilter};
use lintel_scene::paint::Gradient;
use lintel_scene::{Brush, Colour, DisplayList, GlyphRun, Shape};
use lintel_tokens::{Rgba, Theme};

use crate::anim::{AnimCx, Clock};
use crate::appearance::Appearance;
use crate::cursor::{CursorCx, CursorShape};
use crate::event::{Modifiers, WidgetEvent};
use crate::geometry::{Point, Rect, Size};
use crate::id::WidgetId;
use crate::state::{Interaction, ScrollState, StateMap, WindowState};
use crate::task::Command;
use crate::text_measure::{TextMeasure, TextStyle};

/// A solid display-list brush from a token colour.
pub fn brush(colour: Rgba) -> Brush {
	Brush::Solid(Colour::from_rgba8(colour.r, colour.g, colour.b, colour.a))
}

/// What a leaf is given to measure itself against.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Bounds {
	/// A width layout has already decided.
	pub known_width: Option<f32>,
	/// A height layout has already decided.
	pub known_height: Option<f32>,
	/// The widest the widget may be, when that is known: text wraps here.
	pub max_width: Option<f32>,
	/// Layout is asking for the widget's least width (its min-content contribution), not the
	/// width it would like. A widget that can break its content answers with the narrowest it
	/// can be; one that cannot ignores this.
	pub min_content: bool,
}

/// What a widget can read while it measures itself.
pub struct MeasureCx<'a> {
	pub(crate) text: &'a dyn TextMeasure,
	pub(crate) theme: &'a Theme,
	pub(crate) direction: Direction,
	pub(crate) appearance: &'a Appearance,
}

impl MeasureCx<'_> {
	/// The active theme.
	pub fn theme(&self) -> &Theme {
		self.theme
	}

	/// The reading direction.
	pub fn direction(&self) -> Direction {
		self.direction
	}

	/// The text style a design token names (`ui-base`, `app-heading`, ...), falling back to the
	/// base UI style if the theme lacks it.
	pub fn text_style(&self, token: &str) -> TextStyle {
		text_style(self.theme, token, self.direction, self.appearance)
	}

	/// The system's appearance: text scale, accent, reduced motion.
	pub fn appearance(&self) -> &Appearance {
		self.appearance
	}

	/// The size of `text` in `style`, wrapped at `max_width` when there is one.
	pub fn measure_text(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> Size {
		let (width, height) = self.text.measure_styled(text, style, max_width);
		Size::new(f64::from(width), f64::from(height))
	}
}

pub(crate) fn text_style(
	theme: &Theme,
	token: &str,
	direction: Direction,
	appearance: &Appearance,
) -> TextStyle {
	let mut style = base_text_style(theme, token, direction);
	let scale = appearance.clamped_text_scale();
	if (scale - 1.0).abs() > f32::EPSILON {
		style.size *= scale;
		style.line_height *= scale;
	}
	style
}

fn base_text_style(theme: &Theme, token: &str, direction: Direction) -> TextStyle {
	let rtl = direction == Direction::RightToLeft;
	match theme
		.type_style(token)
		.or_else(|| theme.type_style("ui-base"))
	{
		Some(style) => TextStyle::from_token(style, rtl),
		None => TextStyle {
			family: Default::default(),
			size: theme.font_size.base,
			weight: 400,
			line_height: theme.font_size.base * 1.45,
			rtl,
		},
	}
}

/// Where text sits inside the area it is drawn in.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
	/// At the start of the reading direction: left, or right in a right-to-left locale.
	#[default]
	Start,
	/// In the middle.
	Center,
	/// At the end of the reading direction.
	End,
}

/// What a widget paints with.
pub struct PaintCx<'a> {
	pub(crate) list: &'a mut DisplayList,
	pub(crate) rect: Rect,
	pub(crate) theme: &'a Theme,
	pub(crate) text: &'a dyn TextMeasure,
	pub(crate) direction: Direction,
	pub(crate) appearance: &'a Appearance,
	pub(crate) interaction: Interaction,
	pub(crate) window: WindowState,
	pub(crate) state: &'a StateMap,
	pub(crate) id: WidgetId,
	pub(crate) scroll: Option<ScrollInfo>,
	pub(crate) clock: Clock<'a>,
	pub(crate) mnemonics: bool,
}

impl AnimCx for PaintCx<'_> {
	fn frame_time(&self) -> std::time::Duration {
		self.clock.now
	}

	fn request_frame(&mut self) {
		self.clock.wanted.set(true);
	}

	fn reduced_motion(&self) -> bool {
		self.clock.reduced_motion
	}
}

impl PaintCx<'_> {
	/// How far this widget scrolls, when it is a scroll container: what a scrollbar draws from.
	pub fn scroll_info(&self) -> Option<ScrollInfo> {
		self.scroll
	}

	/// The widget's box in window coordinates.
	pub fn rect(&self) -> Rect {
		self.rect
	}

	/// The active theme: every colour and metric a widget paints with comes from here.
	pub fn theme(&self) -> &Theme {
		self.theme
	}

	/// The reading direction.
	pub fn direction(&self) -> Direction {
		self.direction
	}

	/// Whether the locale reads right to left.
	pub fn is_rtl(&self) -> bool {
		self.direction == Direction::RightToLeft
	}

	/// How the pointer and keyboard are interacting with this widget.
	pub fn interaction(&self) -> Interaction {
		self.interaction
	}

	/// Whether the shell shows popup surfaces. When it does, a menu paints its panels with
	/// [`popup`](PaintCx::popup); when it does not, it paints them inside the window.
	pub fn popups_supported(&self) -> bool {
		self.window.popups
	}

	/// Paints one popup. `paint` draws the content in window coordinates (where `spec.preferred()`
	/// is, or where the widget last saw the popup land) and the shell shows that part of the list
	/// in a surface of its own.
	pub fn popup(
		&mut self,
		spec: crate::popup::PopupSpec,
		content: Rect,
		paint: impl FnOnce(&mut PaintCx<'_>),
	) {
		let mut list = DisplayList::new();
		{
			let mut inner = PaintCx {
				mnemonics: self.mnemonics,
				list: &mut list,
				rect: content,
				theme: self.theme,
				text: self.text,
				direction: self.direction,
				appearance: self.appearance,
				interaction: self.interaction,
				window: self.window,
				state: self.state,
				id: self.id,
				scroll: None,
				clock: self.clock,
			};
			paint(&mut inner);
		}
		self.clock
			.popups
			.borrow_mut()
			.push(crate::popup::PopupFrame {
				spec,
				content,
				list,
			});
	}

	/// The window's own state (focused, maximised).
	pub fn window(&self) -> WindowState {
		self.window
	}

	/// This widget's id.
	pub fn id(&self) -> WidgetId {
		self.id
	}

	/// This widget's remembered state of type `T`, if it has any yet.
	pub fn state<T: 'static>(&self) -> Option<&T> {
		self.state.get::<T>(self.id)
	}

	/// The text style a design token names.
	pub fn text_style(&self, token: &str) -> TextStyle {
		text_style(self.theme, token, self.direction, self.appearance)
	}

	/// The system's appearance: text scale, accent, reduced motion.
	pub fn appearance(&self) -> &Appearance {
		self.appearance
	}

	/// The accent: the system's when it has one, else the theme's.
	pub fn accent(&self) -> Rgba {
		self.appearance
			.accent_colour()
			.unwrap_or(self.theme.chrome.accent)
	}

	/// The size of `text` in `style`, wrapped at `max_width` when there is one: what
	/// [`MeasureCx::measure_text`] answers while painting, so a widget can fit or shorten text to the
	/// box it was given (an ellipsis) without having measured it in layout.
	pub fn measure_text(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> Size {
		let (width, height) = self.text.measure_styled(text, style, max_width);
		Size::new(f64::from(width), f64::from(height))
	}

	/// Fills a shape with a token colour.
	pub fn fill(&mut self, shape: impl Into<Shape>, colour: Rgba) {
		self.list.fill(shape, brush(colour));
	}

	/// Fills a shape with any brush: a gradient, say. Colours and gradient stops are the brush's
	/// own, so unlike [`fill`](PaintCx::fill) nothing here comes from the theme.
	pub fn fill_brush(&mut self, shape: impl Into<Shape>, brush: impl Into<Brush>) {
		self.list.fill(shape, brush);
	}

	/// Fills a shape with a linear gradient from `from` to `to` (window coordinates) through
	/// `stops`, each an offset from 0 to 1 and a token colour. Colour before the first stop and
	/// after the last is the first's and the last's. One stop is a solid fill and none paints nothing.
	pub fn fill_linear_gradient(
		&mut self,
		shape: impl Into<Shape>,
		from: Point,
		to: Point,
		stops: &[(f32, Rgba)],
	) {
		match stops {
			[] => return,
			[(_, only)] => return self.fill(shape, *only),
			_ => {}
		}
		let gradient = Gradient::new_linear(from, to).with_stops(
			stops
				.iter()
				.map(|(at, colour)| {
					(
						*at,
						Colour::from_rgba8(colour.r, colour.g, colour.b, colour.a),
					)
				})
				.collect::<Vec<_>>()
				.as_slice(),
		);
		self.list.fill(shape, Brush::Gradient(gradient));
	}

	/// Draws a picture stretched to `dest`, resampled smoothly (see [`ImageFilter::Smooth`]). The
	/// picture is drawn as it is, with no tint and whatever the theme, and it obeys the clips and
	/// opacity layers around it like any other paint.
	pub fn image(&mut self, image: &Image, dest: Rect) {
		self.list.image(image.clone(), dest);
	}

	/// Draws a picture stretched to `dest`, resampled with `filter`.
	pub fn image_with(&mut self, image: &Image, dest: Rect, filter: ImageFilter) {
		self.list.image_with(image.clone(), dest, filter);
	}

	/// Strokes a shape with a token colour.
	pub fn stroke(&mut self, shape: impl Into<Shape>, width: f64, colour: Rgba) {
		self.list.stroke(shape, width, brush(colour));
	}

	/// Starts clipping to a shape.
	pub fn push_clip(&mut self, shape: impl Into<Shape>) {
		self.list.push_clip(shape);
	}

	/// Ends the last clip.
	pub fn pop_clip(&mut self) {
		self.list.pop_clip();
	}

	/// Starts an opacity layer.
	pub fn push_layer(&mut self, opacity: f32) {
		self.list.push_layer(opacity);
	}

	/// Ends the last opacity layer.
	pub fn pop_layer(&mut self) {
		self.list.pop_layer();
	}

	/// Whether Alt is held, so mnemonics are underlined.
	pub fn show_mnemonics(&self) -> bool {
		self.mnemonics
	}

	/// Underlines the first `letter` of `text` (either case) where
	/// [`draw_text`](PaintCx::draw_text) with the same arguments draws it, while Alt is held.
	/// Nothing is drawn when the text does not have the letter.
	pub fn draw_mnemonic(
		&mut self,
		text: &str,
		style: &TextStyle,
		area: Rect,
		colour: Rgba,
		align: TextAlign,
		letter: char,
	) {
		if !self.mnemonics {
			return;
		}
		let same = |found: char| found.to_lowercase().eq(letter.to_lowercase());
		let Some((at, found)) = text.char_indices().find(|(_, found)| same(*found)) else {
			return;
		};
		let max_width = Some(area.width() as f32);
		let (width, height) = self.text.measure_styled(text, style, max_width);
		let (width, height) = (f64::from(width), f64::from(height));
		let rtl = self.is_rtl();
		let x = match (align, rtl) {
			(TextAlign::Center, _) => area.x0 + (area.width() - width) / 2.0,
			(TextAlign::Start, false) | (TextAlign::End, true) => area.x0,
			(TextAlign::Start, true) | (TextAlign::End, false) => area.x1 - width,
		};
		let y = area.y0 + (area.height() - height) / 2.0;
		// The line the letter is on, from the shaped runs: a wrapped label has more than one.
		let runs = self.text.glyph_runs(text, style, max_width);
		let tolerance = line_tolerance(style);
		let baseline = runs
			.iter()
			.find(|run| run.text_range.contains(&at))
			.map(|run| run.origin.y);
		let (start, baseline) = match baseline {
			Some(baseline) => (
				runs.iter()
					.filter(|run| (run.origin.y - baseline).abs() < tolerance)
					.map(|run| run.text_range.start)
					.min()
					.unwrap_or(0),
				baseline,
			),
			// A measurer that draws no glyphs, as a test's may: one line.
			None => (0, height * 0.8),
		};
		let measured = |part: &str| f64::from(self.text.measure_styled(part, style, None).0);
		let through = measured(&text[start..at + found.len_utf8()]);
		let letter_width = measured(&text[at..at + found.len_utf8()]);
		let line = measured(text.get(start..).unwrap_or("")).min(width);
		let shift = match align {
			TextAlign::Start => 0.0,
			TextAlign::Center => (width - line) / 2.0,
			TextAlign::End => width - line,
		};
		// An ASCII letter is in a left-to-right run even in a right-to-left locale.
		let left = if rtl && !found.is_ascii() {
			x + width - shift - through
		} else {
			x + shift + through - letter_width
		};
		let top = (y + baseline + 2.0).round();
		self.fill(
			Shape::Rect(Rect::new(left, top, left + letter_width, top + 1.0)),
			colour,
		);
	}

	/// Draws `text` inside `area`, centred vertically and placed horizontally by `align`
	/// (start meaning the right in a right-to-left locale). Wraps at the area's width.
	pub fn draw_text(
		&mut self,
		text: &str,
		style: &TextStyle,
		area: Rect,
		colour: Rgba,
		align: TextAlign,
	) {
		let max_width = Some(area.width() as f32);
		let (width, height) = self.text.measure_styled(text, style, max_width);
		let (width, height) = (f64::from(width), f64::from(height));
		let rtl = self.is_rtl();
		let x = match (align, rtl) {
			(TextAlign::Center, _) => area.x0 + (area.width() - width) / 2.0,
			(TextAlign::Start, false) | (TextAlign::End, true) => area.x0,
			(TextAlign::Start, true) | (TextAlign::End, false) => area.x1 - width,
		};
		let y = area.y0 + (area.height() - height) / 2.0;
		let paint = brush(colour);
		let runs = self.text.glyph_runs(text, style, max_width);
		// A shaper puts every line of a wrapped paragraph at the start; the alignment places the
		// block, so each shorter line moves by its share of the room the longest one leaves.
		let shifts = if align == TextAlign::Start {
			Vec::new()
		} else {
			line_shifts(self.text, text, style, &runs, width, align)
		};
		let tolerance = line_tolerance(style);
		for run in runs {
			let line = shifts
				.iter()
				.find(|(baseline, _)| (baseline - run.origin.y).abs() < tolerance);
			let shift = line.map_or(0.0, |(_, shift)| *shift);
			// The shaper lays a right-to-left line out from the block's right edge.
			let shift = if rtl { -shift } else { shift };
			self.list.glyphs(GlyphRun {
				brush: paint.clone(),
				..run.translated(x + shift, y)
			});
		}
	}
}

/// How far apart two runs' baselines may be and still be on one line: a run in a fallback font
/// sits a pixel off, and the next line is a whole line height away.
fn line_tolerance(style: &TextStyle) -> f64 {
	f64::from(style.line_height) / 2.0
}

/// For a wrapped paragraph of more than one line, how far each line (by its baseline) moves
/// toward the end of a block `block` wide to sit centred or at the end. The line's width is
/// measured from the text its runs cover, without its trailing spaces.
fn line_shifts(
	measure: &dyn TextMeasure,
	text: &str,
	style: &TextStyle,
	runs: &[GlyphRun],
	block: f64,
	align: TextAlign,
) -> Vec<(f64, f64)> {
	let tolerance = line_tolerance(style);
	let mut lines: Vec<(f64, usize, usize)> = Vec::new();
	for run in runs {
		let range = &run.text_range;
		match lines
			.iter_mut()
			.find(|(baseline, ..)| (*baseline - run.origin.y).abs() < tolerance)
		{
			Some(line) => {
				line.1 = line.1.min(range.start);
				line.2 = line.2.max(range.end);
			}
			None => lines.push((run.origin.y, range.start, range.end)),
		}
	}
	if lines.len() < 2 {
		return Vec::new();
	}
	lines
		.into_iter()
		.map(|(baseline, start, end)| {
			let line = text.get(start..end).unwrap_or("").trim_end();
			let width = f64::from(measure.measure_styled(line, style, None).0);
			let room = (block - width).max(0.0);
			let shift = if align == TextAlign::Center {
				room / 2.0
			} else {
				room
			};
			(baseline, shift)
		})
		.collect()
}

/// Which directions a scroll container scrolls in.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ScrollAxis {
	/// Up and down only.
	#[default]
	Vertical,
	/// Along the reading direction only.
	Horizontal,
	/// Both.
	Both,
}

impl ScrollAxis {
	/// Whether the container scrolls up and down.
	pub fn has_vertical(self) -> bool {
		matches!(self, ScrollAxis::Vertical | ScrollAxis::Both)
	}

	/// Whether the container scrolls sideways.
	pub fn has_horizontal(self) -> bool {
		matches!(self, ScrollAxis::Horizontal | ScrollAxis::Both)
	}
}

/// How far a `Scroll` can scroll. An axis the container does not scroll along reports a content
/// as large as its viewport, so its farthest offset is zero.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct ScrollInfo {
	/// The visible height.
	pub viewport: f32,
	/// The height of everything inside.
	pub content: f32,
	/// The visible width.
	pub viewport_width: f32,
	/// The width of everything inside.
	pub content_width: f32,
}

impl ScrollInfo {
	/// The farthest the content can be scrolled up.
	pub fn max_offset(self) -> f32 {
		(self.content - self.viewport).max(0.0)
	}

	/// The farthest the content can be scrolled sideways.
	pub fn max_offset_x(self) -> f32 {
		(self.content_width - self.viewport_width).max(0.0)
	}
}

/// What an event handler asked for; core acts on it once the handler returns.
pub(crate) struct Effects<Msg> {
	pub messages: Vec<Msg>,
	pub commands: Vec<Command>,
	pub consumed: bool,
	pub focus: Option<FocusRequest>,
	pub repaint: bool,
	pub frame: bool,
	pub relayout: bool,
	pub replace: bool,
}

impl<Msg> Default for Effects<Msg> {
	fn default() -> Self {
		Effects {
			messages: Vec::new(),
			commands: Vec::new(),
			consumed: false,
			focus: None,
			repaint: false,
			frame: false,
			relayout: false,
			replace: false,
		}
	}
}

/// A change of focus a widget asked for.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FocusRequest {
	/// Focus this widget, with the ring showing.
	Widget(WidgetId),
	/// Focus the next focusable widget in tab order.
	Next,
	/// Focus the previous focusable widget in tab order.
	Previous,
	/// Focus nothing.
	Clear,
	/// Give the focus back to what had it before the most recent overlay that took it (see
	/// [`Overlay::take_focus`](crate::overlay::Overlay::take_focus)) opened, if that is still there.
	Restore,
}

/// What a widget can read and ask for while it handles an event.
pub struct EventCx<'a, Msg> {
	pub(crate) id: WidgetId,
	pub(crate) rect: Rect,
	pub(crate) theme: &'a Theme,
	pub(crate) direction: Direction,
	pub(crate) appearance: &'a Appearance,
	pub(crate) interaction: Interaction,
	pub(crate) window: WindowState,
	pub(crate) modifiers: Modifiers,
	pub(crate) state: &'a mut StateMap,
	pub(crate) children: &'a [WidgetId],
	pub(crate) stops: &'a [WidgetId],
	pub(crate) origin: Option<WidgetId>,
	pub(crate) scroll: Option<ScrollInfo>,
	pub(crate) text: &'a dyn TextMeasure,
	pub(crate) focused: Option<WidgetId>,
	pub(crate) rects: &'a dyn Fn(WidgetId) -> Option<Rect>,
	pub(crate) now: std::time::Duration,
	pub(crate) reduced_motion: bool,
	pub(crate) click_count: u8,
	pub(crate) pointer: Option<Point>,
	pub(crate) out: &'a mut Effects<Msg>,
}

impl<Msg> AnimCx for EventCx<'_, Msg> {
	fn frame_time(&self) -> std::time::Duration {
		self.now
	}

	fn request_frame(&mut self) {
		self.out.frame = true;
	}

	fn reduced_motion(&self) -> bool {
		self.reduced_motion
	}
}

impl<Msg> EventCx<'_, Msg> {
	/// Sends `message` to the app's `update`.
	pub fn emit(&mut self, message: Msg) {
		self.out.messages.push(message);
	}

	/// Asks the shell for something.
	pub fn command(&mut self, command: Command) {
		self.out.commands.push(command);
	}

	/// Stops the event reaching this widget's ancestors. A pointer press must be consumed for the
	/// widget to receive the release and the click.
	pub fn consume(&mut self) {
		self.out.consumed = true;
	}

	/// This widget's id.
	pub fn id(&self) -> WidgetId {
		self.id
	}

	/// The widget's box in window coordinates.
	pub fn rect(&self) -> Rect {
		self.rect
	}

	/// The active theme.
	pub fn theme(&self) -> &Theme {
		self.theme
	}

	/// The reading direction.
	pub fn direction(&self) -> Direction {
		self.direction
	}

	/// How the pointer and keyboard are interacting with this widget.
	pub fn interaction(&self) -> Interaction {
		self.interaction
	}

	/// The window's own state.
	pub fn window(&self) -> WindowState {
		self.window
	}

	/// The modifier keys held now: Shift and Ctrl for a click that extends or toggles a selection.
	pub fn modifiers(&self) -> Modifiers {
		self.modifiers
	}

	/// The system's appearance: text scale, accent, reduced motion.
	pub fn appearance(&self) -> &Appearance {
		self.appearance
	}

	/// How many presses of this button have landed on this widget in a row: 1 for a single press,
	/// 2 for the second press of a double click, 3 for a triple click. Presses count when each
	/// comes within [`DOUBLE_CLICK`](crate::event::DOUBLE_CLICK) and
	/// [`DOUBLE_CLICK_SLOP`](crate::event::DOUBLE_CLICK_SLOP) of the last, on the runtime's clock.
	/// Valid while handling `PointerDown`, `PointerUp` and `Click`; 0 for every other event.
	pub fn click_count(&self) -> u8 {
		self.click_count
	}

	/// Where the pointer is, in window coordinates, while it is over the window. A wheel event
	/// carries no position of its own; this answers it for every event.
	pub fn pointer(&self) -> Option<Point> {
		self.pointer
	}

	/// The widget with the keyboard focus, whoever it is: a layer can give it back later.
	pub fn focused(&self) -> Option<WidgetId> {
		self.focused
	}

	/// The box of another widget in window coordinates, as of the last layout: an opener can
	/// anchor a popup to a widget it does not own.
	pub fn rect_of(&self, id: WidgetId) -> Option<Rect> {
		(self.rects)(id)
	}

	/// The text measurer, for widgets that place a caret.
	pub fn text(&self) -> &dyn TextMeasure {
		self.text
	}

	/// The ids of this widget's children, in tree order, for a composite that moves focus among
	/// them with the arrow keys.
	pub fn children(&self) -> &[WidgetId] {
		self.children
	}

	/// The enabled focusable widgets inside this one, in tree order, for a widget that is
	/// [`roving_focus`](Widget::roving_focus); empty for any other.
	pub fn stops(&self) -> &[WidgetId] {
		self.stops
	}

	/// For a widget that is [`roving_focus`](Widget::roving_focus): the widget that had the focus
	/// when it last moved into the group from outside, so the group can give it back with
	/// [`FocusRequest::Widget`]. `None` when the focus has not come from another widget, and for
	/// any other widget.
	pub fn roving_origin(&self) -> Option<WidgetId> {
		self.origin
	}

	/// This widget's remembered state of type `T`, created with its default the first time.
	pub fn state_mut<T: Default + 'static>(&mut self) -> &mut T {
		self.state.get_mut::<T>(self.id)
	}

	/// Another widget's remembered state, such as a child's.
	pub fn state_of<T: Default + 'static>(&mut self, id: WidgetId) -> &mut T {
		self.state.get_mut::<T>(id)
	}

	/// Moves the keyboard focus, with the ring showing.
	pub fn request_focus(&mut self, request: FocusRequest) {
		self.out.focus = Some(request);
	}

	/// Asks for a new frame: the widget's look changed but not its size.
	pub fn request_repaint(&mut self) {
		self.out.repaint = true;
	}

	/// Asks for a layout pass: the widget's size may have changed.
	pub fn request_layout(&mut self) {
		self.out.relayout = true;
	}

	/// How far this widget scrolls, when it is a scroll container.
	pub fn scroll_info(&self) -> Option<ScrollInfo> {
		self.scroll
	}

	/// Scrolls a scroll container by `delta` logical pixels (positive reveals what is below),
	/// clamped to its content. Returns whether it moved.
	pub fn scroll_by(&mut self, delta: f32) -> bool {
		let Some(info) = self.scroll else {
			return false;
		};
		let state = self.state.get_mut::<ScrollState>(self.id);
		let next = (state.offset + delta).clamp(0.0, info.max_offset());
		if (next - state.offset).abs() < f32::EPSILON {
			return false;
		}
		state.offset = next;
		self.out.replace = true;
		true
	}

	/// Scrolls a container sideways by `delta` logical pixels along the reading direction
	/// (positive reveals what lies toward the end: to the right, or to the left in right to left),
	/// clamped to its content. Returns whether it moved. A container that does not scroll
	/// sideways never moves.
	pub fn scroll_by_x(&mut self, delta: f32) -> bool {
		let Some(info) = self.scroll else {
			return false;
		};
		let state = self.state.get_mut::<ScrollState>(self.id);
		let next = (state.offset_x + delta).clamp(0.0, info.max_offset_x());
		if (next - state.offset_x).abs() < f32::EPSILON {
			return false;
		}
		state.offset_x = next;
		self.out.replace = true;
		true
	}
}

/// What a widget can read while it describes itself to assistive technology.
pub struct AccessCx<'a> {
	pub(crate) id: WidgetId,
	pub(crate) rect: Rect,
	pub(crate) interaction: Interaction,
	pub(crate) theme: &'a Theme,
	pub(crate) direction: Direction,
	pub(crate) appearance: &'a Appearance,
	pub(crate) state: &'a StateMap,
	pub(crate) scale: f64,
	pub(crate) window: WindowState,
	pub(crate) scroll: Option<ScrollInfo>,
}

impl AccessCx<'_> {
	/// This widget's id.
	pub fn id(&self) -> WidgetId {
		self.id
	}

	/// The widget's box in logical window coordinates.
	pub fn rect(&self) -> Rect {
		self.rect
	}

	/// The widget's box in physical pixels, as the accessibility tree wants it.
	pub fn physical_rect(&self) -> Rect {
		scale_rect(self.rect, self.scale)
	}

	/// The scale factor from logical to physical pixels.
	pub fn scale(&self) -> f64 {
		self.scale
	}

	/// How the pointer and keyboard are interacting with this widget.
	pub fn interaction(&self) -> Interaction {
		self.interaction
	}

	/// The active theme.
	pub fn theme(&self) -> &Theme {
		self.theme
	}

	/// The reading direction.
	pub fn direction(&self) -> Direction {
		self.direction
	}

	/// The system's appearance: text scale, accent, reduced motion.
	pub fn appearance(&self) -> &Appearance {
		self.appearance
	}

	/// The window's own state (focused, maximised, as the shell last reported it), so a widget
	/// can name itself by it: the maximise button reads "Restore" while the window is maximised.
	pub fn window(&self) -> WindowState {
		self.window
	}

	/// This widget's remembered state of type `T`, if it has any yet.
	pub fn state<T: 'static>(&self) -> Option<&T> {
		self.state.get::<T>(self.id)
	}

	/// How far this widget scrolls, when it is a scroll container.
	pub fn scroll_info(&self) -> Option<ScrollInfo> {
		self.scroll
	}
}

pub(crate) fn scale_rect(rect: Rect, scale: f64) -> Rect {
	Rect::new(
		rect.x0 * scale,
		rect.y0 * scale,
		rect.x1 * scale,
		rect.y1 * scale,
	)
}

/// What a widget tells assistive technology: its node, and extra nodes that are its children but
/// not widgets (the text run inside a text field).
pub struct Access {
	/// The widget's node. Core sets its bounds, children and the actions focus needs.
	pub node: Node,
	/// Extra child nodes, by id: `cx.id().part(n)` makes one.
	pub parts: Vec<(WidgetId, Node)>,
}

impl Access {
	/// A node with no extra parts.
	pub fn new(node: Node) -> Access {
		Access {
			node,
			parts: Vec::new(),
		}
	}
}

/// A thing a view can put on screen.
pub trait Widget<Msg>: 'static {
	/// The size of a leaf, from its content. Containers are sized by layout and are not asked.
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::ZERO
	}

	/// Paints the widget into the display list. Children are painted after it, and the focus
	/// ring after them, by core.
	fn paint(&self, _cx: &mut PaintCx<'_>) {}

	/// Reacts to an event routed to it.
	fn event(&self, _cx: &mut EventCx<'_, Msg>, _event: &WidgetEvent) {}

	/// The cursor this widget wants with the pointer at `pos` (window coordinates). Core asks the
	/// widget holding a pressed pointer first, otherwise the innermost widget under the pointer
	/// and then its ancestors; the first `Some` wins, and `Default` is the fallback. Core asks
	/// again after every pointer, key and rebuild event, so what a widget reads from its state or
	/// the held modifiers is current.
	fn cursor(&self, _cx: &CursorCx<'_>, _pos: Point) -> Option<CursorShape> {
		None
	}

	/// Describes the widget to assistive technology. `None` leaves it out of the tree and lifts
	/// its children into the nearest ancestor that has a node. Every focusable widget must
	/// return a node with a name.
	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		None
	}

	/// Whether Enter presses this widget when nothing else takes it (see
	/// [`Button`](crate::reference::Button) and the toolkit's button).
	fn is_default_button(&self) -> bool {
		false
	}

	/// Whether Enter is this widget's own while it, or something inside it, has the focus, even
	/// when the widget does nothing with a particular press: the default button stays unpressed.
	fn keeps_enter(&self) -> bool {
		false
	}

	/// The letter that, with Alt, presses the widget. The widget underlines it while Alt is
	/// held ([`PaintCx::draw_mnemonic`]) and tells assistive technology of it.
	fn mnemonic(&self) -> Option<char> {
		None
	}

	/// Whether pressing the mnemonic also moves the focus to the widget, as it does for a choice.
	fn mnemonic_focuses(&self) -> bool {
		false
	}

	/// Whether Tab reaches the widget.
	fn focusable(&self) -> bool {
		false
	}

	/// Whether the widget is a fallback Tab stop: Tab and a focus region reach it only when nothing
	/// focusable is inside it, and it draws no focus ring (a scroll view over a page of text, which
	/// scrolls with the arrow keys). A ring around a whole viewport is a web habit; the control
	/// inside is what shows the focus.
	fn focus_fallback(&self) -> bool {
		false
	}

	/// Whether the widget shows where its focus is itself, on one of its parts (the highlighted row
	/// of a list or sidebar), so core draws no ring around the whole widget.
	fn draws_own_focus(&self) -> bool {
		false
	}

	/// Whether the pointer can hit the widget. Decoration returns false so a click falls through
	/// to what is beneath.
	fn hit_testable(&self) -> bool {
		true
	}

	/// The corner radius of the widget's focus ring, before the ring's own offset.
	fn focus_radius(&self, _theme: &Theme) -> f32 {
		0.0
	}

	/// Whether the widget takes text from an input method while focused.
	fn wants_ime(&self) -> bool {
		false
	}

	/// Whether the widget's focusable descendants share one Tab stop (a toolbar): Tab visits the one
	/// that last had the focus, or the first, and the next Tab leaves the group. The widget moves the
	/// focus among them itself with the keys it likes, from [`EventCx::stops`].
	fn roving_focus(&self) -> bool {
		false
	}

	/// Whether the widget clips its children and scrolls them (vertically unless
	/// [`scroll_axis`](Widget::scroll_axis) says otherwise).
	fn scrolls(&self) -> bool {
		false
	}

	/// Which directions a widget that [`scrolls`](Widget::scrolls) scrolls in.
	fn scroll_axis(&self) -> ScrollAxis {
		ScrollAxis::Vertical
	}
}

/// The point at the centre of a rectangle.
pub(crate) fn centre(rect: Rect) -> Point {
	Point::new((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0)
}
