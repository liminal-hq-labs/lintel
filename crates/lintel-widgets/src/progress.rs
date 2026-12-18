// Progress bars and step progress.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Progress bars and step progress.
//!
//! [`ProgressBar`] is a determinate bar (a fraction from 0 to 1) or an indeterminate one (a
//! segment that travels along the track). [`Steps`] is a phase list: a column of named steps, each
//! waiting, current, done or failed.
//!
//! **Animation.** Core has no frame clock, so nothing here moves by itself. The indeterminate
//! segment is drawn at the [`Phase`] the app gives it (a number from 0 to 1 that wraps), and the
//! app advances the phase from a [`ticker`] it starts while the work runs. Under reduced motion
//! (the theme's motion durations are zero) the segment is drawn still, in the middle of the track,
//! and the phase is ignored. Both widgets are otherwise pure functions of their values, so a
//! golden is one frame.
//!
//! **Accessibility.** A bar is a `ProgressIndicator` with its numeric value, minimum (0) and
//! maximum (100) and a text value ("45%"). An indeterminate bar has no numeric value and its text
//! says the work is going on. Steps are a list whose items carry their state as their value.

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

use accesskit::{AriaCurrent, Node, Role};
use lintel_core::anim::AnimCx;
use lintel_core::element::Element;
use lintel_core::exec::{Interval, Stream, interval};
use lintel_core::geometry::{BezPath, Rect, Size};
use lintel_core::task::Task;
use lintel_core::widget::{Access, AccessCx, Bounds, MeasureCx, PaintCx, TextAlign, Widget};
use lintel_i18n::{UiText, msg, t};
use lintel_scene::Shape;
use lintel_tokens::{Rgba, Theme};

use crate::control::HAIRLINE;

// --- The animation clock ----------------------------------------------------------------------

/// How long the indeterminate segment takes to cross the track once, in milliseconds. The one-line
/// swap for a slower or faster sweep.
pub const SWEEP_MS: u32 = 1400;

/// How often [`ticker`] is meant to fire for an indeterminate bar, in milliseconds (about 30
/// frames a second).
pub const FRAME_MS: u32 = 33;

/// Where the indeterminate segment is along its sweep: 0 to 1, wrapping.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Phase(f32);

impl Phase {
	/// The start of the sweep.
	pub const START: Phase = Phase(0.0);

	/// A phase from a fraction of a sweep; it wraps into 0 to 1.
	pub fn new(fraction: f32) -> Phase {
		Phase(fraction.rem_euclid(1.0))
	}

	/// The phase `elapsed_ms` later.
	pub fn advance(self, elapsed_ms: u32) -> Phase {
		Phase::new(self.0 + elapsed_ms as f32 / SWEEP_MS as f32)
	}

	/// The fraction of the sweep, 0 to 1.
	pub fn fraction(self) -> f32 {
		self.0
	}
}

/// A task that sends `message()` every `period` on the runtime's clock until `stop` is set. The
/// app turns each message into a [`Phase::advance`] or a toast tick. No thread runs and nothing
/// sleeps: the shell wakes at each deadline, a missed tick is skipped, not bunched, and the test
/// harness moves the clock by hand (`Harness::advance`). `stop` is read at each tick, so the task
/// ends at the first tick after it is set, without sending.
pub fn ticker<Msg: Send + 'static>(
	period: Duration,
	stop: Arc<AtomicBool>,
	message: impl Fn() -> Msg + Send + 'static,
) -> Task<Msg> {
	Task::stream(Ticks {
		interval: interval(period),
		stop,
		message: Box::new(message),
	})
	.label("ticker")
}

struct Ticks<Msg> {
	interval: Interval,
	stop: Arc<AtomicBool>,
	message: Box<dyn Fn() -> Msg + Send>,
}

impl<Msg> Stream for Ticks<Msg> {
	type Item = Msg;

	fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Msg>> {
		let this = &mut *self;
		if this.stop.load(Ordering::Relaxed) {
			return Poll::Ready(None);
		}
		match this.interval.poll_tick(cx) {
			Poll::Pending => Poll::Pending,
			Poll::Ready(()) if this.stop.load(Ordering::Relaxed) => Poll::Ready(None),
			Poll::Ready(()) => Poll::Ready(Some((this.message)())),
		}
	}
}

/// Whether the theme asks for reduced motion: every duration is zero.
pub(crate) fn motion_reduced(theme: &Theme) -> bool {
	theme.motion.fast_ms == 0 && theme.motion.base_ms == 0
}

// --- The bar ---------------------------------------------------------------------------------

/// What a bar's fill says about the work.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ProgressTone {
	/// Under way: the accent.
	#[default]
	Accent,
	/// Finished well.
	Success,
	/// Needs attention.
	Warning,
	/// Failed.
	Error,
}

impl ProgressTone {
	fn colour(self, theme: &Theme) -> Rgba {
		match self {
			ProgressTone::Accent => theme.chrome.accent,
			ProgressTone::Success => theme.status.success,
			ProgressTone::Warning => theme.status.warning,
			ProgressTone::Error => theme.status.error,
		}
	}
}

/// A progress bar, with its name above the track at the start and its value at the end.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgressBar {
	label: UiText,
	fraction: Option<f32>,
	phase: Phase,
	clocked: bool,
	tone: ProgressTone,
	show_label: bool,
}

impl ProgressBar {
	/// A determinate bar `fraction` of the way (0 to 1; anything else is clamped).
	pub fn determinate(label: UiText, fraction: f32) -> ProgressBar {
		ProgressBar {
			label,
			fraction: Some(if fraction.is_nan() {
				0.0
			} else {
				fraction.clamp(0.0, 1.0)
			}),
			phase: Phase::START,
			clocked: false,
			tone: ProgressTone::Accent,
			show_label: true,
		}
	}

	/// An indeterminate bar: the work has no known end.
	pub fn indeterminate(label: UiText) -> ProgressBar {
		ProgressBar {
			label,
			fraction: None,
			phase: Phase::START,
			clocked: false,
			tone: ProgressTone::Accent,
			show_label: true,
		}
	}

	/// Where the indeterminate segment is. Ignored by a determinate bar and under reduced motion.
	pub fn phase(mut self, phase: Phase) -> ProgressBar {
		self.phase = phase;
		self
	}

	/// Moves the indeterminate segment by core's frame clock instead of a [`Phase`] the app
	/// advances: the bar asks for frames while it paints, and holds still under reduced motion.
	/// The app needs no ticker.
	pub fn clocked(mut self) -> ProgressBar {
		self.clocked = true;
		self
	}

	/// What the fill's colour says.
	pub fn tone(mut self, tone: ProgressTone) -> ProgressBar {
		self.tone = tone;
		self
	}

	/// Whether the name and value are drawn above the track. They are always in the accessibility
	/// tree.
	pub fn show_label(mut self, show: bool) -> ProgressBar {
		self.show_label = show;
		self
	}

	/// The whole percent, for a determinate bar.
	fn percent(&self) -> Option<u32> {
		self.fraction
			.map(|fraction| (fraction * 100.0).round() as u32)
	}

	fn value_text(&self) -> UiText {
		match self.percent() {
			Some(percent) => t(msg::PROGRESS_VALUE).arg("percent", percent),
			None => t(msg::PROGRESS_WORKING),
		}
	}
}

impl<Msg: 'static> From<ProgressBar> for Element<Msg> {
	fn from(bar: ProgressBar) -> Self {
		Element::new(bar)
	}
}

/// The track's thickness: `space-2`.
fn track_height(theme: &Theme) -> f64 {
	f64::from(theme.spacing.s2)
}

impl<Msg: 'static> Widget<Msg> for ProgressBar {
	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let width = bounds
			.known_width
			.or(bounds.max_width)
			.map_or(f64::from(theme.spacing.s14) * 4.0, f64::from);
		let mut height = track_height(theme);
		if self.show_label {
			let style = cx.text_style("ui-sm");
			let text = cx.measure_text(&self.label.resolve(), &style, None);
			height += text.height + f64::from(theme.spacing.s1);
		}
		Size::new(width, height)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rtl = cx.is_rtl();
		let rect = cx.rect();
		let theme = cx.theme();
		let track_h = track_height(theme);
		let gap = f64::from(theme.spacing.s1);
		let reduced = motion_reduced(theme) || (self.clocked && cx.reduced_motion());
		let theme = cx.theme();
		let fill = self.tone.colour(theme);
		let track_colour = theme.border.subtle.mix(60.0, theme.border.default);
		let secondary = theme.text.secondary;
		let value_colour = theme.text.primary;
		let track = Rect::new(rect.x0, rect.y1 - track_h, rect.x1, rect.y1);
		let radius = track_h / 2.0;
		cx.fill(Shape::rounded(track, radius), track_colour);

		match self.fraction {
			Some(fraction) => {
				let width = (track.width() * f64::from(fraction)).max(if fraction > 0.0 {
					track_h
				} else {
					0.0
				});
				if width > 0.0 {
					let part = if rtl {
						Rect::new(track.x1 - width, track.y0, track.x1, track.y1)
					} else {
						Rect::new(track.x0, track.y0, track.x0 + width, track.y1)
					};
					cx.fill(Shape::rounded(part, radius), fill);
				}
			}
			None => {
				let segment = track.width() * 0.4;
				let sweep = if self.clocked && !reduced {
					cx.cycle(SWEEP_MS)
				} else {
					self.phase.fraction()
				};
				// Travels from fully before the track to fully past it; still in the middle under
				// reduced motion.
				let travel = track.width() + segment;
				let along = if reduced {
					(track.width() - segment) / 2.0
				} else {
					f64::from(sweep) * travel - segment
				};
				let start = if rtl {
					track.x1 - along - segment
				} else {
					track.x0 + along
				};
				cx.push_clip(Shape::rounded(track, radius));
				cx.fill(
					Shape::rounded(
						Rect::new(start, track.y0, start + segment, track.y1),
						radius,
					),
					fill,
				);
				cx.pop_clip();
			}
		}

		if self.show_label {
			let style = cx.text_style("ui-sm");
			let above = Rect::new(rect.x0, rect.y0, rect.x1, track.y0 - gap);
			cx.draw_text(
				&self.label.resolve(),
				&style,
				above,
				secondary,
				TextAlign::Start,
			);
			cx.draw_text(
				&self.value_text().resolve(),
				&style,
				above,
				value_colour,
				TextAlign::End,
			);
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::ProgressIndicator);
		node.set_label(self.label.resolve());
		node.set_value(self.value_text().resolve());
		node.set_min_numeric_value(0.0);
		node.set_max_numeric_value(100.0);
		if let Some(percent) = self.percent() {
			node.set_numeric_value(f64::from(percent));
		}
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

// --- Step progress -----------------------------------------------------------------------------

/// Where one step of a phase list stands.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum StepState {
	/// Not started.
	#[default]
	Waiting,
	/// Running now.
	Current,
	/// Finished.
	Done,
	/// Stopped with an error.
	Failed,
}

impl StepState {
	fn text(self) -> UiText {
		match self {
			StepState::Waiting => t(msg::PROGRESS_STEP_WAITING),
			StepState::Current => t(msg::PROGRESS_STEP_CURRENT),
			StepState::Done => t(msg::PROGRESS_STEP_DONE),
			StepState::Failed => t(msg::PROGRESS_STEP_FAILED),
		}
	}
}

/// One step of a phase list.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
	label: UiText,
	state: StepState,
}

impl Step {
	/// A waiting step named `label`.
	pub fn new(label: UiText) -> Step {
		Step {
			label,
			state: StepState::Waiting,
		}
	}

	/// Where the step stands.
	pub fn state(mut self, state: StepState) -> Step {
		self.state = state;
		self
	}
}

/// A vertical phase list: a marker, the step's name and its state, joined by a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Steps {
	label: UiText,
	steps: Vec<Step>,
}

impl Steps {
	/// A phase list named `label` (what the steps are steps of).
	pub fn new(label: UiText, steps: impl IntoIterator<Item = Step>) -> Steps {
		Steps {
			label,
			steps: steps.into_iter().collect(),
		}
	}

	/// The steps before `current` done, `current` running and the rest waiting: the usual way to
	/// show a build moving through its phases. `current` past the end marks every step done.
	pub fn at(label: UiText, labels: impl IntoIterator<Item = UiText>, current: usize) -> Steps {
		Steps::new(
			label,
			labels.into_iter().enumerate().map(|(index, text)| {
				Step::new(text).state(match index.cmp(&current) {
					std::cmp::Ordering::Less => StepState::Done,
					std::cmp::Ordering::Equal => StepState::Current,
					std::cmp::Ordering::Greater => StepState::Waiting,
				})
			}),
		)
	}
}

impl<Msg: 'static> From<Steps> for Element<Msg> {
	fn from(steps: Steps) -> Self {
		Element::new(steps)
	}
}

/// The marker's diameter: `space-5`.
fn marker(theme: &Theme) -> f64 {
	f64::from(theme.spacing.s5)
}

/// The base UI style's line height.
fn base_line(theme: &Theme) -> f64 {
	theme
		.type_style("ui-base")
		.map_or(f64::from(theme.font_size.base) * 1.45, |style| {
			f64::from(style.size * style.line_height)
		})
}

/// One row's height: the taller of the marker and the text, plus `space-3` to the next.
fn row_height(theme: &Theme, text_height: f64) -> f64 {
	marker(theme).max(text_height) + f64::from(theme.spacing.s3)
}

impl<Msg: 'static> Widget<Msg> for Steps {
	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let line = base_line(theme);
		let width = bounds
			.known_width
			.or(bounds.max_width)
			.map_or(f64::from(theme.spacing.s14) * 4.0, f64::from);
		let rows = self.steps.len() as f64;
		let last_gap = f64::from(theme.spacing.s3);
		Size::new(width, (rows * row_height(theme, line) - last_gap).max(0.0))
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rtl = cx.is_rtl();
		let rect = cx.rect();
		let style = cx.text_style("ui-base");
		let small = cx.text_style("ui-xs");
		let theme = cx.theme();
		let size = marker(theme);
		let gap = f64::from(theme.spacing.s2);
		let accent = theme.chrome.accent;
		let contrast = theme.chrome.accent_contrast;
		let error = theme.status.error;
		let line_colour = theme.border.default;
		let ring = theme.border.strong;
		let primary = theme.text.primary;
		let bright = theme.text.bright;
		let muted = theme.text.muted;
		let secondary = theme.text.secondary;
		let on_error = theme.chrome.danger_fg;
		let text_h = base_line(theme);
		let step_h = row_height(theme, text_h);
		let count = self.steps.len();
		for (index, step) in self.steps.iter().enumerate() {
			let top = rect.y0 + index as f64 * step_h;
			let left = if rtl { rect.x1 - size } else { rect.x0 };
			let box_ = Rect::new(left, top, left + size, top + size);
			let centre = box_.center();
			// The line down to the next marker.
			if index + 1 < count {
				let from = box_.y1 + 2.0;
				let to = top + step_h - 2.0;
				let done = step.state == StepState::Done;
				cx.fill(
					Rect::new(
						centre.x - HAIRLINE / 2.0,
						from,
						centre.x + HAIRLINE / 2.0,
						to,
					),
					if done { accent } else { line_colour },
				);
			}
			match step.state {
				StepState::Done => {
					cx.fill(Shape::rounded(box_, size / 2.0), accent);
					let mut tick = BezPath::new();
					tick.move_to((centre.x - size * 0.22, centre.y + size * 0.02));
					tick.line_to((centre.x - size * 0.06, centre.y + size * 0.18));
					tick.line_to((centre.x + size * 0.24, centre.y - size * 0.16));
					cx.stroke(tick, 2.0, contrast);
				}
				StepState::Current => {
					cx.stroke(
						Shape::rounded(box_.inflate(-1.0, -1.0), size / 2.0 - 1.0),
						2.0,
						accent,
					);
					let dot = size * 0.2;
					cx.fill(
						Shape::rounded(
							Rect::new(
								centre.x - dot,
								centre.y - dot,
								centre.x + dot,
								centre.y + dot,
							),
							dot,
						),
						accent,
					);
				}
				StepState::Failed => {
					cx.fill(Shape::rounded(box_, size / 2.0), error);
					let arm = size * 0.18;
					for (a, b) in [(-1.0, -1.0), (-1.0, 1.0)] {
						let mut stroke = BezPath::new();
						stroke.move_to((centre.x + a * arm, centre.y + b * arm));
						stroke.line_to((centre.x - a * arm, centre.y - b * arm));
						cx.stroke(stroke, 2.0, on_error);
					}
				}
				StepState::Waiting => {
					cx.stroke(
						Shape::rounded(box_.inflate(-0.5, -0.5), size / 2.0 - 0.5),
						HAIRLINE,
						ring,
					);
				}
			}
			let text_x0 = if rtl { rect.x0 } else { box_.x1 + gap };
			let text_x1 = if rtl { box_.x0 - gap } else { rect.x1 };
			let row = Rect::new(text_x0, top, text_x1, top + size.max(text_h));
			let (label_colour, state_colour) = match step.state {
				StepState::Current => (bright, accent),
				StepState::Waiting => (muted, muted),
				StepState::Failed => (primary, error),
				StepState::Done => (primary, secondary),
			};
			cx.draw_text(
				&step.label.resolve(),
				&style,
				row,
				label_colour,
				TextAlign::Start,
			);
			cx.draw_text(
				&step.state.text().resolve(),
				&small,
				row,
				state_colour,
				TextAlign::End,
			);
		}
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let mut list = Node::new(Role::List);
		list.set_label(self.label.resolve());
		let count = self.steps.len();
		let theme = cx.theme();
		// Rows are as tall as `paint` places them; the text height is the base line height.
		let step_h = row_height(theme, base_line(theme));
		let rect = cx.physical_rect();
		let scale = cx.scale();
		let mut parts = Vec::new();
		for (index, step) in self.steps.iter().enumerate() {
			let mut node = Node::new(Role::ListItem);
			node.set_label(step.label.resolve());
			node.set_value(step.state.text().resolve());
			node.set_position_in_set(index + 1);
			node.set_size_of_set(count);
			if step.state == StepState::Current {
				node.set_aria_current(AriaCurrent::Step);
			}
			let top = rect.y0 + index as f64 * step_h * scale;
			node.set_bounds(accesskit::Rect {
				x0: rect.x0,
				y0: top,
				x1: rect.x1,
				y1: top + step_h * scale,
			});
			parts.push((cx.id().part(1 + index as u64), node));
		}
		Some(Access { node: list, parts })
	}

	fn hit_testable(&self) -> bool {
		false
	}
}
