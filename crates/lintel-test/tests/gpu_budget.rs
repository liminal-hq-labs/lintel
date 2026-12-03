// The GPU frame-time budget: p95 of 4 ms at 1x and 8 ms at 2x on a hardware adapter.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Times the GPU backend drawing a busy 1280 by 800 window: a ground, a few hundred rounded boxes
//! with borders, icon strokes, clips and layers, as a frame of the gallery would be. A frame is
//! the time from handing the list over to the GPU being done with it.
//!
//! The test only checks the budget when `LINTEL_GPU_BUDGET=1`, in a release build, on a hardware
//! adapter: a debug build and a software adapter (lavapipe, WARP) are far slower by design, and a
//! build machine's speed says nothing about the owner's. Otherwise it measures, prints and passes.
//! `make gpu-budget` runs it as meant.
//! `LINTEL_PARITY_REPORT=<file>` appends the numbers.

use std::io::Write as _;
use std::time::Instant;

use lintel_render::gpu::{AdapterPolicy, GpuBackend};
use lintel_render::{Backend, Target};
use lintel_scene::paint::rgba8;
use lintel_scene::{BezPath, DisplayList, Rect, Shape};

const WIDTH: f64 = 1280.0;
const HEIGHT: f64 = 800.0;
const WARM_UP: usize = 20;
const FRAMES: usize = 200;

fn busy_window() -> DisplayList {
	let mut list = DisplayList::new();
	list.fill(
		Rect::new(0.0, 0.0, WIDTH, HEIGHT),
		rgba8(0x12, 0x17, 0x41, 255),
	);
	for row in 0..16 {
		for column in 0..20 {
			let x = 16.0 + f64::from(column) * 62.0;
			let y = 16.0 + f64::from(row) * 48.0;
			let rect = Rect::new(x, y, x + 54.0, y + 40.0);
			list.fill(Shape::rounded(rect, 8.0), rgba8(0x20, 0x28, 0x5c, 255));
			list.stroke(Shape::rounded(rect, 8.0), 1.0, rgba8(0xe8, 0x99, 0x30, 255));
			let mut check = BezPath::new();
			check.move_to((x + 14.0, y + 22.0));
			check.line_to((x + 22.0, y + 30.0));
			check.line_to((x + 40.0, y + 10.0));
			list.stroke(check, 2.0, rgba8(0x7a, 0xe0, 0x9a, 255));
		}
	}
	list.push_clip(Shape::rounded(Rect::new(40.0, 40.0, 1240.0, 760.0), 16.0));
	list.push_layer(0.8);
	list.fill(
		Rect::new(0.0, 300.0, WIDTH, 500.0),
		rgba8(0xff, 0xff, 0xff, 60),
	);
	list.pop_layer();
	list.pop_clip();
	list
}

fn p95(mut times: Vec<f64>) -> f64 {
	times.sort_by(f64::total_cmp);
	times[(times.len() * 95).div_ceil(100) - 1]
}

fn measure(gpu: &mut GpuBackend, scale: f64) -> (f64, f64) {
	let list = busy_window();
	let target = Target::from_logical(WIDTH, HEIGHT, scale);
	let mut times = Vec::with_capacity(FRAMES);
	for frame in 0..WARM_UP + FRAMES {
		let started = Instant::now();
		gpu.render(&list, target).expect("the GPU draws the frame");
		gpu.wait_idle();
		if frame >= WARM_UP {
			times.push(started.elapsed().as_secs_f64() * 1000.0);
		}
	}
	let median = {
		let mut sorted = times.clone();
		sorted.sort_by(f64::total_cmp);
		sorted[sorted.len() / 2]
	};
	(median, p95(times))
}

#[test]
fn a_busy_frame_is_inside_the_budget() {
	let mut gpu = match GpuBackend::new(AdapterPolicy::Any) {
		Ok(gpu) => gpu,
		Err(reason) => {
			assert!(
				std::env::var("LINTEL_GPU_REQUIRED").as_deref() != Ok("1"),
				"a GPU was required but there is none: {reason}"
			);
			eprintln!("skipped: no GPU adapter ({reason})");
			return;
		}
	};
	let info = gpu.info().clone();
	let (median_1x, p95_1x) = measure(&mut gpu, 1.0);
	let (median_2x, p95_2x) = measure(&mut gpu, 2.0);
	let line = format!(
		"{info}: 1x median {median_1x:.2} ms, p95 {p95_1x:.2} ms (budget 4); 2x median {median_2x:.2} ms, p95 {p95_2x:.2} ms (budget 8)"
	);
	eprintln!("{line}");
	if let Some(report) = std::env::var_os("LINTEL_PARITY_REPORT").filter(|path| !path.is_empty())
		&& let Ok(mut file) = std::fs::OpenOptions::new()
			.create(true)
			.append(true)
			.open(report)
	{
		let _ = writeln!(file, "frame time, 1280x800 busy window: {line}");
	}
	let checked = !cfg!(debug_assertions)
		&& std::env::var_os("LINTEL_GPU_BUDGET").is_some_and(|value| value == "1");
	if checked && !info.software {
		assert!(
			p95_1x <= 4.0,
			"1x p95 {p95_1x:.2} ms is over 4 ms on {info}"
		);
		assert!(
			p95_2x <= 8.0,
			"2x p95 {p95_2x:.2} ms is over 8 ms on {info}"
		);
	}
}
