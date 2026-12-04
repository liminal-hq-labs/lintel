// A lockup: the app's mark and name drawn from one SVG master.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A lockup (UIK-228): the app's mark and its name as paths in one SVG master, such as
//! `assets/wordmark.svg`, drawn at a height in two colours. The master's first `<path>` is the
//! mark and the rest are the lettering; its size is its `viewBox`. The paths are parsed once per
//! master and kept.
//!
//! Planboard's title bar draws its lockup in one ink; here the mark takes the accent and the
//! lettering the text colour, which a caller can make the same.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use lintel_core::geometry::Point;
use lintel_core::widget::PaintCx;
use lintel_scene::{BezPath, Shape};
use lintel_tokens::Rgba;
use peniko::kurbo::Affine;

/// A parsed master.
pub(crate) struct Lockup {
	mark: BezPath,
	lettering: BezPath,
	/// The master's width and height, in its own units.
	size: (f64, f64),
}

thread_local! {
	static PARSED: RefCell<HashMap<usize, Rc<Lockup>>> = RefCell::new(HashMap::new());
}

/// The numbers of the master's `viewBox`.
fn view_box(svg: &str) -> (f64, f64) {
	let numbers: Vec<f64> = svg
		.split("viewBox=\"")
		.nth(1)
		.and_then(|rest| rest.split('"').next())
		.map(|text| {
			text.split_whitespace()
				.filter_map(|number| number.parse().ok())
				.collect()
		})
		.unwrap_or_default();
	match numbers.as_slice() {
		[_, _, width, height] => (*width, *height),
		_ => panic!("a lockup master needs a viewBox of four numbers"),
	}
}

/// The parsed lockup of `master`.
pub(crate) fn parse(master: &'static str) -> Rc<Lockup> {
	PARSED.with(|parsed| {
		Rc::clone(
			parsed
				.borrow_mut()
				.entry(master.as_ptr() as usize)
				.or_insert_with(|| {
					let mut paths = master.split("<path").skip(1).map(|element| {
						crate::window_buttons::parse_master(&format!("<path{element}"))
					});
					let mark = paths.next().expect("a lockup master has a mark path");
					let mut lettering = BezPath::new();
					for path in paths {
						lettering.extend(path.elements().iter().copied());
					}
					Rc::new(Lockup {
						mark,
						lettering,
						size: view_box(master),
					})
				}),
		)
	})
}

/// How wide the lockup of `master` is when drawn `height` tall.
pub(crate) fn width_at(master: &'static str, height: f64) -> f64 {
	let (width, tall) = parse(master).size;
	width * height / tall
}

/// Draws the lockup of `master` with its top start corner at `origin`, `height` tall.
pub(crate) fn paint(
	cx: &mut PaintCx<'_>,
	master: &'static str,
	origin: Point,
	height: f64,
	mark: Rgba,
	lettering: Rgba,
) {
	let lockup = parse(master);
	let scale = height / lockup.size.1;
	let place = Affine::translate((origin.x, origin.y)) * Affine::scale(scale);
	let mut path = lockup.mark.clone();
	path.apply_affine(place);
	cx.fill(Shape::Path(path), mark);
	let mut path = lockup.lettering.clone();
	path.apply_affine(place);
	cx.fill(Shape::Path(path), lettering);
}
