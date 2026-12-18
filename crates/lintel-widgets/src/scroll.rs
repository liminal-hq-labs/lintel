// The scroll view with keyboard scrolling.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The scroll view with keyboard scrolling.
//!
//! [`scroll_view`] puts one child in a viewport that scrolls it vertically. Core's own `scroll`
//! container answers the wheel, Page Up, Page Down, Home and End when something inside it has the
//! focus; this one is also a Tab stop of its own, so a person who has nothing focusable inside
//! (a page of text) can still reach it and scroll with the arrow keys. It also draws a scrollbar
//! thumb in a gutter beside the content, and tells assistive technology it is a scrollable region.
//!
//! - **Keys:** Up and Down scroll a line; Page Up and Page Down a page less a line; Home and End
//!   go to the ends. Keys a focused child does not use reach the view the same way.
//! - **Wheel:** scrolls, as in core's container.
//! - **Offset:** kept by the view, so it survives a rebuild.
//!
//! [`scroll_view_axis`] adds the other directions. A [`ScrollAxis::Horizontal`] view scrolls along
//! the reading direction and a [`ScrollAxis::Both`] view in both; `scroll_view` is the `Vertical`
//! case and draws exactly what it always did.
//!
//! - **Start:** the content starts at the start side, so a right to left view starts at the
//!   right edge; the sideways offset counts from there.
//! - **Wheel:** Shift with the wheel, and a sideways delta, scroll sideways (as in the image
//!   viewer, Shift adds the two deltas). A plain wheel on a view that only scrolls sideways
//!   is left for what is around it, and so is any turn the view cannot move.
//! - **Keys:** Left and Right scroll a line sideways, by what the screen shows (they are physical:
//!   Right shows what is to the right in either reading direction). In a sideways-only view Page
//!   Up, Page Down, Home and End move along the reading direction; in a two-way view they stay
//!   vertical and Shift makes them sideways.
//! - **Scrollbars:** one along the bottom edge for the sideways axis, drawn like the vertical
//!   one, and each shows only when its axis overflows. Where both show, each track stops short of
//!   the corner.
//! - **Focus:** a focused child is kept in view along both axes.

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::Rect;
use lintel_core::layout::{Align, Dim, Padding, Space};
use lintel_core::state::ScrollState;
pub use lintel_core::widget::ScrollAxis;
use lintel_core::widget::ScrollInfo;
use lintel_core::widget::{Access, AccessCx, EventCx, PaintCx, Widget};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::list::row_height;

/// The shortest thumb, in logical pixels.
const MIN_THUMB: f64 = 24.0;

/// How wide the strip along the end edge is that takes a press as a scrollbar's: the view's own
/// end padding (`Space::S4`, 16 px), so it never overlaps the content. The thumb sits 10 px in
/// from the edge, clear of the window's 6 px resize band, which would take a press on it.
const GUTTER: f64 = 16.0;

/// How far the thumb's outer edge is from the view's end edge.
const THUMB_INSET: f64 = 10.0;

/// Where the thumb is: its start and its length along a track `track` px long, for `content` px
/// of content scrolled by `offset` out of at most `max`. `None` when everything fits.
fn thumb_along(track: f64, content: f64, max: f64, offset: f64) -> Option<(f64, f64)> {
	if max <= 0.0 {
		return None;
	}
	let length = (track * track / content).clamp(MIN_THUMB.min(track), track);
	let at = offset.clamp(0.0, max) / max * (track - length);
	Some((at, length))
}

/// Where the vertical thumb is: its top and its length, for a view `track` px tall.
fn thumb(track: f64, info: ScrollInfo, offset: f64) -> Option<(f64, f64)> {
	thumb_along(
		track,
		f64::from(info.content),
		f64::from(info.max_offset()),
		offset,
	)
}

/// Where the sideways thumb is: how far from the start edge it begins and its length, for a view
/// `track` px wide.
fn thumb_x(track: f64, info: ScrollInfo, offset: f64) -> Option<(f64, f64)> {
	thumb_along(
		track,
		f64::from(info.content_width),
		f64::from(info.max_offset_x()),
		offset,
	)
}

/// What a view draws and hits: each bar's track, the other bar's corner taken off it.
struct Bars {
	/// The vertical track's length, when the view scrolls up and down and has room to.
	vertical: Option<f64>,
	/// The sideways track's length, when the view scrolls sideways and has room to.
	horizontal: Option<f64>,
}

impl Bars {
	fn of(axis: ScrollAxis, rect: lintel_core::geometry::Rect, info: ScrollInfo) -> Bars {
		let vertical = axis.has_vertical() && info.max_offset() > 0.0;
		let horizontal = axis.has_horizontal() && info.max_offset_x() > 0.0;
		Bars {
			vertical: vertical.then(|| rect.height() - if horizontal { GUTTER } else { 0.0 }),
			horizontal: horizontal.then(|| rect.width() - if vertical { GUTTER } else { 0.0 }),
		}
	}
}

struct ScrollView {
	label: UiText,
	axis: ScrollAxis,
}

impl<Msg: 'static> Widget<Msg> for ScrollView {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		let Some(info) = cx.scroll_info() else {
			return;
		};
		let bars = Bars::of(self.axis, cx.rect(), info);
		let rect = cx.rect();
		let (offset, offset_x) = cx.state::<ScrollState>().map_or((0.0, 0.0), |state| {
			(f64::from(state.offset), f64::from(state.offset_x))
		});
		let width = f64::from(cx.theme().spacing.s1);
		let margin = THUMB_INSET;
		let colour = if cx.interaction().hovered {
			cx.theme().text.muted
		} else {
			cx.theme().border.strong
		};
		let rtl = cx.is_rtl();
		if let Some(track) = bars.vertical
			&& let Some((at, length)) = thumb(track, info, offset)
		{
			let x = if rtl {
				rect.x0 + margin
			} else {
				rect.x1 - margin - width
			};
			let thumb = Rect::new(x, rect.y0 + at, x + width, rect.y0 + at + length);
			cx.fill(Shape::rounded(thumb, width / 2.0), colour);
		}
		if let Some(track) = bars.horizontal
			&& let Some((at, length)) = thumb_x(track, info, offset_x)
		{
			let (x0, x1) = if rtl {
				(rect.x1 - at - length, rect.x1 - at)
			} else {
				(rect.x0 + at, rect.x0 + at + length)
			};
			let y = rect.y1 - margin - width;
			let thumb = Rect::new(x0, y, x1, y + width);
			cx.fill(Shape::rounded(thumb, width / 2.0), colour);
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		match event {
			WidgetEvent::PointerDown {
				pos,
				button: PointerButton::Primary,
			} => {
				let rect = cx.rect();
				let Some(info) = cx.scroll_info() else {
					return;
				};
				let bars = Bars::of(self.axis, rect, info);
				// The bar along the bottom edge: its gutter is the bottom strip, and its track
				// stops short of the corner.
				if let Some(track) = bars.horizontal
					&& pos.y >= rect.y1 - GUTTER
				{
					let along = along_x(rtl, rect, pos.x);
					if along < 0.0 || along > track {
						return;
					}
					let offset = f64::from(cx.state_mut::<ScrollState>().offset_x);
					let Some((at, length)) = thumb_x(track, info, offset) else {
						return;
					};
					let grab = if along >= at && along <= at + length {
						along - at
					} else {
						length / 2.0
					};
					cx.state_mut::<ScrollState>().thumb_grab_x = Some(grab as f32);
					drag_x(cx, along, grab, info, track);
					cx.consume();
					return;
				}
				let in_gutter = if rtl {
					pos.x <= rect.x0 + GUTTER
				} else {
					pos.x >= rect.x1 - GUTTER
				};
				let Some(track) = bars.vertical else {
					return;
				};
				if !in_gutter || pos.y > rect.y0 + track {
					return;
				}
				let offset = f64::from(cx.state_mut::<ScrollState>().offset);
				let Some((at, length)) = thumb(track, info, offset) else {
					return;
				};
				let top = rect.y0 + at;
				// A press on the thumb takes hold where it is; one on the track puts the thumb's
				// middle under the pointer, then carries on as a drag.
				let grab = if pos.y >= top && pos.y <= top + length {
					pos.y - top
				} else {
					length / 2.0
				};
				cx.state_mut::<ScrollState>().thumb_grab = Some(grab as f32);
				drag_to(cx, pos.y, grab, info, track);
				cx.consume();
			}
			WidgetEvent::PointerMove { pos } => {
				let state = cx.state_mut::<ScrollState>();
				let (grab, grab_x) = (state.thumb_grab, state.thumb_grab_x);
				if grab.is_none() && grab_x.is_none() {
					return;
				}
				if !cx.interaction().pressed {
					let state = cx.state_mut::<ScrollState>();
					state.thumb_grab = None;
					state.thumb_grab_x = None;
					return;
				}
				let Some(info) = cx.scroll_info() else {
					return;
				};
				let rect = cx.rect();
				let bars = Bars::of(self.axis, rect, info);
				if let (Some(grab), Some(track)) = (grab, bars.vertical) {
					drag_to(cx, pos.y, f64::from(grab), info, track);
					cx.consume();
				}
				if let (Some(grab), Some(track)) = (grab_x, bars.horizontal) {
					drag_x(cx, along_x(rtl, rect, pos.x), f64::from(grab), info, track);
					cx.consume();
				}
			}
			WidgetEvent::PointerUp { .. } => {
				let state = cx.state_mut::<ScrollState>();
				state.thumb_grab = None;
				state.thumb_grab_x = None;
			}
			WidgetEvent::Wheel { delta } => {
				if self.axis == ScrollAxis::Vertical {
					if cx.scroll_by(delta.y as f32) {
						cx.consume();
					}
					return;
				}
				// Shift turns the wheel sideways, adding the two deltas as the image viewer does.
				let (dx, dy) = if cx.modifiers().shift {
					(delta.y + delta.x, 0.0)
				} else {
					(delta.x, delta.y)
				};
				let mut moved = false;
				if self.axis.has_vertical() && dy != 0.0 {
					moved |= cx.scroll_by(dy as f32);
				}
				if self.axis.has_horizontal() && dx != 0.0 {
					// The wheel is physical: a positive turn reveals what is to the right.
					moved |= cx.scroll_by_x(if rtl { -dx } else { dx } as f32);
				}
				if moved {
					cx.consume();
				}
			}
			WidgetEvent::Key(key) if key.pressed && !key.modifiers.ctrl && !key.modifiers.alt => {
				let line = row_height(cx.theme()) as f32;
				let rect = cx.rect();
				let tall = (rect.height() as f32 - line).max(line);
				let wide = (rect.width() as f32 - line).max(line);
				// Page and end keys go along the one axis a view has, and up and down in a view
				// with two, where Shift sends them sideways.
				let along = self.axis == ScrollAxis::Horizontal
					|| (self.axis == ScrollAxis::Both && key.modifiers.shift);
				enum Move {
					Up(f32),
					Along(f32),
				}
				let go = match key.key {
					Key::ArrowDown => Move::Up(line),
					Key::ArrowUp => Move::Up(-line),
					Key::ArrowRight if self.axis.has_horizontal() => {
						Move::Along(if rtl { -line } else { line })
					}
					Key::ArrowLeft if self.axis.has_horizontal() => {
						Move::Along(if rtl { line } else { -line })
					}
					Key::PageDown if along => Move::Along(wide),
					Key::PageUp if along => Move::Along(-wide),
					Key::Home if along => Move::Along(f32::MIN),
					Key::End if along => Move::Along(f32::MAX),
					Key::PageDown => Move::Up(tall),
					Key::PageUp => Move::Up(-tall),
					Key::Home => Move::Up(f32::MIN),
					Key::End => Move::Up(f32::MAX),
					_ => return,
				};
				match go {
					Move::Up(_) if !self.axis.has_vertical() => return,
					Move::Up(step) => {
						cx.scroll_by(step);
					}
					Move::Along(step) => {
						cx.scroll_by_x(step);
					}
				}
				cx.consume();
			}
			_ => {}
		}
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::ScrollView);
		node.set_label(self.label.resolve());
		// What scrolls out of the box is clipped, so it is not visible (the drive interface reads this).
		node.set_clips_children();
		// A view that scrolls sideways says where it is, in logical pixels from the start side.
		// The plain vertical view says nothing, as it never did.
		if self.axis != ScrollAxis::Vertical
			&& let Some(info) = cx.scroll_info()
		{
			let state = cx.state::<ScrollState>().copied().unwrap_or_default();
			if self.axis.has_horizontal() {
				node.set_scroll_x_min(0.0);
				node.set_scroll_x_max(f64::from(info.max_offset_x()));
				node.set_scroll_x(f64::from(state.offset_x.clamp(0.0, info.max_offset_x())));
			}
			if self.axis.has_vertical() {
				node.set_scroll_y_min(0.0);
				node.set_scroll_y_max(f64::from(info.max_offset()));
				node.set_scroll_y(f64::from(state.offset.clamp(0.0, info.max_offset())));
			}
		}
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_fallback(&self) -> bool {
		true
	}

	fn scrolls(&self) -> bool {
		true
	}

	fn scroll_axis(&self) -> ScrollAxis {
		self.axis
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.sm
	}
}

/// How far `x` is from the start edge along the reading direction.
fn along_x(rtl: bool, rect: Rect, x: f64) -> f64 {
	if rtl { rect.x1 - x } else { x - rect.x0 }
}

/// Scrolls so the thumb's grab point is under the pointer at `y`, on a track `track` px tall.
fn drag_to<Msg>(cx: &mut EventCx<'_, Msg>, y: f64, grab: f64, info: ScrollInfo, track: f64) {
	let rect = cx.rect();
	let Some((_, length)) = thumb(track, info, 0.0) else {
		return;
	};
	let room = (track - length).max(1.0);
	let wanted = ((y - grab - rect.y0) / room).clamp(0.0, 1.0) * f64::from(info.max_offset());
	let current = f64::from(cx.state_mut::<ScrollState>().offset);
	cx.scroll_by((wanted - current) as f32);
}

/// Scrolls sideways so the thumb's grab point is `along` px from the start edge, on a track
/// `track` px wide.
fn drag_x<Msg>(cx: &mut EventCx<'_, Msg>, along: f64, grab: f64, info: ScrollInfo, track: f64) {
	let Some((_, length)) = thumb_x(track, info, 0.0) else {
		return;
	};
	let room = (track - length).max(1.0);
	let wanted = ((along - grab) / room).clamp(0.0, 1.0) * f64::from(info.max_offset_x());
	let current = f64::from(cx.state_mut::<ScrollState>().offset_x);
	cx.scroll_by_x((wanted - current) as f32);
}

/// `child` in a viewport named `label` that scrolls it vertically. Give the view a height (a
/// fixed one, or `grow` inside a column) so there is something to scroll.
pub fn scroll_view<Msg: 'static>(label: UiText, child: Element<Msg>) -> Element<Msg> {
	scroll_view_axis(label, ScrollAxis::Vertical, child)
}

/// `child` in a viewport named `label` that scrolls it along `axis`: [`ScrollAxis::Vertical`] is
/// [`scroll_view`], `Horizontal` scrolls along the reading direction (give the view a width, or
/// let it fill a column's), and `Both` scrolls either way. A child that scrolls sideways is as
/// wide as its content wants, not squeezed to the view, and the view keeps 16 px along the end
/// edge for the vertical bar and along the bottom edge for the sideways one, so the bars never
/// cover the content.
pub fn scroll_view_axis<Msg: 'static>(
	label: UiText,
	axis: ScrollAxis,
	child: Element<Msg>,
) -> Element<Msg> {
	let padding = Padding {
		end: if axis.has_vertical() {
			Space::S4
		} else {
			Space::None
		},
		bottom: if axis.has_horizontal() {
			Space::S4
		} else {
			Space::None
		},
		..Padding::default()
	};
	Element::new(ScrollView { label, axis })
		.align(Align::Start)
		.min_height(Dim::Px(0.0))
		.padding(padding)
		.child(child.grow(1.0).shrink(0.0))
}
