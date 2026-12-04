// The CPU backend's speed budget, for a full window redraw.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A full redraw of a 1280 by 800 window on the CPU backend: p95 of 8 ms or less at 1x and 16 ms
//! or less at 2x (UIK-17), in the fast mode windows use. The golden mode is slower by design and
//! is measured, not gated. Run it with `cargo test --release -p lintel-render --test budget`. A
//! debug build ignores it (a debug rasteriser is far too slow to time), so `make validate` does not
//! run it.

use std::time::Instant;

use lintel_render::{Backend, CpuBackend, CpuMode, ShadowCache, ShadowSpec, Target};
use lintel_scene::paint::rgba8;
use lintel_scene::{Colour, DisplayList, Rect, Shape, Vec2};

const FRAMES: usize = 60;
const WARM_UP: usize = 5;

/// A window's worth of paint: a ground, a window shadow, 400 rounded rows with a stroke each, a
/// clip and a faded group. No text, which is `lintel-text`'s budget.
fn window() -> DisplayList {
	let mut list = DisplayList::new();
	let mut shadows = ShadowCache::new();
	list.fill(
		Rect::new(0.0, 0.0, 1280.0, 800.0),
		rgba8(0x12, 0x17, 0x41, 255),
	);
	shadows.draw(
		&mut list,
		Rect::new(8.0, 8.0, 1272.0, 792.0),
		ShadowSpec::new(12.0, 24.0, Colour::from_rgba8(0, 0, 0, 110)),
		Vec2::new(0.0, 8.0),
	);
	list.push_clip(Shape::rounded(Rect::new(8.0, 8.0, 1272.0, 792.0), 12.0));
	for row in 0..400 {
		let (x, y) = (
			24.0 + f64::from(row % 4) * 310.0,
			24.0 + f64::from(row / 4) * 7.4,
		);
		let rect = Shape::rounded(Rect::new(x, y, x + 300.0, y + 6.0), 3.0);
		list.fill(rect.clone(), rgba8(0x20, 0x28, 0x70, 255));
		list.stroke(rect, 1.0, rgba8(0xe8, 0x99, 0x30, 200));
	}
	list.push_layer(0.55);
	list.fill(
		Rect::new(300.0, 200.0, 900.0, 600.0),
		rgba8(0xff, 0xf3, 0xde, 255),
	);
	list.pop_layer();
	list.pop_clip();
	list
}

fn p95(mode: CpuMode, scale: f32) -> f64 {
	let list = window();
	let mut backend = CpuBackend::new(mode);
	let target = Target {
		width: (1280.0 * scale) as u32,
		height: (800.0 * scale) as u32,
		scale,
		origin: [0.0, 0.0],
	};
	let mut times = Vec::new();
	for frame in 0..FRAMES + WARM_UP {
		let started = Instant::now();
		backend.render(&list, target).unwrap();
		if frame >= WARM_UP {
			times.push(started.elapsed().as_secs_f64() * 1000.0);
		}
	}
	times.sort_by(f64::total_cmp);
	let p95 = times[((times.len() - 1) as f64 * 0.95).round() as usize];
	println!("{mode:?} at {scale}x: p95 {p95:.2} ms");
	p95
}

#[test]
#[cfg_attr(debug_assertions, ignore = "timing needs a release build")]
fn a_full_redraw_fits_the_budget() {
	let fast_1x = p95(CpuMode::Fast, 1.0);
	let fast_2x = p95(CpuMode::Fast, 2.0);
	let _ = p95(CpuMode::Golden, 1.0);
	let _ = p95(CpuMode::Golden, 2.0);
	assert!(fast_1x <= 8.0, "fast 1x p95 {fast_1x:.2} ms is over 8 ms");
	assert!(fast_2x <= 16.0, "fast 2x p95 {fast_2x:.2} ms is over 16 ms");
}
