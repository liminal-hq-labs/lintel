// The picture widget and the gradient fill from a widget, drawn headless.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A [`Picture`] sized three ways (natural, contained in a wide box, stretched), smooth and
//! nearest, in two themes, and a widget that fills a rounded rectangle with a three-stop
//! gradient through `PaintCx::fill_linear_gradient`. Goldens are in `tests/golden/widgets/`.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::geometry::{Point, Size};
use lintel_core::layout::{Dim, Padding, Space, column, row};
use lintel_core::task::Task;
use lintel_core::widget::{Bounds, MeasureCx, PaintCx, Widget};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_scene::image::{Image, ImageFilter};
use lintel_test::Harness;
use lintel_tokens::{Rgba, ThemeId};
use lintel_widgets::picture::{Fit, Picture};

/// A 40 by 30 picture: a blue sky over green hills with a yellow sun, with a one-pixel white border.
fn scene() -> Image {
	let mut straight = Vec::new();
	for y in 0..30_u32 {
		for x in 0..40_u32 {
			let (dx, dy) = (x as i32 - 28, y as i32 - 8);
			let pixel = if x == 0 || y == 0 || x == 39 || y == 29 {
				[255, 255, 255, 255]
			} else if dx * dx + dy * dy < 25 {
				[0xf5, 0xc8, 0x2a, 255]
			} else if y > 20 - ((x as i32 - 20).abs() / 3) as u32 {
				[0x2e, 0x8b, 0x4a, 255]
			} else {
				[0x3a, 0x7b, 0xd5, 255]
			};
			straight.extend_from_slice(&pixel);
		}
	}
	Image::from_rgba8(40, 30, &straight).unwrap()
}

/// A swatch that fills its box with a gradient through the widget API.
struct Swatch;

impl<Msg: 'static> Widget<Msg> for Swatch {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(160.0, 32.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let stop = |r, g, b| Rgba { r, g, b, a: 255 };
		cx.fill_linear_gradient(
			Shape::rounded(rect, 8.0),
			Point::new(rect.x0, rect.y0),
			Point::new(rect.x1, rect.y0),
			&[
				(0.0, stop(0xe8, 0x99, 0x30)),
				(0.5, stop(0xd8, 0x30, 0x60)),
				(1.0, stop(0x7a, 0x4a, 0xe0)),
			],
		);
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

struct Lab;

fn label(text: &'static str) -> UiText {
	UiText::data(text) // check-i18n: allow
}

impl App for Lab {
	type Msg = ();

	fn update(&mut self, _message: ()) -> Task<()> {
		Task::none()
	}

	fn view(&self) -> Element<()> {
		let natural = Element::from(Picture::new(scene()).label(label("Hills at noon")));
		let contained = Element::from(Picture::new(scene()).label(label("Hills, contained")))
			.width(Dim::Px(120.0))
			.height(Dim::Px(30.0));
		let stretched = Element::from(Picture::new(scene()).fit(Fit::Stretch))
			.width(Dim::Px(120.0))
			.height(Dim::Px(30.0));
		let crisp =
			Element::from(Picture::new(scene()).filter(ImageFilter::Nearest)).width(Dim::Px(120.0));
		let small = Element::from(Picture::new(scene())).width(Dim::Px(16.0));
		column([
			row([natural, contained]).gap(Space::S3),
			row([stretched, crisp, small]).gap(Space::S3),
			Element::new(Swatch),
		])
		.gap(Space::S3)
		.padding(Padding::all(Space::S3))
	}

	fn title(&self) -> UiText {
		label("Pictures")
	}
}

#[test]
fn pictures_are_drawn_in_their_boxes() {
	let mut ui = Harness::builder().size(320.0, 240.0).build(Lab);
	ui.describe();
	ui.assert_png("widgets/picture", 1.0);
	ui.assert_png("widgets/picture", 2.0);
	ui.assert_a11y("widgets/picture");
}

#[test]
fn a_picture_looks_the_same_in_every_theme() {
	let mut dark = Harness::builder()
		.size(320.0, 240.0)
		.theme(ThemeId::AfterglowDark)
		.build(Lab);
	let mut light = Harness::builder()
		.size(320.0, 240.0)
		.theme(ThemeId::AfterglowLight)
		.build(Lab);
	// The ground differs, and the picture's own pixels do not: the natural-size one sits at the
	// padding corner in both.
	let (a, b) = (dark.frame(1.0), light.frame(1.0));
	let at = |frame: &lintel_render::Frame, x: u32, y: u32| {
		let i = ((y * frame.width + x) * 4) as usize;
		[frame.rgba[i], frame.rgba[i + 1], frame.rgba[i + 2]]
	};
	assert_eq!(at(&a, 20, 20), at(&b, 20, 20));
}

#[test]
fn the_gradient_runs_through_its_stops() {
	let mut ui = Harness::builder().size(320.0, 240.0).build(Lab);
	ui.describe();
	let list = ui.display_list().describe();
	assert!(list.contains("gradient"), "{list}");
	let swatch = ui.frame(1.0);
	let rect_y = 172_u32;
	let at = |x: u32| {
		let i = ((rect_y * swatch.width + x) * 4) as usize;
		[swatch.rgba[i], swatch.rgba[i + 1], swatch.rgba[i + 2]]
	};
	let (left, middle, right) = (at(24), at(160), at(296));
	assert!(left[0] > left[2], "orange to the left: {left:?}");
	assert!(
		middle[0] > 0xc0 && middle[1] < 0x60,
		"crimson in the middle: {middle:?}"
	);
	assert!(right[2] > right[0], "violet to the right: {right:?}");
}
