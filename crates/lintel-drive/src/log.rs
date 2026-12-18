// The log ring and the frame ring.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The two bounded rings the drive server reads: the app's log lines and the recent frames.
//!
//! Both are process-wide and bounded; nothing is written to disk. The shell's log macro and the
//! app push log lines with [`push`]; the shell records each frame with [`record_frame`]. When the
//! `drive` feature is off nothing calls them, so they cost nothing.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::protocol::LogLevel;

/// How many log lines are kept.
pub const LOG_CAPACITY: usize = 2000;

/// How many frame records are kept.
pub const FRAME_CAPACITY: usize = 600;

/// One log line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogLine {
	/// A number that grows by one with each line.
	pub seq: u64,
	/// Milliseconds since the first line or frame.
	pub t_ms: u64,
	/// The level.
	pub level: LogLevel,
	/// Who wrote it: `shell`, `app` and so on.
	pub source: String,
	/// The text.
	pub text: String,
}

struct Ring {
	lines: VecDeque<LogLine>,
	next: u64,
	frames: VecDeque<FrameRecord>,
	frame_count: u64,
	started: Instant,
}

impl Ring {
	/// Microseconds since the clock started; never 0.
	fn micros(&self) -> u64 {
		u64::try_from(self.started.elapsed().as_micros())
			.unwrap_or(u64::MAX)
			.max(1)
	}
}

static RING: Mutex<Option<Ring>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Ring) -> R) -> R {
	let mut guard = RING
		.lock()
		.unwrap_or_else(std::sync::PoisonError::into_inner);
	let ring = guard.get_or_insert_with(|| Ring {
		lines: VecDeque::new(),
		next: 1,
		frames: VecDeque::new(),
		frame_count: 0,
		started: Instant::now(),
	});
	f(ring)
}

/// Adds a line to the log ring.
pub fn push(level: LogLevel, source: &str, text: impl Into<String>) {
	let text = text.into();
	with(|ring| {
		let line = LogLine {
			seq: ring.next,
			t_ms: u64::try_from(ring.started.elapsed().as_millis()).unwrap_or(u64::MAX),
			level,
			source: source.to_string(),
			text,
		};
		ring.next += 1;
		if ring.lines.len() == LOG_CAPACITY {
			ring.lines.pop_front();
		}
		ring.lines.push_back(line);
	});
}

/// The lines after `since` that pass the filters, oldest first, at most `limit`; and the number
/// to pass as `since` to continue.
pub fn read(
	since: Option<u64>,
	level: Option<LogLevel>,
	contains: Option<&str>,
	limit: usize,
) -> (Vec<LogLine>, u64) {
	with(|ring| {
		let since = since.unwrap_or(0);
		let lines: Vec<LogLine> = ring
			.lines
			.iter()
			.filter(|line| line.seq > since)
			.filter(|line| level.is_none_or(|level| line.level >= level))
			.filter(|line| contains.is_none_or(|text| line.text.contains(text)))
			.take(limit)
			.cloned()
			.collect();
		let next = lines
			.last()
			.map_or_else(|| ring.next.saturating_sub(1).max(since), |l| l.seq);
		(lines, next)
	})
}

/// How long one frame took, in microseconds, by phase.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameRecord {
	/// The frame's number.
	pub frame: u64,
	/// The window.
	pub window: u64,
	/// The whole redraw.
	pub total_us: u64,
	/// The view and tree rebuild.
	pub view_us: u64,
	/// Layout.
	pub layout_us: u64,
	/// Painting into the display list.
	pub paint_us: u64,
	/// Rendering and presenting.
	pub present_us: u64,
	/// The app's `frame_stamp` for the model this frame was built from (0 when the app sets none).
	pub stamp: u64,
	/// When the frame was presented, in microseconds on the log's clock (see [`now_us`]). A
	/// recorder that leaves it 0 gets the time of the call.
	pub t_us: u64,
}

/// Records a finished frame and returns its number.
pub fn record_frame(window: u64, record: FrameRecord) -> u64 {
	with(|ring| {
		ring.frame_count += 1;
		let frame = ring.frame_count;
		if ring.frames.len() == FRAME_CAPACITY {
			ring.frames.pop_front();
		}
		let t_us = if record.t_us == 0 {
			ring.micros()
		} else {
			record.t_us
		};
		ring.frames.push_back(FrameRecord {
			frame,
			window,
			t_us,
			..record
		});
		frame
	})
}

/// Microseconds on the clock frame records use, from the first line or frame the process logged.
/// An in-process test reads it when it sends input, and subtracts it from a frame's `t_us` to get
/// the time from input to pixels.
///
/// The first call starts the clock and answers 1, so a record never carries 0, which means "not
/// set".
pub fn now_us() -> u64 {
	with(|ring| ring.micros())
}

/// The kept frame records after frame number `frame`, oldest first. Records older than the ring's
/// capacity are gone.
pub fn frames_since(frame: u64) -> Vec<FrameRecord> {
	with(|ring| {
		ring.frames
			.iter()
			.filter(|record| record.frame > frame)
			.copied()
			.collect()
	})
}

/// The first kept frame whose stamp is at least `stamp`, oldest first.
pub fn first_stamped(stamp: u64) -> Option<FrameRecord> {
	with(|ring| {
		ring.frames
			.iter()
			.find(|record| record.stamp >= stamp)
			.copied()
	})
}

/// Frames recorded so far.
pub fn frame_count() -> u64 {
	with(|ring| ring.frame_count)
}

/// Timing figures over the kept frames.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FrameSummary {
	/// Frames recorded since the start (or the last reset).
	pub frames: u64,
	/// The latest frame.
	pub last: Option<FrameRecord>,
	/// Median total, in milliseconds.
	pub p50_ms: f64,
	/// 95th percentile total, in milliseconds.
	pub p95_ms: f64,
	/// The slowest, in milliseconds.
	pub max_ms: f64,
	/// Frames over 16 ms.
	pub over_16ms: u64,
}

/// Summarises the kept frames; `reset` empties the ring afterwards.
pub fn frame_summary(reset: bool) -> FrameSummary {
	with(|ring| {
		let mut totals: Vec<u64> = ring.frames.iter().map(|f| f.total_us).collect();
		totals.sort_unstable();
		let at = |share: f64| {
			if totals.is_empty() {
				0.0
			} else {
				let index = ((totals.len() - 1) as f64 * share).round() as usize;
				totals[index] as f64 / 1000.0
			}
		};
		let summary = FrameSummary {
			frames: ring.frame_count,
			last: ring.frames.back().copied(),
			p50_ms: at(0.5),
			p95_ms: at(0.95),
			max_ms: totals.last().map_or(0.0, |us| *us as f64 / 1000.0),
			over_16ms: totals.iter().filter(|us| **us > 16_000).count() as u64,
		};
		if reset {
			ring.frames.clear();
			ring.frame_count = 0;
		}
		summary
	})
}

/// A stopwatch for one phase.
pub struct Stopwatch(Instant);

impl Stopwatch {
	/// Starts.
	pub fn start() -> Stopwatch {
		Stopwatch(Instant::now())
	}

	/// Microseconds since the start.
	pub fn micros(&self) -> u64 {
		u64::try_from(self.0.elapsed().as_micros()).unwrap_or(u64::MAX)
	}

	/// The time since the start.
	pub fn elapsed(&self) -> Duration {
		self.0.elapsed()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_log_ring_is_bounded_and_readable_from_a_sequence_number() {
		for n in 0..(LOG_CAPACITY + 50) {
			push(LogLevel::Info, "test-ring", format!("line {n}"));
		}
		let (all, next) = read(None, None, Some("line"), usize::MAX);
		assert!(all.len() <= LOG_CAPACITY);
		let (more, _) = read(Some(next), None, Some("line"), 10);
		assert!(more.is_empty());
		push(LogLevel::Error, "test-ring", "boom");
		let (errors, _) = read(Some(next), Some(LogLevel::Warn), None, 10);
		assert_eq!(errors.len(), 1);
		assert_eq!(errors[0].text, "boom");
	}

	#[test]
	fn frames_are_summarised() {
		for total in [1_000, 2_000, 30_000] {
			record_frame(
				1,
				FrameRecord {
					total_us: total,
					..FrameRecord::default()
				},
			);
		}
		let summary = frame_summary(false);
		assert!(summary.frames >= 3);
		assert!(summary.max_ms >= 30.0);
		assert!(summary.over_16ms >= 1);
	}

	#[test]
	fn frames_carry_a_stamp_and_a_time_on_the_log_clock() {
		const WINDOW: u64 = 9_001;
		let start = frame_count();
		let before = now_us();
		for stamp in [1_000_001, 1_000_002, 1_000_003] {
			record_frame(
				WINDOW,
				FrameRecord {
					stamp,
					..FrameRecord::default()
				},
			);
		}
		// A recorder that sets the time keeps it.
		record_frame(
			WINDOW,
			FrameRecord {
				stamp: 1_000_004,
				t_us: 5,
				..FrameRecord::default()
			},
		);
		let mine: Vec<_> = frames_since(start)
			.into_iter()
			.filter(|record| record.window == WINDOW)
			.collect();
		assert_eq!(mine.len(), 4);
		assert!(mine[..3].iter().all(|record| record.t_us >= before));
		assert!(
			mine.windows(2)
				.take(2)
				.all(|pair| pair[0].t_us <= pair[1].t_us)
		);
		assert!(mine.windows(2).all(|pair| pair[0].frame < pair[1].frame));
		assert_eq!(mine[3].t_us, 5);
		let first = first_stamped(1_000_002).expect("a frame carries the stamp");
		assert_eq!(first.stamp, 1_000_002);
		assert!(first_stamped(u64::MAX).is_none());
		assert!(frames_since(u64::MAX).is_empty());
	}

	#[test]
	fn the_clock_never_reads_zero() {
		assert!(now_us() >= 1);
	}
}
