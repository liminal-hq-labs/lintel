// Live images: the backends update only what changed, allocate nothing in a steady stream and hold one entry.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `LiveImage` through the CPU backend (the goldens' reference), the plain `Picture` widget and
//! the image viewer, and the GPU backend where `LINTEL_GPU_PARITY=1` is set.
//!
//! The budgets run in release (`make live-image-budget`); a debug build runs each scenario a few
//! times and checks only what is not about speed. The allocation gate runs in debug too: it counts
//! the allocations of the calling thread only, so tests running side by side do not disturb it.
//!
//! - **Band updates:** 64 new rows of a 1 megapixel picture drawn smaller than itself: p95 4 ms for
//!   the prepare step.
//! - **Platen's live case:** a 512 by 512 live image rewritten whole 300 times, each followed by a
//!   CPU render with the previous display list dropped: p95 2 ms for the write plus the prepare
//!   step, and no allocation inside `write_rect` or the prepare step after the first two writes.

use std::cell::Cell;
use std::time::Instant;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::geometry::{Rect as CoreRect, Size};
use lintel_core::layout::Dim;
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_render::cpu::CpuBackend;
use lintel_render::{Backend, Frame, Target};
use lintel_scene::image::{Image, ImageFilter, LiveImage};
use lintel_scene::{DisplayList, Rect};
use lintel_test::Harness;
use lintel_test::parity::{self, Parity};
use lintel_widgets::image_view::{ImageView, RegionOverlay, View};
use lintel_widgets::marquee::MarqueeRect;
use lintel_widgets::picture::Picture;

/// Counts the allocations (and growths) made on a thread that has turned counting on. The one place
/// in the workspace's tests that needs `unsafe`: a `GlobalAlloc` cannot be written without it.
#[allow(unsafe_code)]
mod counting {
	use std::alloc::{GlobalAlloc, Layout, System};
	use std::cell::Cell;

	pub struct Counting;

	thread_local! {
		pub static COUNTING: Cell<bool> = const { Cell::new(false) };
		pub static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
	}

	fn note() {
		// `try_with`: a thread being torn down has no counters, and must still allocate.
		let _ = COUNTING.try_with(|on| {
			if on.get() {
				let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
			}
		});
	}

	// SAFETY: every method defers to `System`, which upholds the `GlobalAlloc` contract; the counting
	// only touches const-initialised thread-local cells.
	unsafe impl GlobalAlloc for Counting {
		unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
			note();
			unsafe { System.alloc(layout) }
		}
		unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
			note();
			unsafe { System.alloc_zeroed(layout) }
		}
		unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
			unsafe { System.dealloc(pointer, layout) }
		}
		unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
			note();
			unsafe { System.realloc(pointer, layout, size) }
		}
	}

	#[global_allocator]
	static ALLOCATOR: Counting = Counting;
}

use counting::{ALLOCATIONS, COUNTING};

/// How many allocations `work` makes on this thread.
fn allocations_in<T>(work: impl FnOnce() -> T) -> (T, u64) {
	ALLOCATIONS.with(|count| count.set(0));
	COUNTING.with(|on| on.set(true));
	let result = work();
	COUNTING.with(|on| on.set(false));
	(result, ALLOCATIONS.with(Cell::get))
}

/// Straight RGBA8 for `width` by `height` pixels with something in every pixel and some alpha.
fn noise(width: u32, height: u32, seed: u32) -> Vec<u8> {
	let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
	(0..width * height * 4)
		.map(|_| {
			state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
			(state >> 24) as u8
		})
		.collect()
}

fn list_of(image: &Image, dest: Rect, filter: ImageFilter) -> DisplayList {
	let mut list = DisplayList::new();
	list.image_with(image.clone(), dest, filter);
	list
}

fn draw(backend: &mut CpuBackend, list: &DisplayList, width: f64, height: f64) -> Frame {
	backend
		.render(list, Target::from_logical(width, height, 1.0))
		.expect("the CPU draws");
	backend.read_frame().expect("a frame was drawn")
}

/// The finished image drawn by a backend that has never seen a live image.
fn reference(image: &Image, dest: Rect, filter: ImageFilter, size: (f64, f64)) -> Frame {
	let plain = Image::new(image.width, image.height, image.pixels.to_vec()).unwrap();
	assert!(plain.live().is_none());
	draw(
		&mut CpuBackend::golden(),
		&list_of(&plain, dest, filter),
		size.0,
		size.1,
	)
}

/// Fills a live image in eight bands, drawing after each, and returns the last frame and the
/// backend.
fn filled_in_bands(
	live: &mut LiveImage,
	dest: Rect,
	filter: ImageFilter,
	size: (f64, f64),
) -> (Frame, CpuBackend) {
	let mut backend = CpuBackend::golden();
	let height = live.height();
	let band = height.div_ceil(8);
	let mut frame = draw(
		&mut backend,
		&list_of(&live.image(), dest, filter),
		size.0,
		size.1,
	);
	for n in 0..8 {
		let first = n * band;
		if first >= height {
			break;
		}
		let rows = band.min(height - first);
		live.write_rows(first, &noise(live.width(), rows, 100 + n));
		frame = draw(
			&mut backend,
			&list_of(&live.image(), dest, filter),
			size.0,
			size.1,
		);
	}
	(frame, backend)
}

#[test]
fn eight_bands_draw_the_same_bytes_as_one_build() {
	let cases = [
		// Drawn at its own size, drawn smaller (averaged), and nearest.
		(
			(60_u32, 40_u32),
			Rect::new(0.0, 0.0, 60.0, 40.0),
			ImageFilter::Smooth,
		),
		(
			(60, 40),
			Rect::new(0.0, 0.0, 23.0, 17.0),
			ImageFilter::Smooth,
		),
		(
			(61, 43),
			Rect::new(3.0, 2.0, 40.0, 30.0),
			ImageFilter::Nearest,
		),
		(
			(50, 47),
			Rect::new(0.0, 0.0, 90.0, 80.0),
			ImageFilter::Smooth,
		),
	];
	for ((width, height), dest, filter) in cases {
		let mut live = LiveImage::new(width, height, [10, 20, 30, 255]);
		let size = (100.0, 90.0);
		let (frame, backend) = filled_in_bands(&mut live, dest, filter, size);
		assert_eq!(
			frame.rgba,
			reference(&live.image(), dest, filter, size).rgba,
			"{width}x{height} drawn into {dest:?} with {filter:?}"
		);
		assert_eq!(backend.cached_images(), 1);
	}
}

#[test]
fn only_the_changed_rows_are_prepared() {
	// 1:1: ten changed rows are ten rows of work.
	let mut live = LiveImage::new(200, 200, [0, 0, 0, 255]);
	let mut backend = CpuBackend::golden();
	let whole = Rect::new(0.0, 0.0, 200.0, 200.0);
	draw(
		&mut backend,
		&list_of(&live.image(), whole, ImageFilter::Smooth),
		200.0,
		200.0,
	);
	assert_eq!(backend.live_rows_prepared(), 200);
	live.write_rows(50, &noise(200, 10, 1));
	draw(
		&mut backend,
		&list_of(&live.image(), whole, ImageFilter::Smooth),
		200.0,
		200.0,
	);
	assert_eq!(backend.live_rows_prepared(), 210);

	// Drawn at half size: source rows 50..60 reach output rows 25..30.
	let half = Rect::new(0.0, 0.0, 100.0, 100.0);
	let mut backend = CpuBackend::golden();
	draw(
		&mut backend,
		&list_of(&live.image(), half, ImageFilter::Smooth),
		200.0,
		200.0,
	);
	assert_eq!(backend.live_rows_prepared(), 100);
	live.write_rows(50, &noise(200, 10, 2));
	let frame = draw(
		&mut backend,
		&list_of(&live.image(), half, ImageFilter::Smooth),
		200.0,
		200.0,
	);
	assert_eq!(backend.live_rows_prepared(), 105);
	assert_eq!(
		frame.rgba,
		reference(&live.image(), half, ImageFilter::Smooth, (200.0, 200.0)).rgba
	);

	// Nothing new: nothing prepared. A snapshot drawn again is a hit.
	draw(
		&mut backend,
		&list_of(&live.image(), half, ImageFilter::Smooth),
		200.0,
		200.0,
	);
	assert_eq!(backend.live_rows_prepared(), 105);
}

#[test]
fn a_backend_further_behind_than_the_history_prepares_the_whole_image() {
	let mut live = LiveImage::new(64, 64, [0, 0, 0, 255]);
	let mut backend = CpuBackend::golden();
	let dest = Rect::new(0.0, 0.0, 64.0, 64.0);
	draw(
		&mut backend,
		&list_of(&live.image(), dest, ImageFilter::Smooth),
		64.0,
		64.0,
	);
	for n in 0..40_u32 {
		live.write_rows(n % 60, &noise(64, 2, n));
	}
	let frame = draw(
		&mut backend,
		&list_of(&live.image(), dest, ImageFilter::Smooth),
		64.0,
		64.0,
	);
	assert_eq!(backend.live_rows_prepared(), 128);
	assert_eq!(
		frame.rgba,
		reference(&live.image(), dest, ImageFilter::Smooth, (64.0, 64.0)).rgba
	);
}

#[test]
fn three_hundred_replacements_leave_one_entry_and_a_resize_keeps_it() {
	let mut live = LiveImage::new(40, 40, [0, 0, 0, 255]);
	let mut backend = CpuBackend::golden();
	let dest = Rect::new(0.0, 0.0, 40.0, 40.0);
	for n in 0..300_u32 {
		live.write_rect((0, 0, 40, 40), &noise(40, 40, n));
		draw(
			&mut backend,
			&list_of(&live.image(), dest, ImageFilter::Smooth),
			40.0,
			40.0,
		);
	}
	assert_eq!(backend.cached_images(), 1);
	// A selection dragged bigger: the same id, drawn whole at its own size, still one entry.
	for side in 41..60_u32 {
		live.resize(side, side, [9, 9, 9, 255]);
		live.write_rows(0, &noise(side, 3, side));
		let dest = Rect::new(0.0, 0.0, f64::from(side), f64::from(side));
		let frame = draw(
			&mut backend,
			&list_of(&live.image(), dest, ImageFilter::Smooth),
			60.0,
			60.0,
		);
		assert_eq!(
			frame.rgba,
			reference(&live.image(), dest, ImageFilter::Smooth, (60.0, 60.0)).rgba
		);
	}
	assert_eq!(backend.cached_images(), 1);
}

#[test]
fn plain_images_not_drawn_for_120_renders_are_dropped_before_the_limit() {
	let mut backend = CpuBackend::golden();
	let stale = Image::from_rgba8(4, 4, &noise(4, 4, 1)).unwrap();
	let kept = Image::from_rgba8(4, 4, &noise(4, 4, 2)).unwrap();
	let dest = Rect::new(0.0, 0.0, 4.0, 4.0);
	let mut list = DisplayList::new();
	list.image(stale, dest);
	list.image(kept.clone(), dest);
	draw(&mut backend, &list, 8.0, 8.0);
	assert_eq!(backend.cached_images(), 2);
	let only_kept = list_of(&kept, dest, ImageFilter::Smooth);
	for _ in 0..119 {
		draw(&mut backend, &only_kept, 8.0, 8.0);
	}
	assert_eq!(
		backend.cached_images(),
		2,
		"drawn 119 renders ago is not stale yet"
	);
	draw(&mut backend, &only_kept, 8.0, 8.0);
	assert_eq!(
		backend.cached_images(),
		1,
		"120 renders without a draw is stale, and the base picture stays"
	);

	// A new plain image every render, as an app without `LiveImage` does: the cache stays well
	// under the 256-entry limit that used to clear it all.
	let mut most = 0;
	for n in 0..600_u32 {
		let image = Image::from_rgba8(4, 4, &noise(4, 4, 1000 + n)).unwrap();
		let mut list = DisplayList::new();
		list.image(kept.clone(), dest);
		list.image(image, dest);
		draw(&mut backend, &list, 8.0, 8.0);
		most = most.max(backend.cached_images());
	}
	assert!(most <= 121, "the cache held {most} entries");
}

#[test]
fn a_steady_stream_of_writes_allocates_nothing() {
	for dest in [
		Rect::new(0.0, 0.0, 512.0, 512.0),
		Rect::new(0.0, 0.0, 300.0, 300.0),
	] {
		let mut live = LiveImage::new(512, 512, [0, 0, 0, 255]);
		let mut backend = CpuBackend::golden();
		let mut held = live.image();
		let mut counts = Vec::new();
		for n in 0..12_u32 {
			let straight = noise(512, 512, n);
			let ((), written) = allocations_in(|| live.write_rect((0, 0, 512, 512), &straight));
			let snapshot = live.image();
			let (ok, prepared) = allocations_in(|| {
				backend.prepare_image(
					&snapshot,
					ImageFilter::Smooth,
					dest.width(),
					dest.height(),
					1.0,
				)
			});
			assert!(ok);
			// The rest of a render may allocate as it does today; the previous list is dropped.
			let list = list_of(&snapshot, dest, ImageFilter::Smooth);
			draw(&mut backend, &list, 512.0, 512.0);
			held = snapshot;
			counts.push((written, prepared));
		}
		drop(held);
		for (n, (written, prepared)) in counts.iter().enumerate().skip(2) {
			assert_eq!(
				(*written, *prepared),
				(0, 0),
				"write {n} into {dest:?} allocated: {counts:?}"
			);
		}
		assert_eq!(backend.cached_images(), 1);
	}
}

#[test]
fn a_partial_write_to_a_held_snapshot_keeps_the_rest_of_the_picture() {
	// The spare buffer holds the picture of two writes ago: the copy across must make it current.
	let mut live = LiveImage::new(32, 32, [0, 0, 0, 255]);
	let mut backend = CpuBackend::golden();
	let dest = Rect::new(0.0, 0.0, 32.0, 32.0);
	let mut held = live.image();
	for n in 0..10_u32 {
		live.write_rect((n * 3, n * 2, 8, 6), &noise(8, 6, n));
		let snapshot = live.image();
		let frame = draw(
			&mut backend,
			&list_of(&snapshot, dest, ImageFilter::Smooth),
			32.0,
			32.0,
		);
		assert_eq!(
			frame.rgba,
			reference(&snapshot, dest, ImageFilter::Smooth, (32.0, 32.0)).rgba,
			"after write {n}"
		);
		held = snapshot;
	}
	drop(held);
}

#[test]
fn a_live_image_draws_through_the_picture_widget() {
	#[derive(Clone, Debug)]
	enum Msg {}
	struct Shown(Image);
	impl App for Shown {
		type Msg = Msg;
		fn update(&mut self, message: Msg) -> Task<Msg> {
			match message {}
		}
		fn view(&self) -> Element<Msg> {
			Element::from(Picture::new(self.0.clone()))
		}
		fn title(&self) -> UiText {
			UiText::data("Live picture") // check-i18n: allow
		}
	}
	let mut live = LiveImage::new(48, 32, [0, 0, 0, 255]);
	live.write_rows(4, &noise(48, 9, 3));
	let live_shot = Harness::builder()
		.size(60.0, 40.0)
		.build(Shown(live.image()))
		.frame(1.0);
	let plain = Image::new(48, 32, live.image().pixels.to_vec()).unwrap();
	let plain_shot = Harness::builder()
		.size(60.0, 40.0)
		.build(Shown(plain))
		.frame(1.0);
	assert_eq!(live_shot.rgba, plain_shot.rgba);
}

#[test]
fn a_live_overlay_in_the_image_viewer_draws_like_a_plain_one_and_holds_one_entry() {
	#[derive(Clone, Debug)]
	enum Msg {}
	struct Viewer(Image, Image);
	impl App for Viewer {
		type Msg = Msg;
		fn update(&mut self, message: Msg) -> Task<Msg> {
			match message {}
		}
		fn view(&self) -> Element<Msg> {
			let rect = CoreRect::new(20.0, 20.0, 148.0, 148.0);
			Element::from(
				ImageView::new(UiText::data("Preview"), Size::new(200.0, 200.0)) // check-i18n: allow
					.picture(self.1.clone(), CoreRect::new(0.0, 0.0, 200.0, 200.0))
					.view(View::FIT)
					.overlays(vec![RegionOverlay::new(
						self.0.clone(),
						MarqueeRect::from_rect(rect),
					)]),
			)
			.width(Dim::Px(220.0))
			.height(Dim::Px(220.0))
		}
		fn title(&self) -> UiText {
			UiText::data("Viewer") // check-i18n: allow
		}
	}
	let base = Image::from_rgba8(4, 4, &[90; 64]).unwrap();
	let mut live = LiveImage::new(128, 128, [0, 0, 0, 0]);
	let mut backend = CpuBackend::golden();
	let target = Target::from_logical(220.0, 220.0, 1.0);
	for n in 0..20_u32 {
		live.write_rect((0, (n * 6) % 120, 128, 8), &noise(128, 8, n));
		let mut ui = Harness::builder()
			.size(220.0, 220.0)
			.build(Viewer(live.image(), base.clone()));
		backend.render(ui.runtime().frame(), target).unwrap();
	}
	let live_frame = backend.read_frame().unwrap();
	let plain = Image::new(128, 128, live.image().pixels.to_vec()).unwrap();
	let mut plain_ui = Harness::builder()
		.size(220.0, 220.0)
		.build(Viewer(plain, base.clone()));
	let mut fresh = CpuBackend::golden();
	fresh.render(plain_ui.runtime().frame(), target).unwrap();
	assert_eq!(live_frame.rgba, fresh.read_frame().unwrap().rgba);
	// The picture, the overlay's live entry and nothing from the twenty frames before.
	assert!(backend.cached_images() <= 2, "{}", backend.cached_images());
}

#[test]
fn the_gpu_draws_a_live_image_as_it_draws_the_finished_picture() {
	if !parity::enabled() {
		eprintln!("GPU parity is off (LINTEL_GPU_PARITY=1 turns it on)");
		return;
	}
	let mut live = LiveImage::new(96, 64, [0, 0, 0, 255]);
	for (n, dest) in [
		Rect::new(0.0, 0.0, 96.0, 64.0),
		Rect::new(0.0, 0.0, 40.0, 30.0),
	]
	.into_iter()
	.enumerate()
	{
		// Frames in between make the GPU cache see several generations. The bands are smooth, as
		// the parity limits are for pictures and not for noise.
		let mut gpu = Vec::new();
		for band in 0..4_u32 {
			let rows: Vec<u8> = (0..16_u32)
				.flat_map(|row| {
					(0..96_u32).flat_map(move |x| {
						[
							(x * 2) as u8,
							((band * 16 + row) * 3) as u8,
							(n as u32 * 90) as u8,
							255,
						]
					})
				})
				.collect();
			live.write_rows(band * 16, &rows);
			gpu.push(parity::gpu_frame(
				&list_of(&live.image(), dest, ImageFilter::Smooth),
				96.0,
				64.0,
				1.0,
			));
		}
		let Some(Ok(last)) = gpu.pop() else {
			eprintln!("no GPU adapter: {gpu:?}");
			return;
		};
		// The same backend draws the finished picture, plain, to the same bytes; and it matches the
		// CPU reference within the parity limits.
		let plain = Image::new(96, 64, live.image().pixels.to_vec()).unwrap();
		let plain_frame =
			parity::gpu_frame(&list_of(&plain, dest, ImageFilter::Smooth), 96.0, 64.0, 1.0)
				.expect("the adapter drew a frame a moment ago");
		assert_eq!(
			last.rgba, plain_frame.rgba,
			"{dest:?}: live against plain on the GPU"
		);
		let expected = reference(&live.image(), dest, ImageFilter::Smooth, (96.0, 64.0));
		let parity = Parity::compare(&expected, &last);
		assert!(parity.passes(), "{dest:?}: {}", parity.summary());
	}
}

// ---- Budgets ----

fn frames() -> usize {
	if cfg!(debug_assertions) { 6 } else { 300 }
}

fn percentile(times: &mut [f64], share: usize) -> f64 {
	times.sort_by(f64::total_cmp);
	times[(times.len() * share / 100).min(times.len() - 1)]
}

fn report(name: &str, budget: f64, times: &mut [f64]) {
	let (median, p95, max) = (
		percentile(times, 50),
		percentile(times, 95),
		percentile(times, 100),
	);
	eprintln!(
		"{name}: median {median:.3} ms, p95 {p95:.3} ms, max {max:.3} ms (budget p95 {budget} ms)"
	);
	if !cfg!(debug_assertions) {
		assert!(
			p95 <= budget,
			"{name}: p95 {p95:.3} ms is over the {budget} ms budget"
		);
	}
}

fn millis(since: Instant) -> f64 {
	since.elapsed().as_secs_f64() * 1000.0
}

#[test]
fn sixty_four_new_rows_of_a_megapixel_picture_prepare_in_4_ms() {
	// A 1000 by 1000 picture drawn at 784 by 784 on a 1280 by 800 target, on the fast backend.
	let mut live = LiveImage::new(1000, 1000, [0, 0, 0, 255]);
	live.write_rows(0, &noise(1000, 1000, 5));
	let mut backend = CpuBackend::fast();
	let dest = Rect::new(8.0, 8.0, 792.0, 792.0);
	draw(
		&mut backend,
		&list_of(&live.image(), dest, ImageFilter::Smooth),
		1280.0,
		800.0,
	);
	let rows = noise(1000, 64, 6);
	let (mut prepare, mut write, mut render) = (Vec::new(), Vec::new(), Vec::new());
	let mut held = live.image();
	for n in 0..frames() {
		let started = Instant::now();
		live.write_rows(((n * 64) % 936) as u32, &rows);
		write.push(millis(started));
		let snapshot = live.image();
		let started = Instant::now();
		backend.prepare_image(
			&snapshot,
			ImageFilter::Smooth,
			dest.width(),
			dest.height(),
			1.0,
		);
		prepare.push(millis(started));
		let list = list_of(&snapshot, dest, ImageFilter::Smooth);
		let started = Instant::now();
		draw(&mut backend, &list, 1280.0, 800.0);
		render.push(millis(started));
		held = snapshot;
	}
	drop(held);
	report("64 new rows, prepare step", 4.0, &mut prepare);
	report(
		"64 new rows, write (not budgeted)",
		f64::INFINITY,
		&mut write,
	);
	report(
		"64 new rows, whole render (not budgeted)",
		f64::INFINITY,
		&mut render,
	);
	assert_eq!(backend.cached_images(), 1);
}

#[test]
fn a_512_square_live_image_rewritten_whole_takes_2_ms_to_write_and_prepare() {
	let mut live = LiveImage::new(512, 512, [0, 0, 0, 255]);
	let mut backend = CpuBackend::fast();
	let dest = Rect::new(0.0, 0.0, 512.0, 512.0);
	let patterns: Vec<Vec<u8>> = (0..4).map(|n| noise(512, 512, n)).collect();
	let mut times = Vec::new();
	let mut allocations = Vec::new();
	let mut held = live.image();
	for n in 0..frames() {
		let started = Instant::now();
		let ((), written) = allocations_in(|| live.write_rect((0, 0, 512, 512), &patterns[n % 4]));
		let snapshot = live.image();
		let (_, prepared) = allocations_in(|| {
			backend.prepare_image(&snapshot, ImageFilter::Smooth, 512.0, 512.0, 1.0)
		});
		times.push(millis(started));
		allocations.push((written, prepared));
		// The render, then the previous display list goes.
		draw(
			&mut backend,
			&list_of(&snapshot, dest, ImageFilter::Smooth),
			512.0,
			512.0,
		);
		held = snapshot;
	}
	drop(held);
	report(
		"512 x 512 rewritten whole, write plus prepare",
		2.0,
		&mut times,
	);
	let late: u64 = allocations.iter().skip(2).map(|(a, b)| a + b).sum();
	eprintln!(
		"allocations in write_rect and the prepare step after the first two writes: {late} (first two: {:?})",
		&allocations[..2]
	);
	assert_eq!(late, 0);
}
