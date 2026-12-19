// Toasts, as a live region.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Toasts, as a live region: short notices that appear in the corner of the window, say what
//! happened, may offer one action, and go away by themselves.
//!
//! **The queue is the app's.** A [`ToastQueue`] lives in the model. [`ToastQueue::push`] adds a
//! toast and returns the task that announces it, [`ToastQueue::tick`] counts the time down, and
//! [`toast_layer`] puts the toasts that are due over the window's content. Core has no frame
//! clock and timers do not run by themselves, so the app starts a [`ticker`](crate::progress::ticker)
//! (four times a second is plenty) while any toast shows and passes the elapsed time to `tick`.
//! Under reduced motion nothing here animates in any case: a toast appears and disappears.
//!
//! **Drawn inside the window**, by composition, as menus are: [`toast_layer`] returns a stack of
//! the content and a column of toasts aligned to the bottom end of the window (the right in a
//! left-to-right locale). Each toast is a surface, its message, an optional action button and a
//! dismiss button, so keyboard focus and clicks work as for any other button.
//!
//! **A live region.** Pushing a toast returns `Command::Announce` of its message, which core
//! speaks in its polite live region without moving focus. The message itself is a `Status` node,
//! or an `Alert` node for an error, so a screen reader that walks the tree reads it too. Errors
//! stay until dismissed, since an error that vanishes before it is read is lost; the other tones
//! last [`DEFAULT_MS`].

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::geometry::{BezPath, Rect, Size};
use lintel_core::layout::{Align, Dim, Padding, Space, column, row, stack};
use lintel_core::overlay::{Anchor, Overlay, Place, Side};
use lintel_core::task::{Command, Task};
use lintel_core::widget::{Access, AccessCx, Bounds, MeasureCx, PaintCx, TextAlign, Widget};
use lintel_i18n::{UiText, msg, t};
use lintel_scene::Shape;
use lintel_tokens::{Rgba, Theme};

use crate::button::{Button, ButtonVariant};
use crate::control::HAIRLINE;

/// How many toasts show at once; the rest wait their turn.
pub const MAX_VISIBLE: usize = 3;

/// How long a toast that is not an error stays, in milliseconds by tone: information and
/// success, then a warning. The one-line swap.
pub const DEFAULT_MS: [u32; 2] = [5_000, 8_000];

/// What a toast is about.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ToastTone {
	/// For information.
	#[default]
	Info,
	/// Something finished well.
	Success,
	/// Needs attention.
	Warning,
	/// Something failed.
	Error,
}

impl ToastTone {
	fn colour(self, theme: &Theme) -> Rgba {
		match self {
			ToastTone::Info => theme.status.info,
			ToastTone::Success => theme.status.success,
			ToastTone::Warning => theme.status.warning,
			ToastTone::Error => theme.status.error,
		}
	}

	fn lasts(self) -> Option<u32> {
		match self {
			ToastTone::Info | ToastTone::Success => Some(DEFAULT_MS[0]),
			ToastTone::Warning => Some(DEFAULT_MS[1]),
			ToastTone::Error => None,
		}
	}
}

/// Names a toast, so a dismiss finds it.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ToastId(u64);

/// One notice.
pub struct Toast<Msg> {
	tone: ToastTone,
	message: UiText,
	action: Option<(UiText, Msg)>,
	remaining_ms: Option<u32>,
}

impl<Msg> Toast<Msg> {
	/// A toast of `tone` saying `message`, lasting as long as its tone does.
	pub fn new(tone: ToastTone, message: UiText) -> Toast<Msg> {
		Toast {
			tone,
			message,
			action: None,
			remaining_ms: tone.lasts(),
		}
	}

	/// One button on the toast: pressing it sends `message` (and the app usually dismisses the
	/// toast in its handler).
	pub fn action(mut self, label: UiText, message: Msg) -> Toast<Msg> {
		self.action = Some((label, message));
		self
	}

	/// How long the toast stays, in milliseconds, or `None` to stay until dismissed.
	pub fn lasts(mut self, ms: Option<u32>) -> Toast<Msg> {
		self.remaining_ms = ms;
		self
	}
}

struct Entry<Msg> {
	id: ToastId,
	toast: Toast<Msg>,
}

/// The toasts waiting and showing.
pub struct ToastQueue<Msg> {
	entries: Vec<Entry<Msg>>,
	next: u64,
}

impl<Msg> Default for ToastQueue<Msg> {
	fn default() -> Self {
		ToastQueue {
			entries: Vec::new(),
			next: 0,
		}
	}
}

impl<Msg> ToastQueue<Msg> {
	/// An empty queue.
	pub fn new() -> ToastQueue<Msg> {
		ToastQueue::default()
	}

	/// Adds a toast. Returns its id and the task that announces its message to screen readers.
	pub fn push(&mut self, toast: Toast<Msg>) -> (ToastId, Task<Msg>) {
		let id = ToastId(self.next);
		self.next += 1;
		// An error is spoken at once: it must not wait behind what the reader is saying.
		let announcement = Task::command(match toast.tone {
			ToastTone::Error => Command::alert(toast.message.clone()),
			_ => Command::announce(toast.message.clone()),
		});
		self.entries.push(Entry { id, toast });
		(id, announcement)
	}

	/// Removes a toast, showing or waiting.
	pub fn dismiss(&mut self, id: ToastId) {
		self.entries.retain(|entry| entry.id != id);
	}

	/// Counts `elapsed_ms` off the toasts that show, and removes those whose time is up. Returns
	/// whether anything went, so the app knows to redraw.
	pub fn tick(&mut self, elapsed_ms: u32) -> bool {
		let before = self.entries.len();
		for entry in self.entries.iter_mut().take(MAX_VISIBLE) {
			if let Some(remaining) = &mut entry.toast.remaining_ms {
				*remaining = remaining.saturating_sub(elapsed_ms);
			}
		}
		let shown = MAX_VISIBLE.min(self.entries.len());
		let mut index = 0;
		self.entries.retain(|entry| {
			let keep = index >= shown || entry.toast.remaining_ms != Some(0);
			index += 1;
			keep
		});
		before != self.entries.len()
	}

	/// How many toasts there are, showing and waiting.
	pub fn len(&self) -> usize {
		self.entries.len()
	}

	/// Whether there are none.
	pub fn is_empty(&self) -> bool {
		self.entries.is_empty()
	}

	/// Whether any toast is on its way out, so the app keeps its ticker running.
	pub fn is_timed(&self) -> bool {
		self.entries
			.iter()
			.take(MAX_VISIBLE)
			.any(|entry| entry.toast.remaining_ms.is_some())
	}
}

/// `content` with the queue's due toasts over it, at the bottom end. `on_dismiss` builds the
/// message the dismiss button sends.
pub fn toast_layer<Msg: Clone + 'static>(
	content: Element<Msg>,
	queue: &ToastQueue<Msg>,
	on_dismiss: impl Fn(ToastId) -> Msg,
) -> Element<Msg> {
	toast_layer_inset(content, queue, on_dismiss, 0.0)
}

/// As [`toast_layer`], with the toasts lifted `bottom` logical pixels above their usual place at
/// the window's bottom end (16 px from the edge). An app with a status bar or a readout row at the
/// bottom passes that row's height, so the toasts float above it and not over it.
pub fn toast_layer_inset<Msg: Clone + 'static>(
	content: Element<Msg>,
	queue: &ToastQueue<Msg>,
	on_dismiss: impl Fn(ToastId) -> Msg,
	bottom: f32,
) -> Element<Msg> {
	let Some(cards) = cards(queue, on_dismiss) else {
		return stack([content]);
	};
	// The toasts float on core's overlay stack at the bottom end of the window, over whatever the
	// content has, so the app composes nothing (UIK-173).
	let mut column_children = vec![cards];
	if bottom > 0.0 {
		column_children.push(Element::new(Lift).height(Dim::Px(bottom)).shrink(0.0));
	}
	let host = column(column_children)
		.gap(Space::None)
		.padding(Padding::all(Space::S4))
		.overlay(Overlay::new(Anchor::Window {
			horizontal: Place::End,
			vertical: Place::End,
		}));
	stack([content, host])
}

/// `target` with the queue's due toasts floating just above it, at its end edge: for an app whose
/// footer (a status bar, a readout row, a button bar) changes height with the window, so a fixed
/// inset would guess. The toasts follow the element's laid-out box, and sit 8 px above it, 16 px
/// in from the window's end edge. Wrap the footer where it is in the view:
/// `column([page, toast_above(footer, &queue, Msg::DismissToast)])`. The wrapper is a stack that
/// is as large as `target`; give `target` its size and growth as usual. With no toast due the
/// wrapper adds nothing. If there is no room above the element the toasts flip below it, and are
/// kept inside the window.
pub fn toast_above<Msg: Clone + 'static>(
	target: Element<Msg>,
	queue: &ToastQueue<Msg>,
	on_dismiss: impl Fn(ToastId) -> Msg,
) -> Element<Msg> {
	let Some(cards) = cards(queue, on_dismiss) else {
		return target;
	};
	let host = column([cards])
		.padding(Padding::symmetric(Space::S4, Space::None))
		.overlay(
			Overlay::new(Anchor::Parent {
				side: Side::Above,
				align: Place::End,
			})
			.gap(f64::from(ABOVE_GAP)),
		);
	stack([target, host])
}

/// The space between a footer and the toasts that float above it, in logical pixels.
const ABOVE_GAP: f32 = 8.0;

/// The column of the queue's visible cards, or `None` when there are none.
fn cards<Msg: Clone + 'static>(
	queue: &ToastQueue<Msg>,
	on_dismiss: impl Fn(ToastId) -> Msg,
) -> Option<Element<Msg>> {
	let cards: Vec<Element<Msg>> = queue
		.entries
		.iter()
		.take(MAX_VISIBLE)
		.map(|entry| card(entry, on_dismiss(entry.id)))
		.collect();
	(!cards.is_empty()).then(|| column(cards).gap(Space::S2))
}

/// The empty space under the toasts that lifts them.
struct Lift;

impl<Msg: 'static> Widget<Msg> for Lift {
	fn hit_testable(&self) -> bool {
		false
	}
}

fn card<Msg: Clone + 'static>(entry: &Entry<Msg>, dismiss: Msg) -> Element<Msg> {
	let toast = &entry.toast;
	let mut buttons = Vec::new();
	if let Some((label, message)) = &toast.action {
		buttons.push(
			Button::new(label.clone())
				.variant(ButtonVariant::Secondary)
				.on_press(message.clone())
				.into(),
		);
	}
	buttons.push(
		Button::new(t(msg::TOAST_DISMISS))
			.variant(ButtonVariant::Ghost)
			.on_press(dismiss)
			.into(),
	);
	let mut content = vec![Element::new(Message {
		tone: toast.tone,
		text: toast.message.clone(),
	})];
	content.extend(buttons);
	stack([
		Element::new(Surface { tone: toast.tone }),
		row(content)
			.padding(Padding::symmetric(Space::S3, Space::S2))
			.gap(Space::S2)
			.align(Align::Center),
	])
	.key(entry.id.0)
}

/// The toast's surface: shadow, fill, border and the tone's stripe at the start edge.
struct Surface {
	tone: ToastTone,
}

/// The stripe's width: `space-1`.
fn stripe(theme: &Theme) -> f64 {
	f64::from(theme.spacing.s1)
}

impl<Msg: 'static> Widget<Msg> for Surface {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::ZERO
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rtl = cx.is_rtl();
		let rect = cx.rect();
		let theme = cx.theme();
		let radius = f64::from(theme.radius.md);
		let fill = theme.surface.modal;
		let border = theme.border.default;
		let tone = self.tone.colour(theme);
		let width = stripe(theme);
		let lift = f64::from(theme.spacing.s1);
		let shadow = Rgba::rgb(0, 0, 0);
		for (grow, opacity) in [(lift * 2.0, 0.06), (lift, 0.10)] {
			cx.fill(
				Shape::rounded(
					Rect::new(
						rect.x0 - grow,
						rect.y0 - grow + lift,
						rect.x1 + grow,
						rect.y1 + grow + lift,
					),
					radius + grow,
				),
				shadow.with_opacity(opacity),
			);
		}
		cx.fill(Shape::rounded(rect, radius), fill);
		cx.push_clip(Shape::rounded(rect, radius));
		let band = if rtl {
			Rect::new(rect.x1 - width, rect.y0, rect.x1, rect.y1)
		} else {
			Rect::new(rect.x0, rect.y0, rect.x0 + width, rect.y1)
		};
		cx.fill(band, tone);
		cx.pop_clip();
		cx.stroke(
			Shape::rounded(rect.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0), radius - 0.5),
			HAIRLINE,
			border,
		);
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// The toast's icon and message, the live node.
struct Message {
	tone: ToastTone,
	text: UiText,
}

/// The icon's side: `space-5`.
fn icon_size(theme: &Theme) -> f64 {
	f64::from(theme.spacing.s5)
}

/// How wide the message may be before it wraps: `space-14` four times.
fn text_width(theme: &Theme) -> f32 {
	theme.spacing.s14 * 4.0
}

impl<Msg: 'static> Widget<Msg> for Message {
	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let theme = cx.theme();
		let icon = icon_size(theme) + f64::from(theme.spacing.s2);
		let style = cx.text_style("ui-base");
		let room = bounds
			.max_width
			.map_or(text_width(theme), |width| {
				text_width(theme).min(width - icon as f32)
			})
			.max(0.0);
		let text = cx.measure_text(&self.text.resolve(), &style, Some(room));
		Size::new(icon + text.width, text.height.max(icon_size(theme)))
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rtl = cx.is_rtl();
		let rect = cx.rect();
		let style = cx.text_style("ui-base");
		let theme = cx.theme();
		let size = icon_size(theme);
		let gap = f64::from(theme.spacing.s2);
		let colour = self.tone.colour(theme);
		let primary = theme.text.primary;
		let on_tone = theme.chrome.accent_contrast;
		let top = rect.y0 + (rect.height() - size) / 2.0;
		let left = if rtl { rect.x1 - size } else { rect.x0 };
		let box_ = Rect::new(left, top, left + size, top + size);
		let c = box_.center();
		let u = size / 20.0;
		match self.tone {
			ToastTone::Info | ToastTone::Success | ToastTone::Error => {
				cx.fill(Shape::rounded(box_, size / 2.0), colour);
			}
			ToastTone::Warning => {
				let mut triangle = BezPath::new();
				triangle.move_to((c.x, c.y - 9.0 * u));
				triangle.line_to((c.x + 10.0 * u, c.y + 8.0 * u));
				triangle.line_to((c.x - 10.0 * u, c.y + 8.0 * u));
				triangle.close_path();
				cx.fill(triangle, colour);
			}
		}
		let mut glyph = BezPath::new();
		match self.tone {
			ToastTone::Info => {
				glyph.move_to((c.x, c.y - 1.0 * u));
				glyph.line_to((c.x, c.y + 5.0 * u));
				cx.fill(
					Shape::rounded(Rect::new(c.x - u, c.y - 5.0 * u, c.x + u, c.y - 3.0 * u), u),
					on_tone,
				);
			}
			ToastTone::Success => {
				glyph.move_to((c.x - 5.0 * u, c.y + 0.5 * u));
				glyph.line_to((c.x - 1.5 * u, c.y + 4.0 * u));
				glyph.line_to((c.x + 5.0 * u, c.y - 3.5 * u));
			}
			ToastTone::Warning => {
				glyph.move_to((c.x, c.y - 3.0 * u));
				glyph.line_to((c.x, c.y + 2.0 * u));
				cx.fill(
					Shape::rounded(Rect::new(c.x - u, c.y + 4.0 * u, c.x + u, c.y + 6.0 * u), u),
					on_tone,
				);
			}
			ToastTone::Error => {
				glyph.move_to((c.x - 4.0 * u, c.y - 4.0 * u));
				glyph.line_to((c.x + 4.0 * u, c.y + 4.0 * u));
				glyph.move_to((c.x - 4.0 * u, c.y + 4.0 * u));
				glyph.line_to((c.x + 4.0 * u, c.y - 4.0 * u));
			}
		}
		cx.stroke(glyph, 2.0 * u.max(0.5), on_tone);
		let area = if rtl {
			Rect::new(rect.x0, rect.y0, box_.x0 - gap, rect.y1)
		} else {
			Rect::new(box_.x1 + gap, rect.y0, rect.x1, rect.y1)
		};
		cx.draw_text(
			&self.text.resolve(),
			&style,
			area,
			primary,
			TextAlign::Start,
		);
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(match self.tone {
			ToastTone::Error => Role::Alert,
			_ => Role::Status,
		});
		node.set_label(self.text.resolve());
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}
