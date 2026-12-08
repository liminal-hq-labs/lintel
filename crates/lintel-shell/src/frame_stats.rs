// Opt-in frame statistics, printed to stderr once a second.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Frame statistics (`LINTEL_FRAME_STATS=1`, or `WindowConfig::frame_stats`): once a second, one
//! line with the redraws that second and where the time went per redraw: the view and tree
//! rebuild, layout, painting the display list, drawing it (the raster step on the CPU, the draw
//! call on the GPU) and showing it. The first line says which renderer draws and why.

use std::time::{Duration, Instant};

use lintel_core::runtime::Stats;

/// How long the stages of one redraw took.
#[derive(Copy, Clone, Debug, Default)]
pub struct PresentTimes {
	/// Drawing the display list.
	pub render: Duration,
	/// Showing the drawn frame.
	pub show: Duration,
}

/// The counters of one second.
pub struct FrameStats {
	since: Instant,
	redraws: u32,
	render: Duration,
	show: Duration,
	slowest: Duration,
	before: Stats,
	said_renderer: bool,
}

impl FrameStats {
	/// Starts counting from `stats`.
	pub fn new(stats: Option<Stats>) -> FrameStats {
		FrameStats {
			since: Instant::now(),
			redraws: 0,
			render: Duration::ZERO,
			show: Duration::ZERO,
			slowest: Duration::ZERO,
			before: stats.unwrap_or_default(),
			said_renderer: false,
		}
	}

	/// Notes one redraw that took `total`, and prints the line when a second has passed.
	pub fn redraw(
		&mut self,
		total: Duration,
		times: PresentTimes,
		stats: Option<Stats>,
		renderer: &str,
	) {
		if !self.said_renderer {
			self.said_renderer = true;
			eprintln!("frame-stats: renderer: {renderer}");
		}
		self.redraws += 1;
		self.render += times.render;
		self.show += times.show;
		self.slowest = self.slowest.max(total);
		if self.since.elapsed() < Duration::from_secs(1) {
			return;
		}
		let stats = stats.unwrap_or_default();
		let seconds = self.since.elapsed().as_secs_f64();
		let n = f64::from(self.redraws.max(1));
		let ms = |micros: u64| micros as f64 / 1000.0 / n;
		let each = |time: Duration| time.as_secs_f64() * 1000.0 / n;
		eprintln!(
			"frame-stats: {:.1} redraws/s | per redraw: view {:.2} ms ({} rebuilds), layout {:.2} ms ({} layouts), paint {:.2} ms ({} paints), render {:.2} ms, present {:.2} ms | slowest {:.1} ms",
			f64::from(self.redraws) / seconds,
			ms(stats.view_micros - self.before.view_micros),
			stats.rebuilds - self.before.rebuilds,
			ms(stats.layout_micros - self.before.layout_micros),
			stats.layouts - self.before.layouts,
			ms(stats.paint_micros - self.before.paint_micros),
			stats.paints - self.before.paints,
			each(self.render),
			each(self.show),
			self.slowest.as_secs_f64() * 1000.0,
		);
		self.since = Instant::now();
		self.redraws = 0;
		self.render = Duration::ZERO;
		self.show = Duration::ZERO;
		self.slowest = Duration::ZERO;
		self.before = stats;
	}
}

/// Whether the environment turns the statistics on.
pub fn from_environment() -> bool {
	std::env::var_os("LINTEL_FRAME_STATS").is_some_and(|value| value != "0")
}
