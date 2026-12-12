// The image viewer: painting, goldens and what is drawn, through the harness.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The image viewer drawn headless: an empty glass, a picture at fit, a picture partly ready with
//! its scan line, marquees with the dim, overlays (one under a marquee, two overlapping with the
//! top one at half opacity), nearest-neighbour pixels above 400%, the pseudo-locales and the light
//! theme. Goldens are in `tests/golden/widgets/image_view-*`.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::geometry::{Point, Rect, Size};
use lintel_core::layout::{Dim, Padding, Space, column};
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_scene::image::Image;
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use lintel_widgets::image_view::{ImageView, RegionOverlay, View, Zoom};
use lintel_widgets::marquee::{Marquee, MarqueeId, MarqueeRect, MarqueeRules, Quarter};

/// The viewer's size in logical pixels.
const VIEWER: (f64, f64) = (360.0, 240.0);

/// The window's size: the viewer with a 16 px margin.
const WINDOW: (f64, f64) = (392.0, 272.0);

/// The content is 200 by 150 units, and the picture is 400 by 300 pixels: two pixels a unit.
const CONTENT: (f64, f64) = (200.0, 150.0);

fn text(text: &'static str) -> UiText {
	UiText::data(text) // check-i18n: allow
}

/// A test chart: a diagonal gradient, a grid every 50 pixels and four coloured squares, so a zoom
/// or a pan shows where it is and a nearest-neighbour edge is visible.
fn chart() -> Image {
	let (width, height) = (400_u32, 300_u32);
	let mut straight = Vec::with_capacity((width * height * 4) as usize);
	for y in 0..height {
		for x in 0..width {
			let grid = x % 50 == 0 || y % 50 == 0;
			let square = |cx: u32, cy: u32| x >= cx && x < cx + 24 && y >= cy && y < cy + 24;
			let pixel = if square(20, 20) {
				[0xe0, 0x40, 0x40, 255]
			} else if square(356, 20) {
				[0x40, 0xc0, 0x60, 255]
			} else if square(20, 256) {
				[0x40, 0x60, 0xe0, 255]
			} else if square(356, 256) {
				[0xf0, 0xc0, 0x30, 255]
			} else if grid {
				[0xff, 0xff, 0xff, 90]
			} else {
				let shade = ((x + y) * 255 / (width + height)) as u8;
				[0x30 + shade / 3, 0x50 + shade / 2, 0xa0 + shade / 3, 255]
			};
			straight.extend_from_slice(&pixel);
		}
	}
	Image::from_rgba8(width, height, &straight).expect("the chart's size is right")
}

/// A processed region: the chart's colours pushed to orange, `width` by `height` pixels.
fn tinted(width: u32, height: u32, alpha: u8) -> Image {
	let mut straight = Vec::new();
	for y in 0..height {
		for x in 0..width {
			let stripe = (x / 8 + y / 8) % 2 == 0;
			straight.extend_from_slice(&if stripe {
				[0xf0, 0x90, 0x30, alpha]
			} else {
				[0xc0, 0x50, 0x20, alpha]
			});
		}
	}
	Image::from_rgba8(width, height, &straight).expect("the tint's size is right")
}

fn marquee(id: u64, centre: (f64, f64), size: (f64, f64), angle: f64) -> Marquee {
	Marquee {
		id: MarqueeId(id),
		rect: MarqueeRect {
			centre: Point::new(centre.0, centre.1),
			size: Size::new(size.0, size.1),
			angle,
		},
		chip: Some(UiText::data(id.to_string())), // check-i18n: allow
		checked: None,
		turn: Quarter::Up,
		name: text("Selection"),
		description: None,
		locked: false,
	}
}

/// Three marquees: one on the left, one turned in the middle, one locked at the right.
fn three() -> Vec<Marquee> {
	let mut left = marquee(1, (50.0, 60.0), (60.0, 50.0), 0.0);
	left.checked = Some(true);
	let turned = marquee(2, (110.0, 80.0), (50.0, 40.0), 20.0);
	let mut locked = marquee(3, (160.0, 100.0), (40.0, 50.0), 0.0);
	locked.locked = true;
	locked.turn = Quarter::Right;
	vec![left, turned, locked]
}

#[derive(Clone)]
struct Lab {
	picture: bool,
	view: View,
	ready: Option<u32>,
	scan: bool,
	marquees: Vec<Marquee>,
	active: Option<MarqueeId>,
	selected: Vec<MarqueeId>,
	dim: Option<f32>,
	overlays: Vec<RegionOverlay>,
	rules: MarqueeRules,
}

impl Lab {
	fn new() -> Lab {
		Lab {
			picture: true,
			view: View::FIT,
			ready: None,
			scan: false,
			marquees: Vec::new(),
			active: None,
			selected: Vec::new(),
			dim: None,
			overlays: Vec::new(),
			rules: MarqueeRules::default(),
		}
	}

	fn viewer(&self) -> ImageView<()> {
		let mut viewer = ImageView::new(Size::new(CONTENT.0, CONTENT.1))
			.pixels_per_unit(2.0)
			.view(self.view)
			.rows_ready(self.ready)
			.scan_line(self.scan)
			.marquees(self.marquees.clone())
			.active(self.active)
			.selected(&self.selected)
			.rules(self.rules)
			.dim_outside(self.dim)
			.overlays(self.overlays.clone())
			.empty_text(text("No preview yet"));
		if self.picture {
			viewer = viewer.picture(chart(), Rect::new(0.0, 0.0, CONTENT.0, CONTENT.1));
		}
		viewer
	}
}

impl App for Lab {
	type Msg = ();

	fn update(&mut self, _message: ()) -> Task<()> {
		Task::none()
	}

	fn view(&self) -> Element<()> {
		column([Element::from(self.viewer())
			.width(Dim::Px(VIEWER.0 as f32))
			.height(Dim::Px(VIEWER.1 as f32))])
		.padding(Padding::all(Space::S4))
	}

	fn title(&self) -> UiText {
		text("Image viewer")
	}
}

fn harness(lab: Lab) -> Harness<Lab> {
	let mut ui = Harness::builder().size(WINDOW.0, WINDOW.1).build(lab);
	ui.describe();
	ui
}

fn golden(lab: Lab, name: &str) {
	let mut ui = harness(lab);
	ui.assert_png(&format!("widgets/image_view-{name}"), 1.0);
	ui.assert_png(&format!("widgets/image_view-{name}"), 2.0);
}

fn marked() -> Lab {
	let mut lab = Lab::new();
	lab.marquees = three();
	lab.active = Some(MarqueeId(2));
	lab.selected = vec![MarqueeId(1)];
	lab.dim = Some(0.35);
	lab.rules = MarqueeRules {
		rotatable: true,
		..MarqueeRules::default()
	};
	lab
}

#[test]
fn an_empty_viewer_shows_its_text_on_the_glass() {
	let mut lab = Lab::new();
	lab.picture = false;
	golden(lab, "empty");
}

#[test]
fn a_picture_is_drawn_at_fit() {
	golden(Lab::new(), "fit");
}

#[test]
fn a_picture_partly_ready_stops_at_the_scan_line() {
	let mut lab = Lab::new();
	lab.ready = Some(120);
	lab.scan = true;
	golden(lab, "scan");
}

#[test]
fn marquees_draw_outlines_handles_chips_and_the_dim() {
	golden(marked(), "marquees");
}

#[test]
fn an_overlay_is_clipped_to_its_marquee() {
	let mut lab = marked();
	lab.overlays =
		vec![RegionOverlay::new(tinted(100, 80, 255), lab.marquees[1].rect).clip(MarqueeId(2))];
	golden(lab, "overlay");
}

#[test]
fn two_overlapping_overlays_draw_the_top_one_at_half_opacity() {
	let mut lab = Lab::new();
	let first = MarqueeRect::from_rect(Rect::new(30.0, 30.0, 110.0, 100.0));
	let second = MarqueeRect::from_rect(Rect::new(70.0, 50.0, 170.0, 120.0));
	lab.overlays = vec![
		RegionOverlay::new(tinted(160, 140, 255), first),
		RegionOverlay::new(tinted(200, 140, 255), second).opacity(0.5),
	];
	golden(lab, "overlays");
}

#[test]
fn zoomed_past_four_hundred_percent_the_pixels_are_hard() {
	let mut lab = Lab::new();
	lab.view = View {
		zoom: Zoom::Scale(6.0),
		centre: Some(Point::new(20.0, 20.0)),
	};
	golden(lab, "zoomed");
}

#[test]
fn the_pseudo_locales_and_the_light_theme() {
	for (locale, name) in [("en-XA", "en-xa"), ("ar-XB", "ar-xb")] {
		let mut ui = Harness::builder()
			.size(WINDOW.0, WINDOW.1)
			.locale(locale)
			.build(marked());
		ui.describe();
		ui.assert_png(&format!("widgets/image_view-{name}"), 1.0);
	}
	let mut ui = Harness::builder()
		.size(WINDOW.0, WINDOW.1)
		.theme(ThemeId::AfterglowLight)
		.build(marked());
	ui.describe();
	ui.assert_png("widgets/image_view-light", 1.0);
}

/// The distinct pixel buffers of the images in a display list, by address: what the CPU backend
/// keys its prepared images on.
fn image_keys(list: &lintel_scene::DisplayList) -> Vec<usize> {
	list.items()
		.iter()
		.filter_map(|item| match item {
			lintel_scene::Item::Image { image, .. } => {
				Some(std::sync::Arc::as_ptr(&image.pixels).cast::<u8>() as usize)
			}
			_ => None,
		})
		.collect()
}

#[test]
fn overlays_are_drawn_in_the_order_given_with_a_layer_only_below_full_opacity() {
	let mut lab = Lab::new();
	let place = MarqueeRect::from_rect(Rect::new(10.0, 10.0, 90.0, 80.0));
	let (a, b, c) = (
		tinted(40, 30, 255),
		tinted(41, 30, 255),
		tinted(42, 30, 255),
	);
	lab.overlays = vec![
		RegionOverlay::new(a.clone(), place),
		RegionOverlay::new(b.clone(), place).opacity(0.5),
		RegionOverlay::new(c.clone(), place),
	];
	let mut ui = harness(lab);
	let list = ui.display_list();
	let keys = image_keys(&list);
	let key = |image: &Image| std::sync::Arc::as_ptr(&image.pixels).cast::<u8>() as usize;
	let positions: Vec<_> = [&a, &b, &c]
		.into_iter()
		.map(|image| keys.iter().position(|k| *k == key(image)).expect("drawn"))
		.collect();
	assert!(
		positions[0] < positions[1] && positions[1] < positions[2],
		"{positions:?}"
	);
	let described = list.describe();
	assert_eq!(
		described.matches("layer opacity=").count(),
		1,
		"only the half-opaque overlay is in a layer:\n{described}"
	);
}

#[test]
fn replacing_one_overlay_leaves_the_others_images_alone() {
	let place = MarqueeRect::from_rect(Rect::new(10.0, 10.0, 90.0, 80.0));
	let (a, b, c) = (
		tinted(40, 30, 255),
		tinted(41, 30, 255),
		tinted(42, 30, 255),
	);
	let mut lab = Lab::new();
	lab.overlays = vec![
		RegionOverlay::new(a.clone(), place),
		RegionOverlay::new(b, place),
		RegionOverlay::new(c.clone(), place),
	];
	let mut ui = harness(lab.clone());
	let before = image_keys(&ui.display_list());
	lab.overlays[1] = RegionOverlay::new(tinted(41, 30, 255), place);
	let mut ui_after = harness(lab);
	let after = image_keys(&ui_after.display_list());
	// The picture and the outer overlays are the same buffers in both frames (the picture is the
	// chart built afresh by each frame here, so compare the overlays only).
	let key = |image: &Image| std::sync::Arc::as_ptr(&image.pixels).cast::<u8>() as usize;
	assert!(before.contains(&key(&a)) && before.contains(&key(&c)));
	assert!(after.contains(&key(&a)) && after.contains(&key(&c)));
	assert_eq!(before.len(), after.len());
}

#[test]
fn marquees_are_left_out_while_they_are_hidden() {
	let mut shown = harness(marked());
	let with = shown.display_list().describe();
	let mut hidden = Harness::builder()
		.size(WINDOW.0, WINDOW.1)
		.build(Hidden(marked()));
	hidden.describe();
	let without = hidden.display_list().describe();
	assert!(
		with.len() > without.len(),
		"hidden marquees add nothing to the list"
	);
	assert!(!without.contains("w=2 "), "no accent outline:\n{without}");
}

/// A lab whose viewer hides its marquees.
struct Hidden(Lab);

impl App for Hidden {
	type Msg = ();

	fn update(&mut self, _message: ()) -> Task<()> {
		Task::none()
	}

	fn view(&self) -> Element<()> {
		column([Element::from(self.0.viewer().show_marquees(false))
			.width(Dim::Px(VIEWER.0 as f32))
			.height(Dim::Px(VIEWER.1 as f32))])
		.padding(Padding::all(Space::S4))
	}

	fn title(&self) -> UiText {
		text("Image viewer")
	}
}
