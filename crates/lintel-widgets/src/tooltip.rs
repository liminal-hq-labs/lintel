// Tooltips: a name, a shortcut chip, a description and the reason a control is off.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tooltips (UIK-220), after Folio's: a name in semibold, a shortcut chip in mono, a description
//! in secondary text and, for a control that is off, the reason.
//!
//! A tooltip is an overlay (UIK-173) that belongs to the widget it describes, placed below it and
//! centred, flipped above when there is no room and kept inside the window. It never takes a
//! press or the focus, so it cannot get in the way of the control under it.
//!
//! - **Delay.** 450 ms after the pointer enters, 60 ms when another tooltip closed less than
//!   400 ms ago (a pointer sweeping along a row). The frame clock times it, so a window that has
//!   nothing else moving draws only the frames the delay needs.
//! - **Closing.** Leaving the control or pressing it closes it, and so does a key press while the
//!   control has the focus (Escape included).
//! - **Reduced motion.** There is no fade, so nothing changes; the delay stays.
//!
//! Two ways to use it. [`tooltip`] wraps any element and takes its `PointerEnter` and `PointerLeave`
//! (they bubble from the children). A widget that already handles its own events, such as a ribbon
//! button, owns the overlay as its one child instead: it builds it with [`bubble`] and calls
//! [`Hover::enter`], [`Hover::leave`] from its own `event`.

use std::cell::Cell;
use std::time::Duration;

use lintel_core::anim::AnimCx;
use lintel_core::element::Element;
use lintel_core::event::WidgetEvent;
use lintel_core::geometry::{Point, Rect, Size};
use lintel_core::overlay::{Anchor, Overlay, Place, Side};
use lintel_core::text_measure::{TextFamily, TextStyle};
use lintel_core::widget::{Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget};
use lintel_i18n::UiText;
use lintel_scene::Shape;

use crate::control;

/// How long the pointer rests before a tooltip shows, in milliseconds.
pub const DELAY_MS: u64 = 450;
/// The delay when a tooltip closed less than [`WARM_WINDOW_MS`] ago.
pub const WARM_DELAY_MS: u64 = 60;
/// How recently one must have closed for the next to show at [`WARM_DELAY_MS`].
pub const WARM_WINDOW_MS: u64 = 400;
/// The widest a tooltip gets, in logical pixels.
pub const MAX_WIDTH: f64 = 260.0;
/// The space between the control and its tooltip.
const GAP: f64 = 6.0;
/// Padding inside a tooltip, across and down.
const PAD: (f64, f64) = (8.0, 6.0);

thread_local! {
	/// When a tooltip last closed, on the frame clock, so the next one can show sooner.
	static LAST_CLOSED: Cell<Option<Duration>> = const { Cell::new(None) };
}

/// What a tooltip says.
#[derive(Clone, Debug, PartialEq)]
pub struct TooltipContent {
	/// The control's name.
	pub name: UiText,
	/// Its shortcut, already spelled as the platform shows it (`Ctrl+S`).
	pub shortcut: Option<UiText>,
	/// What it does.
	pub description: Option<UiText>,
	/// Why it is off, when it is.
	pub reason: Option<UiText>,
}

impl TooltipContent {
	/// A tooltip that names the control.
	pub fn new(name: UiText) -> TooltipContent {
		TooltipContent {
			name,
			shortcut: None,
			description: None,
			reason: None,
		}
	}

	/// Adds the shortcut chip.
	pub fn shortcut(mut self, shortcut: UiText) -> TooltipContent {
		self.shortcut = Some(shortcut);
		self
	}

	/// Adds the description.
	pub fn description(mut self, description: UiText) -> TooltipContent {
		self.description = Some(description);
		self
	}

	/// Adds the reason the control is off, so a disabled control still says why.
	pub fn reason(mut self, reason: UiText) -> TooltipContent {
		self.reason = Some(reason);
		self
	}

	/// The text a screen reader reads as the control's description.
	pub fn spoken(&self) -> String {
		[
			self.description.as_ref(),
			self.reason.as_ref(),
			self.shortcut.as_ref(),
		]
		.into_iter()
		.flatten()
		.map(UiText::resolve)
		.collect::<Vec<_>>()
		.join(". ")
	}
}

/// What sizing and painting a bubble need from a context: the theme's text styles and a measure.
/// `MeasureCx` and `PaintCx` both have them under the same names.
trait TextSource {
	fn style_of(&self, token: &str) -> TextStyle;
	fn measure(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> Size;
}

impl TextSource for MeasureCx<'_> {
	fn style_of(&self, token: &str) -> TextStyle {
		self.text_style(token)
	}

	fn measure(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> Size {
		self.measure_text(text, style, max_width)
	}
}

impl TextSource for PaintCx<'_> {
	fn style_of(&self, token: &str) -> TextStyle {
		self.text_style(token)
	}

	fn measure(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> Size {
		self.measure_text(text, style, max_width)
	}
}

/// What the tooltip's widget remembers: when the pointer came, if it is waiting or showing.
#[derive(Default)]
struct BubbleState {
	since: Option<Duration>,
	delay_ms: u64,
}

/// What a control does with the pointer to drive its tooltip: it holds the id of the bubble child
/// ([`bubble`] is the control's last child).
pub struct Hover;

impl Hover {
	/// The pointer entered the control: start the delay.
	pub fn enter<Msg>(cx: &mut EventCx<'_, Msg>) {
		let Some(&bubble) = cx.children().last() else {
			return;
		};
		let now = cx.frame_time();
		let warm = LAST_CLOSED.with(Cell::get).is_some_and(|closed| {
			now.saturating_sub(closed) < Duration::from_millis(WARM_WINDOW_MS)
		});
		let state = cx.state_of::<BubbleState>(bubble);
		state.since = Some(now);
		state.delay_ms = if warm { WARM_DELAY_MS } else { DELAY_MS };
		cx.request_frame();
	}

	/// The pointer left, the control was used or a key went down: close the tooltip.
	pub fn leave<Msg>(cx: &mut EventCx<'_, Msg>) {
		let Some(&bubble) = cx.children().last() else {
			return;
		};
		let now = cx.frame_time();
		let state = cx.state_of::<BubbleState>(bubble);
		let was_shown = state.since.is_some_and(|since| {
			now.saturating_sub(since) >= Duration::from_millis(state.delay_ms)
		});
		if was_shown {
			LAST_CLOSED.with(|closed| closed.set(Some(now)));
		}
		state.since = None;
		cx.request_repaint();
	}

	/// Handles the events that drive a tooltip: enter starts it; leaving, a press, a key or Escape
	/// ends it. Call it first in a control's `event`; it never consumes anything.
	pub fn handle<Msg>(cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerEnter => Hover::enter(cx),
			WidgetEvent::PointerLeave
			| WidgetEvent::PointerDown { .. }
			| WidgetEvent::Click { .. } => Hover::leave(cx),
			WidgetEvent::Key(key) if key.pressed && !key.key.is_quiet_modifier() => {
				Hover::leave(cx);
			}
			_ => {}
		}
	}
}

/// The overlay a control owns as its last child: it paints the tooltip once the delay has run.
pub fn bubble<Msg: 'static>(content: TooltipContent) -> Element<Msg> {
	Element::new(Bubble { content }).overlay(
		Overlay::new(Anchor::Parent {
			side: Side::Below,
			align: Place::Center,
		})
		.gap(GAP),
	)
}

/// The tooltip's own widget.
struct Bubble {
	content: TooltipContent,
}

impl Bubble {
	fn name_style(cx_style: TextStyle) -> TextStyle {
		TextStyle {
			weight: 600,
			..cx_style
		}
	}

	fn chip_style(base: TextStyle) -> TextStyle {
		TextStyle {
			family: TextFamily::Mono,
			size: base.size - 1.0,
			line_height: (base.size - 1.0) * 1.4,
			weight: 400,
			..base
		}
	}

	fn size(&self, cx: &impl TextSource) -> Size {
		let base = cx.style_of("ui-sm");
		let name_style = Bubble::name_style(base);
		let chip_style = Bubble::chip_style(base);
		let inner_max = (MAX_WIDTH - PAD.0 * 2.0) as f32;
		let name = cx.measure(&self.content.name.resolve(), &name_style, Some(inner_max));
		let chip = self
			.content
			.shortcut
			.as_ref()
			.map(|shortcut| cx.measure(&shortcut.resolve(), &chip_style, None));
		let head_width = name.width + chip.map_or(0.0, |chip| 8.0 + chip.width + 12.0);
		let mut width = head_width;
		let mut height = name.height.max(if chip.is_some() { 20.0 } else { 0.0 });
		for text in [&self.content.description, &self.content.reason]
			.into_iter()
			.flatten()
		{
			let part = cx.measure(&text.resolve(), &base, Some(inner_max));
			width = width.max(part.width);
			height += 2.0 + part.height;
		}
		Size::new(
			width.min(f64::from(inner_max)) + PAD.0 * 2.0,
			height + PAD.1 * 2.0,
		)
	}

	/// Draws the bubble into `rect`, which is [`Bubble::size`] large.
	fn paint_in(&self, cx: &mut PaintCx<'_>, rect: Rect) {
		let radius = f64::from(cx.theme().radius.sm) + 1.0;
		control::paint_float(cx, rect, radius);
		let base = cx.text_style("ui-sm");
		let name_style = Bubble::name_style(base);
		let chip_style = Bubble::chip_style(base);
		let (primary, secondary, muted, chip_fill) = {
			let chrome = &cx.theme().chrome;
			(
				chrome.text_primary,
				chrome.text_secondary,
				chrome.text_muted,
				chrome.control_bg,
			)
		};
		let inner = Rect::new(
			rect.x0 + PAD.0,
			rect.y0 + PAD.1,
			rect.x1 - PAD.0,
			rect.y1 - PAD.1,
		);
		let name_text = self.content.name.resolve();
		let name_size = cx.measure_text(&name_text, &name_style, Some(inner.width() as f32));
		let head_height = name_size.height.max(if self.content.shortcut.is_some() {
			20.0
		} else {
			0.0
		});
		let name_area = Rect::new(inner.x0, inner.y0, inner.x1, inner.y0 + head_height);
		cx.draw_text(
			&name_text,
			&name_style,
			name_area,
			primary,
			TextAlign::Start,
		);
		if let Some(shortcut) = &self.content.shortcut {
			let text = shortcut.resolve();
			let size = cx.measure_text(&text, &chip_style, None);
			let width = size.width + 12.0;
			let x1 = inner.x1;
			let chip = Rect::new(x1 - width, inner.y0, x1, inner.y0 + 20.0);
			cx.fill(Shape::rounded(chip, 4.0), chip_fill);
			cx.draw_text(&text, &chip_style, chip, secondary, TextAlign::Center);
		}
		let mut y = inner.y0 + head_height;
		for (text, colour) in [
			(&self.content.description, secondary),
			(&self.content.reason, muted),
		] {
			let Some(text) = text else {
				continue;
			};
			let text = text.resolve();
			let size = cx.measure_text(&text, &base, Some(inner.width() as f32));
			let area = Rect::new(inner.x0, y + 2.0, inner.x1, y + 2.0 + size.height);
			cx.draw_text(&text, &base, area, colour, TextAlign::Start);
			y += 2.0 + size.height;
		}
	}
}

impl<Msg: 'static> Widget<Msg> for Bubble {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		self.size(cx)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let Some(state) = cx.state::<BubbleState>() else {
			return;
		};
		let (Some(since), delay) = (state.since, state.delay_ms) else {
			return;
		};
		let waited = cx.frame_time().saturating_sub(since);
		if waited < Duration::from_millis(delay) {
			cx.request_frame();
			return;
		}
		self.paint_in(cx, cx.rect());
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// Draws a tooltip for `content` from inside a widget's own paint, for a part of the widget that
/// is not an element of its own (the image viewer's chip): below `anchor`, centred on it, flipped
/// above when there is no room below, and kept inside `bounds`. The widget times the delay itself
/// (see [`DELAY_MS`]) and calls this once it is due. It is drawn with the widget, so it is clipped
/// to `bounds`, which should be the widget's box.
pub(crate) fn paint_beside(
	cx: &mut PaintCx<'_>,
	content: &TooltipContent,
	anchor: Rect,
	bounds: Rect,
) {
	let bubble = Bubble {
		content: content.clone(),
	};
	let size = bubble.size(&*cx);
	let x = ((anchor.x0 + anchor.x1) / 2.0 - size.width / 2.0)
		.min(bounds.x1 - size.width)
		.max(bounds.x0);
	let below = anchor.y1 + GAP;
	let y = if below + size.height <= bounds.y1 {
		below
	} else {
		(anchor.y0 - GAP - size.height).max(bounds.y0)
	};
	bubble.paint_in(cx, Rect::from_origin_size(Point::new(x, y), size));
}

// --- A tooltip on any element ---------------------------------------------------------------

/// The wrapper [`tooltip`] returns: it listens for the pointer and keeps its bubble as its last
/// child.
struct Host;

impl<Msg: 'static> Widget<Msg> for Host {
	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		Hover::handle(cx, event);
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// `child` with a tooltip that says `content`. The wrapper is as large as the child and passes
/// every event on.
pub fn tooltip<Msg: 'static>(child: Element<Msg>, content: TooltipContent) -> Element<Msg> {
	Element::new(Host).child(child).child(bubble(content))
}

#[cfg(test)]
mod tests {
	use super::*;
	use lintel_i18n::{msg, t};

	#[test]
	fn the_spoken_text_joins_description_reason_and_shortcut() {
		let content = TooltipContent::new(t(msg::COMMON_OK))
			.description(t(msg::COMMON_CANCEL))
			.shortcut(t(msg::COMMON_OK));
		assert!(content.spoken().contains(". "));
	}
}
