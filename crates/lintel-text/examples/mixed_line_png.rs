// Draws mixed-direction lines with their caret stops and runs, for the WP-UIK-5 evidence.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `cargo run -p lintel-text --example mixed_line_png -- <out.png>`
//!
//! Draws, with the same glyph runs the display list will carry, a mixed Arabic and English line,
//! a right-to-left paragraph, a ligature and an emoji with no bundled glyph. Behind each line the
//! direction runs are tinted (blue left to right, orange right to left), and a gold stroke marks
//! every caret stop with its byte index beneath it.

use std::fs::File;
use std::io::BufWriter;

use lintel_text::{Face, GlyphRun, ShapedText, TextStyle, TextSystem};
use vello_cpu::kurbo::{Affine, Rect};
use vello_cpu::peniko::Color;
use vello_cpu::{
	Level, Pixmap, RasterizerSettings, RenderContext, RenderMode, RenderSettings, Resources,
};

const SCALE: f64 = 2.0;
const WIDTH: u16 = 760;
const HEIGHT: u16 = 450;

fn main() {
	let out = std::env::args()
		.nth(1)
		.expect("usage: mixed_line_png <out.png>");
	let system = TextSystem::default();

	let mut context = RenderContext::new_with(
		WIDTH * SCALE as u16,
		HEIGHT * SCALE as u16,
		RenderSettings {
			level: Level::baseline(),
			num_threads: 0,
		},
	);
	let mut resources = Resources::new();
	context.set_transform(Affine::scale(SCALE));
	fill(
		&mut context,
		0.0,
		0.0,
		f64::from(WIDTH),
		f64::from(HEIGHT),
		Color::from_rgba8(0xfb, 0xfa, 0xf6, 255),
	);

	let label_style = TextStyle::new(Face::Mono, 11.0);
	let big = TextStyle::new(Face::Body, 34.0);
	let lines = [
		(
			"mixed line, left-to-right paragraph",
			"Hello \u{645}\u{631}\u{62D}\u{628}\u{627} world",
			big,
		),
		(
			"right-to-left paragraph",
			"\u{645}\u{631}\u{62D}\u{628}\u{627} Hello 42",
			big,
		),
		(
			"ligature: a->b (Inter turns -> into one arrow glyph)",
			"a->b",
			big,
		),
		(
			"emoji with no bundled glyph: the missing box",
			"ok \u{1F600} ok",
			big,
		),
	];

	let mut y = 10.0_f64;
	for (caption, text, style) in lines {
		let caption_shaped = system.shape(caption, &label_style, None);
		draw_runs(
			&mut context,
			&mut resources,
			&caption_shaped.glyph_runs(),
			20.0,
			y,
			Color::from_rgba8(0x55, 0x55, 0x66, 255),
		);
		y += f64::from(caption_shaped.height()) + 2.0;

		let shaped = system.shape(text, &style, None);
		let origin_x = 20.0;
		for run in shaped.direction_runs() {
			let tint = if run.is_rtl {
				Color::from_rgba8(0xb4, 0x53, 0x09, 40)
			} else {
				Color::from_rgba8(0x25, 0x63, 0xeb, 40)
			};
			fill(
				&mut context,
				origin_x + f64::from(run.x),
				y,
				f64::from(run.width),
				f64::from(shaped.height()),
				tint,
			);
		}
		draw_runs(
			&mut context,
			&mut resources,
			&shaped.glyph_runs(),
			origin_x,
			y,
			Color::from_rgba8(0x1c, 0x1b, 0x20, 255),
		);
		draw_stops(
			&mut context,
			&mut resources,
			&system,
			&shaped,
			origin_x,
			y,
			&label_style,
		);
		y += f64::from(shaped.height()) + 40.0;
	}

	context.flush();
	let mut pixmap = Pixmap::new(WIDTH * SCALE as u16, HEIGHT * SCALE as u16);
	context.render_with(
		&mut pixmap,
		&mut resources,
		RasterizerSettings {
			render_mode: RenderMode::OptimizeQuality,
			..Default::default()
		},
	);
	let file = File::create(&out).expect("create the PNG");
	let mut encoder = png::Encoder::new(
		BufWriter::new(file),
		u32::from(WIDTH) * SCALE as u32,
		u32::from(HEIGHT) * SCALE as u32,
	);
	encoder.set_color(png::ColorType::Rgba);
	encoder.set_depth(png::BitDepth::Eight);
	let mut writer = encoder.write_header().expect("PNG header");
	writer
		.write_image_data(pixmap.data_as_u8_slice())
		.expect("PNG data");
	println!("wrote {out}");
}

fn fill(context: &mut RenderContext, x: f64, y: f64, width: f64, height: f64, colour: Color) {
	context.set_paint(colour);
	context.fill_rect(&Rect::new(x, y, x + width, y + height));
}

fn draw_runs(
	context: &mut RenderContext,
	resources: &mut Resources,
	runs: &[GlyphRun],
	x: f64,
	y: f64,
	colour: Color,
) {
	context.set_paint(colour);
	for run in runs {
		context.set_transform(Affine::scale(SCALE) * Affine::translate((x, y)));
		let _ = context
			.glyph_run(resources, &run.font)
			.font_size(run.size)
			.hint(false)
			.fill_glyphs(run.glyphs.iter().map(|glyph| vello_cpu::Glyph {
				id: glyph.id,
				x: glyph.x,
				y: glyph.y,
			}));
	}
	context.set_transform(Affine::scale(SCALE));
}

fn draw_stops(
	context: &mut RenderContext,
	resources: &mut Resources,
	system: &TextSystem,
	shaped: &ShapedText,
	x: f64,
	y: f64,
	label_style: &TextStyle,
) {
	for (ordinal, stop) in shaped.caret_stops().into_iter().enumerate() {
		let caret = shaped.caret_at(stop.index, lintel_text::Affinity::Downstream);
		let rect = shaped.caret_rect(caret, 1.0);
		let gold = Color::from_rgba8(0xc2, 0x8a, 0x0a, 255);
		fill(
			context,
			x + f64::from(stop.x),
			y,
			1.0,
			f64::from(rect.height()),
			gold,
		);
		let label = system.shape(&stop.index.to_string(), label_style, None);
		draw_runs(
			context,
			resources,
			&label.glyph_runs(),
			x + f64::from(stop.x) - f64::from(label.width()) / 2.0,
			// Alternate two rows so neighbouring indices do not overprint.
			y + f64::from(shaped.height()) + 2.0 + if ordinal % 2 == 0 { 0.0 } else { 12.0 },
			Color::from_rgba8(0x7c, 0x87, 0x96, 255),
		);
	}
}
