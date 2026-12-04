// Window creation, undecorated, with the shadow margin and edge hit-testing.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Window description and geometry, undecorated.
//!
//! The pure parts live here so they are tested without a display: how big the shadow margin is,
//! which part of the window a point is in (client area, or one of the eight resize zones), and the
//! frame the app draws in once the margin is taken out. The winit calls that act on the answers are
//! in [`app`](crate::app).
//!
//! An undecorated window has no compositor-drawn frame, so the app draws its own. On Wayland the
//! window is larger than the frame by a transparent margin on every side: the soft shadow is drawn
//! there, and the resize zones reach out into it, as GNOME's own windows do. On X11, and whenever
//! the window is maximised, there is no margin and the resize zones sit just inside the edge.

use lintel_scene::DisplayList;

/// The shadow margin on Wayland, in logical pixels on each side (the spike's figure).
pub const SHADOW_MARGIN: f64 = 8.0;

/// How far in from an edge, in logical pixels, a press starts a resize when there is no margin.
pub const RESIZE_BORDER: f64 = 6.0;

/// The side length of a corner's resize zone, in logical pixels. Wider than the edge zones so a
/// corner is easy to hit.
pub const RESIZE_CORNER: f64 = 12.0;

/// The windowing system the window is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
	/// A Wayland compositor.
	Wayland,
	/// An X server (including Xwayland).
	X11,
	/// Anything else, such as Windows.
	Other,
}

/// An edge or corner of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edge {
	/// The top edge.
	North,
	/// The bottom edge.
	South,
	/// The right edge.
	East,
	/// The left edge.
	West,
	/// The top right corner.
	NorthEast,
	/// The top left corner.
	NorthWest,
	/// The bottom right corner.
	SouthEast,
	/// The bottom left corner.
	SouthWest,
}

/// Where a point in the window is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
	/// In the frame: the app handles it.
	Client,
	/// In a resize zone: the shell starts a resize.
	Resize(Edge),
	/// Outside the window, where a press does nothing.
	Outside,
}

/// What the app asks for when it opens a window.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowConfig {
	/// The window's title, as the compositor's task switcher shows it.
	pub title: String,
	/// The frame's logical size, without the shadow margin.
	pub size: (f64, f64),
	/// The smallest the frame may be, logically.
	pub min_size: (f64, f64),
	/// Whether the frame may be resized.
	pub resizable: bool,
	/// An application id: the Wayland `app_id` and the X11 class, which desktops use to match the
	/// window to its launcher.
	pub app_id: String,
	/// The shadow margin to use on Wayland, logically. Zero turns it off.
	pub shadow_margin: f64,
}

impl Default for WindowConfig {
	fn default() -> Self {
		Self {
			title: String::new(),
			size: (960.0, 640.0),
			min_size: (360.0, 280.0),
			resizable: true,
			app_id: "lintel".to_string(),
			shadow_margin: SHADOW_MARGIN,
		}
	}
}

/// The margin the window really has right now.
///
/// It is the configured margin on Wayland while the window is neither maximised nor fullscreen, and
/// only when the presenter can show a transparent surface; otherwise zero.
pub fn effective_margin(
	configured: f64,
	session: Session,
	maximised: bool,
	fullscreen: bool,
	can_be_transparent: bool,
) -> f64 {
	if session == Session::Wayland && !maximised && !fullscreen && can_be_transparent {
		configured.max(0.0)
	} else {
		0.0
	}
}

/// The frame inside a window of `window` logical size with `margin` on every side, as
/// `(x, y, width, height)`. Never negative.
pub fn frame_in(window: (f64, f64), margin: f64) -> (f64, f64, f64, f64) {
	let width = (window.0 - 2.0 * margin).max(0.0);
	let height = (window.1 - 2.0 * margin).max(0.0);
	(margin, margin, width, height)
}

/// Which part of the window `point` is in. `window` is the window's logical size and `margin` the
/// current margin. Nothing resizes while `resizable` is false or the window is maximised.
pub fn hit_test(
	point: (f64, f64),
	window: (f64, f64),
	margin: f64,
	resizable: bool,
	maximised: bool,
) -> Hit {
	let (x, y) = point;
	let (width, height) = window;
	let inside = x >= 0.0 && y >= 0.0 && x < width && y < height;
	if !inside {
		return Hit::Outside;
	}
	if !resizable || maximised {
		return Hit::Client;
	}
	// The zone runs from the window's edge in to the margin plus the border, so a margin of 8 and
	// a border of 6 resize from 14 logical pixels in; with no margin it is the border alone.
	let band = if margin > 0.0 { margin } else { RESIZE_BORDER };
	let corner = band.max(RESIZE_CORNER);
	let near_left = x < band;
	let near_right = x >= width - band;
	let near_top = y < band;
	let near_bottom = y >= height - band;
	// The corner squares are checked first, and are wider than the bands.
	let corner_left = x < corner;
	let corner_right = x >= width - corner;
	let corner_top = y < corner;
	let corner_bottom = y >= height - corner;
	if corner_left && corner_top {
		return Hit::Resize(Edge::NorthWest);
	}
	if corner_right && corner_top {
		return Hit::Resize(Edge::NorthEast);
	}
	if corner_left && corner_bottom {
		return Hit::Resize(Edge::SouthWest);
	}
	if corner_right && corner_bottom {
		return Hit::Resize(Edge::SouthEast);
	}
	if near_top {
		return Hit::Resize(Edge::North);
	}
	if near_bottom {
		return Hit::Resize(Edge::South);
	}
	if near_left {
		return Hit::Resize(Edge::West);
	}
	if near_right {
		return Hit::Resize(Edge::East);
	}
	Hit::Client
}

/// A failure to show a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresentError {
	/// The window has no area to draw into yet.
	NoArea,
	/// The renderer or the window system refused, with its words.
	Failed(String),
}

/// What a presenter is told about each frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameInfo {
	/// The window's width in physical pixels.
	pub width: u32,
	/// The window's height in physical pixels.
	pub height: u32,
	/// Physical pixels per logical pixel.
	pub scale: f64,
	/// The shadow margin in logical pixels; the display list's origin is inside it.
	pub margin: f64,
	/// The ground colour the host's theme has now (red, green, blue), which can change while the
	/// window is open when the theme follows the system. `None` keeps the colour the presenter was
	/// made with.
	pub ground: Option<[u8; 3]>,
}

/// Puts a display list on the window. The shell's is
/// `BackendPresenter` in `render`.
pub trait Presenter {
	/// Whether this presenter can show a transparent surface, which the shadow margin needs.
	fn can_be_transparent(&self) -> bool;

	/// A one-line description for the log, such as "CPU".
	fn describe(&self) -> String;

	/// Draws `list` and shows it.
	fn present(&mut self, list: &DisplayList, frame: FrameInfo) -> Result<(), PresentError>;
}

#[cfg(test)]
mod tests {
	use super::*;

	const WINDOW: (f64, f64) = (976.0, 656.0);

	#[test]
	fn the_margin_exists_only_on_wayland_and_only_while_not_maximised() {
		assert_eq!(
			effective_margin(8.0, Session::Wayland, false, false, true),
			8.0
		);
		assert_eq!(
			effective_margin(8.0, Session::Wayland, true, false, true),
			0.0
		);
		assert_eq!(
			effective_margin(8.0, Session::Wayland, false, true, true),
			0.0
		);
		assert_eq!(effective_margin(8.0, Session::X11, false, false, true), 0.0);
		assert_eq!(
			effective_margin(8.0, Session::Other, false, false, true),
			0.0
		);
		// A presenter that cannot be transparent drops the margin (UIK-36).
		assert_eq!(
			effective_margin(8.0, Session::Wayland, false, false, false),
			0.0
		);
		assert_eq!(
			effective_margin(-3.0, Session::Wayland, false, false, true),
			0.0
		);
	}

	#[test]
	fn the_frame_is_the_window_less_the_margin_and_never_negative() {
		assert_eq!(frame_in((976.0, 656.0), 8.0), (8.0, 8.0, 960.0, 640.0));
		assert_eq!(frame_in((10.0, 10.0), 8.0), (8.0, 8.0, 0.0, 0.0));
		assert_eq!(frame_in((100.0, 50.0), 0.0), (0.0, 0.0, 100.0, 50.0));
	}

	#[test]
	fn with_a_margin_the_whole_margin_resizes() {
		assert_eq!(
			hit_test((0.0, 300.0), WINDOW, 8.0, true, false),
			Hit::Resize(Edge::West)
		);
		assert_eq!(
			hit_test((7.9, 300.0), WINDOW, 8.0, true, false),
			Hit::Resize(Edge::West)
		);
		assert_eq!(
			hit_test((8.0, 300.0), WINDOW, 8.0, true, false),
			Hit::Client
		);
		assert_eq!(
			hit_test((WINDOW.0 - 1.0, 300.0), WINDOW, 8.0, true, false),
			Hit::Resize(Edge::East)
		);
		assert_eq!(
			hit_test((400.0, 2.0), WINDOW, 8.0, true, false),
			Hit::Resize(Edge::North)
		);
		assert_eq!(
			hit_test((400.0, WINDOW.1 - 2.0), WINDOW, 8.0, true, false),
			Hit::Resize(Edge::South)
		);
	}

	#[test]
	fn corners_win_over_edges_and_are_wider() {
		assert_eq!(
			hit_test((2.0, 2.0), WINDOW, 8.0, true, false),
			Hit::Resize(Edge::NorthWest)
		);
		assert_eq!(
			hit_test((WINDOW.0 - 2.0, 2.0), WINDOW, 8.0, true, false),
			Hit::Resize(Edge::NorthEast)
		);
		assert_eq!(
			hit_test((2.0, WINDOW.1 - 2.0), WINDOW, 8.0, true, false),
			Hit::Resize(Edge::SouthWest)
		);
		assert_eq!(
			hit_test((WINDOW.0 - 2.0, WINDOW.1 - 2.0), WINDOW, 8.0, true, false),
			Hit::Resize(Edge::SouthEast)
		);
		// 10 px along the top edge is still the corner, because the corner is 12 px wide.
		assert_eq!(
			hit_test((10.0, 2.0), WINDOW, 8.0, true, false),
			Hit::Resize(Edge::NorthWest)
		);
		assert_eq!(
			hit_test((13.0, 2.0), WINDOW, 8.0, true, false),
			Hit::Resize(Edge::North)
		);
		// And down the side.
		assert_eq!(
			hit_test((2.0, 10.0), WINDOW, 8.0, true, false),
			Hit::Resize(Edge::NorthWest)
		);
		assert_eq!(
			hit_test((2.0, 13.0), WINDOW, 8.0, true, false),
			Hit::Resize(Edge::West)
		);
	}

	#[test]
	fn with_no_margin_the_resize_zone_sits_just_inside_the_edge() {
		let window = (960.0, 640.0);
		assert_eq!(
			hit_test((0.0, 300.0), window, 0.0, true, false),
			Hit::Resize(Edge::West)
		);
		assert_eq!(
			hit_test((5.9, 300.0), window, 0.0, true, false),
			Hit::Resize(Edge::West)
		);
		assert_eq!(
			hit_test((6.0, 300.0), window, 0.0, true, false),
			Hit::Client
		);
		assert_eq!(
			hit_test((959.0, 639.0), window, 0.0, true, false),
			Hit::Resize(Edge::SouthEast)
		);
	}

	#[test]
	fn nothing_resizes_when_maximised_or_fixed_size() {
		let window = (960.0, 640.0);
		assert_eq!(hit_test((0.0, 300.0), window, 0.0, true, true), Hit::Client);
		assert_eq!(
			hit_test((0.0, 300.0), window, 0.0, false, false),
			Hit::Client
		);
	}

	#[test]
	fn a_point_outside_the_window_is_margin() {
		assert_eq!(
			hit_test((-1.0, 5.0), WINDOW, 8.0, true, false),
			Hit::Outside
		);
		assert_eq!(
			hit_test((WINDOW.0, 5.0), WINDOW, 8.0, true, false),
			Hit::Outside
		);
	}

	#[test]
	fn the_client_area_starts_where_the_band_ends() {
		assert_eq!(
			hit_test((19.9, 300.0), (1000.0, 700.0), 20.0, true, false),
			Hit::Resize(Edge::West)
		);
		assert_eq!(
			hit_test((20.0, 300.0), (1000.0, 700.0), 20.0, true, false),
			Hit::Client
		);
	}
}
