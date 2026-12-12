// Speed budget: the image viewer's frames while a marquee is dragged and while pictures change.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The image viewer's speed budgets. Run them in release: `make image-view-budget`. A debug build
//! only runs each scenario a few frames, because debug code is not what the budgets are about.
//!
//! A frame is the whole of what a pointer move costs: the event, the app's `update` and the view
//! rebuilt from it, layout, painting the display list, and rasterising it on the CPU backend in its
//! fast mode (what the shell draws with when there is no GPU), at 1280 by 800 at 1x. The picture
//! is 1 megapixel, drawn smaller than itself, with 50 marquees and the dim on, which redraws the
//! picture under every marquee. The new pictures are made before the timer starts: the viewer's
//! cost is what is measured, not the app's raster.
//!
//! - **Handle drag:** p95 8 ms, the toolkit's full-redraw budget.
//! - **New picture each frame:** p95 16 ms, a preview filling in without `LiveImage`.
//! - **Live case (Platen):** three 512 by 512 overlays over the picture, one replaced by a new
//!   plain image every frame while another marquee is dragged: p95 8 ms. The maximum is reported
//!   too: the backend's image cache clears at 256 entries, and that frame is slower.

use std::time::Instant;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::geometry::{Point, Rect, Size};
use lintel_core::layout::Dim;
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_render::cpu::CpuBackend;
use lintel_render::{Backend, Target};
use lintel_scene::image::Image;
use lintel_test::Harness;
use lintel_widgets::image_view::{ImageView, MarqueeEvent, RegionOverlay, View};
use lintel_widgets::marquee::{Marquee, MarqueeId, MarqueeRect, MarqueeRules, Quarter};

const WIDTH: f64 = 1280.0;
const HEIGHT: f64 = 800.0;

/// The picture is 1000 by 1000 pixels: one megapixel.
const SIDE: u32 = 1000;

fn text(text: &'static str) -> UiText {
	UiText::data(text) // check-i18n: allow
}

/// A picture with something in every pixel, as a new buffer each call.
fn picture(seed: u8) -> Image {
	let mut pixels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
	for y in 0..SIDE {
		for x in 0..SIDE {
			pixels.extend_from_slice(&[
				(x as u8).wrapping_add(seed),
				(y as u8).wrapping_add(seed),
				((x + y) / 8) as u8,
				255,
			]);
		}
	}
	Image::new(SIDE, SIDE, pixels).expect("the size is right")
}

fn overlay_image(seed: u8) -> Image {
	let mut pixels = Vec::with_capacity(512 * 512 * 4);
	for y in 0..512_u32 {
		for x in 0..512_u32 {
			pixels.extend_from_slice(&[(x as u8) ^ seed, (y as u8) ^ seed, seed, 255]);
		}
	}
	Image::new(512, 512, pixels).expect("the size is right")
}

fn marquee(id: u64, rect: Rect) -> Marquee {
	Marquee {
		id: MarqueeId(id),
		rect: MarqueeRect::from_rect(rect),
		chip: Some(UiText::data(id.to_string())), // check-i18n: allow
		checked: Some(true),
		turn: Quarter::Up,
		name: UiText::data(format!("Selection {id}")), // check-i18n: allow
		description: None,
		locked: false,
	}
}

#[derive(Clone, Debug)]
enum Msg {
	Marquee(MarqueeEvent),
	Picture(Image),
	Overlay(usize, Image),
}

struct Scene {
	picture: Image,
	marquees: Vec<Marquee>,
	active: MarqueeId,
	overlays: Vec<RegionOverlay>,
}

impl App for Scene {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::Marquee(MarqueeEvent::Changed(changes)) => {
				for (id, rect) in changes {
					if let Some(marquee) = self.marquees.iter_mut().find(|m| m.id == id) {
						marquee.rect = rect;
					}
				}
			}
			Msg::Marquee(_) => {}
			Msg::Picture(image) => self.picture = image,
			Msg::Overlay(index, image) => self.overlays[index].image = image,
		}
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let side = f64::from(SIDE);
		Element::from(
			ImageView::new(text("Preview"), Size::new(side, side))
				.picture(self.picture.clone(), Rect::new(0.0, 0.0, side, side))
				.view(View::FIT)
				.marquees(self.marquees.clone())
				.active(Some(self.active))
				.rules(MarqueeRules::default())
				.dim_outside(Some(0.35))
				.overlays(self.overlays.clone())
				.on_marquee(Msg::Marquee),
		)
		.width(Dim::Px(WIDTH as f32))
		.height(Dim::Px(HEIGHT as f32))
	}

	fn title(&self) -> UiText {
		text("Image viewer budget")
	}
}

/// Fifty marquees of 80 by 60 units in ten columns, and one more (id 100) to drag.
fn fifty() -> Vec<Marquee> {
	let mut all: Vec<Marquee> = (0..50_u64)
		.map(|n| {
			let (column, row) = ((n % 10) as f64, (n / 10) as f64);
			let (x, y) = (30.0 + column * 95.0, 30.0 + row * 80.0);
			marquee(n + 1, Rect::new(x, y, x + 80.0, y + 60.0))
		})
		.collect();
	all.push(marquee(100, Rect::new(300.0, 500.0, 420.0, 600.0)));
	all
}

fn percentile(times: &mut [f64], share: usize) -> f64 {
	times.sort_by(f64::total_cmp);
	times[(times.len() * share / 100).min(times.len() - 1)]
}

/// Where the active marquee's bottom right handle is in the window, for the Fit view.
fn handle_at() -> Point {
	// Fit: (800 - 16) / 1000 units a pixel, centred in 1280 by 800.
	let scale = (HEIGHT - 16.0) / f64::from(SIDE);
	let left = (WIDTH - f64::from(SIDE) * scale) / 2.0;
	Point::new(left + 420.0 * scale, 8.0 + 600.0 * scale)
}

struct Run {
	ui: Harness<Scene>,
	backend: CpuBackend,
}

impl Run {
	fn new(overlays: Vec<RegionOverlay>) -> Run {
		let scene = Scene {
			picture: picture(0),
			marquees: fifty(),
			active: MarqueeId(100),
			overlays,
		};
		let mut ui = Harness::builder().size(WIDTH, HEIGHT).build(scene);
		ui.describe();
		let mut run = Run {
			ui,
			backend: CpuBackend::fast(),
		};
		run.draw();
		run
	}

	/// Paints the window and rasterises it, as the shell does.
	fn draw(&mut self) {
		let target = Target::from_logical(WIDTH, HEIGHT, 1.0);
		let list = self.ui.runtime().frame();
		self.backend.render(list, target).expect("the CPU draws");
	}

	/// Times one frame after `work`.
	fn timed(&mut self, work: impl FnOnce(&mut Harness<Scene>)) -> f64 {
		let start = Instant::now();
		work(&mut self.ui);
		self.draw();
		start.elapsed().as_secs_f64() * 1000.0
	}
}

fn frames() -> usize {
	if cfg!(debug_assertions) { 6 } else { 300 }
}

fn report(name: &str, budget: f64, times: &mut [f64]) {
	let (median, p95) = (percentile(times, 50), percentile(times, 95));
	let max = percentile(times, 100);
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

#[test]
fn dragging_a_handle_with_fifty_marquees_takes_8_ms_or_less_per_frame() {
	let mut run = Run::new(Vec::new());
	let from = handle_at();
	run.ui.press_pointer(from.x, from.y);
	let mut times: Vec<f64> = (1..=frames())
		.map(|step| {
			let to = Point::new(from.x + step as f64 * 0.5, from.y + step as f64 * 0.4);
			run.timed(|ui| {
				ui.hover(to.x, to.y);
			})
		})
		.collect();
	report("handle drag, 50 marquees, 1 MP picture", 8.0, &mut times);
}

#[test]
fn a_new_megapixel_picture_each_frame_takes_16_ms_or_less() {
	let mut run = Run::new(Vec::new());
	let mut times: Vec<f64> = (1..=frames())
		.map(|step| {
			let image = picture(step as u8);
			run.timed(|ui| {
				ui.dispatch(Msg::Picture(image));
			})
		})
		.collect();
	report("new 1 MP picture each frame", 16.0, &mut times);
}

#[test]
fn platens_live_case_takes_8_ms_or_less_per_frame() {
	// Three 512 by 512 overlays clipped to three marquees; the first is replaced by a new plain
	// image every frame while the active marquee's handle is dragged.
	let places = [(40.0, 40.0), (400.0, 80.0), (200.0, 420.0)];
	let overlays: Vec<RegionOverlay> = places
		.iter()
		.enumerate()
		.map(|(n, (x, y))| {
			let rect = Rect::new(*x, *y, x + 512.0, y + 512.0);
			RegionOverlay::new(overlay_image(n as u8), MarqueeRect::from_rect(rect))
				.clip(MarqueeId(n as u64 * 11 + 1))
		})
		.collect();
	let mut run = Run::new(overlays);
	let from = handle_at();
	run.ui.press_pointer(from.x, from.y);
	let mut times: Vec<f64> = (1..=frames())
		.map(|step| {
			let image = overlay_image(step as u8);
			let to = Point::new(from.x + step as f64 * 0.5, from.y + step as f64 * 0.4);
			run.timed(|ui| {
				ui.dispatch(Msg::Overlay(0, image));
				ui.hover(to.x, to.y);
			})
		})
		.collect();
	report(
		"live case: one of three 512 x 512 overlays replaced, another marquee dragged",
		8.0,
		&mut times,
	);
}
