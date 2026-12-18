// The image viewer's painting: surround, picture, overlays, dim, marquees and scroll indicators.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The image viewer's painting.
//!
//! In order: the surround, the content rectangle on its glass with a hairline, the picture (clipped
//! to its ready rows, with the scan line), the overlays, the dim with the content drawn again
//! under each marquee, the marquees with their handles and chips, and the scroll indicators.
//! Everything is a theme role; the only values defined here are relative ones (a line's width, a
//! handle's size).

use lintel_core::anim::AnimCx;
use lintel_core::geometry::{BezPath, Point, Rect, Size};
use lintel_core::widget::PaintCx;
use lintel_scene::Shape;
use lintel_scene::image::ImageFilter;
use lintel_tokens::{Rgba, Scheme};

use super::transform::Transform;
use super::{ImageView, RegionOverlay};
use crate::marquee::{
	self, ChipPlacement, ChipStyle, Drag, Handle, Marquee, MarqueeId, MarqueeRect, Quarter,
	handle_position,
};

/// A handle's visible side, in logical pixels.
pub(super) const HANDLE: f64 = 10.0;

/// The handle's hit radius, in logical pixels (a 24 px hit area around a 10 px handle).
pub(super) const SLOP: f64 = 12.0;

/// The length of a dash and of a gap in an inactive outline.
const DASH: f64 = 6.0;
const GAP: f64 = 4.0;

/// The height of the chip, and the room it keeps either side of its contents.
const CHIP_HEIGHT: f64 = 20.0;
const CHIP_PAD: f64 = 6.0;
const TICK_SIDE: f64 = 12.0;
const ARROW_SIDE: f64 = 10.0;

/// The scroll indicator's thickness, its distance from the edge, and its least length.
const THUMB_WIDTH: f64 = 4.0;
const THUMB_INSET: f64 = 4.0;
const THUMB_MIN: f64 = 24.0;

/// Where the content is in the window: the widget's box and the transform inside it.
#[derive(Copy, Clone, Debug)]
pub(super) struct Layout {
	pub rect: Rect,
	pub transform: Transform,
	pub content: Size,
}

impl Layout {
	/// A content point in window coordinates.
	pub fn to_window(self, p: Point) -> Point {
		let s = self.transform.to_screen(p);
		Point::new(self.rect.x0 + s.x, self.rect.y0 + s.y)
	}

	/// A window point in content units.
	pub fn content_at(self, p: Point) -> Point {
		self.transform
			.to_content(Point::new(p.x - self.rect.x0, p.y - self.rect.y0))
	}

	/// A content rectangle in window coordinates.
	pub fn rect_to_window(&self, rect: Rect) -> Rect {
		let (a, b) = (
			self.to_window(Point::new(rect.x0, rect.y0)),
			self.to_window(Point::new(rect.x1, rect.y1)),
		);
		Rect::new(a.x, a.y, b.x, b.y)
	}

	/// The whole content in window coordinates.
	pub fn content_window(&self) -> Rect {
		self.rect_to_window(Rect::new(0.0, 0.0, self.content.width, self.content.height))
	}

	/// The handle's hit radius in content units.
	pub fn slop(&self) -> f64 {
		SLOP / self.transform.scale()
	}
}

/// The colours the viewer paints with, read once so painting can borrow the context mutably.
#[derive(Copy, Clone)]
struct Colours {
	surround: Rgba,
	glass: Rgba,
	hairline: Rgba,
	light: Rgba,
	dark: Rgba,
	accent: Rgba,
	raised: Rgba,
	text: Rgba,
	on_accent: Rgba,
	thumb: Rgba,
	radius: f64,
}

impl Colours {
	fn of(cx: &PaintCx<'_>) -> Colours {
		let theme = cx.theme();
		Colours {
			surround: match theme.scheme {
				Scheme::Dark => theme.surface.app,
				_ => theme.surface.panel,
			},
			glass: theme.surface.glass,
			hairline: theme.border.default,
			light: theme.text.bright,
			dark: theme.surface.deep,
			accent: cx.accent(),
			raised: theme.surface.raised,
			text: theme.text.primary,
			on_accent: theme.text.inverse,
			thumb: theme.border.strong,
			radius: f64::from(theme.radius.sm),
		}
	}
}

/// A marquee as it is drawn now: its place may be a drag's proposal.
pub(super) struct Shown<'a> {
	pub marquee: &'a Marquee,
	pub rect: MarqueeRect,
}

/// The marquees with any drag proposal applied.
pub(super) fn shown<'a, Msg>(
	view: &'a ImageView<Msg>,
	proposal: &[(MarqueeId, MarqueeRect)],
) -> Vec<Shown<'a>> {
	view.marquees
		.iter()
		.map(|marquee| Shown {
			marquee,
			rect: proposal
				.iter()
				.find(|(id, _)| *id == marquee.id)
				.map_or(marquee.rect, |(_, rect)| *rect),
		})
		.collect()
}

/// The outline of a rectangle in window coordinates: a rectangle when it is unturned or turned a
/// quarter, else a path through its corners.
pub(super) fn outline(layout: &Layout, rect: &MarqueeRect) -> Shape {
	let turned = rect.angle.rem_euclid(90.0);
	if turned < 1e-6 || 90.0 - turned < 1e-6 {
		// On whole pixels, so every backend cuts the same edge instead of anti-aliasing it
		// differently.
		let r = layout.rect_to_window(rect.bounds());
		return Shape::Rect(Rect::new(
			r.x0.round(),
			r.y0.round(),
			r.x1.round(),
			r.y1.round(),
		));
	}
	Shape::Path(polygon(&window_corners(layout, rect), Point::ZERO))
}

fn window_corners(layout: &Layout, rect: &MarqueeRect) -> [Point; 4] {
	rect.corners().map(|corner| layout.to_window(corner))
}

/// Strokes the outline as dashes: whole-pixel rectangles when it is unturned (or turned a quarter),
/// so every backend draws the same dashes, and a dashed path otherwise.
fn stroke_dashed(cx: &mut PaintCx<'_>, corners: &[Point; 4], offset: Point, colour: Rgba) {
	let aligned = (0..4).all(|index| {
		let (a, b) = (corners[index], corners[(index + 1) % 4]);
		(a.x - b.x).abs() < 1e-6 || (a.y - b.y).abs() < 1e-6
	}) && corners
		.iter()
		.all(|c| (c.x.fract() - 0.5).abs() < 1e-6 && (c.y.fract() - 0.5).abs() < 1e-6);
	if !aligned {
		cx.stroke(dashed(corners, offset), 1.0, colour);
		return;
	}
	let mut drawing = true;
	let mut left = DASH;
	for index in 0..4 {
		let (a, b) = (corners[index], corners[(index + 1) % 4]);
		let (a, b) = (
			Point::new(a.x + offset.x, a.y + offset.y),
			Point::new(b.x + offset.x, b.y + offset.y),
		);
		let length = a.distance(b);
		if length <= f64::EPSILON {
			continue;
		}
		let (dx, dy) = ((b.x - a.x) / length, (b.y - a.y) / length);
		let mut at = 0.0;
		while at < length {
			let step = left.min(length - at);
			if drawing {
				let (p, q) = (
					Point::new(a.x + dx * at, a.y + dy * at),
					Point::new(a.x + dx * (at + step), a.y + dy * (at + step)),
				);
				cx.fill(
					Rect::new(
						p.x.min(q.x) - 0.5,
						p.y.min(q.y) - 0.5,
						p.x.max(q.x) + 0.5,
						p.y.max(q.y) + 0.5,
					),
					colour,
				);
			}
			at += step;
			left -= step;
			if left <= 1e-9 {
				drawing = !drawing;
				left = if drawing { DASH } else { GAP };
			}
		}
	}
}

/// The corners of a dashed outline. When the rectangle is unturned (or turned a quarter) they are
/// moved to pixel centres, so a one-pixel dash covers whole pixels and its ends fall on pixel
/// boundaries: every rasteriser then draws the same dashes.
fn dash_corners(layout: &Layout, rect: &MarqueeRect) -> [Point; 4] {
	let corners = window_corners(layout, rect);
	let turned = rect.angle.rem_euclid(90.0);
	if turned < 1e-6 || 90.0 - turned < 1e-6 {
		return corners.map(|corner| Point::new(corner.x.round() + 0.5, corner.y.round() + 0.5));
	}
	corners
}

fn polygon(corners: &[Point; 4], offset: Point) -> BezPath {
	let mut path = BezPath::new();
	for (index, corner) in corners.iter().enumerate() {
		let at = Point::new(corner.x + offset.x, corner.y + offset.y);
		if index == 0 {
			path.move_to(at);
		} else {
			path.line_to(at);
		}
	}
	path.close_path();
	path
}

/// The outline as dashes, all in one path: the scene has no dash.
fn dashed(corners: &[Point; 4], offset: Point) -> BezPath {
	let mut path = BezPath::new();
	let mut drawing = true;
	let mut left = DASH;
	for index in 0..4 {
		let (a, b) = (corners[index], corners[(index + 1) % 4]);
		let (a, b) = (
			Point::new(a.x + offset.x, a.y + offset.y),
			Point::new(b.x + offset.x, b.y + offset.y),
		);
		let length = a.distance(b);
		if length <= f64::EPSILON {
			continue;
		}
		let (dx, dy) = ((b.x - a.x) / length, (b.y - a.y) / length);
		let mut at = 0.0;
		if drawing {
			path.move_to(a);
		}
		while at < length {
			let step = left.min(length - at);
			at += step;
			left -= step;
			let to = Point::new(a.x + dx * at, a.y + dy * at);
			if drawing {
				path.line_to(to);
			}
			if left <= 1e-9 {
				drawing = !drawing;
				left = if drawing { DASH } else { GAP };
				if drawing {
					path.move_to(to);
				}
			}
		}
	}
	path
}

/// The tick box's centre in window coordinates. It sits at the top start corner in the reading
/// direction: where [`tick_position`] puts it, or mirrored about the rectangle's vertical axis in
/// a right-to-left locale.
pub(super) fn tick_centre(layout: &Layout, rect: &MarqueeRect, rtl: bool, outside: bool) -> Point {
	layout.to_window(tick_content(rect, layout.slop(), rtl, outside))
}

/// Whether the chip of `rect` is drawn outside it under `placement`: the marquee is smaller on
/// screen than [`marquee::SMALL_WIDTH`] by [`marquee::SMALL_HEIGHT`] logical pixels (`slop` is
/// [`SLOP`] logical pixels in content units).
pub(super) fn chip_outside(rect: &MarqueeRect, slop: f64, placement: ChipPlacement) -> bool {
	if placement != ChipPlacement::OutsideWhenSmall {
		return false;
	}
	let per_pixel = slop / SLOP;
	rect.size.width / per_pixel < marquee::SMALL_WIDTH
		|| rect.size.height / per_pixel < marquee::SMALL_HEIGHT
}

/// How far above the top edge, in logical pixels, an outside chip's centre sits.
const OUTSIDE_RISE: f64 = CHIP_HEIGHT / 2.0 + 3.0;

/// As [`tick_centre`], in content units: what a click on the tick is tested against.
pub(super) fn tick_content(rect: &MarqueeRect, slop: f64, rtl: bool, outside: bool) -> Point {
	// How far below the top edge the tick's centre is: in, or above it when the chip is outside.
	let drop = if outside {
		-OUTSIDE_RISE * slop / SLOP
	} else {
		marquee::TICK_INSET * slop
	};
	if !rtl {
		return rect.content_at(
			-rect.size.width / 2.0 + marquee::TICK_INSET * slop,
			-rect.size.height / 2.0 + drop,
		);
	}
	let [top_left, top_right, _, bottom_left] = rect.corners();
	let (width, height) = (
		rect.size.width.max(f64::EPSILON),
		rect.size.height.max(f64::EPSILON),
	);
	let across = (
		(top_right.x - top_left.x) / width,
		(top_right.y - top_left.y) / width,
	);
	let down = (
		(bottom_left.x - top_left.x) / height,
		(bottom_left.y - top_left.y) / height,
	);
	let inset = marquee::TICK_INSET * slop;
	Point::new(
		top_right.x - across.0 * inset + down.0 * drop,
		top_right.y - across.1 * inset + down.1 * drop,
	)
}

pub(super) fn paint<Msg>(
	view: &ImageView<Msg>,
	cx: &mut PaintCx<'_>,
	proposal: &[(MarqueeId, MarqueeRect)],
) {
	let rect = cx.rect();
	if rect.is_zero_area() {
		return;
	}
	let colours = Colours::of(cx);
	let layout = view.layout(rect);
	let content = layout.content_window();
	cx.push_clip(rect);
	cx.fill(rect, colours.surround);
	paint_base(view, cx, &layout, &colours, proposal);
	if view.picture.is_none() && view.overlays.is_empty() {
		paint_empty(view, cx, content);
	}

	let marquees = shown(view, proposal);
	let marked = view.show_marquees && !marquees.is_empty();
	if marked && let Some(opacity) = view.dim_outside.filter(|opacity| *opacity > 0.0) {
		let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
		cx.fill(
			content,
			Rgba {
				r: 0,
				g: 0,
				b: 0,
				a: alpha,
			},
		);
		let drawn = proposal
			.iter()
			.find(|(id, _)| *id == Drag::NEW)
			.map(|(_, rect)| rect);
		let rects = marquees.iter().map(|shown| &shown.rect).chain(drawn);
		for each in rects {
			let shape = outline(&layout, each);
			let bounds = shape.bounding_box();
			if bounds.intersect(rect).is_zero_area() {
				continue;
			}
			cx.push_clip(shape);
			cx.fill(rect, colours.surround);
			paint_base(view, cx, &layout, &colours, proposal);
			cx.pop_clip();
		}
	}
	cx.stroke(
		Rect::new(
			content.x0 - 0.5,
			content.y0 - 0.5,
			content.x1 + 0.5,
			content.y1 + 0.5,
		),
		1.0,
		colours.hairline,
	);

	if marked {
		paint_marquees(view, cx, &layout, &colours, &marquees);
	}
	if let Some((_, drawn)) = proposal.iter().find(|(id, _)| *id == Drag::NEW) {
		let corners = dash_corners(&layout, drawn);
		stroke_dashed(cx, &corners, Point::new(1.0, 1.0), colours.dark);
		stroke_dashed(cx, &corners, Point::ZERO, colours.accent);
	}
	paint_indicators(cx, &layout, &colours);
	cx.pop_clip();
}

/// The glass, the picture with its scan line, and the overlays: what the dim draws again under
/// each marquee.
fn paint_base<Msg>(
	view: &ImageView<Msg>,
	cx: &mut PaintCx<'_>,
	layout: &Layout,
	colours: &Colours,
	proposal: &[(MarqueeId, MarqueeRect)],
) {
	cx.fill(layout.content_window(), colours.glass);
	let filter = if layout.transform.zoom() > view.nearest_above {
		ImageFilter::Nearest
	} else {
		ImageFilter::Smooth
	};
	if let Some((image, place)) = &view.picture {
		let dest = layout.rect_to_window(*place);
		let ready = view
			.rows_ready
			.map_or(1.0, |rows| f64::from(rows) / f64::from(image.height.max(1)))
			.clamp(0.0, 1.0);
		if ready >= 1.0 {
			cx.image_with(image, dest, filter);
		} else if ready > 0.0 {
			cx.push_clip(Rect::new(
				dest.x0,
				dest.y0,
				dest.x1,
				dest.y0 + dest.height() * ready,
			));
			cx.image_with(image, dest, filter);
			cx.pop_clip();
		}
		if view.scan_line && view.rows_ready.is_some() {
			let y = dest.y0 + dest.height() * ready;
			cx.fill(
				Rect::new(dest.x0, y - 1.0, dest.x1, y + 1.0),
				colours.accent,
			);
		}
	}
	for overlay in &view.overlays {
		paint_overlay(view, cx, layout, overlay, filter, proposal);
	}
}

fn paint_overlay<Msg>(
	view: &ImageView<Msg>,
	cx: &mut PaintCx<'_>,
	layout: &Layout,
	overlay: &RegionOverlay,
	filter: ImageFilter,
	proposal: &[(MarqueeId, MarqueeRect)],
) {
	if overlay.opacity <= 0.0 {
		return;
	}
	let place = overlay.place;
	let upright = Rect::from_center_size(place.centre, place.size);
	let dest = layout.rect_to_window(upright);
	let clip = match overlay.clip {
		None => Shape::Rect(dest),
		Some(id) => {
			let Some(marquee) = view.marquees.iter().find(|marquee| marquee.id == id) else {
				return;
			};
			let rect = proposal
				.iter()
				.find(|(proposed, _)| *proposed == id)
				.map_or(marquee.rect, |(_, rect)| *rect);
			outline(layout, &rect)
		}
	};
	let faded = overlay.opacity < 1.0;
	if faded {
		cx.push_layer(overlay.opacity.max(0.0));
	}
	cx.push_clip(clip);
	cx.image_with(&overlay.image, dest, filter);
	cx.pop_clip();
	if faded {
		cx.pop_layer();
	}
}

fn paint_empty<Msg>(view: &ImageView<Msg>, cx: &mut PaintCx<'_>, content: Rect) {
	let Some(text) = &view.empty_text else {
		return;
	};
	let colour = cx.theme().text.muted;
	let style = cx.text_style("ui-base");
	let area = Rect::new(
		content.x0 + 16.0,
		content.y0,
		(content.x1 - 16.0).max(content.x0 + 16.0),
		content.y1,
	);
	cx.draw_text(
		&text.resolve(),
		&style,
		area,
		colour,
		lintel_core::widget::TextAlign::Center,
	);
}

fn paint_marquees<Msg>(
	view: &ImageView<Msg>,
	cx: &mut PaintCx<'_>,
	layout: &Layout,
	colours: &Colours,
	marquees: &[Shown<'_>],
) {
	let viewport = cx.rect();
	let rtl = cx.is_rtl();
	let on_screen = |shown: &Shown<'_>| {
		!outline(layout, &shown.rect)
			.bounding_box()
			.intersect(viewport.inflate(HANDLE * 3.0, HANDLE * 3.0))
			.is_zero_area()
	};
	// The active one is drawn last, so it is on top.
	let order: Vec<&Shown<'_>> = marquees
		.iter()
		.filter(|shown| Some(shown.marquee.id) != view.active)
		.chain(
			marquees
				.iter()
				.filter(|shown| Some(shown.marquee.id) == view.active),
		)
		.filter(|shown| on_screen(shown))
		.collect();
	let offset = Point::new(1.0, 1.0);
	for shown in &order {
		let corners = window_corners(layout, &shown.rect);
		let dashes = dash_corners(layout, &shown.rect);
		let active = Some(shown.marquee.id) == view.active;
		if active {
			cx.stroke(polygon(&corners, offset), 1.0, colours.dark);
			cx.stroke(polygon(&corners, Point::ZERO), 2.0, colours.accent);
		} else {
			let chosen = view.selected.contains(&shown.marquee.id);
			stroke_dashed(cx, &dashes, offset, colours.dark);
			let light = if chosen {
				colours.accent
			} else if view.muted_unticked && shown.marquee.checked == Some(false) {
				colours.light.with_opacity(0.5)
			} else {
				colours.light
			};
			stroke_dashed(cx, &dashes, Point::ZERO, light);
		}
	}
	for shown in &order {
		if Some(shown.marquee.id) == view.active && !shown.marquee.locked {
			paint_handles(view, cx, layout, colours, &shown.rect);
		}
	}
	let mut chips = Vec::new();
	for shown in &order {
		let drawn = paint_chip(
			cx,
			layout,
			colours,
			shown,
			rtl,
			(view.chip_style, view.chip_placement),
		);
		if let Some(chip) = drawn {
			chips.push((shown.marquee.id, chip));
		}
	}
	paint_chip_tooltip(view, cx, &chips);
	if let Some(state) = cx.state::<super::input::Interact>() {
		*state.chips.borrow_mut() = chips;
	}
}

/// The tooltip of the chip the pointer rests on, once the usual delay has passed.
fn paint_chip_tooltip<Msg>(
	view: &ImageView<Msg>,
	cx: &mut PaintCx<'_>,
	chips: &[(MarqueeId, Rect)],
) {
	let Some(tip) = &view.chip_tip else {
		return;
	};
	// The chip under the pointer, which this paint decides: a change restarts the delay.
	let Some(state) = cx.state::<super::input::Interact>() else {
		return;
	};
	let over = state.pointer().and_then(|pos| {
		chips
			.iter()
			.rev()
			.find(|(_, chip)| chip.contains(pos))
			.map(|(id, chip)| (*id, *chip))
	});
	let now = cx.frame_time();
	let held = state.chip_hover.get();
	let Some((id, chip)) = over else {
		state.chip_hover.set(None);
		return;
	};
	let since = match held {
		Some((held_id, since)) if held_id == id => since,
		_ => {
			state.chip_hover.set(Some((id, now)));
			now
		}
	};
	let Some(text) = view
		.marquees
		.iter()
		.find(|marquee| marquee.id == id)
		.and_then(|marquee| tip(marquee))
	else {
		return;
	};
	let waited = now.saturating_sub(since);
	if waited < std::time::Duration::from_millis(crate::tooltip::DELAY_MS) {
		cx.request_frame();
		return;
	}
	let bounds = cx.rect();
	crate::tooltip::paint_beside(cx, &crate::tooltip::TooltipContent::new(text), chip, bounds);
}

fn paint_handles<Msg>(
	view: &ImageView<Msg>,
	cx: &mut PaintCx<'_>,
	layout: &Layout,
	colours: &Colours,
	rect: &MarqueeRect,
) {
	let slop = layout.slop();
	let square = |at: Point| Rect::from_center_size(at, (HANDLE, HANDLE));
	if view.rules.rotatable {
		let top = layout.to_window(handle_position(rect, Handle::N, slop));
		let knob = layout.to_window(handle_position(rect, Handle::Rotate, slop));
		let mut stem = BezPath::new();
		stem.move_to(top);
		stem.line_to(knob);
		cx.stroke(stem, 1.0, colours.accent);
		let circle = square(knob);
		cx.fill(Shape::rounded(circle, HANDLE / 2.0), colours.light);
		cx.stroke(Shape::rounded(circle, HANDLE / 2.0), 1.0, colours.accent);
	}
	for handle in Handle::RESIZE {
		let at = layout.to_window(handle_position(rect, handle, slop));
		cx.fill(square(at), colours.light);
		cx.stroke(square(at), 1.0, colours.dark);
	}
}

fn paint_chip(
	cx: &mut PaintCx<'_>,
	layout: &Layout,
	colours: &Colours,
	shown: &Shown<'_>,
	rtl: bool,
	style_of: (ChipStyle, ChipPlacement),
) -> Option<Rect> {
	let outside = chip_outside(&shown.rect, layout.slop(), style_of.1);
	// A dark chip is dark with light text whatever the theme, so it reads on any picture.
	let (fill, edge, ink) = match style_of.0 {
		ChipStyle::Themed => (colours.raised, colours.hairline, colours.text),
		ChipStyle::Dark => (
			Rgba::rgb(0, 0, 0).with_opacity(0.78),
			Rgba::rgb(255, 255, 255).with_opacity(0.28),
			Rgba::rgb(255, 255, 255),
		),
	};
	let colours = &Colours {
		raised: fill,
		hairline: edge,
		text: ink,
		..*colours
	};
	let marquee = shown.marquee;
	let arrow = marquee.turn != Quarter::Up;
	if marquee.chip.is_none() && marquee.checked.is_none() && !arrow {
		return None;
	}
	let style = cx.text_style("ui-sm");
	let text = marquee.chip.as_ref().map(|chip| chip.resolve());
	let text_width = text
		.as_ref()
		.map_or(0.0, |text| cx.measure_text(text, &style, None).width.ceil());
	let anchor = tick_centre(layout, &shown.rect, rtl, outside);
	let sign = if rtl { -1.0 } else { 1.0 };
	let lead = anchor.x - sign * (CHIP_PAD + TICK_SIDE / 2.0);
	// `span(from, width)`: the window x range `width` wide, `from` into the chip in reading order.
	let span = |from: f64, width: f64| {
		let (a, b) = (lead + sign * from, lead + sign * (from + width));
		(a.min(b), a.max(b))
	};
	let mut at = CHIP_PAD;
	let tick_span = marquee.checked.map(|checked| {
		let found = span(at, TICK_SIDE);
		at += TICK_SIDE + 4.0;
		(found, checked)
	});
	let text_span = text.as_ref().map(|_| {
		let found = span(at, text_width);
		at += text_width + 4.0;
		found
	});
	let arrow_span = arrow.then(|| {
		let found = span(at, ARROW_SIDE);
		at += ARROW_SIDE + 4.0;
		found
	});
	let total = (at - 4.0) + CHIP_PAD;
	let (x0, x1) = span(0.0, total);
	let chip = Rect::new(
		x0,
		anchor.y - CHIP_HEIGHT / 2.0,
		x1,
		anchor.y + CHIP_HEIGHT / 2.0,
	);
	cx.fill(Shape::rounded(chip, colours.radius), colours.raised);
	cx.stroke(Shape::rounded(chip, colours.radius), 1.0, colours.hairline);
	if let Some(((x0, x1), checked)) = tick_span {
		let side = Rect::from_center_size(
			Point::new((x0 + x1) / 2.0, anchor.y),
			(TICK_SIDE, TICK_SIDE),
		);
		if checked {
			cx.fill(Shape::rounded(side, 2.0), colours.accent);
			let mut tick = BezPath::new();
			tick.move_to((side.x0 + 3.0, side.y0 + 6.5));
			tick.line_to((side.x0 + 5.2, side.y0 + 8.7));
			tick.line_to((side.x0 + 9.0, side.y0 + 3.8));
			cx.stroke(tick, 1.6, colours.on_accent);
		} else {
			cx.stroke(Shape::rounded(side, 2.0), 1.0, colours.text);
		}
	}
	if let (Some(text), Some((x0, x1))) = (&text, text_span) {
		cx.draw_text(
			text,
			&style,
			Rect::new(x0, chip.y0, x1, chip.y1),
			colours.text,
			lintel_core::widget::TextAlign::Start,
		);
	}
	if let Some((x0, x1)) = arrow_span {
		let centre = Point::new((x0 + x1) / 2.0, anchor.y);
		cx.fill(arrow_path(centre, marquee.turn), colours.text);
	}
	Some(chip)
}

/// A small arrow pointing the way `turn` says the output's top edge goes.
fn arrow_path(centre: Point, turn: Quarter) -> BezPath {
	let r = ARROW_SIDE / 2.0;
	// Pointing up in a frame centred on the origin; then turned by quarters.
	let points = [
		(0.0, -r),
		(r * 0.9, r * 0.7),
		(0.0, r * 0.25),
		(-r * 0.9, r * 0.7),
	];
	let (cos, sin) = match turn {
		Quarter::Up => (1.0, 0.0),
		Quarter::Right => (0.0, 1.0),
		Quarter::Down => (-1.0, 0.0),
		Quarter::Left => (0.0, -1.0),
	};
	let mut path = BezPath::new();
	for (index, (x, y)) in points.into_iter().enumerate() {
		let at = Point::new(centre.x + x * cos - y * sin, centre.y + x * sin + y * cos);
		if index == 0 {
			path.move_to(at);
		} else {
			path.line_to(at);
		}
	}
	path.close_path();
	path
}

/// Which way a scroll indicator runs.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum Axis {
	Horizontal,
	Vertical,
}

/// The scroll indicator's thumb for `axis`, or `None` when the content fits on that axis, at the end edge (the start edge on the vertical axis in a
/// right-to-left locale).
pub(super) fn thumb(layout: &Layout, axis: Axis, rtl: bool) -> Option<Rect> {
	let rect = layout.rect;
	let scale = layout.transform.scale();
	let (viewport, content, start) = match axis {
		Axis::Horizontal => (
			rect.width(),
			layout.content.width * scale,
			layout.transform.to_content(Point::ZERO).x * scale,
		),
		Axis::Vertical => (
			rect.height(),
			layout.content.height * scale,
			layout.transform.to_content(Point::ZERO).y * scale,
		),
	};
	if content <= viewport + 0.5 {
		return None;
	}
	let length = (viewport * viewport / content).clamp(THUMB_MIN.min(viewport), viewport);
	let range = content - viewport;
	let at = (start / range).clamp(0.0, 1.0) * (viewport - length);
	Some(match axis {
		Axis::Horizontal => {
			let y1 = rect.y1 - THUMB_INSET;
			Rect::new(rect.x0 + at, y1 - THUMB_WIDTH, rect.x0 + at + length, y1)
		}
		Axis::Vertical => {
			let (x0, x1) = if rtl {
				(rect.x0 + THUMB_INSET, rect.x0 + THUMB_INSET + THUMB_WIDTH)
			} else {
				(rect.x1 - THUMB_INSET - THUMB_WIDTH, rect.x1 - THUMB_INSET)
			};
			Rect::new(x0, rect.y0 + at, x1, rect.y0 + at + length)
		}
	})
}

/// The strip along the edge that takes a press as a scroll indicator's, when the content overflows
/// on `axis`.
pub(super) fn gutter(layout: &Layout, axis: Axis, rtl: bool) -> Option<Rect> {
	thumb(layout, axis, rtl)?;
	let rect = layout.rect;
	let width = THUMB_INSET * 2.0 + THUMB_WIDTH;
	Some(match axis {
		Axis::Horizontal => Rect::new(rect.x0, rect.y1 - width, rect.x1, rect.y1),
		Axis::Vertical if rtl => Rect::new(rect.x0, rect.y0, rect.x0 + width, rect.y1),
		Axis::Vertical => Rect::new(rect.x1 - width, rect.y0, rect.x1, rect.y1),
	})
}

fn paint_indicators(cx: &mut PaintCx<'_>, layout: &Layout, colours: &Colours) {
	let rtl = cx.is_rtl();
	for axis in [Axis::Horizontal, Axis::Vertical] {
		if let Some(found) = thumb(layout, axis, rtl) {
			cx.fill(Shape::rounded(found, THUMB_WIDTH / 2.0), colours.thumb);
		}
	}
}
