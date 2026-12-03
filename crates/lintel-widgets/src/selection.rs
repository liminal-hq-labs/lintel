// Selection logic for lists: ranges, toggles, movement and type-ahead, with no UI in it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Selection logic for lists: ranges, toggles, movement and type-ahead, with no UI in it.
//!
//! The list widget translates pointer and keyboard events into [`Gesture`]s and asks
//! [`Selection::apply`] for the selection they leave behind; the app owns the [`Selection`] and
//! gets the new one in a message. Items are named by a stable [`ItemId`], not by their position,
//! so a selection survives a filter that hides rows and a sort that moves them. Ranges run along
//! the rows as they are shown, from the anchor (the last row clicked or toggled) to the target.
//!
//! The rules are the platforms' shared ones:
//!
//! - **Single:** the selection is the active row. Moving the active row selects it.
//! - **Multi:** a plain click or arrow selects only that row; Ctrl toggles a row; Shift selects
//!   the range from the anchor (and Ctrl with Shift adds the range to what is selected); Ctrl with
//!   an arrow moves the active row and leaves the selection alone; Space toggles the active row;
//!   Ctrl+A selects every enabled row.
//! - **Check:** the selection is the set of ticked rows. A click or Space toggles the row's tick;
//!   a Shift-click ticks the range; arrows only move the active row, and Shift with an arrow ticks
//!   the range it crosses.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use lintel_core::event::Modifiers;

/// What names a row: stable across filtering and sorting, chosen by the app.
pub type ItemId = u64;

/// How a list selects.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum SelectMode {
	/// One row at a time; the active row is the selected one.
	#[default]
	Single,
	/// Any number of rows, with Shift and Ctrl ranges.
	Multi,
	/// A tick beside each row; the selection is the ticked rows.
	Check,
}

/// The set of selected (or ticked) rows, and the anchor ranges grow from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
	ids: BTreeSet<ItemId>,
	anchor: Option<ItemId>,
}

/// What the person did to the rows.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Gesture {
	/// Clicked the row at this position.
	Click(usize, Modifiers),
	/// Moved the active row to this position with the keyboard.
	Move(usize, Modifiers),
	/// Pressed Space on the active row at this position.
	Toggle(usize),
	/// Pressed Ctrl+A.
	SelectAll,
}

impl Selection {
	/// An empty selection.
	pub fn new() -> Selection {
		Selection::default()
	}

	/// A selection of exactly `id`.
	pub fn single(id: ItemId) -> Selection {
		Selection {
			ids: BTreeSet::from([id]),
			anchor: Some(id),
		}
	}

	/// A selection of `ids`, with the anchor on the last of them.
	pub fn of(ids: impl IntoIterator<Item = ItemId>) -> Selection {
		let mut selection = Selection::new();
		for id in ids {
			selection.ids.insert(id);
			selection.anchor = Some(id);
		}
		selection
	}

	/// Whether `id` is selected.
	pub fn contains(&self, id: ItemId) -> bool {
		self.ids.contains(&id)
	}

	/// How many rows are selected.
	pub fn len(&self) -> usize {
		self.ids.len()
	}

	/// Whether nothing is selected.
	pub fn is_empty(&self) -> bool {
		self.ids.is_empty()
	}

	/// The selected ids, in order.
	pub fn iter(&self) -> impl Iterator<Item = ItemId> + '_ {
		self.ids.iter().copied()
	}

	/// The row ranges grow from.
	pub fn anchor(&self) -> Option<ItemId> {
		self.anchor
	}

	/// Selects `id` and nothing else.
	pub fn set_only(&mut self, id: ItemId) {
		self.ids.clear();
		self.ids.insert(id);
		self.anchor = Some(id);
	}

	/// Adds or removes `id`, and moves the anchor to it.
	pub fn toggle(&mut self, id: ItemId) {
		if !self.ids.remove(&id) {
			self.ids.insert(id);
		}
		self.anchor = Some(id);
	}

	/// Empties the selection.
	pub fn clear(&mut self) {
		self.ids.clear();
		self.anchor = None;
	}

	/// Drops every id `keep` rejects: what a list does when rows leave the data.
	pub fn retain(&mut self, mut keep: impl FnMut(ItemId) -> bool) {
		self.ids.retain(|id| keep(*id));
		if self.anchor.is_some_and(|anchor| !keep(anchor)) {
			self.anchor = None;
		}
	}

	/// The selection `gesture` leaves behind. `ids` holds the id of every row in the order shown,
	/// and `enabled(position)` says whether the row at a position can be selected.
	pub fn apply(
		&self,
		mode: SelectMode,
		ids: &[ItemId],
		enabled: &dyn Fn(usize) -> bool,
		gesture: Gesture,
	) -> Selection {
		let mut next = self.clone();
		match (mode, gesture) {
			(_, Gesture::SelectAll) => {
				if mode != SelectMode::Single {
					for (position, id) in ids.iter().enumerate() {
						if enabled(position) {
							next.ids.insert(*id);
						}
					}
				}
			}
			(_, Gesture::Toggle(position)) => {
				if let Some(id) = pick(ids, position, enabled) {
					match mode {
						SelectMode::Single => next.set_only(id),
						SelectMode::Multi | SelectMode::Check => next.toggle(id),
					}
				}
			}
			(SelectMode::Single, Gesture::Click(position, _) | Gesture::Move(position, _)) => {
				if let Some(id) = pick(ids, position, enabled) {
					next.set_only(id);
				}
			}
			(SelectMode::Multi, Gesture::Click(position, modifiers)) => {
				next.multi_click(ids, enabled, position, modifiers);
			}
			(SelectMode::Multi, Gesture::Move(position, modifiers)) => {
				if modifiers.ctrl && !modifiers.shift {
					// Ctrl moves the cursor and leaves what is selected.
				} else if modifiers.shift {
					next.range_to(ids, enabled, position, modifiers.ctrl);
				} else if let Some(id) = pick(ids, position, enabled) {
					next.set_only(id);
				}
			}
			(SelectMode::Check, Gesture::Click(position, modifiers)) => {
				if modifiers.shift {
					next.range_to(ids, enabled, position, true);
				} else if let Some(id) = pick(ids, position, enabled) {
					next.toggle(id);
				}
			}
			(SelectMode::Check, Gesture::Move(position, modifiers)) => {
				if modifiers.shift {
					next.range_to(ids, enabled, position, true);
				}
			}
		}
		next
	}

	fn multi_click(
		&mut self,
		ids: &[ItemId],
		enabled: &dyn Fn(usize) -> bool,
		position: usize,
		modifiers: Modifiers,
	) {
		if modifiers.shift {
			self.range_to(ids, enabled, position, modifiers.ctrl);
		} else if let Some(id) = pick(ids, position, enabled) {
			if modifiers.ctrl {
				self.toggle(id);
			} else {
				self.set_only(id);
			}
		}
	}

	/// Selects the enabled rows between the anchor and `position`, replacing the selection unless
	/// `additive`. The anchor stays where it was, so the range can grow and shrink.
	fn range_to(
		&mut self,
		ids: &[ItemId],
		enabled: &dyn Fn(usize) -> bool,
		position: usize,
		additive: bool,
	) {
		if position >= ids.len() {
			return;
		}
		let anchor = self
			.anchor
			.and_then(|anchor| ids.iter().position(|id| *id == anchor));
		let anchor = match anchor {
			Some(anchor) => anchor,
			None => {
				self.anchor = Some(ids[position]);
				position
			}
		};
		let (from, to) = (anchor.min(position), anchor.max(position));
		if !additive {
			self.ids.clear();
		}
		for (covered, id) in ids.iter().enumerate().take(to + 1).skip(from) {
			if enabled(covered) {
				self.ids.insert(*id);
			}
		}
	}
}

fn pick(ids: &[ItemId], position: usize, enabled: &dyn Fn(usize) -> bool) -> Option<ItemId> {
	(position < ids.len() && enabled(position)).then(|| ids[position])
}

/// How the keyboard moves the active row.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Movement {
	/// One row up.
	Up,
	/// One row down.
	Down,
	/// The first row.
	First,
	/// The last row.
	Last,
	/// A page up.
	PageUp,
	/// A page down.
	PageDown,
}

/// Where the active row goes for `movement` among `count` rows, skipping rows `enabled` rejects.
/// `page` is how many rows a page moves. Returns `None` when nothing is enabled; stays put when
/// there is nowhere further to go.
pub fn move_active(
	count: usize,
	active: Option<usize>,
	movement: Movement,
	page: usize,
	enabled: &dyn Fn(usize) -> bool,
) -> Option<usize> {
	if count == 0 {
		return None;
	}
	let last = count - 1;
	let target = match (movement, active) {
		(Movement::First, _) => 0,
		(Movement::Last, _) => last,
		(Movement::Down, None) | (Movement::PageDown, None) => 0,
		(Movement::Up, None) | (Movement::PageUp, None) => last,
		(Movement::Down, Some(at)) => (at + 1).min(last),
		(Movement::Up, Some(at)) => at.saturating_sub(1),
		(Movement::PageDown, Some(at)) => (at + page.max(1)).min(last),
		(Movement::PageUp, Some(at)) => at.saturating_sub(page.max(1)),
	};
	// Slide to the nearest enabled row in the direction of travel, then back the other way.
	let forward = matches!(
		movement,
		Movement::Down | Movement::PageDown | Movement::First
	);
	let search = |from: usize, forward: bool| -> Option<usize> {
		if forward {
			(from..count).find(|position| enabled(*position))
		} else {
			(0..=from).rev().find(|position| enabled(*position))
		}
	};
	// Nothing enabled further on: stay where it is, or look the other way from nowhere.
	search(target, forward)
		.or_else(|| active.filter(|at| enabled(*at)))
		.or_else(|| search(target, !forward))
}

/// How long a pause ends a typed prefix.
pub const TYPE_AHEAD_PAUSE: Duration = Duration::from_millis(1000);

/// Type-to-find: the letters typed so far, forgotten after a pause.
#[derive(Clone, Debug, Default)]
pub struct TypeAhead {
	buffer: String,
	last: Option<Instant>,
}

impl TypeAhead {
	/// The prefix typed so far.
	pub fn prefix(&self) -> &str {
		&self.buffer
	}

	/// Whether letters have been typed and the pause that forgets them has not passed at `now`:
	/// a space then belongs to the prefix instead of toggling the active row.
	pub fn is_active(&self, now: Instant) -> bool {
		!self.buffer.is_empty()
			&& self
				.last
				.is_some_and(|last| now.duration_since(last) <= TYPE_AHEAD_PAUSE)
	}

	/// Forgets what was typed.
	pub fn clear(&mut self) {
		self.buffer.clear();
		self.last = None;
	}

	/// Adds `typed` at time `now` and returns the position of the row to move to: the first row
	/// from the active one (or the one after it, for a repeated letter) whose label starts with
	/// the prefix. `label(position)` is the text of a row; `enabled` skips rows that cannot be
	/// chosen. Typing the same letter again walks through the rows that start with it.
	pub fn find(
		&mut self,
		typed: &str,
		now: Instant,
		count: usize,
		active: Option<usize>,
		label: &dyn Fn(usize) -> String,
		enabled: &dyn Fn(usize) -> bool,
	) -> Option<usize> {
		if self
			.last
			.is_some_and(|last| now.duration_since(last) > TYPE_AHEAD_PAUSE)
		{
			self.buffer.clear();
		}
		self.last = Some(now);
		let lowered = typed.to_lowercase();
		let repeated = !self.buffer.is_empty()
			&& self.buffer.chars().all(|c| lowered.starts_with(c))
			&& lowered.chars().count() == 1;
		self.buffer.push_str(&lowered);
		let prefix = if repeated {
			// "aaa" cycles through the rows that start with "a".
			self.buffer.chars().next().map(String::from)?
		} else {
			self.buffer.clone()
		};
		// A growing prefix may stay on the current row; a repeated letter moves on from it.
		let start = match (active, repeated) {
			(Some(at), false) => at,
			(Some(at), true) => at + 1,
			(None, _) => 0,
		};
		(0..count)
			.map(|step| (start + step) % count)
			.find(|position| {
				enabled(*position) && label(*position).to_lowercase().starts_with(&prefix)
			})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn ids(count: u64) -> Vec<ItemId> {
		(0..count).map(|index| index * 10).collect()
	}

	fn all(_: usize) -> bool {
		true
	}

	fn apply(
		selection: &Selection,
		mode: SelectMode,
		order: &[ItemId],
		gesture: Gesture,
	) -> Selection {
		selection.apply(mode, order, &all, gesture)
	}

	fn selected(selection: &Selection) -> Vec<ItemId> {
		selection.iter().collect()
	}

	#[test]
	fn single_mode_selects_what_is_clicked_or_moved_to() {
		let order = ids(5);
		let first = apply(
			&Selection::new(),
			SelectMode::Single,
			&order,
			Gesture::Click(2, Modifiers::NONE),
		);
		assert_eq!(selected(&first), vec![20]);
		let second = apply(
			&first,
			SelectMode::Single,
			&order,
			Gesture::Move(3, Modifiers::SHIFT),
		);
		assert_eq!(
			selected(&second),
			vec![30],
			"Shift does not extend a single"
		);
	}

	#[test]
	fn multi_click_replaces_ctrl_click_toggles() {
		let order = ids(5);
		let mut selection = Selection::new();
		selection = apply(
			&selection,
			SelectMode::Multi,
			&order,
			Gesture::Click(1, Modifiers::NONE),
		);
		selection = apply(
			&selection,
			SelectMode::Multi,
			&order,
			Gesture::Click(3, Modifiers::CTRL),
		);
		assert_eq!(selected(&selection), vec![10, 30]);
		selection = apply(
			&selection,
			SelectMode::Multi,
			&order,
			Gesture::Click(1, Modifiers::CTRL),
		);
		assert_eq!(
			selected(&selection),
			vec![30],
			"Ctrl on a selected row removes it"
		);
		selection = apply(
			&selection,
			SelectMode::Multi,
			&order,
			Gesture::Click(4, Modifiers::NONE),
		);
		assert_eq!(selected(&selection), vec![40]);
	}

	#[test]
	fn shift_click_selects_the_range_from_the_anchor_either_way() {
		let order = ids(8);
		let anchor = apply(
			&Selection::new(),
			SelectMode::Multi,
			&order,
			Gesture::Click(3, Modifiers::NONE),
		);
		let down = apply(
			&anchor,
			SelectMode::Multi,
			&order,
			Gesture::Click(6, Modifiers::SHIFT),
		);
		assert_eq!(selected(&down), vec![30, 40, 50, 60]);
		let up = apply(
			&anchor,
			SelectMode::Multi,
			&order,
			Gesture::Click(1, Modifiers::SHIFT),
		);
		assert_eq!(selected(&up), vec![10, 20, 30]);
		// A second Shift-click moves the end of the range; the anchor stays.
		let shrunk = apply(
			&down,
			SelectMode::Multi,
			&order,
			Gesture::Click(4, Modifiers::SHIFT),
		);
		assert_eq!(selected(&shrunk), vec![30, 40]);
		assert_eq!(shrunk.anchor(), Some(30));
	}

	#[test]
	fn ctrl_shift_click_adds_the_range_to_what_is_selected() {
		let order = ids(8);
		let mut selection = apply(
			&Selection::new(),
			SelectMode::Multi,
			&order,
			Gesture::Click(0, Modifiers::NONE),
		);
		selection = apply(
			&selection,
			SelectMode::Multi,
			&order,
			Gesture::Click(4, Modifiers::CTRL),
		);
		let both = Modifiers {
			shift: true,
			ctrl: true,
			..Modifiers::NONE
		};
		selection = apply(
			&selection,
			SelectMode::Multi,
			&order,
			Gesture::Click(6, both),
		);
		assert_eq!(selected(&selection), vec![0, 40, 50, 60]);
	}

	#[test]
	fn ranges_skip_disabled_rows_and_follow_the_order_shown() {
		let order = vec![70, 10, 50, 30];
		let enabled = |position: usize| position != 2;
		let anchor = Selection::single(70);
		let range = anchor.apply(
			SelectMode::Multi,
			&order,
			&enabled,
			Gesture::Click(3, Modifiers::SHIFT),
		);
		assert_eq!(selected(&range), vec![10, 30, 70]);
	}

	#[test]
	fn shift_with_no_anchor_starts_at_the_clicked_row() {
		let order = ids(4);
		let range = apply(
			&Selection::new(),
			SelectMode::Multi,
			&order,
			Gesture::Click(2, Modifiers::SHIFT),
		);
		assert_eq!(selected(&range), vec![20]);
	}

	#[test]
	fn arrows_select_and_ctrl_arrows_only_move() {
		let order = ids(5);
		let start = Selection::single(10);
		let moved = apply(
			&start,
			SelectMode::Multi,
			&order,
			Gesture::Move(2, Modifiers::NONE),
		);
		assert_eq!(selected(&moved), vec![20]);
		let ctrl = apply(
			&start,
			SelectMode::Multi,
			&order,
			Gesture::Move(3, Modifiers::CTRL),
		);
		assert_eq!(selected(&ctrl), vec![10], "Ctrl+Arrow leaves the selection");
		let extended = apply(
			&start,
			SelectMode::Multi,
			&order,
			Gesture::Move(3, Modifiers::SHIFT),
		);
		assert_eq!(selected(&extended), vec![10, 20, 30]);
	}

	#[test]
	fn space_toggles_and_ctrl_a_selects_every_enabled_row() {
		let order = ids(4);
		let toggled = apply(
			&Selection::new(),
			SelectMode::Multi,
			&order,
			Gesture::Toggle(1),
		);
		assert_eq!(selected(&toggled), vec![10]);
		let untoggled = apply(&toggled, SelectMode::Multi, &order, Gesture::Toggle(1));
		assert!(untoggled.is_empty());
		let enabled = |position: usize| position != 3;
		let everything =
			Selection::new().apply(SelectMode::Multi, &order, &enabled, Gesture::SelectAll);
		assert_eq!(selected(&everything), vec![0, 10, 20]);
		let single = apply(
			&Selection::single(10),
			SelectMode::Single,
			&order,
			Gesture::SelectAll,
		);
		assert_eq!(
			selected(&single),
			vec![10],
			"Ctrl+A does nothing in a single list"
		);
	}

	#[test]
	fn check_mode_toggles_ticks_and_arrows_only_move() {
		let order = ids(6);
		let mut ticks = apply(
			&Selection::new(),
			SelectMode::Check,
			&order,
			Gesture::Click(1, Modifiers::NONE),
		);
		ticks = apply(
			&ticks,
			SelectMode::Check,
			&order,
			Gesture::Click(3, Modifiers::NONE),
		);
		assert_eq!(selected(&ticks), vec![10, 30], "clicks accumulate");
		let moved = apply(
			&ticks,
			SelectMode::Check,
			&order,
			Gesture::Move(4, Modifiers::NONE),
		);
		assert_eq!(selected(&moved), vec![10, 30], "an arrow ticks nothing");
		let range = apply(
			&ticks,
			SelectMode::Check,
			&order,
			Gesture::Click(5, Modifiers::SHIFT),
		);
		assert_eq!(selected(&range), vec![10, 30, 40, 50]);
		let space = apply(&ticks, SelectMode::Check, &order, Gesture::Toggle(1));
		assert_eq!(selected(&space), vec![30]);
	}

	#[test]
	fn retain_drops_rows_that_left_the_data_and_the_anchor_with_them() {
		let mut selection = Selection::of([10, 20, 30]);
		selection.retain(|id| id != 30);
		assert_eq!(selected(&selection), vec![10, 20]);
		assert_eq!(selection.anchor(), None);
	}

	#[test]
	fn movement_steps_jumps_and_pages() {
		let count = 100;
		let step = |active: Option<usize>, movement| move_active(count, active, movement, 10, &all);
		assert_eq!(step(None, Movement::Down), Some(0));
		assert_eq!(step(None, Movement::Up), Some(99));
		assert_eq!(step(Some(5), Movement::Down), Some(6));
		assert_eq!(step(Some(5), Movement::Up), Some(4));
		assert_eq!(step(Some(0), Movement::Up), Some(0), "stops at the top");
		assert_eq!(
			step(Some(99), Movement::Down),
			Some(99),
			"stops at the bottom"
		);
		assert_eq!(step(Some(50), Movement::First), Some(0));
		assert_eq!(step(Some(50), Movement::Last), Some(99));
		assert_eq!(step(Some(50), Movement::PageDown), Some(60));
		assert_eq!(step(Some(95), Movement::PageDown), Some(99));
		assert_eq!(step(Some(3), Movement::PageUp), Some(0));
		assert_eq!(move_active(0, None, Movement::Down, 10, &all), None);
	}

	#[test]
	fn movement_skips_disabled_rows_and_stays_when_none_are_left() {
		let enabled = |position: usize| ![2, 3, 9].contains(&position);
		let step = |active, movement| move_active(10, Some(active), movement, 4, &enabled);
		assert_eq!(step(1, Movement::Down), Some(4));
		assert_eq!(step(4, Movement::Up), Some(1));
		assert_eq!(
			step(8, Movement::Down),
			Some(8),
			"nothing enabled below stays put"
		);
		assert_eq!(step(0, Movement::Last), Some(8));
		assert_eq!(move_active(3, None, Movement::Down, 1, &|_| false), None);
	}

	fn labels() -> Vec<&'static str> {
		vec![
			"Apache-2.0",
			"Apple",
			"BSD-3-Clause",
			"Boost",
			"MIT",
			"MPL-2.0",
		]
	}

	#[test]
	fn typing_finds_the_first_row_with_the_prefix_and_extends_it() {
		let names = labels();
		let label = |position: usize| names[position].to_string();
		let mut find = TypeAhead::default();
		let now = Instant::now();
		let first = find.find("b", now, names.len(), None, &label, &all);
		assert_eq!(first, Some(2));
		let longer = find.find("o", now, names.len(), first, &label, &all);
		assert_eq!(longer, Some(3), "\"bo\" moves to Boost");
		assert_eq!(find.prefix(), "bo");
	}

	#[test]
	fn repeating_a_letter_cycles_through_rows_that_start_with_it() {
		let names = labels();
		let label = |position: usize| names[position].to_string();
		let mut find = TypeAhead::default();
		let now = Instant::now();
		let one = find.find("a", now, names.len(), None, &label, &all);
		assert_eq!(one, Some(0));
		let two = find.find("a", now, names.len(), one, &label, &all);
		assert_eq!(two, Some(1));
		let three = find.find("a", now, names.len(), two, &label, &all);
		assert_eq!(three, Some(0), "wraps round");
	}

	#[test]
	fn a_pause_forgets_the_prefix_and_disabled_rows_are_skipped() {
		let names = labels();
		let label = |position: usize| names[position].to_string();
		let mut find = TypeAhead::default();
		let now = Instant::now();
		find.find("m", now, names.len(), None, &label, &all);
		let later = now + TYPE_AHEAD_PAUSE + Duration::from_millis(1);
		let found = find.find("a", later, names.len(), Some(4), &label, &all);
		assert_eq!(found, Some(0), "\"a\", not \"ma\"");
		let no_apache = |position: usize| position != 0;
		let skipped = TypeAhead::default().find("a", later, names.len(), None, &label, &no_apache);
		assert_eq!(skipped, Some(1));
		assert_eq!(
			TypeAhead::default().find("z", later, names.len(), None, &label, &all),
			None
		);
	}
}
