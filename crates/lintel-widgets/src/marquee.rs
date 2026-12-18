// The marquee model: selection rectangles, hit-testing, drags and constraints.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The marquee model: pure geometry for the image viewer's selection rectangles.
//!
//! Types and functions only, with no widget and no painting, so the geometry is tested on its own
//! and the viewer stays about input and pixels. Coordinates are **content units**, whatever the
//! app chooses (device millimetres, points). Angles are degrees, clockwise on screen, about the
//! rectangle's centre. Content does not mirror in a right-to-left locale, so neither does this
//! module: the chip and tick sit at the top left corner of the unturned rectangle.
//!
//! The viewer and this module share three conventions, all measured in `slop` (the handle's hit
//! radius in content units): a handle sits on the rectangle's outline, the rotate handle floats
//! [`ROTATE_DISTANCE`] slops beyond the middle of the top side, and the tick box is centred
//! [`TICK_INSET`] slops in from the top left corner.

use lintel_core::event::Modifiers;
use lintel_core::geometry::{Point, Rect, Size};
use lintel_i18n::UiText;

/// How far beyond the top side the rotate handle floats, in slops.
pub const ROTATE_DISTANCE: f64 = 2.0;

/// How far in from the top left corner the tick box is centred, along both sides, in slops.
pub const TICK_INSET: f64 = 1.5;

/// How close to 0°, 90°, 180° or 270° a rotation always catches, in degrees.
pub const CATCH: f64 = 2.0;

/// The tolerance when asking whether a corner is inside the bounds, in content units.
const EPS: f64 = 1e-9;

/// The name the app gives a marquee.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MarqueeId(pub u64);

/// A rectangle that may be turned: what the app stores.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MarqueeRect {
	/// The middle, which the rectangle turns about.
	pub centre: Point,
	/// The width and height of the unturned rectangle.
	pub size: Size,
	/// Degrees, clockwise.
	pub angle: f64,
}

impl MarqueeRect {
	/// An unturned rectangle covering `rect`.
	pub fn from_rect(rect: Rect) -> Self {
		MarqueeRect {
			centre: rect.center(),
			size: Size::new(rect.width(), rect.height()),
			angle: 0.0,
		}
	}

	/// Where the offset `(x, y)` from the centre, in the rectangle's own frame, lands in content
	/// space.
	pub(crate) fn content_at(&self, x: f64, y: f64) -> Point {
		let (s, c) = self.angle.to_radians().sin_cos();
		Point::new(self.centre.x + x * c - y * s, self.centre.y + x * s + y * c)
	}

	/// The offset from the centre of `p`, in the rectangle's own frame.
	fn offset(&self, p: Point) -> (f64, f64) {
		let (s, c) = self.angle.to_radians().sin_cos();
		let (dx, dy) = (p.x - self.centre.x, p.y - self.centre.y);
		(dx * c + dy * s, -dx * s + dy * c)
	}

	/// The four corners in content units, the top left of the unturned rectangle first, then
	/// clockwise.
	pub fn corners(&self) -> [Point; 4] {
		let (hw, hh) = (self.size.width / 2.0, self.size.height / 2.0);
		[
			self.content_at(-hw, -hh),
			self.content_at(hw, -hh),
			self.content_at(hw, hh),
			self.content_at(-hw, hh),
		]
	}

	/// The axis-aligned box around the corners.
	pub fn bounds(&self) -> Rect {
		let corners = self.corners();
		let mut rect = Rect::new(corners[0].x, corners[0].y, corners[0].x, corners[0].y);
		for corner in &corners[1..] {
			rect.x0 = rect.x0.min(corner.x);
			rect.y0 = rect.y0.min(corner.y);
			rect.x1 = rect.x1.max(corner.x);
			rect.y1 = rect.y1.max(corner.y);
		}
		rect
	}

	/// Whether `p` is inside the rectangle, its edge included.
	pub fn contains(&self, p: Point) -> bool {
		let (x, y) = self.offset(p);
		x.abs() <= self.size.width / 2.0 + EPS && y.abs() <= self.size.height / 2.0 + EPS
	}

	/// `p` in the rectangle's own unturned frame: where the point would be if the rectangle were
	/// turned back to 0° about its centre.
	pub fn to_local(&self, p: Point) -> Point {
		let (x, y) = self.offset(p);
		Point::new(self.centre.x + x, self.centre.y + y)
	}
}

/// How the app draws one marquee: the viewer reads these.
#[derive(Clone, Debug, PartialEq)]
pub struct Marquee {
	/// The app's name for it.
	pub id: MarqueeId,
	/// Where it is.
	pub rect: MarqueeRect,
	/// Drawn in a small chip at the top start corner ("2").
	pub chip: Option<UiText>,
	/// A tick box in the chip; `None` draws none.
	pub checked: Option<bool>,
	/// An arrow in the chip toward the output's top edge.
	pub turn: Quarter,
	/// The accessible name.
	pub name: UiText,
	/// The accessible description.
	pub description: Option<UiText>,
	/// Drawn and selectable, but never moved or resized.
	pub locked: bool,
}

/// A quarter turn: which way the output's top edge points.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Quarter {
	/// Not turned.
	#[default]
	Up,
	/// A quarter turn clockwise.
	Right,
	/// Upside down.
	Down,
	/// A quarter turn anticlockwise.
	Left,
}

/// How a marquee's chip is coloured.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ChipStyle {
	/// The theme's raised surface with its text colour.
	#[default]
	Themed,
	/// Dark with light text in every theme, so the chip reads on any picture.
	Dark,
}

/// Where a marquee's chip is drawn.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ChipPlacement {
	/// Inside the marquee, at its top start corner.
	#[default]
	Inside,
	/// Inside, except that a marquee smaller than [`SMALL_WIDTH`] by [`SMALL_HEIGHT`] logical pixels
	/// on screen draws it outside and above its top edge, so it does not cover the picture
	/// the marquee frames. The tick box in the chip moves with it.
	OutsideWhenSmall,
}

/// The width, in logical pixels, under which a marquee counts as small for [`ChipPlacement`].
pub const SMALL_WIDTH: f64 = 96.0;
/// The height, in logical pixels, under which a marquee counts as small for [`ChipPlacement`].
pub const SMALL_HEIGHT: f64 = 48.0;

/// What constrains the rectangles.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MarqueeRules {
	/// Every corner stays inside.
	pub bounds: Option<Rect>,
	/// The least size, in content units.
	pub min_size: Size,
	/// A grid applied when a drag or nudge commits.
	pub snap: Option<Size>,
	/// Whether the rotate handle works, at any angle.
	pub rotatable: bool,
	/// Degrees a rotation snaps to while Shift is held (15); 0°, 90°, 180° and 270° always catch
	/// within [`CATCH`]. Zero means Shift adds nothing.
	pub rotate_snap: f64,
	/// Resizes keep their proportions, as if Shift were held.
	pub keep_aspect: bool,
}

impl Default for MarqueeRules {
	fn default() -> Self {
		MarqueeRules {
			bounds: None,
			min_size: Size::new(0.0, 0.0),
			snap: None,
			rotatable: false,
			rotate_snap: 15.0,
			keep_aspect: false,
		}
	}
}

/// A handle on the active marquee.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Handle {
	/// The middle of the top side.
	N,
	/// The top right corner.
	NE,
	/// The middle of the right side.
	E,
	/// The bottom right corner.
	SE,
	/// The middle of the bottom side.
	S,
	/// The bottom left corner.
	SW,
	/// The middle of the left side.
	W,
	/// The top left corner.
	NW,
	/// The rotate handle, beyond the top side.
	Rotate,
}

impl Handle {
	/// The eight resize handles.
	pub const RESIZE: [Handle; 8] = [
		Handle::N,
		Handle::NE,
		Handle::E,
		Handle::SE,
		Handle::S,
		Handle::SW,
		Handle::W,
		Handle::NW,
	];

	/// `(x, y)` in `-1..=1`: which sides the handle moves, in the rectangle's own frame.
	fn sides(self) -> (i8, i8) {
		match self {
			Handle::N | Handle::Rotate => (0, -1),
			Handle::NE => (1, -1),
			Handle::E => (1, 0),
			Handle::SE => (1, 1),
			Handle::S => (0, 1),
			Handle::SW => (-1, 1),
			Handle::W => (-1, 0),
			Handle::NW => (-1, -1),
		}
	}
}

/// What a point is over.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Hit {
	/// Nothing: a press here draws a new rectangle.
	Nothing,
	/// The inside of a marquee.
	Body(MarqueeId),
	/// A handle of the active marquee.
	Handle(MarqueeId, Handle),
	/// The tick box of a marquee.
	Tick(MarqueeId),
}

/// Where `handle` is on `rect`, in content units. The rotate handle floats [`ROTATE_DISTANCE`]
/// slops beyond the middle of the top side.
pub fn handle_position(rect: &MarqueeRect, handle: Handle, slop: f64) -> Point {
	let (hw, hh) = (rect.size.width / 2.0, rect.size.height / 2.0);
	if handle == Handle::Rotate {
		return rect.content_at(0.0, -hh - ROTATE_DISTANCE * slop);
	}
	let (sx, sy) = handle.sides();
	rect.content_at(f64::from(sx) * hw, f64::from(sy) * hh)
}

/// Where the tick box of `rect` is centred, in content units.
pub fn tick_position(rect: &MarqueeRect, slop: f64) -> Point {
	rect.content_at(
		-rect.size.width / 2.0 + TICK_INSET * slop,
		-rect.size.height / 2.0 + TICK_INSET * slop,
	)
}

/// What `p` is over, in content units. Handles belong to the active marquee only (and not a
/// locked one); `slop` is the handle's hit radius in content units, which the viewer converts from
/// 12 logical pixels. The order is the nearest handle, then a tick box, then the topmost body: the
/// active marquee counts as topmost, then the last in `marquees`, which is drawn last. The rotate
/// handle is reported whether or not the rules allow rotation; the viewer ignores it then.
pub fn hit(marquees: &[Marquee], active: Option<MarqueeId>, p: Point, slop: f64) -> Hit {
	let active_marquee = active.and_then(|id| marquees.iter().find(|m| m.id == id));
	if let Some(marquee) = active_marquee
		&& !marquee.locked
	{
		let mut best: Option<(f64, Handle)> = None;
		for handle in Handle::RESIZE.into_iter().chain([Handle::Rotate]) {
			let distance = handle_position(&marquee.rect, handle, slop).distance(p);
			if distance <= slop && best.is_none_or(|(nearest, _)| distance < nearest) {
				best = Some((distance, handle));
			}
		}
		if let Some((_, handle)) = best {
			return Hit::Handle(marquee.id, handle);
		}
	}
	// Topmost first: the active marquee, then the last drawn.
	let order = || {
		active_marquee
			.into_iter()
			.chain(marquees.iter().rev().filter(move |m| Some(m.id) != active))
	};
	for marquee in order() {
		if marquee.checked.is_some() {
			let centre = tick_position(&marquee.rect, slop);
			if (p.x - centre.x).abs() <= slop && (p.y - centre.y).abs() <= slop {
				return Hit::Tick(marquee.id);
			}
		}
	}
	for marquee in order() {
		if marquee.rect.contains(p) {
			return Hit::Body(marquee.id);
		}
	}
	Hit::Nothing
}

/// What a drag grabbed.
#[derive(Clone, Debug, PartialEq)]
enum Grab {
	/// Moving these rectangles.
	Move(Vec<(MarqueeId, MarqueeRect)>),
	/// Resizing one by a handle.
	Resize(MarqueeId, MarqueeRect, Handle),
	/// Turning one.
	Rotate(MarqueeId, MarqueeRect),
	/// Drawing a new one.
	Create,
}

/// A drag in progress: what was grabbed, where, and the originals, so a cancel is the app keeping
/// what it has.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
	grab: Grab,
	start: Point,
}

impl Drag {
	/// The id [`Drag::update`] gives the rectangle a [`Drag::create`] is drawing.
	pub const NEW: MarqueeId = MarqueeId(u64::MAX);

	/// Starts a drag from a press at `at` that hit `hit`. A body drag moves every unlocked
	/// marquee in `selected` (or just the one pressed, when it is not selected); a handle resizes
	/// or turns its marquee. `None` when nothing can move: nothing hit, a tick, or only locked
	/// marquees.
	pub fn begin(
		hit: Hit,
		at: Point,
		marquees: &[Marquee],
		selected: &[MarqueeId],
	) -> Option<Drag> {
		let find = |id: MarqueeId| marquees.iter().find(|m| m.id == id);
		let grab = match hit {
			Hit::Nothing | Hit::Tick(_) => return None,
			Hit::Body(id) => {
				find(id)?;
				let ids: Vec<MarqueeId> = if selected.contains(&id) {
					selected.to_vec()
				} else {
					vec![id]
				};
				let originals: Vec<_> = marquees
					.iter()
					.filter(|m| ids.contains(&m.id) && !m.locked)
					.map(|m| (m.id, m.rect))
					.collect();
				if originals.is_empty() {
					return None;
				}
				Grab::Move(originals)
			}
			Hit::Handle(id, handle) => {
				let marquee = find(id).filter(|m| !m.locked)?;
				if handle == Handle::Rotate {
					Grab::Rotate(id, marquee.rect)
				} else {
					Grab::Resize(id, marquee.rect, handle)
				}
			}
		};
		Some(Drag { grab, start: at })
	}

	/// Starts drawing a new rectangle from a press at `at`.
	pub fn create(at: Point) -> Drag {
		Drag {
			grab: Grab::Create,
			start: at,
		}
	}

	/// The proposed rectangles with the pointer at `at`: a body drag moves every grabbed marquee
	/// together; a handle resizes (Shift keeps proportions, Alt resizes from the centre) in the
	/// rectangle's own frame, so a turned rectangle resizes along its own sides; Rotate turns about
	/// the centre. A rectangle being drawn comes back as [`Drag::NEW`].
	pub fn update(
		&self,
		at: Point,
		mods: Modifiers,
		rules: &MarqueeRules,
	) -> Vec<(MarqueeId, MarqueeRect)> {
		match &self.grab {
			Grab::Move(originals) => move_all(originals, at - self.start, rules),
			Grab::Resize(id, rect, handle) => {
				let keep = mods.shift || rules.keep_aspect;
				vec![(*id, resize(rect, *handle, at, keep, mods.alt, rules))]
			}
			Grab::Rotate(id, rect) => {
				let rect = if rules.rotatable {
					rotate(rect, self.start, at, mods.shift, rules)
				} else {
					*rect
				};
				vec![(*id, rect)]
			}
			Grab::Create => {
				vec![(Drag::NEW, create(self.start, at, mods, rules))]
			}
		}
	}

	/// As [`Drag::update`], then snapped to the rules' grid: what the app keeps on release.
	pub fn commit(
		&self,
		at: Point,
		mods: Modifiers,
		rules: &MarqueeRules,
	) -> Vec<(MarqueeId, MarqueeRect)> {
		let mut proposed = self.update(at, mods, rules);
		for (_, rect) in &mut proposed {
			*rect = snap(*rect, rules);
		}
		proposed
	}
}

/// How a nudge changes a rectangle.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Nudge {
	/// Moves the rectangle.
	Move,
	/// Moves the bottom right corner (the unturned one) in content space.
	Resize,
}

/// `rect` moved or resized by `(dx, dy)` content units, kept to the rules and snapped. Callers
/// nudge by the snap step, or the snap would round a small nudge away.
pub fn nudge(rect: MarqueeRect, dx: f64, dy: f64, how: Nudge, rules: &MarqueeRules) -> MarqueeRect {
	let moved = match how {
		Nudge::Move => {
			let mut moved = rect;
			moved.centre = Point::new(rect.centre.x + dx, rect.centre.y + dy);
			constrain(moved, rules)
		}
		Nudge::Resize => {
			let corner = handle_position(&rect, Handle::SE, 0.0);
			let target = Point::new(corner.x + dx, corner.y + dy);
			resize(&rect, Handle::SE, target, false, false, rules)
		}
	};
	snap(moved, rules)
}

/// `rect` kept to the rules: grown about its centre to the least size, then moved to keep every
/// corner inside the bounds, and shrunk (in proportion, about its centre) only if it cannot fit
/// even then.
pub fn constrain(rect: MarqueeRect, rules: &MarqueeRules) -> MarqueeRect {
	let mut rect = rect;
	rect.size = Size::new(
		rect.size.width.max(rules.min_size.width),
		rect.size.height.max(rules.min_size.height),
	);
	let Some(bounds) = rules.bounds else {
		return rect;
	};
	let extent = rect.bounds();
	let (width, height) = (extent.width(), extent.height());
	if width > bounds.width() + EPS || height > bounds.height() + EPS {
		let factor = (bounds.width() / width).min(bounds.height() / height);
		rect.size = Size::new(rect.size.width * factor, rect.size.height * factor);
	}
	let extent = rect.bounds();
	let dx = (bounds.x0 - extent.x0).max(0.0) + (bounds.x1 - extent.x1).min(0.0);
	let dy = (bounds.y0 - extent.y0).max(0.0) + (bounds.y1 - extent.y1).min(0.0);
	rect.centre = Point::new(rect.centre.x + dx, rect.centre.y + dy);
	rect
}

/// The direction `handle` points on screen once the rectangle is turned by `angle`, in degrees
/// clockwise from straight up (N is 0, E is 90), in `0..360`, for the viewer to pick a resize
/// cursor. The rotate handle points the way N does.
pub fn handle_direction(handle: Handle, angle: f64) -> f64 {
	let base = match handle {
		Handle::N | Handle::Rotate => 0.0,
		Handle::NE => 45.0,
		Handle::E => 90.0,
		Handle::SE => 135.0,
		Handle::S => 180.0,
		Handle::SW => 225.0,
		Handle::W => 270.0,
		Handle::NW => 315.0,
	};
	(base + angle).rem_euclid(360.0)
}

// --- The drags ---------------------------------------------------------------------------------

/// Every rectangle moved by `delta`, together, and stopped at the bounds as a group so they keep
/// their places relative to each other; a group too big for the bounds is constrained one by one.
fn move_all(
	originals: &[(MarqueeId, MarqueeRect)],
	delta: lintel_core::geometry::Vec2,
	rules: &MarqueeRules,
) -> Vec<(MarqueeId, MarqueeRect)> {
	let mut delta = delta;
	let mut fits = true;
	if let Some(bounds) = rules.bounds {
		let (mut x_lo, mut x_hi) = (f64::NEG_INFINITY, f64::INFINITY);
		let (mut y_lo, mut y_hi) = (f64::NEG_INFINITY, f64::INFINITY);
		for (_, rect) in originals {
			let extent = rect.bounds();
			x_lo = x_lo.max(bounds.x0 - extent.x0);
			x_hi = x_hi.min(bounds.x1 - extent.x1);
			y_lo = y_lo.max(bounds.y0 - extent.y0);
			y_hi = y_hi.min(bounds.y1 - extent.y1);
		}
		if x_lo <= x_hi && y_lo <= y_hi {
			delta.x = delta.x.clamp(x_lo, x_hi);
			delta.y = delta.y.clamp(y_lo, y_hi);
		} else {
			fits = false;
		}
	}
	originals
		.iter()
		.map(|(id, rect)| {
			let mut moved = *rect;
			moved.centre = Point::new(rect.centre.x + delta.x, rect.centre.y + delta.y);
			(*id, if fits { moved } else { constrain(moved, rules) })
		})
		.collect()
}

/// Whether every corner of `rect` is inside the bounds, if there are any.
fn inside(rect: &MarqueeRect, rules: &MarqueeRules) -> bool {
	rules.bounds.is_none_or(|bounds| {
		rect.corners().iter().all(|c| {
			c.x >= bounds.x0 - EPS
				&& c.x <= bounds.x1 + EPS
				&& c.y >= bounds.y0 - EPS
				&& c.y <= bounds.y1 + EPS
		})
	})
}

/// `rect` resized by `handle` with the pointer at `at`, in the rectangle's own frame. The
/// opposite side (or the centre, with `from_centre`) stays put; the size never goes under the
/// least; with `keep` the proportions are kept. A resize that would leave the bounds stops where
/// the corners reach them, instead of sliding the rectangle.
fn resize(
	rect: &MarqueeRect,
	handle: Handle,
	at: Point,
	keep: bool,
	from_centre: bool,
	rules: &MarqueeRules,
) -> MarqueeRect {
	let (hw, hh) = (rect.size.width / 2.0, rect.size.height / 2.0);
	let (sx, sy) = handle.sides();
	// The pointer in the rectangle's frame, and where the handle started: the drag runs from one
	// to the other, and is cut short where the bounds are reached.
	let (qx, qy) = rect.offset(at);
	let (hx, hy) = (f64::from(sx) * hw, f64::from(sy) * hh);
	let attempt = |t: f64| {
		let target = (hx + (qx - hx) * t, hy + (qy - hy) * t);
		resize_to(rect, handle, target, keep, from_centre, rules)
	};
	let full = attempt(1.0);
	if inside(&full, rules) || !inside(rect, rules) {
		return constrain_min(full, rules);
	}
	let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
	for _ in 0..40 {
		let mid = (lo + hi) / 2.0;
		if inside(&attempt(mid), rules) {
			lo = mid;
		} else {
			hi = mid;
		}
	}
	constrain_min(attempt(lo), rules)
}

/// The least size, as the resize left it.
fn constrain_min(rect: MarqueeRect, rules: &MarqueeRules) -> MarqueeRect {
	let mut rect = rect;
	rect.size = Size::new(
		rect.size.width.max(rules.min_size.width),
		rect.size.height.max(rules.min_size.height),
	);
	rect
}

/// The resize with the handle dragged to `target`, an offset from the centre in the rectangle's
/// own frame.
fn resize_to(
	rect: &MarqueeRect,
	handle: Handle,
	target: (f64, f64),
	keep: bool,
	from_centre: bool,
	rules: &MarqueeRules,
) -> MarqueeRect {
	let (hw, hh) = (rect.size.width / 2.0, rect.size.height / 2.0);
	let (sx, sy) = handle.sides();
	// Each axis: the moved side's new position `m` (in the direction of the handle) and the fixed
	// side `f`. A side the handle does not move keeps both.
	let axis = |side: i8, half: f64, q: f64, least: f64| -> (f64, f64) {
		match side {
			0 => (-half, half),
			1 => {
				let m = q.max(if from_centre {
					least / 2.0
				} else {
					-half + least
				});
				(if from_centre { -m } else { -half }, m)
			}
			_ => {
				let m = q.min(if from_centre {
					-least / 2.0
				} else {
					half - least
				});
				(m, if from_centre { -m } else { half })
			}
		}
	};
	let (mut l, mut r) = axis(sx, hw, target.0, rules.min_size.width);
	let (mut t, mut b) = axis(sy, hh, target.1, rules.min_size.height);
	if keep && hw > 0.0 && hh > 0.0 {
		let (w, h) = (r - l, b - t);
		let scale = match (sx != 0, sy != 0) {
			(true, true) => (w / (2.0 * hw)).max(h / (2.0 * hh)),
			(true, false) => w / (2.0 * hw),
			_ => h / (2.0 * hh),
		};
		let (nw, nh) = (2.0 * hw * scale, 2.0 * hh * scale);
		// Grow or shrink each axis about its fixed side, or about its middle where the handle does
		// not move that axis or the resize is from the centre.
		let fix = |side: i8, low: f64, high: f64, new: f64| match side {
			_ if from_centre => (-new / 2.0, new / 2.0),
			0 => (-new / 2.0, new / 2.0),
			1 => (low, low + new),
			_ => (high - new, high),
		};
		(l, r) = fix(sx, l, r, nw);
		(t, b) = fix(sy, t, b, nh);
	}
	let mut out = *rect;
	out.size = Size::new(r - l, b - t);
	out.centre = rect.content_at((l + r) / 2.0, (t + b) / 2.0);
	out
}

/// `rect` turned by the angle the pointer has swept about the centre since `start`.
fn rotate(
	rect: &MarqueeRect,
	start: Point,
	at: Point,
	shift: bool,
	rules: &MarqueeRules,
) -> MarqueeRect {
	let bearing = |p: Point| {
		(p.x - rect.centre.x)
			.atan2(-(p.y - rect.centre.y))
			.to_degrees()
	};
	let mut out = *rect;
	let raw = rect.angle + bearing(at) - bearing(start);
	out.angle = snap_angle(raw, shift, rules.rotate_snap);
	constrain(out, rules)
}

/// `angle` in `0..360`, snapped to `step` degrees when `shift` and `step` is above zero, and
/// caught on the four right angles within [`CATCH`] either way.
pub fn snap_angle(angle: f64, shift: bool, step: f64) -> f64 {
	let mut angle = angle.rem_euclid(360.0);
	if shift && step > 0.0 {
		angle = (angle / step).round() * step;
	}
	let nearest = (angle / 90.0).round() * 90.0;
	if (angle - nearest).abs() <= CATCH {
		angle = nearest;
	}
	angle.rem_euclid(360.0)
}

/// A new rectangle from the press at `start` to the pointer at `at`: corner to corner (Shift
/// makes a square, Alt draws from the centre), kept to the rules.
fn create(start: Point, at: Point, mods: Modifiers, rules: &MarqueeRules) -> MarqueeRect {
	let (mut dx, mut dy) = (at.x - start.x, at.y - start.y);
	if mods.shift || rules.keep_aspect && rules.min_size.width > 0.0 && rules.min_size.height > 0.0
	{
		let side = if mods.shift {
			dx.abs().max(dy.abs())
		} else {
			// Proportions of the least size.
			let ratio = rules.min_size.width / rules.min_size.height;
			dx.abs().max(dy.abs() * ratio)
		};
		let (w, h) = if mods.shift {
			(side, side)
		} else {
			(side, side / (rules.min_size.width / rules.min_size.height))
		};
		dx = w * if dx < 0.0 { -1.0 } else { 1.0 };
		dy = h * if dy < 0.0 { -1.0 } else { 1.0 };
	}
	let rect = if mods.alt {
		Rect::new(start.x - dx, start.y - dy, start.x + dx, start.y + dy).abs()
	} else {
		Rect::new(start.x, start.y, start.x + dx, start.y + dy).abs()
	};
	constrain(MarqueeRect::from_rect(rect), rules)
}

// --- Snapping ----------------------------------------------------------------------------------

/// `rect` on the rules' grid. An unturned (or quarter-turned) rectangle has its four edges put on
/// the grid; at other angles the size and the centre are, since no edge lies along the grid.
/// Then the rules apply again, in case rounding left the bounds or the least size.
fn snap(rect: MarqueeRect, rules: &MarqueeRules) -> MarqueeRect {
	let Some(grid) = rules.snap else {
		return rect;
	};
	let round = |value: f64, step: f64| {
		if step > 0.0 {
			(value / step).round() * step
		} else {
			value
		}
	};
	let quarter = (rect.angle / 90.0).round() * 90.0;
	let snapped = if (rect.angle - quarter).abs() < 1e-9 {
		let b = rect.bounds();
		let sideways = (quarter / 90.0).rem_euclid(2.0) == 1.0;
		let (gx, gy) = (grid.width, grid.height);
		let grown = Rect::new(
			round(b.x0, gx),
			round(b.y0, gy),
			round(b.x1, gx),
			round(b.y1, gy),
		);
		let (w, h) = if sideways {
			(grown.height(), grown.width())
		} else {
			(grown.width(), grown.height())
		};
		MarqueeRect {
			centre: grown.center(),
			size: Size::new(w, h),
			angle: rect.angle,
		}
	} else {
		MarqueeRect {
			centre: Point::new(
				round(rect.centre.x, grid.width),
				round(rect.centre.y, grid.height),
			),
			size: Size::new(
				round(rect.size.width, grid.width),
				round(rect.size.height, grid.height),
			),
			angle: rect.angle,
		}
	};
	let mut out = constrain(snapped, rules);
	// A rectangle the grid collapsed keeps its least size.
	out.size = Size::new(
		out.size.width.max(rules.min_size.width),
		out.size.height.max(rules.min_size.height),
	);
	out
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::time::Instant;

	fn pt(x: f64, y: f64) -> Point {
		Point::new(x, y)
	}

	fn rect(x: f64, y: f64, w: f64, h: f64, angle: f64) -> MarqueeRect {
		MarqueeRect {
			centre: pt(x, y),
			size: Size::new(w, h),
			angle,
		}
	}

	fn marquee(id: u64, rect: MarqueeRect) -> Marquee {
		Marquee {
			id: MarqueeId(id),
			rect,
			chip: None,
			checked: None,
			turn: Quarter::Up,
			name: lintel_i18n::t(lintel_i18n::msg::COMMON_OK),
			description: None,
			locked: false,
		}
	}

	fn near(a: f64, b: f64) -> bool {
		(a - b).abs() < 1e-6
	}

	fn near_pt(a: Point, b: Point) -> bool {
		near(a.x, b.x) && near(a.y, b.y)
	}

	const ROOMY: MarqueeRules = MarqueeRules {
		bounds: Some(Rect {
			x0: 0.0,
			y0: 0.0,
			x1: 1000.0,
			y1: 1000.0,
		}),
		min_size: Size {
			width: 10.0,
			height: 10.0,
		},
		snap: None,
		rotatable: true,
		rotate_snap: 15.0,
		keep_aspect: false,
	};

	// --- MarqueeRect ---

	#[test]
	fn corners_start_top_left_and_go_clockwise() {
		let r = MarqueeRect::from_rect(Rect::new(10.0, 20.0, 50.0, 40.0));
		let c = r.corners();
		assert_eq!(c[0], pt(10.0, 20.0));
		assert_eq!(c[1], pt(50.0, 20.0));
		assert_eq!(c[2], pt(50.0, 40.0));
		assert_eq!(c[3], pt(10.0, 40.0));
	}

	#[test]
	fn a_quarter_turn_moves_the_top_left_to_the_top_right() {
		let r = rect(0.0, 0.0, 40.0, 20.0, 90.0);
		let c = r.corners();
		// Clockwise on screen: the top left corner (-20, -10) goes to (10, -20).
		assert!(near_pt(c[0], pt(10.0, -20.0)), "{c:?}");
		assert!(near_pt(c[1], pt(10.0, 20.0)), "{c:?}");
		let b = r.bounds();
		assert!(near(b.width(), 20.0) && near(b.height(), 40.0));
	}

	#[test]
	fn contains_follows_the_turn() {
		let r = rect(0.0, 0.0, 100.0, 10.0, 90.0);
		assert!(r.contains(pt(0.0, 40.0)));
		assert!(!r.contains(pt(40.0, 0.0)));
		assert!(r.contains(pt(5.0, 50.0)), "the edge counts");
	}

	#[test]
	fn to_local_turns_a_point_back_about_the_centre() {
		let r = rect(100.0, 100.0, 40.0, 20.0, 90.0);
		// The turned rectangle's top right corner in content space is a corner of the unturned one.
		let local = r.to_local(r.corners()[1]);
		assert!(near_pt(local, pt(120.0, 90.0)), "{local:?}");
		assert!(near_pt(
			rect(5.0, 5.0, 2.0, 2.0, 0.0).to_local(pt(9.0, 1.0)),
			pt(9.0, 1.0)
		));
	}

	// --- hit ---

	#[test]
	fn handles_win_over_ticks_and_bodies_and_only_the_active_has_them() {
		let mut a = marquee(1, rect(100.0, 100.0, 100.0, 60.0, 0.0));
		a.checked = Some(false);
		let b = marquee(2, rect(100.0, 100.0, 100.0, 60.0, 0.0));
		let all = [a, b];
		// On the active marquee's east handle.
		assert_eq!(
			hit(&all, Some(MarqueeId(1)), pt(150.0, 100.0), 6.0),
			Hit::Handle(MarqueeId(1), Handle::E)
		);
		// The same spot with another marquee active is a body hit (the active one is topmost).
		assert_eq!(
			hit(&all, Some(MarqueeId(2)), pt(150.0, 100.0), 6.0),
			Hit::Handle(MarqueeId(2), Handle::E)
		);
		// No active marquee: no handles, the topmost (last) body.
		assert_eq!(
			hit(&all, None, pt(150.0, 100.0), 6.0),
			Hit::Body(MarqueeId(2))
		);
		// Outside everything.
		assert_eq!(hit(&all, None, pt(400.0, 400.0), 6.0), Hit::Nothing);
	}

	#[test]
	fn the_tick_wins_over_a_body() {
		let mut a = marquee(1, rect(100.0, 100.0, 100.0, 60.0, 0.0));
		a.checked = Some(true);
		let top = marquee(2, rect(100.0, 100.0, 100.0, 60.0, 0.0));
		let slop = 6.0;
		let tick = tick_position(&a.rect, slop);
		assert_eq!(
			hit(&[a.clone(), top.clone()], None, tick, slop),
			Hit::Tick(MarqueeId(1))
		);
		// Without the tick the topmost body is the later one.
		a.checked = None;
		assert_eq!(hit(&[a, top], None, tick, slop), Hit::Body(MarqueeId(2)));
	}

	#[test]
	fn the_active_marquee_counts_as_topmost() {
		let a = marquee(1, rect(100.0, 100.0, 100.0, 60.0, 0.0));
		let b = marquee(2, rect(100.0, 100.0, 100.0, 60.0, 0.0));
		let at = pt(100.0, 100.0);
		assert_eq!(
			hit(&[a.clone(), b.clone()], None, at, 6.0),
			Hit::Body(MarqueeId(2))
		);
		assert_eq!(
			hit(&[a, b], Some(MarqueeId(1)), at, 6.0),
			Hit::Body(MarqueeId(1))
		);
	}

	#[test]
	fn the_rotate_handle_floats_beyond_the_top_and_follows_the_turn() {
		let a = marquee(1, rect(100.0, 100.0, 100.0, 60.0, 90.0));
		let at = handle_position(&a.rect, Handle::Rotate, 6.0);
		// Turned a quarter clockwise, the top side faces right.
		assert!(near_pt(at, pt(100.0 + 30.0 + 12.0, 100.0)), "{at:?}");
		assert_eq!(
			hit(&[a], Some(MarqueeId(1)), at, 6.0),
			Hit::Handle(MarqueeId(1), Handle::Rotate)
		);
	}

	#[test]
	fn a_locked_marquee_has_no_handles_but_is_hit() {
		let mut a = marquee(1, rect(100.0, 100.0, 100.0, 60.0, 0.0));
		a.locked = true;
		assert_eq!(
			hit(&[a], Some(MarqueeId(1)), pt(100.0, 70.0), 6.0),
			Hit::Body(MarqueeId(1))
		);
	}

	#[test]
	fn the_nearest_handle_wins_on_a_tiny_rectangle() {
		let a = marquee(1, rect(100.0, 100.0, 8.0, 8.0, 0.0));
		// Within slop of several handles: the closest is the south east one.
		assert_eq!(
			hit(&[a], Some(MarqueeId(1)), pt(105.0, 105.0), 12.0),
			Hit::Handle(MarqueeId(1), Handle::SE)
		);
	}

	// --- Drag ---

	fn begin(hit_at: Hit, at: Point, all: &[Marquee], selected: &[MarqueeId]) -> Drag {
		Drag::begin(hit_at, at, all, selected).expect("a drag begins")
	}

	#[test]
	fn nothing_to_drag_on_empty_ticks_and_locked_marquees() {
		let mut a = marquee(1, rect(100.0, 100.0, 50.0, 50.0, 0.0));
		assert!(Drag::begin(Hit::Nothing, pt(0.0, 0.0), &[a.clone()], &[]).is_none());
		assert!(Drag::begin(Hit::Tick(MarqueeId(1)), pt(0.0, 0.0), &[a.clone()], &[]).is_none());
		a.locked = true;
		assert!(Drag::begin(Hit::Body(MarqueeId(1)), pt(0.0, 0.0), &[a.clone()], &[]).is_none());
		assert!(
			Drag::begin(
				Hit::Handle(MarqueeId(1), Handle::E),
				pt(0.0, 0.0),
				&[a],
				&[]
			)
			.is_none()
		);
	}

	#[test]
	fn a_body_drag_moves_every_selected_unlocked_marquee() {
		let a = marquee(1, rect(100.0, 100.0, 50.0, 50.0, 0.0));
		let mut b = marquee(2, rect(300.0, 100.0, 50.0, 50.0, 30.0));
		let c = marquee(3, rect(500.0, 100.0, 50.0, 50.0, 0.0));
		let all = [a, b.clone(), c.clone()];
		let selected = [MarqueeId(1), MarqueeId(2)];
		let drag = begin(Hit::Body(MarqueeId(1)), pt(100.0, 100.0), &all, &selected);
		let out = drag.update(pt(110.0, 125.0), Modifiers::NONE, &ROOMY);
		assert_eq!(out.len(), 2);
		assert_eq!(out[0].1.centre, pt(110.0, 125.0));
		assert_eq!(out[1].1.centre, pt(310.0, 125.0));
		assert_eq!(out[1].1.angle, 30.0);
		assert_eq!(out[1].1.size, b.rect.size);
		// A locked one stays.
		b.locked = true;
		let all = [all[0].clone(), b, c];
		let drag = begin(Hit::Body(MarqueeId(1)), pt(100.0, 100.0), &all, &selected);
		assert_eq!(
			drag.update(pt(110.0, 125.0), Modifiers::NONE, &ROOMY).len(),
			1
		);
		// Pressing an unselected marquee drags just that one.
		let drag = begin(Hit::Body(MarqueeId(3)), pt(500.0, 100.0), &all, &selected);
		let out = drag.update(pt(510.0, 100.0), Modifiers::NONE, &ROOMY);
		assert_eq!(out.len(), 1);
		assert_eq!(out[0].0, MarqueeId(3));
	}

	#[test]
	fn a_group_stops_at_the_bounds_together() {
		let a = marquee(1, rect(100.0, 100.0, 50.0, 50.0, 0.0));
		let b = marquee(2, rect(300.0, 100.0, 50.0, 50.0, 0.0));
		let selected = [MarqueeId(1), MarqueeId(2)];
		let drag = begin(
			Hit::Body(MarqueeId(1)),
			pt(100.0, 100.0),
			&[a, b],
			&selected,
		);
		let out = drag.update(pt(5000.0, 100.0), Modifiers::NONE, &ROOMY);
		assert_eq!(out[1].1.centre, pt(975.0, 100.0));
		assert_eq!(
			out[0].1.centre,
			pt(775.0, 100.0),
			"the gap between them is kept"
		);
	}

	#[test]
	fn a_resize_works_in_the_rectangles_own_frame() {
		// Turned a quarter: the east side faces down, so dragging down grows the width.
		let a = marquee(1, rect(500.0, 500.0, 100.0, 40.0, 90.0));
		let handle_at = handle_position(&a.rect, Handle::E, 6.0);
		let drag = begin(Hit::Handle(MarqueeId(1), Handle::E), handle_at, &[a], &[]);
		let out = drag.update(pt(handle_at.x, handle_at.y + 30.0), Modifiers::NONE, &ROOMY);
		let r = out[0].1;
		assert!(
			near(r.size.width, 130.0) && near(r.size.height, 40.0),
			"{r:?}"
		);
		assert_eq!(r.angle, 90.0);
		// The west side stayed: it faces up, at y = 450.
		let west = handle_position(&r, Handle::W, 6.0);
		assert!(near_pt(west, pt(500.0, 450.0)), "{west:?}");
	}

	#[test]
	fn shift_keeps_proportions_and_alt_resizes_from_the_centre() {
		let a = marquee(1, rect(500.0, 500.0, 100.0, 50.0, 0.0));
		let at = handle_position(&a.rect, Handle::SE, 6.0);
		let drag = begin(Hit::Handle(MarqueeId(1), Handle::SE), at, &[a], &[]);
		let target = pt(at.x + 40.0, at.y + 5.0);
		let shifted = drag.update(target, Modifiers::SHIFT, &ROOMY)[0].1;
		assert!(
			near(shifted.size.width / shifted.size.height, 2.0),
			"{shifted:?}"
		);
		assert!(near(shifted.size.width, 140.0), "{shifted:?}");
		let alt = Modifiers {
			alt: true,
			..Modifiers::NONE
		};
		let from_centre = drag.update(target, alt, &ROOMY)[0].1;
		assert!(
			near_pt(from_centre.centre, pt(500.0, 500.0)),
			"{from_centre:?}"
		);
		assert!(near(from_centre.size.width, 180.0) && near(from_centre.size.height, 60.0));
	}

	#[test]
	fn a_resize_never_goes_under_the_least_size() {
		let a = marquee(1, rect(500.0, 500.0, 100.0, 50.0, 0.0));
		let at = handle_position(&a.rect, Handle::SE, 6.0);
		let drag = begin(Hit::Handle(MarqueeId(1), Handle::SE), at, &[a], &[]);
		let r = drag.update(pt(0.0, 0.0), Modifiers::NONE, &ROOMY)[0].1;
		assert_eq!(r.size, Size::new(10.0, 10.0));
		assert!(
			near_pt(r.corners()[0], pt(450.0, 475.0)),
			"the anchor stays"
		);
	}

	#[test]
	fn a_resize_stops_at_the_bounds_without_sliding() {
		let a = marquee(1, rect(900.0, 500.0, 100.0, 50.0, 0.0));
		let at = handle_position(&a.rect, Handle::E, 6.0);
		let drag = begin(Hit::Handle(MarqueeId(1), Handle::E), at, &[a], &[]);
		let r = drag.update(pt(5000.0, 500.0), Modifiers::NONE, &ROOMY)[0].1;
		assert!(near(r.bounds().x1, 1000.0), "{r:?}");
		assert!(near(r.bounds().x0, 850.0), "the other side stays: {r:?}");
	}

	#[test]
	fn rotating_turns_by_the_swept_angle_and_catches_right_angles() {
		let a = marquee(1, rect(500.0, 500.0, 100.0, 50.0, 0.0));
		let start = handle_position(&a.rect, Handle::Rotate, 6.0);
		let drag = begin(Hit::Handle(MarqueeId(1), Handle::Rotate), start, &[a], &[]);
		// Straight to the right of the centre is a quarter turn.
		let r = drag.update(pt(700.0, 500.0), Modifiers::NONE, &ROOMY)[0].1;
		assert!(near(r.angle, 90.0), "{r:?}");
		// 40° is free without Shift and 45° with it.
		let at = |deg: f64| {
			let rad = deg.to_radians();
			pt(500.0 + 200.0 * rad.sin(), 500.0 - 200.0 * rad.cos())
		};
		assert!(near(
			drag.update(at(40.0), Modifiers::NONE, &ROOMY)[0].1.angle,
			40.0
		));
		assert!(near(
			drag.update(at(40.0), Modifiers::SHIFT, &ROOMY)[0].1.angle,
			45.0
		));
		// Within 2° of a right angle always catches.
		assert!(near(
			drag.update(at(91.5), Modifiers::NONE, &ROOMY)[0].1.angle,
			90.0
		));
		assert!(near(
			drag.update(at(-1.0), Modifiers::NONE, &ROOMY)[0].1.angle,
			0.0
		));
		// Not rotatable: nothing changes.
		let fixed = MarqueeRules {
			rotatable: false,
			..ROOMY
		};
		assert_eq!(
			drag.update(at(40.0), Modifiers::NONE, &fixed)[0].1.angle,
			0.0
		);
	}

	#[test]
	fn creating_draws_corner_to_corner_square_or_from_the_centre() {
		let drag = Drag::create(pt(100.0, 100.0));
		let r = drag.update(pt(60.0, 160.0), Modifiers::NONE, &ROOMY);
		assert_eq!(r[0].0, Drag::NEW);
		assert_eq!(r[0].1.bounds(), Rect::new(60.0, 100.0, 100.0, 160.0));
		let square = drag.update(pt(190.0, 130.0), Modifiers::SHIFT, &ROOMY)[0].1;
		assert_eq!(square.size, Size::new(90.0, 90.0));
		let alt = Modifiers {
			alt: true,
			..Modifiers::NONE
		};
		let centred = drag.update(pt(130.0, 120.0), alt, &ROOMY)[0].1;
		assert_eq!(centred.centre, pt(100.0, 100.0));
		assert_eq!(centred.size, Size::new(60.0, 40.0));
		// A click without a drag grows to the least size.
		let tiny = drag.update(pt(100.0, 100.0), Modifiers::NONE, &ROOMY)[0].1;
		assert_eq!(tiny.size, Size::new(10.0, 10.0));
		// Outside the bounds it is cut at them.
		let edge =
			Drag::create(pt(990.0, 990.0)).update(pt(1500.0, 1500.0), Modifiers::NONE, &ROOMY)[0].1;
		assert!(near(edge.bounds().x1, 1000.0) && near(edge.bounds().y1, 1000.0));
	}

	#[test]
	fn commit_snaps_and_update_does_not() {
		let rules = MarqueeRules {
			snap: Some(Size::new(10.0, 10.0)),
			..ROOMY
		};
		let a = marquee(1, rect(100.0, 100.0, 50.0, 50.0, 0.0));
		let drag = begin(Hit::Body(MarqueeId(1)), pt(100.0, 100.0), &[a], &[]);
		let at = pt(103.0, 107.0);
		assert_eq!(
			drag.update(at, Modifiers::NONE, &rules)[0].1.centre,
			pt(103.0, 107.0)
		);
		let kept = drag.commit(at, Modifiers::NONE, &rules)[0].1;
		// The edges land on the grid: 78..128 rounds to 80..130 and 82..132 to 80..130.
		assert_eq!(kept.bounds(), Rect::new(80.0, 80.0, 130.0, 130.0));
	}

	// --- nudge, constrain, direction ---

	#[test]
	fn a_nudge_moves_or_resizes_the_bottom_right_corner() {
		let r = rect(100.0, 100.0, 40.0, 20.0, 0.0);
		let moved = nudge(r, 5.0, -3.0, Nudge::Move, &ROOMY);
		assert_eq!(moved.centre, pt(105.0, 97.0));
		let grown = nudge(r, 5.0, 3.0, Nudge::Resize, &ROOMY);
		assert!(
			near(grown.size.width, 45.0) && near(grown.size.height, 23.0),
			"{grown:?}"
		);
		assert!(near_pt(grown.corners()[0], r.corners()[0]));
		// Turned: the corner moves in content space, so a move along x is a mix of both sides.
		let turned = rect(500.0, 500.0, 40.0, 20.0, 90.0);
		let before = turned.corners()[2];
		let after = nudge(turned, 4.0, 0.0, Nudge::Resize, &ROOMY).corners()[2];
		assert!(
			near_pt(after, pt(before.x + 4.0, before.y)),
			"{before:?} {after:?}"
		);
		// And it stops at the least size.
		let small = nudge(r, -100.0, -100.0, Nudge::Resize, &ROOMY);
		assert_eq!(small.size, Size::new(10.0, 10.0));
	}

	#[test]
	fn constrain_moves_before_it_shrinks_and_grows_about_the_centre() {
		let outside = rect(990.0, 20.0, 100.0, 40.0, 0.0);
		let c = constrain(outside, &ROOMY);
		assert_eq!(c.size, outside.size);
		assert!(near(c.bounds().x1, 1000.0) && near(c.bounds().y0, 0.0));
		// Too big for the bounds: shrinks in proportion about its centre, then fits.
		let huge = rect(500.0, 500.0, 4000.0, 2000.0, 0.0);
		let c = constrain(huge, &ROOMY);
		assert!(
			near(c.size.width, 1000.0) && near(c.size.height, 500.0),
			"{c:?}"
		);
		// Under the least size: grows about its centre.
		let tiny = rect(500.0, 500.0, 2.0, 4.0, 0.0);
		let c = constrain(tiny, &ROOMY);
		assert_eq!(
			(c.centre, c.size),
			(pt(500.0, 500.0), Size::new(10.0, 10.0))
		);
		// A turned rectangle keeps all four corners inside.
		let turned = constrain(rect(5.0, 5.0, 300.0, 100.0, 33.0), &ROOMY);
		assert!(inside(&turned, &ROOMY));
	}

	#[test]
	fn handle_direction_turns_with_the_rectangle() {
		assert_eq!(handle_direction(Handle::N, 0.0), 0.0);
		assert_eq!(handle_direction(Handle::E, 0.0), 90.0);
		assert_eq!(handle_direction(Handle::E, 90.0), 180.0);
		assert_eq!(handle_direction(Handle::NW, 90.0), 45.0);
		assert_eq!(handle_direction(Handle::Rotate, 30.0), 30.0);
		assert_eq!(handle_direction(Handle::W, -90.0), 180.0);
	}

	#[test]
	fn snap_angle_catches_and_rounds() {
		assert_eq!(snap_angle(1.9, false, 15.0), 0.0);
		assert_eq!(snap_angle(2.5, false, 15.0), 2.5);
		assert_eq!(snap_angle(-1.0, false, 15.0), 0.0);
		assert_eq!(snap_angle(358.5, false, 15.0), 0.0);
		assert_eq!(snap_angle(181.9, false, 15.0), 180.0);
		assert_eq!(snap_angle(52.0, true, 15.0), 45.0);
		assert_eq!(snap_angle(52.0, true, 0.0), 52.0);
		assert_eq!(snap_angle(352.0, true, 15.0), 345.0);
		assert_eq!(snap_angle(353.0, true, 15.0), 0.0);
	}

	// --- Properties: a small generator with a fixed seed, no new dependency ---

	/// xorshift64*: the same numbers on every run and platform.
	struct Rng(u64);

	impl Rng {
		fn next(&mut self) -> u64 {
			self.0 ^= self.0 >> 12;
			self.0 ^= self.0 << 25;
			self.0 ^= self.0 >> 27;
			self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
		}

		/// A number in `lo..hi`.
		fn range(&mut self, lo: f64, hi: f64) -> f64 {
			lo + (self.next() >> 11) as f64 / (1u64 << 53) as f64 * (hi - lo)
		}

		fn rect(&mut self) -> MarqueeRect {
			rect(
				self.range(-200.0, 1200.0),
				self.range(-200.0, 1200.0),
				self.range(1.0, 600.0),
				self.range(1.0, 600.0),
				self.range(0.0, 360.0),
			)
		}

		fn handle(&mut self) -> Handle {
			Handle::RESIZE[(self.next() % 8) as usize]
		}
	}

	const CASES: usize = 2000;

	#[test]
	fn a_constrained_rectangle_never_leaves_the_bounds() {
		let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
		for _ in 0..CASES {
			let c = constrain(rng.rect(), &ROOMY);
			assert!(inside(&c, &ROOMY), "{c:?}");
			assert!(c.size.width >= 10.0 - EPS || c.bounds().width() >= 999.0);
		}
	}

	#[test]
	fn every_drag_stays_inside_the_bounds() {
		let mut rng = Rng(7);
		for _ in 0..CASES {
			let start = constrain(rng.rect(), &ROOMY);
			let m = marquee(1, start);
			let at = pt(rng.range(-500.0, 1500.0), rng.range(-500.0, 1500.0));
			let mods = Modifiers {
				shift: rng.next().is_multiple_of(2),
				alt: rng.next().is_multiple_of(2),
				..Modifiers::NONE
			};
			let handle = rng.handle();
			let from = handle_position(&start, handle, 6.0);
			for hit in [Hit::Body(MarqueeId(1)), Hit::Handle(MarqueeId(1), handle)] {
				let drag = Drag::begin(hit, from, std::slice::from_ref(&m), &[]).unwrap();
				for (_, r) in drag.update(at, mods, &ROOMY) {
					assert!(inside(&r, &ROOMY), "{hit:?} {r:?} from {start:?} to {at:?}");
				}
			}
		}
	}

	#[test]
	fn resize_then_the_inverse_resize_is_the_identity_within_a_snap_step() {
		let mut rng = Rng(42);
		let rules = MarqueeRules {
			snap: Some(Size::new(1.0, 1.0)),
			..ROOMY
		};
		for _ in 0..CASES {
			let mut start = rect(
				rng.range(300.0, 700.0),
				rng.range(300.0, 700.0),
				rng.range(60.0, 200.0),
				rng.range(60.0, 200.0),
				rng.range(0.0, 360.0),
			);
			start.angle = (start.angle / 15.0).round() * 15.0 % 360.0;
			let handle = rng.handle();
			let home = handle_position(&start, handle, 6.0);
			let (dx, dy) = (rng.range(-40.0, 40.0), rng.range(-40.0, 40.0));
			let away = pt(home.x + dx, home.y + dy);
			let m = marquee(1, start);
			let out = Drag::begin(Hit::Handle(MarqueeId(1), handle), home, &[m], &[])
				.unwrap()
				.update(away, Modifiers::NONE, &ROOMY)[0]
				.1;
			// Dragging the same handle back to where it started undoes it, from the new rectangle.
			let grabbed = handle_position(&out, handle, 6.0);
			let m = marquee(1, out);
			let back = Drag::begin(Hit::Handle(MarqueeId(1), handle), grabbed, &[m], &[])
				.unwrap()
				.commit(home, Modifiers::NONE, &rules)[0]
				.1;
			let step = 1.0 + 1e-6;
			assert!(
				(back.size.width - start.size.width).abs() <= step
					&& (back.size.height - start.size.height).abs() <= step
					&& back.centre.distance(start.centre) <= step * 2.0,
				"{handle:?}\n start {start:?}\n out {out:?}\n back {back:?}"
			);
			assert!(near(back.angle, start.angle));
		}
	}

	#[test]
	fn moving_a_turned_rectangle_keeps_its_size_and_angle() {
		let mut rng = Rng(99);
		for _ in 0..CASES {
			let start = rect(
				rng.range(300.0, 700.0),
				rng.range(300.0, 700.0),
				rng.range(20.0, 150.0),
				rng.range(20.0, 150.0),
				rng.range(0.0, 360.0),
			);
			let m = marquee(1, start);
			let at = pt(rng.range(-2000.0, 3000.0), rng.range(-2000.0, 3000.0));
			let drag = Drag::begin(Hit::Body(MarqueeId(1)), pt(500.0, 500.0), &[m], &[]).unwrap();
			let moved = drag.update(at, Modifiers::NONE, &ROOMY)[0].1;
			assert_eq!(moved.size, start.size);
			assert_eq!(moved.angle, start.angle);
			assert!(inside(&moved, &ROOMY));
		}
	}

	#[test]
	fn rotation_snapping_lands_on_the_angles_promised() {
		let mut rng = Rng(5);
		for _ in 0..CASES {
			let angle = rng.range(-720.0, 720.0);
			let free = snap_angle(angle, false, 15.0);
			assert!((0.0..360.0).contains(&free));
			let nearest = (free / 90.0).round() * 90.0;
			// Free rotation only ever lands on a right angle by being caught.
			if (free - nearest).abs() < 1e-9 {
				let raw = angle.rem_euclid(360.0);
				let d = (raw - nearest).abs().min(360.0 - (raw - nearest).abs());
				assert!(d <= CATCH + 1e-9, "{angle} became {free}");
			} else {
				assert!(near(free, angle.rem_euclid(360.0)));
			}
			let shifted = snap_angle(angle, true, 15.0);
			let steps = shifted / 15.0;
			assert!(near(steps, steps.round()), "{angle} -> {shifted}");
		}
	}

	#[test]
	fn the_hit_order_is_handle_then_tick_then_the_topmost_body() {
		let mut rng = Rng(1234);
		let slop = 8.0;
		for _ in 0..CASES {
			let count = 1 + (rng.next() % 5) as usize;
			let all: Vec<Marquee> = (0..count)
				.map(|i| {
					let mut m = marquee(
						i as u64 + 1,
						rect(
							rng.range(100.0, 400.0),
							rng.range(100.0, 400.0),
							rng.range(30.0, 200.0),
							rng.range(30.0, 200.0),
							rng.range(0.0, 360.0),
						),
					);
					if rng.next().is_multiple_of(2) {
						m.checked = Some(rng.next().is_multiple_of(2));
					}
					m.locked = rng.next().is_multiple_of(5);
					m
				})
				.collect();
			let active =
				(rng.next().is_multiple_of(2)).then(|| all[(rng.next() as usize) % count].id);
			let p = pt(rng.range(0.0, 600.0), rng.range(0.0, 600.0));
			let got = hit(&all, active, p, slop);
			// The same answer from a straightforward reading of the rule.
			let near_handle = active
				.and_then(|id| all.iter().find(|m| m.id == id))
				.filter(|m| !m.locked)
				.is_some_and(|m| {
					Handle::RESIZE
						.into_iter()
						.chain([Handle::Rotate])
						.any(|h| handle_position(&m.rect, h, slop).distance(p) <= slop)
				});
			if near_handle {
				assert!(
					matches!(got, Hit::Handle(id, _) if Some(id) == active),
					"{got:?}"
				);
				continue;
			}
			assert!(!matches!(got, Hit::Handle(..)));
			let mut ordered: Vec<&Marquee> = all.iter().collect();
			ordered.reverse();
			if let Some(id) = active {
				let pos = ordered.iter().position(|m| m.id == id).unwrap();
				let a = ordered.remove(pos);
				ordered.insert(0, a);
			}
			let tick = ordered.iter().find(|m| {
				m.checked.is_some() && {
					let c = tick_position(&m.rect, slop);
					(p.x - c.x).abs() <= slop && (p.y - c.y).abs() <= slop
				}
			});
			let expected = match tick {
				Some(m) => Hit::Tick(m.id),
				None => ordered
					.iter()
					.find(|m| m.rect.contains(p))
					.map_or(Hit::Nothing, |m| Hit::Body(m.id)),
			};
			assert_eq!(got, expected);
		}
	}

	// --- Budget ---

	#[test]
	fn hit_over_fifty_marquees_is_under_twenty_microseconds() {
		let mut rng = Rng(77);
		let all: Vec<Marquee> = (0..50).map(|i| marquee(i + 1, rng.rect())).collect();
		let active = Some(MarqueeId(25));
		let points: Vec<Point> = (0..1000)
			.map(|_| pt(rng.range(-200.0, 1200.0), rng.range(-200.0, 1200.0)))
			.collect();
		let mut sink = 0usize;
		let start = Instant::now();
		for p in &points {
			if hit(&all, active, *p, 8.0) != Hit::Nothing {
				sink += 1;
			}
		}
		let each = start.elapsed().as_secs_f64() * 1e6 / points.len() as f64;
		println!("hit over 50 marquees: {each:.2} us each ({sink} of 1000 hit)");
		// A debug build only has to run: the budget is a release figure (`make marquee-budget`).
		if !cfg!(debug_assertions) {
			assert!(each < 20.0, "{each:.2} us");
		}
	}
}
