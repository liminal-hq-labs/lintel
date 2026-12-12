// The image viewer's keyboard: nudging, resizing, moving among marquees, removing, opening.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The image viewer's keyboard. The viewer is one Tab stop.
//!
//! With an active marquee the arrows move the selection by the small step (Shift: the large step,
//! Ctrl: the fine one) and Alt with an arrow resizes from the bottom right corner in content
//! space; with none they pan by a tenth of the viewport (Shift: a page). Arrows are physical in
//! content space in every locale, because the picture does not mirror. Tab and Shift+Tab walk the
//! marquees in the order given and then leave the viewer. Space held with a primary drag pans, and
//! a Space tap that panned nothing toggles the active marquee's tick. Escape is taken only during
//! a drag, so the app's own Escape still works.

use lintel_core::event::{Key, KeyEvent};
use lintel_core::geometry::Vec2;
use lintel_core::widget::EventCx;

use super::input::{Active, Interact};
use super::{ImageView, MarqueeEvent};
use crate::marquee::{self, MarqueeId, MarqueeRect, Nudge};

/// The share of the viewport an arrow pans by, and a page's share.
const PAN_STEP: f64 = 0.1;
const PAN_PAGE: f64 = 0.9;

impl<Msg: 'static> ImageView<Msg> {
	pub(super) fn key(&self, cx: &mut EventCx<'_, Msg>, key: &KeyEvent) {
		if key.key == Key::Space {
			self.space(cx, key);
			return;
		}
		if !key.pressed {
			return;
		}
		let mods = key.modifiers;
		match key.key {
			Key::Escape => {
				let state = cx.state_mut::<Interact>();
				if matches!(state.drag, Some(Active::Marquee(_))) {
					state.drag = None;
					self.emit_marquee(cx, MarqueeEvent::Cancelled);
					cx.request_repaint();
					cx.consume();
				}
			}
			Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight => {
				let (dx, dy) = match key.key {
					Key::ArrowUp => (0.0, -1.0),
					Key::ArrowDown => (0.0, 1.0),
					Key::ArrowLeft => (-1.0, 0.0),
					_ => (1.0, 0.0),
				};
				if self.active_marquee().is_some() {
					let (small, large, fine) = self.nudge_steps;
					let step = if mods.shift {
						large
					} else if mods.ctrl {
						fine
					} else {
						small
					};
					let how = if mods.alt { Nudge::Resize } else { Nudge::Move };
					self.nudge_selection(cx, dx * step, dy * step, how);
					cx.consume();
				} else if !mods.alt && !mods.ctrl {
					self.pan_by_key(cx, dx, dy, mods.shift);
				}
			}
			Key::Tab if !mods.ctrl && !mods.alt => self.tab(cx, mods.shift),
			Key::Delete | Key::Backspace => {
				let chosen = self.selection();
				if !chosen.is_empty() {
					self.emit_marquee(cx, MarqueeEvent::Remove(chosen));
					cx.consume();
				}
			}
			Key::Enter => {
				if let Some(id) = self.active_marquee() {
					self.emit_marquee(cx, MarqueeEvent::Open(Some(id)));
					cx.consume();
				}
			}
			Key::Home | Key::End if self.active_marquee().is_some() => {
				let target = if key.key == Key::Home {
					self.marquees.first()
				} else {
					self.marquees.last()
				};
				if let Some(marquee) = target {
					self.emit_marquee(cx, MarqueeEvent::Activate(Some(marquee.id)));
					cx.consume();
				}
			}
			_ => {}
		}
	}

	/// The active marquee's id when it is one of the marquees.
	fn active_marquee(&self) -> Option<MarqueeId> {
		self.active
			.filter(|id| self.marquees.iter().any(|marquee| marquee.id == *id))
	}

	/// Space down arms panning; Space up toggles the active marquee's tick when nothing panned.
	fn space(&self, cx: &mut EventCx<'_, Msg>, key: &KeyEvent) {
		cx.consume();
		if key.pressed {
			if !key.repeat {
				let state = cx.state_mut::<Interact>();
				state.space = true;
				state.space_used = false;
			}
			return;
		}
		let state = cx.state_mut::<Interact>();
		let toggle = state.space && !state.space_used && state.drag.is_none();
		state.space = false;
		if !toggle {
			return;
		}
		let ticked = self.active_marquee().filter(|id| {
			self.marquees
				.iter()
				.any(|m| m.id == *id && m.checked.is_some())
		});
		if let Some(id) = ticked {
			self.emit_marquee(cx, MarqueeEvent::Toggle(id));
		}
	}

	/// Moves or resizes every unlocked marquee in the selection.
	fn nudge_selection(&self, cx: &mut EventCx<'_, Msg>, dx: f64, dy: f64, how: Nudge) {
		let chosen = self.selection();
		let changes: Vec<(MarqueeId, MarqueeRect)> = self
			.marquees
			.iter()
			.filter(|marquee| chosen.contains(&marquee.id) && !marquee.locked)
			.filter_map(|marquee| {
				let moved = marquee::nudge(marquee.rect, dx, dy, how, &self.rules);
				(moved != marquee.rect).then_some((marquee.id, moved))
			})
			.collect();
		if !changes.is_empty() {
			self.emit_marquee(cx, MarqueeEvent::Changed(changes));
		}
	}

	fn pan_by_key(&self, cx: &mut EventCx<'_, Msg>, dx: f64, dy: f64, page: bool) {
		let layout = self.layout(cx.rect());
		let share = if page { PAN_PAGE } else { PAN_STEP };
		let scale = layout.transform.scale();
		let by = Vec2::new(
			dx * layout.rect.width() * share / scale,
			dy * layout.rect.height() * share / scale,
		);
		let geometry = self.geometry(layout.rect.size());
		let view = self.view.panned(by, &geometry);
		if view.resolve(&geometry) != layout.transform {
			self.emit_view(cx, view);
			cx.consume();
		}
	}

	/// Tab to the next marquee, Shift+Tab to the previous; at the ends, and with no marquees,
	/// the key is left for core to move the focus out of the viewer.
	fn tab(&self, cx: &mut EventCx<'_, Msg>, backwards: bool) {
		let position = self
			.active_marquee()
			.and_then(|id| self.marquees.iter().position(|m| m.id == id));
		let target = match (position, backwards) {
			(None, false) => self.marquees.first(),
			(None, true) => self.marquees.last(),
			(Some(at), false) => self.marquees.get(at + 1),
			(Some(at), true) => at.checked_sub(1).and_then(|at| self.marquees.get(at)),
		};
		if let Some(marquee) = target {
			self.emit_marquee(cx, MarqueeEvent::Activate(Some(marquee.id)));
			cx.consume();
		}
	}
}
