// The frame clock: how widgets ask for animation frames and read the time of the frame they paint.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The frame clock: how widgets ask for animation frames and read the time of the frame they
//! paint.
//!
//! Core has no timers. The shell passes the time in with [`Runtime::advance`](crate::runtime::Runtime::advance)
//! before it draws, and draws again while [`Runtime::wants_frame`](crate::runtime::Runtime::wants_frame)
//! says an animation is running. A widget asks for the next frame with
//! [`AnimCx::request_frame`] while it paints; one that stops asking stops the loop, so an idle
//! window draws nothing. The time is monotonic and counts from whatever the shell chose as zero.
//!
//! Under reduced motion every animation here finishes at once: [`AnimCx::animate`] returns 1,
//! [`AnimCx::cycle`] returns its resting value and neither asks for a frame.

use std::cell::Cell;
use std::time::Duration;

/// What a context shares with the frame clock.
#[derive(Copy, Clone)]
pub(crate) struct Clock<'a> {
	pub now: Duration,
	pub reduced_motion: bool,
	pub wanted: &'a Cell<bool>,
	/// Where popups painted this frame are collected.
	pub popups: &'a std::cell::RefCell<Vec<crate::popup::PopupFrame>>,
}

/// The frame clock, as a widget's paint and event contexts offer it.
pub trait AnimCx {
	/// The time of the frame being drawn, from a monotonic clock the shell started.
	fn frame_time(&self) -> Duration;

	/// Asks for another frame after this one. Call it every frame the animation is still moving.
	fn request_frame(&mut self);

	/// Whether the system asks for reduced motion.
	fn reduced_motion(&self) -> bool;

	/// How far `tween` has run, from 0 to 1, asking for another frame while it has not finished.
	/// Under reduced motion it is 1 at once and asks for nothing.
	fn animate(&mut self, tween: Tween) -> f32 {
		if self.reduced_motion() {
			return 1.0;
		}
		let progress = tween.progress(self.frame_time());
		if progress < 1.0 {
			self.request_frame();
		}
		progress
	}

	/// Where a repeating animation of `period_ms` is in its cycle, from 0 up to but not including
	/// 1, wrapping, asking for a frame every time. Under reduced motion it rests at
	/// [`CYCLE_REST`] and asks for nothing.
	fn cycle(&mut self, period_ms: u32) -> f32 {
		if self.reduced_motion() || period_ms == 0 {
			return CYCLE_REST;
		}
		self.request_frame();
		let period = u128::from(period_ms);
		(self.frame_time().as_millis() % period) as f32 / period_ms as f32
	}
}

/// Where a repeating animation sits under reduced motion: the middle of its cycle.
pub const CYCLE_REST: f32 = 0.5;

/// A one-shot animation: when it started and how long it lasts.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Tween {
	/// The frame time it started at.
	pub start: Duration,
	/// How long it lasts, in milliseconds. Zero finishes at once.
	pub duration_ms: u32,
}

impl Tween {
	/// An animation that starts at `start` and lasts `duration_ms`.
	pub fn new(start: Duration, duration_ms: u32) -> Tween {
		Tween { start, duration_ms }
	}

	/// How far along it is at `now`, from 0 to 1, eased out. Before its start it is 0.
	pub fn progress(self, now: Duration) -> f32 {
		if self.duration_ms == 0 {
			return 1.0;
		}
		let elapsed = now.saturating_sub(self.start).as_secs_f32() * 1000.0;
		ease_out((elapsed / self.duration_ms as f32).clamp(0.0, 1.0))
	}

	/// Whether it has run its course at `now`.
	pub fn finished(self, now: Duration) -> bool {
		now.saturating_sub(self.start).as_millis() >= u128::from(self.duration_ms)
	}
}

/// A cubic ease-out: fast at first, settling at 1.
pub fn ease_out(t: f32) -> f32 {
	let inverse = 1.0 - t.clamp(0.0, 1.0);
	1.0 - inverse * inverse * inverse
}

/// The value between `from` and `to` at `progress`.
pub fn lerp(from: f32, to: f32, progress: f32) -> f32 {
	from + (to - from) * progress
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_tween_runs_from_zero_to_one() {
		let tween = Tween::new(Duration::from_millis(100), 200);
		assert_eq!(tween.progress(Duration::from_millis(0)), 0.0);
		assert_eq!(tween.progress(Duration::from_millis(100)), 0.0);
		assert!(tween.progress(Duration::from_millis(150)) > 0.5);
		assert_eq!(tween.progress(Duration::from_millis(300)), 1.0);
		assert_eq!(tween.progress(Duration::from_millis(900)), 1.0);
		assert!(!tween.finished(Duration::from_millis(299)));
		assert!(tween.finished(Duration::from_millis(300)));
	}

	#[test]
	fn a_zero_length_tween_is_done() {
		assert_eq!(Tween::new(Duration::ZERO, 0).progress(Duration::ZERO), 1.0);
	}

	#[test]
	fn lerp_goes_between_the_ends() {
		assert_eq!(lerp(2.0, 4.0, 0.5), 3.0);
	}
}
