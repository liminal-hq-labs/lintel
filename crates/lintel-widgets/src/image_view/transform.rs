// Zoom, pan and the transform between content units and the viewer's pixels.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Zoom, pan and the transform between content units and the viewer's pixels.
//!
//! Pure functions, so the maths is tested without a widget. A [`View`] is what the app stores: a
//! [`Zoom`] and the content point shown at the middle of the viewport. [`View::resolve`] turns it
//! into a [`Transform`] for one [`ViewGeometry`], clamping the pan so the picture never leaves the
//! viewport and centring it on an axis where it is smaller than the viewport.

use lintel_core::geometry::{Point, Rect, Size, Vec2};

/// How much one zoom step multiplies the scale by.
pub const STEP: f64 = 1.25;

/// The space [`Zoom::Fit`] leaves around the content, in logical pixels, so its border shows.
pub const FIT_MARGIN: f64 = 8.0;

/// How the picture is scaled in the viewport.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Zoom {
	/// The whole content fits inside the viewport, with a small margin.
	Fit,
	/// The content covers the whole viewport on both axes.
	Fill,
	/// Logical pixels per picture pixel: 1.0 is 100%.
	Scale(f64),
}

/// What the app stores about the viewer's zoom and pan.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct View {
	/// How the picture is scaled.
	pub zoom: Zoom,
	/// The content point at the middle of the viewport, in content units; `None` is the middle of
	/// the content.
	pub centre: Option<Point>,
}

impl Default for View {
	fn default() -> Self {
		View::FIT
	}
}

/// What a [`View`] is resolved against.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ViewGeometry {
	/// The viewport's size in logical pixels.
	pub viewport: Size,
	/// The content's size in content units.
	pub content: Size,
	/// Picture pixels per content unit: what makes a scale of 1.0 one picture pixel per logical
	/// pixel, whatever the content units are.
	pub pixels_per_unit: f64,
	/// The least and greatest [`Zoom::Scale`] the viewer allows.
	pub limits: (f64, f64),
}

/// The least and greatest zoom scale by default.
pub const DEFAULT_LIMITS: (f64, f64) = (0.1, 16.0);

impl ViewGeometry {
	/// A geometry with one picture pixel per content unit and the default limits.
	pub fn new(viewport: Size, content: Size) -> Self {
		ViewGeometry {
			viewport,
			content,
			pixels_per_unit: 1.0,
			limits: DEFAULT_LIMITS,
		}
	}

	/// The same geometry with `pixels_per_unit` picture pixels per content unit.
	pub fn pixels_per_unit(mut self, pixels_per_unit: f64) -> Self {
		self.pixels_per_unit = pixels_per_unit;
		self
	}

	/// The same geometry with zoom limits.
	pub fn limits(mut self, min: f64, max: f64) -> Self {
		self.limits = (min, max);
		self
	}

	/// Whether there is anything to lay out: a viewport and content with an area.
	fn usable(&self) -> bool {
		self.viewport.width > 0.0
			&& self.viewport.height > 0.0
			&& self.content.width > 0.0
			&& self.content.height > 0.0
	}

	fn ppu(&self) -> f64 {
		if self.pixels_per_unit > 0.0 {
			self.pixels_per_unit
		} else {
			1.0
		}
	}

	/// The smallest and largest logical pixels per content unit the limits allow.
	fn scale_limits(&self) -> (f64, f64) {
		let ppu = self.ppu();
		let (min, max) = self.limits;
		let (min, max) = (min.max(f64::EPSILON), max.max(min.max(f64::EPSILON)));
		(min * ppu, max * ppu)
	}

	/// The scale at which `rect` (content units) fits the viewport with the margin.
	fn fit_scale(&self, width: f64, height: f64) -> f64 {
		let room_x = (self.viewport.width - 2.0 * FIT_MARGIN).max(1.0);
		let room_y = (self.viewport.height - 2.0 * FIT_MARGIN).max(1.0);
		(room_x / width).min(room_y / height)
	}
}

/// Where content units land in the viewer: `screen = content * scale + offset`, in logical pixels
/// from the viewport's top left corner.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Transform {
	scale: f64,
	offset: Vec2,
	pixels_per_unit: f64,
}

impl Transform {
	/// Logical pixels per content unit.
	pub fn scale(&self) -> f64 {
		self.scale
	}

	/// The zoom this transform shows, as a [`Zoom::Scale`] value: logical pixels per picture pixel.
	pub fn zoom(&self) -> f64 {
		self.scale / self.pixels_per_unit
	}

	/// A content point in the viewport's pixels.
	pub fn to_screen(&self, p: Point) -> Point {
		Point::new(
			p.x * self.scale + self.offset.x,
			p.y * self.scale + self.offset.y,
		)
	}

	/// A point in the viewport's pixels in content units.
	pub fn to_content(&self, p: Point) -> Point {
		Point::new(
			(p.x - self.offset.x) / self.scale,
			(p.y - self.offset.y) / self.scale,
		)
	}

	/// A content rectangle in the viewport's pixels.
	pub fn rect_to_screen(&self, rect: Rect) -> Rect {
		let (a, b) = (
			self.to_screen(Point::new(rect.x0, rect.y0)),
			self.to_screen(Point::new(rect.x1, rect.y1)),
		);
		Rect::new(a.x, a.y, b.x, b.y)
	}
}

/// Where the viewport's middle may be on one axis: the content's middle when it is smaller than
/// the viewport, else anywhere that keeps the viewport inside the content.
fn clamp_axis(centre: f64, extent: f64, visible: f64) -> f64 {
	if extent <= visible {
		extent / 2.0
	} else {
		centre.clamp(visible / 2.0, extent - visible / 2.0)
	}
}

impl View {
	/// The whole picture, fitted.
	pub const FIT: View = View {
		zoom: Zoom::Fit,
		centre: None,
	};

	/// The scale shown, in `zoom` terms, and the content point at the middle, for `geometry`.
	pub fn resolve(&self, geometry: &ViewGeometry) -> Transform {
		let ppu = geometry.ppu();
		if !geometry.usable() {
			return Transform {
				scale: ppu,
				offset: Vec2::ZERO,
				pixels_per_unit: ppu,
			};
		}
		let (content, viewport) = (geometry.content, geometry.viewport);
		let (least, most) = geometry.scale_limits();
		let scale = match self.zoom {
			Zoom::Fit => geometry.fit_scale(content.width, content.height),
			Zoom::Fill => (viewport.width / content.width).max(viewport.height / content.height),
			Zoom::Scale(zoom) => (zoom * ppu).clamp(least, most),
		};
		let middle = Point::new(content.width / 2.0, content.height / 2.0);
		let wanted = match self.zoom {
			Zoom::Fit => middle,
			_ => self.centre.unwrap_or(middle),
		};
		let centre = Point::new(
			clamp_axis(wanted.x, content.width, viewport.width / scale),
			clamp_axis(wanted.y, content.height, viewport.height / scale),
		);
		Transform {
			scale,
			offset: Vec2::new(
				viewport.width / 2.0 - centre.x * scale,
				viewport.height / 2.0 - centre.y * scale,
			),
			pixels_per_unit: ppu,
		}
	}

	/// The view `steps` zoom steps on (each times [`STEP`], negative to zoom out), keeping the
	/// content point `anchor` where it is on screen; `None` anchors the middle of the viewport.
	/// The result is always a [`Zoom::Scale`] within the limits.
	pub fn step(self, steps: i32, anchor: Option<Point>, geometry: &ViewGeometry) -> View {
		self.step_by(f64::from(steps), anchor, geometry)
	}

	/// As [`View::step`] for a fraction of a step, which a smooth wheel or touchpad sends.
	pub fn step_by(self, steps: f64, anchor: Option<Point>, geometry: &ViewGeometry) -> View {
		let now = self.resolve(geometry);
		if !geometry.usable() {
			return self;
		}
		let (least, most) = geometry.scale_limits();
		let scale = (now.scale * STEP.powf(steps)).clamp(least, most);
		let middle = Point::new(
			geometry.viewport.width / 2.0,
			geometry.viewport.height / 2.0,
		);
		let held = anchor.unwrap_or_else(|| now.to_content(middle));
		let at = now.to_screen(held);
		// The anchor stays under the same screen point: the middle moves by what the anchor's
		// distance from the middle shrinks or grows by.
		let centre = Point::new(
			held.x - (at.x - middle.x) / scale,
			held.y - (at.y - middle.y) / scale,
		);
		View {
			zoom: Zoom::Scale(scale / geometry.ppu()),
			centre: Some(centre),
		}
	}

	/// The view that shows `rect` (content units) as large as fits, centred.
	pub fn fit_rect(rect: Rect, geometry: &ViewGeometry) -> View {
		if !geometry.usable() || rect.width() <= 0.0 || rect.height() <= 0.0 {
			return View::FIT;
		}
		let (least, most) = geometry.scale_limits();
		let scale = geometry
			.fit_scale(rect.width(), rect.height())
			.clamp(least, most);
		View {
			zoom: Zoom::Scale(scale / geometry.ppu()),
			centre: Some(rect.center()),
		}
	}

	/// The view panned so the content point at the viewport's middle moves by `delta` content
	/// units, as a [`Zoom::Scale`] of what is shown now.
	pub fn panned(self, delta: Vec2, geometry: &ViewGeometry) -> View {
		let now = self.resolve(geometry);
		if !geometry.usable() {
			return self;
		}
		let middle = Point::new(
			geometry.viewport.width / 2.0,
			geometry.viewport.height / 2.0,
		);
		let centre = now.to_content(middle);
		View {
			zoom: Zoom::Scale(now.zoom()),
			centre: Some(Point::new(centre.x + delta.x, centre.y + delta.y)),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn geometry(viewport: (f64, f64), content: (f64, f64)) -> ViewGeometry {
		ViewGeometry::new(
			Size::new(viewport.0, viewport.1),
			Size::new(content.0, content.1),
		)
	}

	fn near(a: Point, b: Point) -> bool {
		(a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
	}

	#[test]
	fn a_transform_round_trips_points() {
		let g = geometry((400.0, 300.0), (200.0, 100.0)).pixels_per_unit(2.0);
		for view in [
			View::FIT,
			View {
				zoom: Zoom::Fill,
				centre: Some(Point::new(30.0, 40.0)),
			},
			View {
				zoom: Zoom::Scale(3.0),
				centre: Some(Point::new(150.0, 20.0)),
			},
		] {
			let t = view.resolve(&g);
			for p in [
				Point::new(0.0, 0.0),
				Point::new(12.5, 77.0),
				Point::new(-4.0, 300.0),
			] {
				assert!(near(t.to_content(t.to_screen(p)), p), "{view:?} {p:?}");
			}
		}
	}

	#[test]
	fn fit_keeps_a_margin_and_centres_wide_and_tall_content() {
		let wide = geometry((400.0, 300.0), (200.0, 50.0)).resolve_fit();
		assert!((wide.scale() - (400.0 - 2.0 * FIT_MARGIN) / 200.0).abs() < 1e-9);
		let top_left = wide.to_screen(Point::new(0.0, 0.0));
		let bottom_right = wide.to_screen(Point::new(200.0, 50.0));
		assert!((top_left.x - FIT_MARGIN).abs() < 1e-9);
		assert!(
			(top_left.y + bottom_right.y - 300.0).abs() < 1e-9,
			"centred vertically"
		);

		let tall = geometry((400.0, 300.0), (50.0, 200.0)).resolve_fit();
		assert!((tall.scale() - (300.0 - 2.0 * FIT_MARGIN) / 200.0).abs() < 1e-9);
	}

	#[test]
	fn fill_covers_the_viewport_on_both_axes() {
		let g = geometry((400.0, 300.0), (200.0, 50.0));
		let t = View {
			zoom: Zoom::Fill,
			centre: None,
		}
		.resolve(&g);
		assert!(
			(t.scale() - 6.0).abs() < 1e-9,
			"300 / 50 wins over 400 / 200"
		);
		let right = t.to_screen(Point::new(200.0, 50.0));
		assert!(right.x >= 400.0 && right.y >= 300.0 - 1e-9);
	}

	#[test]
	fn a_scale_is_logical_pixels_per_picture_pixel() {
		let g = geometry((400.0, 300.0), (100.0, 100.0)).pixels_per_unit(4.0);
		let t = View {
			zoom: Zoom::Scale(1.0),
			centre: None,
		}
		.resolve(&g);
		assert!(
			(t.scale() - 4.0).abs() < 1e-9,
			"one picture pixel is four content units"
		);
		assert!((t.zoom() - 1.0).abs() < 1e-9);
	}

	#[test]
	fn zooming_about_a_point_keeps_that_point_fixed() {
		let g = geometry((400.0, 300.0), (4000.0, 3000.0));
		let before = View {
			zoom: Zoom::Scale(1.0),
			centre: Some(Point::new(2000.0, 1500.0)),
		};
		let anchor = Point::new(2120.0, 1410.0);
		let t0 = before.resolve(&g);
		for steps in [-3, -1, 1, 2, 5] {
			let after = before.step(steps, Some(anchor), &g);
			let t1 = after.resolve(&g);
			assert!(
				near(t0.to_screen(anchor), t1.to_screen(anchor)),
				"{steps} steps moved the anchor"
			);
			let expected = 1.0 * STEP.powi(steps);
			assert!(
				(t1.zoom() - expected).abs() < 1e-9,
				"{steps}: {}",
				t1.zoom()
			);
		}
	}

	#[test]
	fn stepping_without_an_anchor_keeps_the_middle() {
		let g = geometry((400.0, 300.0), (1000.0, 800.0));
		let before = View {
			zoom: Zoom::Scale(1.0),
			centre: Some(Point::new(300.0, 250.0)),
		};
		let after = before.step(2, None, &g);
		assert!(near(after.centre.unwrap(), Point::new(300.0, 250.0)));
	}

	#[test]
	fn a_step_from_fit_becomes_a_scale_of_what_was_shown() {
		let g = geometry((400.0, 300.0), (200.0, 100.0));
		let fitted = View::FIT.resolve(&g).zoom();
		let stepped = View::FIT.step(0, None, &g);
		assert_eq!(stepped.zoom, Zoom::Scale(fitted));
	}

	#[test]
	fn steps_stop_at_the_limits() {
		let g = geometry((400.0, 300.0), (200.0, 100.0)).limits(0.5, 4.0);
		let most = View::FIT.step(50, None, &g);
		assert_eq!(most.zoom, Zoom::Scale(4.0));
		let least = View::FIT.step(-50, None, &g);
		assert_eq!(least.zoom, Zoom::Scale(0.5));
		let beyond = View {
			zoom: Zoom::Scale(40.0),
			centre: None,
		};
		assert!((beyond.resolve(&g).zoom() - 4.0).abs() < 1e-9);
	}

	#[test]
	fn the_pan_keeps_the_picture_in_the_viewport() {
		let g = geometry((400.0, 300.0), (1000.0, 800.0));
		let t = View {
			zoom: Zoom::Scale(1.0),
			centre: Some(Point::new(-500.0, 5000.0)),
		}
		.resolve(&g);
		let top_left = t.to_screen(Point::new(0.0, 0.0));
		assert!(
			top_left.x.abs() < 1e-9,
			"the left edge stops at the viewport's"
		);
		let bottom = t.to_screen(Point::new(1000.0, 800.0));
		assert!(
			(bottom.y - 300.0).abs() < 1e-9,
			"the bottom edge stops at the viewport's"
		);
	}

	#[test]
	fn content_smaller_than_the_viewport_stays_centred() {
		let g = geometry((400.0, 300.0), (100.0, 100.0));
		let t = View {
			zoom: Zoom::Scale(1.0),
			centre: Some(Point::new(0.0, 0.0)),
		}
		.resolve(&g);
		assert!(near(
			t.to_screen(Point::new(50.0, 50.0)),
			Point::new(200.0, 150.0)
		));
	}

	#[test]
	fn fit_rect_shows_the_selection_centred() {
		let g = geometry((400.0, 300.0), (1000.0, 800.0));
		let rect = Rect::new(100.0, 100.0, 300.0, 200.0);
		let view = View::fit_rect(rect, &g);
		let t = view.resolve(&g);
		let shown = t.rect_to_screen(rect);
		assert!((shown.width() - (400.0 - 2.0 * FIT_MARGIN)).abs() < 1e-9);
		assert!(((shown.x0 + shown.x1) / 2.0 - 200.0).abs() < 1e-9);
		assert!(((shown.y0 + shown.y1) / 2.0 - 150.0).abs() < 1e-9);
	}

	#[test]
	fn panning_moves_the_middle_by_content_units() {
		let g = geometry((400.0, 300.0), (1000.0, 800.0));
		let before = View {
			zoom: Zoom::Scale(1.0),
			centre: Some(Point::new(400.0, 400.0)),
		};
		let after = before.panned(Vec2::new(50.0, -20.0), &g);
		assert!(near(after.centre.unwrap(), Point::new(450.0, 380.0)));
	}

	#[test]
	fn an_empty_viewport_or_content_resolves_without_dividing_by_zero() {
		let t = View::FIT.resolve(&geometry((0.0, 0.0), (100.0, 100.0)));
		assert!(t.scale().is_finite());
		let t = View::FIT.resolve(&geometry((100.0, 100.0), (0.0, 0.0)));
		assert!(t.scale().is_finite());
		assert_eq!(
			View::FIT.step(2, None, &geometry((0.0, 0.0), (1.0, 1.0))),
			View::FIT
		);
	}

	impl ViewGeometry {
		fn resolve_fit(&self) -> Transform {
			View::FIT.resolve(self)
		}
	}
}
