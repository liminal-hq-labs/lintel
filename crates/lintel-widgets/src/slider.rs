// The slider: a number chosen by dragging a thumb along a track.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The slider: a number chosen by dragging a thumb along a track.
//!
//! The app owns the number. The slider shows it, and sends it back as the thumb moves
//! (`on_change`, at most once a frame while dragging, and on each key) and once it has settled
//! (`on_commit`, on release, and on each key, wheel notch and double-click), so an app can draw
//! a cheap draft while the thumb moves and do the real work on the commit.
//!
//! - **Track:** 4 px of `border.default` with the part from the minimum (or from the detent) to the
//!   value filled in the accent colour, and a 14 px thumb. The minimum is at the start side, so it
//!   mirrors in a right-to-left locale. Ticks sit under the track, with optional labels.
//! - **Pointer:** a press on the thumb grabs it where it was pressed; a press on the track moves the
//!   thumb there and starts a drag. A detent catches the thumb within 2 px while it is dragged. A
//!   double-click sends the `reset_to` value; Escape in a drag puts the value back. The cursor is
//!   `Grab` over the thumb and `Grabbing` while dragging it.
//! - **Keys:** Left and Down step down, Right and Up step up (Left and Right swap in a right-to-left
//!   locale); Shift with an arrow and Page Up and Page Down take the big step; Home and End go to the
//!   ends. The wheel steps only while the slider has the focus.
//! - **Label:** without [`Slider::label_inline`] the label is only the accessible name. With it the
//!   slider draws the label before the track when it fits in the width asked for, and above the
//!   track when it does not, so a long translation falls back without the app measuring text.
//! - **Pair:** [`slider_with_field`] puts a [`NumberField`] after the slider (and an optional element
//!   after that, such as a reset button) in one row, aligned to the track's row in both label forms.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use accesskit::{Action, Node, Orientation, Role};
use lintel_core::anim::AnimCx;
use lintel_core::cursor::{CursorCx, CursorShape};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Rect, Size};
use lintel_core::layout::{Align, Dim, Padding, Space, column, row};
use lintel_core::text_measure::TextStyle;
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::{UiText, msg, t};
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::control::{self, HAIRLINE};
use crate::number_field::NumberField;

/// The height of the track's row, thumb included: the row Platen's adjustments use.
const ROW: f64 = 28.0;
/// The thumb's diameter.
const THUMB: f64 = 14.0;
/// The track's thickness.
const TRACK: f64 = 4.0;
/// How near, in pixels, the thumb must be to the detent to be caught by it.
const CATCH: f64 = 2.0;
/// The narrowest a track may be before an inline label gives way to a label above.
const MIN_TRACK: f64 = 64.0;
/// The width a slider asks for when layout gives it none.
const PREFERRED_TRACK: f64 = 160.0;
/// The reference marker: across the track.
const MARKER: (f64, f64) = (2.0, 8.0);
/// The detent's own mark: a hairline reaching past the track.
const NOTCH_HEIGHT: f64 = 10.0;
/// A tick under the track.
const TICK_HEIGHT: f64 = 4.0;
/// How many steps a big step is, when `big_step` is not set: a tenth of the range.
const BIG_FRACTION: f64 = 10.0;
/// The width of the number field in a pair.
const FIELD_WIDTH: f32 = 88.0;

/// Rounds away the noise a sum of steps leaves (0.1 + 0.2).
fn clean(value: f64) -> f64 {
	let rounded = (value * 1e9).round() / 1e9;
	if rounded == 0.0 { 0.0 } else { rounded }
}

/// Where the label is drawn.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Form {
	/// Nowhere: the app draws it.
	Plain,
	/// Before the track, on its row.
	Inline,
	/// On a line above the track.
	Above,
}

/// What the text says about the layout, measured where text can be measured and remembered for the
/// events and the cursor, which cannot.
#[derive(Copy, Clone, Debug)]
struct Fit {
	/// The label's one-line width is within the width `label_inline` asked for.
	fits: bool,
	/// The label's height when it is drawn above the track at the width it was given.
	label_height: f64,
	/// The room under the track's row: tick labels, or the pair's alignment inset.
	below: f64,
}

/// Where the parts of a slider are inside its box.
#[derive(Copy, Clone, Debug)]
struct Geometry {
	/// The label's box, when the slider draws it.
	label: Option<Rect>,
	/// The track's horizontal extent: the thumb's centre travels `THUMB / 2` inside it.
	track: Rect,
	/// The top of the track's row, and the middle of the track.
	row_top: f64,
	centre: f64,
}

/// What a drag remembers between events.
#[derive(Clone, Debug, Default)]
struct Drag {
	dragging: bool,
	/// From the pointer to the thumb's centre where the thumb was grabbed.
	grab: f64,
	/// The value when the press landed.
	start: f64,
	/// The value under the thumb now, drawn while dragging.
	value: f64,
	/// The last value sent through `on_change`, and the frame it went in.
	sent: Option<f64>,
	sent_at: Option<Duration>,
	/// The app has been sent a value during this drag.
	changed: bool,
}

/// A number the app owns, chosen by dragging a thumb.
pub struct Slider<Msg> {
	label: UiText,
	value: f64,
	min: f64,
	max: f64,
	step: f64,
	big_step: Option<f64>,
	ticks: Vec<(f64, Option<UiText>)>,
	detent: Option<f64>,
	reset_to: Option<f64>,
	marker: Option<(f64, UiText)>,
	inline: Option<f64>,
	value_text: Option<UiText>,
	invalid: bool,
	paired: bool,
	on_change: Option<Rc<dyn Fn(f64) -> Msg>>,
	on_commit: Option<Rc<dyn Fn(f64) -> Msg>>,
	fit: Cell<Option<Fit>>,
}

impl<Msg: 'static> Slider<Msg> {
	/// A slider named `label` (what the number is) holding `value` between `min` and `max`.
	pub fn new(label: UiText, value: f64, min: f64, max: f64) -> Slider<Msg> {
		let (min, max) = if min <= max { (min, max) } else { (max, min) };
		Slider {
			label,
			value,
			min,
			max,
			step: 1.0,
			big_step: None,
			ticks: Vec::new(),
			detent: None,
			reset_to: None,
			marker: None,
			inline: None,
			value_text: None,
			invalid: false,
			paired: false,
			on_change: None,
			on_commit: None,
			fit: Cell::new(None),
		}
	}

	/// How far an arrow key or a wheel notch moves the number, and the grid it snaps to while
	/// dragging (from the minimum). 1 by default; 0 or less turns snapping off.
	pub fn step(mut self, step: f64) -> Slider<Msg> {
		self.step = step;
		self
	}

	/// How far Shift with an arrow and the Page keys move it (a tenth of the range by default).
	pub fn big_step(mut self, step: f64) -> Slider<Msg> {
		self.big_step = Some(step);
		self
	}

	/// Marks under the track, each with an optional label under the mark.
	pub fn ticks(mut self, ticks: Vec<(f64, Option<UiText>)>) -> Slider<Msg> {
		self.ticks = ticks;
		self
	}

	/// A value the thumb catches within 2 px of while it is dragged, and the value the fill starts
	/// from (so a range from -100 to 100 fills from 0).
	pub fn detent(mut self, value: f64) -> Slider<Msg> {
		self.detent = Some(value);
		self
	}

	/// The value a double-click returns to, sent through `on_change` and `on_commit`.
	pub fn reset_to(mut self, value: f64) -> Slider<Msg> {
		self.reset_to = Some(value);
		self
	}

	/// A reference mark across the track at `value`, drawn under the thumb, with a name that joins
	/// the slider's description ("Auto: 12"). The detent does not catch on it.
	pub fn marker(mut self, value: f64, name: UiText) -> Slider<Msg> {
		self.marker = Some((value, name));
		self
	}

	/// Draws the label: before the track when its one-line width fits in `width` (and the track keeps
	/// a usable length), on a line above the track otherwise.
	pub fn label_inline(mut self, width: f64) -> Slider<Msg> {
		self.inline = Some(width);
		self
	}

	/// What assistive technology reads as the value, for example "Brightness 20". The number is read
	/// when this is not set.
	pub fn value_text(mut self, text: UiText) -> Slider<Msg> {
		self.value_text = Some(text);
		self
	}

	/// Whether the value is in error: the fill and the thumb's edge take the error tone.
	pub fn invalid(mut self, invalid: bool) -> Slider<Msg> {
		self.invalid = invalid;
		self
	}

	/// What the app receives for every value the thumb passes while dragging (at most once a frame)
	/// and for each key.
	pub fn on_change(mut self, message: impl Fn(f64) -> Msg + 'static) -> Slider<Msg> {
		self.on_change = Some(Rc::new(message));
		self
	}

	/// What the app receives once when the thumb is released, and for each key, wheel notch,
	/// double-click and set-value request.
	pub fn on_commit(mut self, message: impl Fn(f64) -> Msg + 'static) -> Slider<Msg> {
		self.on_commit = Some(Rc::new(message));
		self
	}

	// --- The number ---------------------------------------------------------------------

	fn span(&self) -> f64 {
		self.max - self.min
	}

	fn clamp(&self, value: f64) -> f64 {
		value.max(self.min).min(self.max)
	}

	/// Clamps, snaps to the grid and removes sum noise: what a value from the pointer, a key or an
	/// assistive technology becomes.
	fn settle(&self, value: f64) -> f64 {
		let mut value = if value.is_finite() { value } else { self.value };
		value = self.clamp(value);
		let step = self.step.abs();
		if step > 0.0 {
			value = self.min + ((value - self.min) / step).round() * step;
			value = self.clamp(value);
		}
		clean(value)
	}

	/// The number one step (or a big step) from `from`, on the grid.
	fn stepped(&self, from: f64, up: bool, big: bool) -> f64 {
		let step = self.step.abs();
		if big {
			let jump = self
				.big_step
				.map_or(self.span() / BIG_FRACTION, f64::abs)
				.max(step);
			return self.settle(if up { from + jump } else { from - jump });
		}
		if step <= 0.0 {
			return self.clamp(from);
		}
		// Walk the grid: the next point beyond `from`, so a value between two goes to the near one.
		let n = clean((from - self.min) / step);
		let next = if up { n.floor() + 1.0 } else { n.ceil() - 1.0 };
		self.settle(self.min + next * step)
	}

	/// Where along the track, 0 to 1 from the minimum, `value` is.
	fn fraction(&self, value: f64) -> f64 {
		if self.span() <= 0.0 {
			0.0
		} else {
			((value - self.min) / self.span()).clamp(0.0, 1.0)
		}
	}

	/// The x of the thumb's centre for `value` on `track`.
	fn x_of(&self, track: Rect, rtl: bool, value: f64) -> f64 {
		let (from, length) = (track.x0 + THUMB / 2.0, track.width() - THUMB);
		let fraction = self.fraction(value);
		if rtl {
			from + length - fraction * length
		} else {
			from + fraction * length
		}
	}

	/// The value under x on `track`, before it is snapped.
	fn value_at(&self, track: Rect, rtl: bool, x: f64) -> f64 {
		let (from, length) = (track.x0 + THUMB / 2.0, (track.width() - THUMB).max(1.0));
		let mut fraction = ((x - from) / length).clamp(0.0, 1.0);
		if rtl {
			fraction = 1.0 - fraction;
		}
		self.min + fraction * self.span()
	}

	/// What a pointer at x means: the detent when the thumb would be within 2 px of it, else the
	/// snapped value.
	fn resolve(&self, track: Rect, rtl: bool, x: f64) -> f64 {
		let raw = self.value_at(track, rtl, x);
		if let Some(detent) = self.detent {
			let near = self.x_of(track, rtl, raw) - self.x_of(track, rtl, detent);
			if near.abs() <= CATCH {
				return self.clamp(detent);
			}
		}
		self.settle(raw)
	}

	// --- Layout -------------------------------------------------------------------------

	fn has_tick_labels(&self) -> bool {
		self.ticks.iter().any(|(_, label)| label.is_some())
	}

	fn form_for(&self, width: f64, fits: bool, gap: f64) -> Form {
		match self.inline {
			None => Form::Plain,
			Some(label) if fits && width >= label + gap + MIN_TRACK => Form::Inline,
			Some(_) => Form::Above,
		}
	}

	/// What the text contributes, measured with whatever can measure it.
	fn measure_fit(
		&self,
		theme: &Theme,
		base: &TextStyle,
		small: &TextStyle,
		width: f64,
		measure: impl Fn(&str, &TextStyle, Option<f32>) -> Size,
	) -> Fit {
		let label = self.label.resolve();
		let fits = self.inline.is_some_and(|room| {
			let line = measure(&label, base, None);
			line.width <= room + 0.01
		});
		let label_height = if self.inline.is_some() {
			measure(&label, base, Some(width.max(1.0) as f32)).height
		} else {
			0.0
		};
		let labels = if self.has_tick_labels() {
			f64::from(small.line_height)
		} else {
			0.0
		};
		let inset = if self.paired {
			f64::from(theme.spacing.s1)
		} else {
			0.0
		};
		Fit {
			fits,
			label_height,
			below: labels.max(inset),
		}
	}

	fn geometry(&self, rect: Rect, rtl: bool, theme: &Theme, fit: Fit) -> Geometry {
		let gap = f64::from(theme.spacing.s2);
		let form = self.form_for(rect.width(), fit.fits, gap);
		let above = if form == Form::Above {
			fit.label_height + f64::from(theme.spacing.s1)
		} else {
			0.0
		};
		let row_top = rect.y0 + above;
		let (label, track) = match (form, self.inline) {
			(Form::Inline, Some(room)) => {
				if rtl {
					(
						Some(Rect::new(rect.x1 - room, row_top, rect.x1, row_top + ROW)),
						Rect::new(rect.x0, row_top, rect.x1 - room - gap, row_top + ROW),
					)
				} else {
					(
						Some(Rect::new(rect.x0, row_top, rect.x0 + room, row_top + ROW)),
						Rect::new(rect.x0 + room + gap, row_top, rect.x1, row_top + ROW),
					)
				}
			}
			(Form::Above, _) => (
				Some(Rect::new(
					rect.x0,
					rect.y0,
					rect.x1,
					rect.y0 + fit.label_height,
				)),
				Rect::new(rect.x0, row_top, rect.x1, row_top + ROW),
			),
			_ => (None, Rect::new(rect.x0, row_top, rect.x1, row_top + ROW)),
		};
		Geometry {
			label,
			track,
			row_top,
			centre: row_top + ROW / 2.0,
		}
	}

	/// The fit remembered from the last measure or paint, or a guess before there was one.
	fn remembered(&self) -> Fit {
		self.fit.get().unwrap_or(Fit {
			fits: true,
			label_height: 18.0,
			below: 0.0,
		})
	}

	/// The value to draw: the drag's while dragging, else the app's.
	fn shown(&self, drag: Option<&Drag>) -> f64 {
		match drag {
			Some(drag) if drag.dragging => drag.value,
			_ => self.value,
		}
	}

	// --- Sending ------------------------------------------------------------------------

	fn change(&self, cx: &mut EventCx<'_, Msg>, value: f64) {
		if let Some(on_change) = &self.on_change {
			cx.emit(on_change(value));
		}
	}

	fn commit(&self, cx: &mut EventCx<'_, Msg>, value: f64) {
		if let Some(on_commit) = &self.on_commit {
			cx.emit(on_commit(value));
		}
	}

	fn both(&self, cx: &mut EventCx<'_, Msg>, value: f64) {
		self.change(cx, value);
		self.commit(cx, value);
	}

	/// A key, a wheel notch or a request for assistive technology: one step, through both.
	fn nudge(&self, cx: &mut EventCx<'_, Msg>, target: f64) {
		if target != self.value {
			self.both(cx, target);
		}
		cx.consume();
	}

	fn geometry_of_event(&self, cx: &EventCx<'_, Msg>) -> Geometry {
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		self.geometry(cx.rect(), rtl, cx.theme(), self.remembered())
	}
}

impl<Msg: Clone + 'static> From<Slider<Msg>> for Element<Msg> {
	fn from(slider: Slider<Msg>) -> Self {
		Element::new(slider)
	}
}

impl<Msg: 'static> Widget<Msg> for Slider<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let base = cx.text_style("ui-base");
		let small = cx.text_style("ui-sm");
		let gap = f64::from(theme.spacing.s2);
		let preferred = self.inline.map_or(0.0, |room| room + gap) + PREFERRED_TRACK;
		let width = if bounds.min_content {
			MIN_TRACK
		} else if let Some(known) = bounds.known_width {
			f64::from(known)
		} else {
			bounds
				.max_width
				.map_or(preferred, |max| preferred.min(f64::from(max)))
		};
		let fit = self.measure_fit(theme, &base, &small, width, |text, style, max| {
			cx.measure_text(text, style, max)
		});
		self.fit.set(Some(fit));
		let form = self.form_for(width, fit.fits, gap);
		let above = if form == Form::Above {
			fit.label_height + f64::from(theme.spacing.s1)
		} else {
			0.0
		};
		Size::new(width, above + ROW + fit.below)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let opened = control::begin(cx);
		let interaction = cx.interaction();
		let rtl = cx.is_rtl();
		let rect = cx.rect();
		let base = cx.text_style("ui-base");
		let small = cx.text_style("ui-sm");
		let fit = {
			let theme = cx.theme();
			let (width, text) = (rect.width(), &*cx);
			self.measure_fit(theme, &base, &small, width, |t, style, max| {
				text.measure_text(t, style, max)
			})
		};
		self.fit.set(Some(fit));
		let geometry = self.geometry(rect, rtl, cx.theme(), fit);
		let shown = self.shown(cx.state::<Drag>());
		let track = geometry.track;
		let centre = geometry.centre;
		let (bar, muted, strong, text_colour, accent, thumb_colour, ring, error) = {
			let theme = cx.theme();
			(
				theme.border.default,
				theme.text.muted,
				theme.border.strong,
				theme.text.primary,
				theme.chrome.accent,
				theme.chrome.switch_thumb,
				theme.chrome.focus_ring,
				theme.status.error,
			)
		};

		if let Some(label) = geometry.label {
			cx.draw_text(
				&self.label.resolve(),
				&base,
				label,
				text_colour,
				TextAlign::Start,
			);
		}

		// The track, and the fill from the origin to the thumb.
		let half = TRACK / 2.0;
		cx.fill(
			Shape::rounded(
				Rect::new(track.x0, centre - half, track.x1, centre + half),
				half,
			),
			bar,
		);
		let thumb_x = self.x_of(track, rtl, shown);
		let origin = match self.detent {
			Some(detent) => self.x_of(track, rtl, self.clamp(detent)),
			None if rtl => track.x1,
			None => track.x0,
		};
		let fill = if self.invalid { error } else { accent };
		let fill = control::lift(fill, interaction);
		let (left, right) = if origin <= thumb_x {
			(origin, thumb_x)
		} else {
			(thumb_x, origin)
		};
		if right - left > 0.0 {
			cx.fill(
				Shape::rounded(Rect::new(left, centre - half, right, centre + half), half),
				fill,
			);
		}

		// Ticks and their labels.
		for (value, label) in &self.ticks {
			let x = self.x_of(track, rtl, self.clamp(*value));
			let top = centre + THUMB / 2.0 + 2.0;
			cx.fill(
				Rect::new(
					x - HAIRLINE / 2.0,
					top,
					x + HAIRLINE / 2.0,
					top + TICK_HEIGHT,
				),
				strong,
			);
			if let Some(label) = label {
				let text = label.resolve();
				let size = cx.measure_text(&text, &small, None);
				let wide = size.width + 1.0;
				let left = (x - wide / 2.0).clamp(rect.x0, (rect.x1 - wide).max(rect.x0));
				let area = Rect::new(
					left,
					geometry.row_top + ROW,
					left + wide,
					geometry.row_top + ROW + size.height,
				);
				cx.draw_text(&text, &small, area, muted, TextAlign::Center);
			}
		}

		// The detent's notch and the reference marker, under the thumb.
		if let Some(detent) = self.detent {
			let x = self.x_of(track, rtl, self.clamp(detent));
			cx.fill(
				Rect::new(
					x - HAIRLINE / 2.0,
					centre - NOTCH_HEIGHT / 2.0,
					x + HAIRLINE / 2.0,
					centre + NOTCH_HEIGHT / 2.0,
				),
				strong,
			);
		}
		if let Some((value, _)) = &self.marker {
			let x = self.x_of(track, rtl, self.clamp(*value));
			cx.fill(
				Rect::new(
					x - MARKER.0 / 2.0,
					centre - MARKER.1 / 2.0,
					x + MARKER.0 / 2.0,
					centre + MARKER.1 / 2.0,
				),
				muted,
			);
		}

		// The thumb, and the focus ring around it.
		let thumb = Rect::new(
			thumb_x - THUMB / 2.0,
			centre - THUMB / 2.0,
			thumb_x + THUMB / 2.0,
			centre + THUMB / 2.0,
		);
		cx.fill(
			Shape::rounded(thumb, THUMB / 2.0),
			control::lift(thumb_colour, interaction),
		);
		let edge = if self.invalid { error } else { accent };
		cx.stroke(
			Shape::rounded(
				thumb.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0),
				THUMB / 2.0 - HAIRLINE / 2.0,
			),
			HAIRLINE,
			edge,
		);
		if interaction.focused && interaction.focus_visible {
			let grow = 2.0 + 1.0;
			cx.stroke(
				Shape::rounded(thumb.inflate(grow, grow), THUMB / 2.0 + grow),
				2.0,
				ring,
			);
		}
		control::end(cx, opened);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		match event {
			WidgetEvent::PointerDown {
				pos,
				button: PointerButton::Primary,
			} => {
				cx.consume();
				*cx.state_mut::<Drag>() = Drag::default();
				if cx.click_count() >= 2 {
					if let Some(target) = self.reset_to {
						self.both(cx, self.settle(target));
					}
					return;
				}
				let geometry = self.geometry_of_event(cx);
				let track = geometry.track;
				let in_row = pos.y >= geometry.row_top && pos.y <= geometry.row_top + ROW;
				if !in_row || pos.x < track.x0 || pos.x > track.x1 {
					return;
				}
				let thumb = self.x_of(track, rtl, self.value);
				let grab = if (pos.x - thumb).abs() <= THUMB / 2.0 {
					thumb - pos.x
				} else {
					0.0
				};
				let value = self.resolve(track, rtl, pos.x + grab);
				let now = cx.frame_time();
				let mut drag = Drag {
					dragging: true,
					grab,
					start: self.value,
					value,
					..Drag::default()
				};
				if value != self.value {
					self.change(cx, value);
					drag.sent = Some(value);
					drag.sent_at = Some(now);
					drag.changed = true;
				}
				*cx.state_mut::<Drag>() = drag;
				cx.request_repaint();
			}
			WidgetEvent::PointerMove { pos } => {
				if !cx.state_mut::<Drag>().dragging {
					return;
				}
				if !cx.interaction().pressed {
					cx.state_mut::<Drag>().dragging = false;
					return;
				}
				let track = self.geometry_of_event(cx).track;
				let now = cx.frame_time();
				let (grab, last) = {
					let drag = cx.state_mut::<Drag>();
					(drag.grab, drag.sent.unwrap_or(drag.start))
				};
				let value = self.resolve(track, rtl, pos.x + grab);
				let due = {
					let drag = cx.state_mut::<Drag>();
					drag.value = value;
					value != last && drag.sent_at != Some(now)
				};
				if due {
					self.change(cx, value);
					let drag = cx.state_mut::<Drag>();
					drag.sent = Some(value);
					drag.sent_at = Some(now);
					drag.changed = true;
				}
				cx.request_repaint();
				cx.consume();
			}
			WidgetEvent::PointerUp {
				button: PointerButton::Primary,
				..
			} => {
				let drag = cx.state_mut::<Drag>().clone();
				if !drag.dragging {
					return;
				}
				cx.state_mut::<Drag>().dragging = false;
				let value = drag.value;
				let mut changed = drag.changed;
				if drag.sent.unwrap_or(drag.start) != value {
					self.change(cx, value);
					changed = true;
				}
				if changed || value != drag.start {
					self.commit(cx, value);
				}
				cx.request_repaint();
			}
			WidgetEvent::Key(key) if key.pressed && !key.modifiers.ctrl && !key.modifiers.alt => {
				let drag = cx.state_mut::<Drag>().clone();
				if key.key == Key::Escape {
					if drag.dragging {
						cx.state_mut::<Drag>().dragging = false;
						if drag.changed {
							self.both(cx, drag.start);
						}
						cx.request_repaint();
						cx.consume();
					}
					return;
				}
				if drag.dragging {
					return;
				}
				let big = key.modifiers.shift;
				let target = match key.key {
					Key::ArrowLeft => self.stepped(self.value, rtl, big),
					Key::ArrowRight => self.stepped(self.value, !rtl, big),
					Key::ArrowUp => self.stepped(self.value, true, big),
					Key::ArrowDown => self.stepped(self.value, false, big),
					Key::PageUp => self.stepped(self.value, true, true),
					Key::PageDown => self.stepped(self.value, false, true),
					Key::Home => self.settle(self.min),
					Key::End => self.settle(self.max),
					_ => return,
				};
				self.nudge(cx, target);
			}
			WidgetEvent::Wheel { delta } if cx.interaction().focused => {
				if delta.y != 0.0 && !cx.state_mut::<Drag>().dragging {
					let target = self.stepped(self.value, delta.y < 0.0, false);
					self.nudge(cx, target);
				}
			}
			WidgetEvent::SetValue(text) => {
				if let Ok(value) = text.trim().replace(',', ".").parse::<f64>() {
					let target = self.settle(value);
					self.nudge(cx, target);
				}
			}
			_ => {}
		}
	}

	fn cursor(&self, cx: &CursorCx<'_>, pos: Point) -> Option<CursorShape> {
		let drag = cx.state::<Drag>();
		if drag.is_some_and(|drag| drag.dragging) {
			return Some(CursorShape::Grabbing);
		}
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		let geometry = self.geometry(cx.rect(), rtl, cx.theme(), self.remembered());
		let x = self.x_of(geometry.track, rtl, self.shown(drag));
		let over =
			(pos.x - x).abs() <= THUMB / 2.0 && (pos.y - geometry.centre).abs() <= THUMB / 2.0;
		over.then_some(CursorShape::Grab)
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Slider);
		node.set_label(self.label.resolve());
		node.set_orientation(Orientation::Horizontal);
		node.set_numeric_value(self.value);
		node.set_min_numeric_value(self.min);
		node.set_max_numeric_value(self.max);
		node.set_numeric_value_step(self.step.abs());
		node.set_value(match &self.value_text {
			Some(text) => text.resolve(),
			None => format!("{}", clean(self.value)),
		});
		if let Some((value, name)) = &self.marker {
			node.set_description(
				t(msg::SLIDER_MARKER)
					.arg("name", name)
					.arg("value", clean(*value))
					.resolve(),
			);
		}
		node.add_action(Action::SetValue);
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn draws_own_focus(&self) -> bool {
		true
	}
}

/// A slider and a number field that show the same value, in one row: the field after the slider,
/// then an optional element (a reset button), each aligned to the track's row whether the slider
/// draws its label before the track or above it. The app gives both the same value and handles
/// both their messages; the field is 88 px wide.
pub fn slider_with_field<Msg: Clone + 'static>(
	mut slider: Slider<Msg>,
	field: NumberField<Msg>,
	trailing: Option<Element<Msg>>,
) -> Element<Msg> {
	slider.paired = true;
	let mut items = vec![
		Element::from(slider).grow(1.0).min_width(Dim::Px(0.0)),
		Element::from(field).width(Dim::Px(FIELD_WIDTH)),
	];
	if let Some(trailing) = trailing {
		// Lifted by the slider's own inset, so a 28 px button centres on the 36 px field.
		items.push(column([trailing]).padding(Padding {
			bottom: Space::S1,
			..Padding::default()
		}));
	}
	row(items).gap(Space::S2).align(Align::End)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn slider() -> Slider<()> {
		Slider::new(t(msg::SLIDER_MARKER), 0.0, -100.0, 100.0)
	}

	fn track() -> Rect {
		Rect::new(0.0, 0.0, 214.0, 28.0)
	}

	#[test]
	fn settling_clamps_and_snaps_to_the_grid() {
		let slider = slider().step(5.0);
		assert_eq!(slider.settle(500.0), 100.0);
		assert_eq!(slider.settle(-500.0), -100.0);
		assert_eq!(slider.settle(12.0), 10.0);
		assert_eq!(slider.settle(13.0), 15.0);
		assert_eq!(slider.settle(f64::NAN), 0.0);
	}

	#[test]
	fn a_step_of_zero_does_not_snap() {
		let slider = slider().step(0.0);
		assert_eq!(slider.settle(12.34), 12.34);
		assert_eq!(slider.stepped(5.0, true, false), 5.0);
	}

	#[test]
	fn steps_walk_the_grid_without_float_noise() {
		let slider = Slider::<()>::new(t(msg::SLIDER_MARKER), 1.0, 0.5, 3.0).step(0.1);
		assert_eq!(slider.stepped(1.0, true, false), 1.1);
		assert_eq!(slider.stepped(1.1, true, false), 1.2);
		assert_eq!(slider.stepped(1.04, true, false), 1.1);
		assert_eq!(slider.stepped(1.04, false, false), 1.0);
		assert_eq!(slider.stepped(3.0, true, false), 3.0);
	}

	#[test]
	fn a_big_step_is_a_tenth_of_the_range_unless_set() {
		let slider = slider();
		assert_eq!(slider.stepped(0.0, true, true), 20.0);
		let slider = slider.big_step(25.0);
		assert_eq!(slider.stepped(0.0, false, true), -25.0);
		assert_eq!(slider.stepped(90.0, true, true), 100.0);
	}

	#[test]
	fn the_thumb_travels_inside_the_track_and_mirrors() {
		let slider = slider();
		assert_eq!(slider.x_of(track(), false, -100.0), 7.0);
		assert_eq!(slider.x_of(track(), false, 100.0), 207.0);
		assert_eq!(slider.x_of(track(), false, 0.0), 107.0);
		assert_eq!(slider.x_of(track(), true, -100.0), 207.0);
		assert_eq!(slider.x_of(track(), true, 100.0), 7.0);
		assert_eq!(slider.value_at(track(), false, 207.0), 100.0);
		assert_eq!(slider.value_at(track(), true, 207.0), -100.0);
		assert_eq!(slider.value_at(track(), false, -50.0), -100.0);
	}

	#[test]
	fn a_detent_catches_within_two_pixels() {
		let slider = slider().detent(0.0);
		// One value is 1 px here, so 2 px is two values.
		assert_eq!(slider.resolve(track(), false, 107.0 + 2.0), 0.0);
		assert_eq!(slider.resolve(track(), false, 107.0 - 2.0), 0.0);
		assert_eq!(slider.resolve(track(), false, 107.0 + 3.0), 3.0);
	}

	#[test]
	fn the_label_form_follows_the_label_and_the_width() {
		let slider = slider().label_inline(96.0);
		assert_eq!(slider.form_for(340.0, true, 8.0), Form::Inline);
		assert_eq!(slider.form_for(340.0, false, 8.0), Form::Above);
		assert_eq!(slider.form_for(150.0, true, 8.0), Form::Above);
		assert_eq!(self::slider().form_for(340.0, true, 8.0), Form::Plain);
	}
}
