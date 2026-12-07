// Goldens of hand-built display lists: what the CPU backend draws for each kind of item.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Goldens of the renderer itself: shapes, strokes, gradients, clips, opacity layers, images and
//! shadows, from lists built by hand, at 1x and 2x. They are in `tests/golden/scene/`.

use lintel_render::{ShadowCache, ShadowSpec};
use lintel_scene::image::{Image, ImageFilter, NineSlice};
use lintel_scene::paint::{Gradient, rgba8};
use lintel_scene::{BezPath, Brush, Colour, DisplayList, Insets, Rect, Shape, Vec2};
use lintel_test::{assert_list_png, render_list};

const NAVY: (u8, u8, u8) = (0x12, 0x17, 0x41);

fn ground(list: &mut DisplayList, width: f64, height: f64) {
	list.fill(
		Rect::new(0.0, 0.0, width, height),
		rgba8(NAVY.0, NAVY.1, NAVY.2, 255),
	);
}

fn both_scales(name: &str, list: &DisplayList, width: f64, height: f64) {
	assert_list_png(name, list, width, height, 1.0);
	assert_list_png(name, list, width, height, 2.0);
}

#[test]
fn shapes_and_strokes() {
	let mut list = DisplayList::new();
	ground(&mut list, 240.0, 120.0);
	list.fill(
		Rect::new(12.0, 12.0, 72.0, 52.0),
		rgba8(0xe8, 0x99, 0x30, 255),
	);
	list.fill(
		Shape::rounded(Rect::new(84.5, 12.5, 144.5, 52.5), 10.0),
		rgba8(0xff, 0xf3, 0xde, 255),
	);
	list.stroke(
		Shape::rounded(Rect::new(156.0, 12.0, 228.0, 52.0), 8.0),
		2.0,
		rgba8(0xe8, 0x99, 0x30, 255),
	);
	list.stroke(
		Rect::new(12.0, 64.0, 72.0, 108.0),
		1.0,
		rgba8(0xff, 0xf3, 0xde, 255),
	);
	// A check mark, as an icon is drawn: round caps and joins.
	let mut check = BezPath::new();
	check.move_to((96.0, 88.0));
	check.line_to((106.0, 98.0));
	check.line_to((124.0, 72.0));
	list.stroke(check, 2.5, rgba8(0x7a, 0xe0, 0x9a, 255));
	list.fill(
		Shape::rounded(Rect::new(156.0, 64.0, 228.0, 108.0), 22.0),
		rgba8(0xff, 0xff, 0xff, 40),
	);
	both_scales("scene/shapes", &list, 240.0, 120.0);
}

#[test]
fn gradients() {
	let mut list = DisplayList::new();
	ground(&mut list, 240.0, 80.0);
	let gradient = Gradient::new_linear((12.0, 0.0), (228.0, 0.0)).with_stops([
		(0.0, Colour::from_rgba8(0xe8, 0x99, 0x30, 255)),
		(1.0, Colour::from_rgba8(0x7a, 0x4a, 0xe0, 255)),
	]);
	list.fill(
		Shape::rounded(Rect::new(12.0, 12.0, 228.0, 68.0), 12.0),
		Brush::Gradient(gradient),
	);
	both_scales("scene/gradient", &list, 240.0, 80.0);
}

#[test]
fn clips_and_layers() {
	let mut list = DisplayList::new();
	ground(&mut list, 240.0, 120.0);
	// A rounded clip cuts the corners of a square fill and of a stroke that crosses its edge.
	list.push_clip(Shape::rounded(Rect::new(12.0, 12.0, 100.0, 108.0), 20.0));
	list.fill(
		Rect::new(0.0, 0.0, 240.0, 60.0),
		rgba8(0xe8, 0x99, 0x30, 255),
	);
	list.fill(
		Rect::new(0.0, 60.0, 240.0, 120.0),
		rgba8(0x7a, 0xe0, 0x9a, 255),
	);
	list.stroke(
		Rect::new(30.0, 30.0, 140.0, 90.0),
		6.0,
		rgba8(0x12, 0x17, 0x41, 255),
	);
	list.pop_clip();
	// An opacity layer fades two overlapping squares as one piece: no darker overlap.
	list.push_layer(0.55);
	list.fill(
		Rect::new(124.0, 20.0, 184.0, 80.0),
		rgba8(0xff, 0xf3, 0xde, 255),
	);
	list.fill(
		Rect::new(154.0, 40.0, 224.0, 100.0),
		rgba8(0xff, 0xf3, 0xde, 255),
	);
	list.pop_layer();
	both_scales("scene/clips-and-layers", &list, 240.0, 120.0);
}

#[test]
fn images() {
	// A 4 by 4 checker, stretched without a seam and drawn at a fraction of a pixel.
	let mut pixels = Vec::new();
	for y in 0..4 {
		for x in 0..4 {
			let on = (x + y) % 2 == 0;
			pixels.extend_from_slice(if on {
				&[0xe8, 0x99, 0x30, 255]
			} else {
				&[0x12, 0x17, 0x41, 255]
			});
		}
	}
	let image = Image::new(4, 4, pixels).unwrap();
	let mut list = DisplayList::new();
	ground(&mut list, 160.0, 80.0);
	list.image(image, Rect::new(12.0, 12.0, 68.0, 68.0));
	// A translucent image over the ground: premultiplied pixels blend, not add.
	let glass = Image::new(1, 1, vec![40, 40, 40, 80]).unwrap();
	list.image(glass, Rect::new(92.0, 12.0, 148.0, 68.0));
	both_scales("scene/images", &list, 160.0, 80.0);
}

#[test]
fn shadows() {
	let mut cache = ShadowCache::new();
	let mut list = DisplayList::new();
	list.fill(
		Rect::new(0.0, 0.0, 320.0, 200.0),
		rgba8(0xdd, 0xdf, 0xea, 255),
	);
	let black = |alpha: u8| Colour::from_rgba8(0, 0, 0, alpha);
	// A menu-sized shadow, then a window-sized one with an offset.
	let menu = Rect::new(24.0, 24.0, 124.0, 104.0);
	cache.draw(
		&mut list,
		menu,
		ShadowSpec::new(8.0, 12.0, black(90)),
		Vec2::new(0.0, 4.0),
	);
	list.fill(Shape::rounded(menu, 8.0), rgba8(255, 255, 255, 255));
	let window = Rect::new(164.0, 40.0, 296.0, 168.0);
	cache.draw(
		&mut list,
		window,
		ShadowSpec::new(12.0, 24.0, black(110)),
		Vec2::new(0.0, 8.0),
	);
	list.fill(Shape::rounded(window, 12.0), rgba8(255, 255, 255, 255));
	assert_eq!(cache.len(), 2);
	both_scales("scene/shadows", &list, 320.0, 200.0);
}

#[test]
fn a_nine_slice_stretches_its_middle_only() {
	// A frame with a 3 px border: 12 by 12 pixels, border 3. Stretched wide, the border stays 3.
	let mut pixels = Vec::new();
	for y in 0..12_u32 {
		for x in 0..12_u32 {
			let edge = x < 3 || y < 3 || x >= 9 || y >= 9;
			pixels.extend_from_slice(if edge {
				&[0xe8, 0x99, 0x30, 255]
			} else {
				&[0x20, 0x28, 0x70, 255]
			});
		}
	}
	let slice = NineSlice {
		image: Image::new(12, 12, pixels).unwrap(),
		insets: Insets::uniform(3.0),
	};
	let mut list = DisplayList::new();
	ground(&mut list, 200.0, 100.0);
	list.nine_slice(slice.clone(), Rect::new(10.0, 10.0, 70.0, 40.0));
	list.nine_slice(slice.clone(), Rect::new(80.0, 10.0, 190.0, 90.0));
	list.nine_slice(slice, Rect::new(10.0, 50.0, 40.0, 90.0));
	both_scales("scene/nine-slice", &list, 200.0, 100.0);
}

/// A 64 by 48 test picture: one-pixel black and white columns on the left half, which only an
/// average can show as grey, and a smooth ramp with a red square on the right.
fn photo() -> Image {
	let mut straight = Vec::new();
	for y in 0..48_u32 {
		for x in 0..64_u32 {
			let pixel = if x < 32 {
				let on = if x % 2 == 0 { 255 } else { 0 };
				[on, on, on, 255]
			} else if (40..56).contains(&x) && (12..28).contains(&y) {
				[0xd8, 0x30, 0x30, 255]
			} else {
				[(x * 4) as u8, (y * 5) as u8, 0xa0, 255]
			};
			straight.extend_from_slice(&pixel);
		}
	}
	Image::from_rgba8(64, 48, &straight).unwrap()
}

fn pixel(frame: &lintel_render::Frame, x: u32, y: u32) -> [u8; 4] {
	let at = ((y * frame.width + x) * 4) as usize;
	[
		frame.rgba[at],
		frame.rgba[at + 1],
		frame.rgba[at + 2],
		frame.rgba[at + 3],
	]
}

#[test]
fn pictures() {
	// The same picture four ways: shrunk smooth (the stripes average to grey), enlarged smooth,
	// enlarged nearest (hard pixels), and smooth inside a rounded clip under a half opacity layer.
	let mut list = DisplayList::new();
	ground(&mut list, 320.0, 140.0);
	list.image(photo(), Rect::new(8.0, 8.0, 40.0, 32.0));
	list.image(photo(), Rect::new(52.0, 8.0, 148.0, 80.0));
	list.image_with(
		photo(),
		Rect::new(160.0, 8.0, 224.0, 44.0),
		ImageFilter::Nearest,
	);
	list.push_layer(0.5);
	list.push_clip(Shape::rounded(Rect::new(236.0, 8.0, 312.0, 64.0), 16.0));
	list.image(photo(), Rect::new(236.0, 8.0, 312.0, 64.0));
	list.pop_clip();
	list.pop_layer();
	// A picture drawn very small is the average of the whole, not one of its pixels.
	list.image(photo(), Rect::new(8.0, 100.0, 20.0, 109.0));
	both_scales("scene/pictures", &list, 320.0, 140.0);
}

#[test]
fn a_shrunk_picture_is_an_average_and_a_nearest_one_is_a_sample() {
	for scale in [1.0, 2.0] {
		let mut smooth = DisplayList::new();
		smooth.image(photo(), Rect::new(0.0, 0.0, 16.0, 12.0));
		let frame = render_list(&smooth, 16.0, 12.0, scale);
		// The stripes cover the left 8 columns of the 16: black and white pairs average to grey.
		let grey = pixel(&frame, (2.0 * scale) as u32, (6.0 * scale) as u32);
		assert!(
			(120..=136).contains(&grey[0]) && grey[0] == grey[1] && grey[1] == grey[2],
			"{grey:?} at {scale}x"
		);
		assert_eq!(grey[3], 255);
		// The same bytes and rectangle give the same pixels every time.
		assert_eq!(frame.rgba, render_list(&smooth, 16.0, 12.0, scale).rgba);

		let mut nearest = DisplayList::new();
		nearest.image_with(
			photo(),
			Rect::new(0.0, 0.0, 64.0, 48.0),
			ImageFilter::Nearest,
		);
		let frame = render_list(&nearest, 64.0, 48.0, scale);
		let at = |x: f64| pixel(&frame, (x * scale) as u32, (10.0 * scale) as u32);
		assert_eq!(at(0.5), [255, 255, 255, 255], "{scale}x");
		assert_eq!(at(1.5), [0, 0, 0, 255], "hard edges, no blend at {scale}x");
	}
}

#[test]
fn a_picture_obeys_clips_and_opacity_and_is_not_tinted() {
	let red = Image::from_rgba8(1, 1, &[255, 0, 0, 255]).unwrap();
	let mut list = DisplayList::new();
	list.fill(Rect::new(0.0, 0.0, 20.0, 10.0), rgba8(0, 0, 0, 255));
	list.push_clip(Rect::new(0.0, 0.0, 10.0, 10.0));
	list.image(red.clone(), Rect::new(0.0, 0.0, 20.0, 10.0));
	list.pop_clip();
	let frame = render_list(&list, 20.0, 10.0, 1.0);
	assert_eq!(pixel(&frame, 4, 5), [255, 0, 0, 255], "drawn as given");
	assert_eq!(pixel(&frame, 15, 5), [0, 0, 0, 255], "clipped");
	let mut faint = DisplayList::new();
	faint.fill(Rect::new(0.0, 0.0, 20.0, 10.0), rgba8(0, 0, 0, 255));
	faint.push_layer(0.5);
	faint.image(red, Rect::new(0.0, 0.0, 20.0, 10.0));
	faint.pop_layer();
	let frame = render_list(&faint, 20.0, 10.0, 1.0);
	let blended = pixel(&frame, 10, 5);
	assert!(
		(126..=130).contains(&blended[0]) && blended[1] == 0,
		"{blended:?}"
	);
}
