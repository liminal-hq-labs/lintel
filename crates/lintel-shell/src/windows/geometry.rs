// The title bar's hit-test geometry, free of any Win32 call so it is tested on its own.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The title bar's hit-test geometry. Everything is in logical pixels and nothing here calls
//! Win32, so the rules are unit-tested with plain numbers at any scale.
//!
//! The caption buttons sit flush at the window's end (right, or left in a right-to-left locale),
//! full height, in the order minimise, maximise, close with close outermost.

/// Which edge or corner a resize starts from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
	/// Left edge.
	Left,
	/// Right edge.
	Right,
	/// Top edge.
	Top,
	/// Bottom edge.
	Bottom,
	/// Top left corner.
	TopLeft,
	/// Top right corner.
	TopRight,
	/// Bottom left corner.
	BottomLeft,
	/// Bottom right corner.
	BottomRight,
}

/// What a point of the window is, in the terms the system's hit test needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
	/// Ordinary client content: the app handles the pointer.
	Client,
	/// The draggable caption: the system moves, snaps and maximises the window from here.
	Caption,
	/// The maximise button, which makes Windows 11 show its snap layouts flyout.
	MaximiseButton,
	/// A resize edge or corner.
	Resize(Edge),
}

/// A rectangle in logical pixels, `x0..x1` by `y0..y1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
	/// Left.
	pub x0: f64,
	/// Top.
	pub y0: f64,
	/// Right, exclusive.
	pub x1: f64,
	/// Bottom, exclusive.
	pub y1: f64,
}

impl Area {
	/// Whether the point is inside (right and bottom edges excluded).
	pub fn contains(&self, x: f64, y: f64) -> bool {
		x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
	}
}

/// The title bar's shape, set by the app and read by the window subclass.
#[derive(Clone, Debug, PartialEq)]
pub struct ChromeLayout {
	/// Title bar height.
	pub title_bar_height: f64,
	/// Width of each caption button (Windows 11: 46).
	pub control_width: f64,
	/// How many buttons sit outside the maximise button, toward the window's end. Close only: 1.
	pub buttons_after_maximise: u32,
	/// How many caption buttons there are in all. Minimise, maximise and close: 3.
	pub button_count: u32,
	/// Whether the layout is mirrored (a right-to-left language puts the buttons on the left).
	pub rtl: bool,
	/// Width of the edge resize bands inside the window.
	pub edge_band: f64,
	/// Length of the corner zones along each edge.
	pub corner_band: f64,
	/// Whether the title bar's empty area answers `HTCAPTION`, so the system drags, snaps and
	/// maximises (on double click) from it, and shows the window menu on a right click.
	pub native_caption: bool,
	/// Parts of the title bar that take the pointer themselves (a menu, tabs, a search field).
	/// Only read with `native_caption`.
	pub interactive: Vec<Area>,
	/// Whether the user can resize the window.
	pub resizable: bool,
}

impl Default for ChromeLayout {
	fn default() -> Self {
		Self {
			title_bar_height: 40.0,
			control_width: 46.0,
			buttons_after_maximise: 1,
			button_count: 3,
			rtl: false,
			edge_band: 8.0,
			corner_band: 16.0,
			native_caption: true,
			interactive: Vec::new(),
			resizable: true,
		}
	}
}

impl ChromeLayout {
	/// The maximise button for a window `width` logical pixels wide.
	pub fn maximise_area(&self, width: f64) -> Area {
		let after = f64::from(self.buttons_after_maximise) * self.control_width;
		let (x0, x1) = if self.rtl {
			(after, after + self.control_width)
		} else {
			let x1 = width - after;
			(x1 - self.control_width, x1)
		};
		Area {
			x0,
			y0: 0.0,
			x1,
			y1: self.title_bar_height,
		}
	}

	/// The whole strip of caption buttons.
	pub fn strip_area(&self, width: f64) -> Area {
		// A fixed-size window draws no maximise button.
		let buttons = self.button_count - u32::from(!self.resizable).min(self.button_count);
		let length = f64::from(buttons) * self.control_width;
		let (x0, x1) = if self.rtl {
			(0.0, length)
		} else {
			(width - length, width)
		};
		Area {
			x0,
			y0: 0.0,
			x1,
			y1: self.title_bar_height,
		}
	}

	/// The resize zone under a point of a restored window, if any.
	pub fn resize_edge(&self, width: f64, height: f64, x: f64, y: f64) -> Option<Edge> {
		if !self.resizable {
			return None;
		}
		let left = x < self.edge_band;
		let right = x >= width - self.edge_band;
		let top = y < self.edge_band;
		let bottom = y >= height - self.edge_band;
		let near_left = x < self.corner_band;
		let near_right = x >= width - self.corner_band;
		let near_top = y < self.corner_band;
		let near_bottom = y >= height - self.corner_band;
		let edge = match (left, right, top, bottom) {
			(true, _, _, _) if near_top => Edge::TopLeft,
			(true, _, _, _) if near_bottom => Edge::BottomLeft,
			(_, true, _, _) if near_top => Edge::TopRight,
			(_, true, _, _) if near_bottom => Edge::BottomRight,
			(_, _, true, _) if near_left => Edge::TopLeft,
			(_, _, true, _) if near_right => Edge::TopRight,
			(_, _, _, true) if near_left => Edge::BottomLeft,
			(_, _, _, true) if near_right => Edge::BottomRight,
			(true, ..) => Edge::Left,
			(_, true, ..) => Edge::Right,
			(_, _, true, _) => Edge::Top,
			(_, _, _, true) => Edge::Bottom,
			_ => return None,
		};
		Some(edge)
	}

	/// What the point `(x, y)` of a `width` by `height` window is. A maximised window has no
	/// resize zones.
	pub fn hit_test(&self, width: f64, height: f64, x: f64, y: f64, maximised: bool) -> Hit {
		if !maximised && let Some(edge) = self.resize_edge(width, height, x, y) {
			return Hit::Resize(edge);
		}
		if self.resizable && self.maximise_area(width).contains(x, y) {
			return Hit::MaximiseButton;
		}
		let in_title_bar = (0.0..self.title_bar_height).contains(&y) && (0.0..width).contains(&x);
		if self.native_caption
			&& in_title_bar
			&& !self.strip_area(width).contains(x, y)
			&& !self.interactive.iter().any(|area| area.contains(x, y))
		{
			return Hit::Caption;
		}
		Hit::Client
	}
}

/// Physical pixels per logical pixel for a window's DPI (96 is 1.0).
pub fn scale_for_dpi(dpi: u32) -> f64 {
	f64::from(dpi.max(96)) / 96.0
}

#[cfg(test)]
mod tests {
	use super::*;

	const W: f64 = 800.0;
	const H: f64 = 600.0;

	fn hit(layout: &ChromeLayout, x: f64, y: f64) -> Hit {
		layout.hit_test(W, H, x, y, false)
	}

	#[test]
	fn maximise_button_sits_left_of_close() {
		let layout = ChromeLayout::default();
		let area = layout.maximise_area(W);
		assert_eq!((area.x0, area.x1), (708.0, 754.0));
		assert_eq!(hit(&layout, 730.0, 20.0), Hit::MaximiseButton);
		assert_eq!(
			hit(&layout, 707.0, 20.0),
			Hit::Client,
			"minimise is client area"
		);
		assert_eq!(
			hit(&layout, 754.0, 20.0),
			Hit::Client,
			"close is client area"
		);
	}

	#[test]
	fn buttons_mirror_in_a_right_to_left_layout() {
		let layout = ChromeLayout {
			rtl: true,
			..ChromeLayout::default()
		};
		let area = layout.maximise_area(W);
		assert_eq!((area.x0, area.x1), (46.0, 92.0));
		assert_eq!(hit(&layout, 70.0, 20.0), Hit::MaximiseButton);
		assert_eq!(hit(&layout, 730.0, 20.0), Hit::Caption);
		assert_eq!(layout.strip_area(W).x1, 138.0);
	}

	#[test]
	fn right_edge_resizes_at_every_pixel_of_the_band() {
		let layout = ChromeLayout::default();
		for x in [792.0, 795.0, 799.0, 799.99] {
			assert_eq!(hit(&layout, x, 300.0), Hit::Resize(Edge::Right), "x = {x}");
		}
		assert_eq!(hit(&layout, 791.9, 300.0), Hit::Client);
	}

	#[test]
	fn edges_and_corners() {
		let layout = ChromeLayout::default();
		assert_eq!(hit(&layout, 0.0, 300.0), Hit::Resize(Edge::Left));
		assert_eq!(hit(&layout, 400.0, 0.0), Hit::Resize(Edge::Top));
		assert_eq!(hit(&layout, 400.0, 599.0), Hit::Resize(Edge::Bottom));
		assert_eq!(hit(&layout, 1.0, 1.0), Hit::Resize(Edge::TopLeft));
		assert_eq!(hit(&layout, 799.0, 1.0), Hit::Resize(Edge::TopRight));
		assert_eq!(hit(&layout, 1.0, 599.0), Hit::Resize(Edge::BottomLeft));
		assert_eq!(hit(&layout, 799.0, 599.0), Hit::Resize(Edge::BottomRight));
		assert_eq!(hit(&layout, 790.0, 599.0), Hit::Resize(Edge::BottomRight));
		assert_eq!(hit(&layout, 400.0, 3.0), Hit::Resize(Edge::Top));
	}

	#[test]
	fn the_top_band_wins_over_the_buttons_and_the_caption() {
		let layout = ChromeLayout::default();
		assert_eq!(hit(&layout, 730.0, 2.0), Hit::Resize(Edge::Top));
		assert_eq!(hit(&layout, 730.0, 8.0), Hit::MaximiseButton);
		assert_eq!(hit(&layout, 300.0, 8.0), Hit::Caption);
	}

	#[test]
	fn a_maximised_window_has_no_resize_zones() {
		let layout = ChromeLayout::default();
		assert_eq!(layout.hit_test(W, H, 799.0, 300.0, true), Hit::Client);
		assert_eq!(layout.hit_test(W, H, 730.0, 2.0, true), Hit::MaximiseButton);
		assert_eq!(layout.hit_test(W, H, 300.0, 2.0, true), Hit::Caption);
	}

	#[test]
	fn a_fixed_size_window_has_no_resize_zones() {
		let layout = ChromeLayout {
			resizable: false,
			..ChromeLayout::default()
		};
		assert_eq!(hit(&layout, 799.0, 300.0), Hit::Client);
	}

	#[test]
	fn a_fixed_size_window_answers_nothing_as_the_maximise_button() {
		let layout = ChromeLayout {
			resizable: false,
			..ChromeLayout::default()
		};
		// Where the button was: two buttons make the strip, and the rest is caption.
		assert_eq!(hit(&layout, 730.0, 8.0), Hit::Client);
		assert_eq!(hit(&layout, 680.0, 8.0), Hit::Caption);
		assert_eq!(layout.strip_area(W).x0, W - 92.0);
	}

	#[test]
	fn the_empty_title_bar_is_the_caption_and_interactive_parts_are_not() {
		let mut layout = ChromeLayout::default();
		assert_eq!(hit(&layout, 300.0, 20.0), Hit::Caption);
		layout.interactive.push(Area {
			x0: 10.0,
			y0: 0.0,
			x1: 200.0,
			y1: 40.0,
		});
		assert_eq!(hit(&layout, 100.0, 20.0), Hit::Client);
		assert_eq!(hit(&layout, 300.0, 20.0), Hit::Caption);
		assert_eq!(
			hit(&layout, 300.0, 40.0),
			Hit::Client,
			"below the title bar"
		);
		layout.native_caption = false;
		assert_eq!(hit(&layout, 300.0, 20.0), Hit::Client);
	}

	#[test]
	fn scale_follows_dpi() {
		assert_eq!(scale_for_dpi(96), 1.0);
		assert_eq!(scale_for_dpi(120), 1.25);
		assert_eq!(scale_for_dpi(168), 1.75);
		assert_eq!(scale_for_dpi(192), 2.0);
		assert_eq!(scale_for_dpi(0), 1.0);
	}

	/// The same physical pixel is the same logical place at every scale.
	#[test]
	fn the_maximise_button_is_the_same_place_at_every_scale() {
		let layout = ChromeLayout::default();
		for dpi in [96u32, 120, 144, 168, 192, 288] {
			let scale = scale_for_dpi(dpi);
			let width = 800.0 * scale;
			let logical_width = width / scale;
			let physical_x = 730.0 * scale;
			let result = layout.hit_test(logical_width, H, physical_x / scale, 20.0, false);
			assert_eq!(result, Hit::MaximiseButton, "dpi {dpi}");
		}
	}
}
