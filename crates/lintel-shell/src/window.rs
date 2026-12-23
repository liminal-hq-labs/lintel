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

/// The shadow margin on Wayland, in logical pixels on each side. libadwaita's focused shadow reaches
/// about 17 px (a 9 px blur and its spread and offset), so 24 leaves room for the blur to fade out.
pub const SHADOW_MARGIN: f64 = 24.0;

/// How far outside the frame, inside the shadow margin, a press still starts a resize.
pub const RESIZE_OUTSIDE: f64 = 8.0;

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

/// A window's icon: straight RGBA8 pixels, row by row.
///
/// X11 and Windows show it in the title bar, the task switcher and the taskbar. Wayland has no
/// per-window icon: the compositor takes the icon from the desktop file that matches the window's
/// [`app_id`](WindowConfig::app_id), so ship one with `Icon=` set and name the `app_id` after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowIcon {
	width: u32,
	height: u32,
	rgba: std::sync::Arc<[u8]>,
}

impl WindowIcon {
	/// An icon from `rgba`, `width * height * 4` bytes of straight (not premultiplied) RGBA8, or
	/// `None` when the size is zero or the byte count does not match it.
	pub fn new(
		width: u32,
		height: u32,
		rgba: impl Into<std::sync::Arc<[u8]>>,
	) -> Option<WindowIcon> {
		let rgba = rgba.into();
		let expected = (width as usize)
			.checked_mul(height as usize)?
			.checked_mul(4)?;
		(width > 0 && height > 0 && rgba.len() == expected).then_some(WindowIcon {
			width,
			height,
			rgba,
		})
	}

	/// The width in pixels.
	pub fn width(&self) -> u32 {
		self.width
	}

	/// The height in pixels.
	pub fn height(&self) -> u32 {
		self.height
	}

	/// The pixels, `width * height * 4` bytes.
	pub fn rgba(&self) -> &[u8] {
		&self.rgba
	}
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
	/// Whether the frame may be resized. A fixed-size window also cannot be maximised: it has no
	/// maximise button and a double click on its title bar does nothing.
	pub resizable: bool,
	/// Open the window centred on the monitor under the pointer (its work area on Windows), rather
	/// than where the window system would put it. Nothing on Wayland, where a client cannot place
	/// its window. A child window centres on its parent instead
	/// ([`ChildSpec::centre`](crate::child::ChildSpec)).
	pub centred: bool,
	/// An application id: the Wayland `app_id` and the X11 class, which desktops use to match the
	/// window to its launcher.
	pub app_id: String,
	/// The shadow margin to use on Wayland, logically. Zero turns it off.
	pub shadow_margin: f64,
	/// The window's icon on X11 and Windows (nothing on Wayland, see [`WindowIcon`]). Child windows
	/// share it unless their [`ChildSpec`](crate::child::ChildSpec) has one of its own.
	pub icon: Option<WindowIcon>,
	/// Print frame statistics to stderr once a second (`LINTEL_FRAME_STATS=1` does the same).
	pub frame_stats: bool,
}

impl Default for WindowConfig {
	fn default() -> Self {
		Self {
			title: String::new(),
			size: (960.0, 640.0),
			min_size: (360.0, 280.0),
			resizable: true,
			centred: false,
			app_id: "lintel".to_string(),
			shadow_margin: SHADOW_MARGIN,
			icon: None,
			frame_stats: false,
		}
	}
}

/// The margin the window really has right now.
///
/// It is the configured margin on Wayland while the window is not maximised, fullscreen or tiled, and
/// only when the presenter can show a transparent surface; otherwise zero.
pub fn effective_margin(
	configured: f64,
	session: Session,
	maximised: bool,
	fullscreen: bool,
	tiled: bool,
	can_be_transparent: bool,
) -> f64 {
	if session == Session::Wayland && !maximised && !fullscreen && !tiled && can_be_transparent {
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
	// With a margin, a press resizes from `RESIZE_OUTSIDE` pixels outside the frame to the
	// border just inside it, as GTK's windows do, and the rest of the shadow does nothing (the
	// window's input region leaves it to the window behind). With none, the zone is the border.
	let reach = margin.min(RESIZE_OUTSIDE);
	let start = margin - reach;
	if margin > 0.0 && (x < start || y < start || x >= width - start || y >= height - start) {
		return Hit::Outside;
	}
	let band = margin + RESIZE_BORDER;
	let corner = margin + RESIZE_CORNER;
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
	/// Whether the window has the keyboard focus, which the shadow shows (a focused window's is
	/// darker).
	pub focused: bool,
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

	/// Whether this presenter draws on the GPU, so popups do too.
	fn uses_gpu(&self) -> bool {
		false
	}

	/// How long the last `present` spent drawing and showing, for the frame statistics.
	fn last_times(&self) -> crate::frame_stats::PresentTimes {
		crate::frame_stats::PresentTimes::default()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const WINDOW: (f64, f64) = (1008.0, 688.0);

	#[test]
	fn an_icon_needs_pixels_for_every_cell() {
		let icon = WindowIcon::new(2, 3, vec![255_u8; 24]).expect("2 by 3 pixels");
		assert_eq!((icon.width(), icon.height(), icon.rgba().len()), (2, 3, 24));
		assert!(WindowIcon::new(2, 3, vec![0_u8; 23]).is_none());
		assert!(WindowIcon::new(0, 3, Vec::<u8>::new()).is_none());
		assert!(WindowIcon::new(u32::MAX, u32::MAX, vec![0_u8; 4]).is_none());
		assert_eq!(WindowConfig::default().icon, None);
	}

	#[test]
	fn the_margin_exists_only_on_wayland_and_only_while_floating() {
		let wayland = |maximised, fullscreen, tiled, alpha| {
			effective_margin(24.0, Session::Wayland, maximised, fullscreen, tiled, alpha)
		};
		assert_eq!(wayland(false, false, false, true), 24.0);
		assert_eq!(wayland(true, false, false, true), 0.0);
		assert_eq!(wayland(false, true, false, true), 0.0);
		assert_eq!(wayland(false, false, true, true), 0.0);
		assert_eq!(
			effective_margin(24.0, Session::X11, false, false, false, true),
			0.0
		);
		assert_eq!(
			effective_margin(24.0, Session::Other, false, false, false, true),
			0.0
		);
		// A presenter that cannot be transparent drops the margin (UIK-36).
		assert_eq!(wayland(false, false, false, false), 0.0);
		assert_eq!(
			effective_margin(-3.0, Session::Wayland, false, false, false, true),
			0.0
		);
	}

	#[test]
	fn the_frame_is_the_window_less_the_margin_and_never_negative() {
		assert_eq!(frame_in((1008.0, 688.0), 24.0), (24.0, 24.0, 960.0, 640.0));
		assert_eq!(frame_in((10.0, 10.0), 24.0), (24.0, 24.0, 0.0, 0.0));
		assert_eq!(frame_in((100.0, 50.0), 0.0), (0.0, 0.0, 100.0, 50.0));
	}

	#[test]
	fn with_a_margin_the_resize_zone_straddles_the_frame_edge() {
		// The frame's left edge is at 24: 16 to 30 resizes, left of that is shadow, right is client.
		assert_eq!(
			hit_test((10.0, 300.0), WINDOW, 24.0, true, false),
			Hit::Outside
		);
		assert_eq!(
			hit_test((16.0, 300.0), WINDOW, 24.0, true, false),
			Hit::Resize(Edge::West)
		);
		assert_eq!(
			hit_test((29.9, 300.0), WINDOW, 24.0, true, false),
			Hit::Resize(Edge::West)
		);
		assert_eq!(
			hit_test((30.0, 300.0), WINDOW, 24.0, true, false),
			Hit::Client
		);
		assert_eq!(
			hit_test((WINDOW.0 - 17.0, 300.0), WINDOW, 24.0, true, false),
			Hit::Resize(Edge::East)
		);
		assert_eq!(
			hit_test((WINDOW.0 - 9.0, 300.0), WINDOW, 24.0, true, false),
			Hit::Outside
		);
		assert_eq!(
			hit_test((400.0, 20.0), WINDOW, 24.0, true, false),
			Hit::Resize(Edge::North)
		);
		assert_eq!(
			hit_test((400.0, WINDOW.1 - 20.0), WINDOW, 24.0, true, false),
			Hit::Resize(Edge::South)
		);
	}

	#[test]
	fn corners_win_over_edges_and_are_wider() {
		let at = |x: f64, y: f64| hit_test((x, y), WINDOW, 24.0, true, false);
		assert_eq!(at(20.0, 20.0), Hit::Resize(Edge::NorthWest));
		assert_eq!(at(WINDOW.0 - 20.0, 20.0), Hit::Resize(Edge::NorthEast));
		assert_eq!(at(20.0, WINDOW.1 - 20.0), Hit::Resize(Edge::SouthWest));
		assert_eq!(
			at(WINDOW.0 - 20.0, WINDOW.1 - 20.0),
			Hit::Resize(Edge::SouthEast)
		);
		// 35 px along the top is still the corner (24 + 12 = 36 wide), 37 is the edge.
		assert_eq!(at(35.0, 20.0), Hit::Resize(Edge::NorthWest));
		assert_eq!(at(37.0, 20.0), Hit::Resize(Edge::North));
		assert_eq!(at(20.0, 35.0), Hit::Resize(Edge::NorthWest));
		assert_eq!(at(20.0, 37.0), Hit::Resize(Edge::West));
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
			hit_test((-1.0, 5.0), WINDOW, 24.0, true, false),
			Hit::Outside
		);
		assert_eq!(
			hit_test((WINDOW.0, 5.0), WINDOW, 24.0, true, false),
			Hit::Outside
		);
	}

	#[test]
	fn a_small_margin_reaches_to_the_window_edge() {
		// A margin under the outside reach has no dead shadow: the zone starts at the edge.
		assert_eq!(
			hit_test((0.0, 300.0), WINDOW, 4.0, true, false),
			Hit::Resize(Edge::West)
		);
	}
}
