// Widget ids and the path-and-key identity of widget state.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Widget ids and the path-and-key identity of widget state.
//!
//! A view is rebuilt after every message, so a widget's identity cannot be an object. It is its
//! path from the root: each step is the child's index, or its key when the view gave it one with
//! [`Element::key`](crate::element::Element::key). The same path gives the same [`WidgetId`] on
//! every rebuild, which is how focus, carets, scroll offsets and open menus survive.
//!
//! Give a key to children that can be reordered, inserted or removed (list rows), so their state
//! follows them. Two siblings with the same key share an id and therefore share state.

use std::hash::{BuildHasherDefault, Hash, Hasher};

/// The identity of one widget: a hash of its path from the root.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WidgetId(pub(crate) u64);

/// Ids start with the top bit set, so they never meet the window node's accessibility id.
const TAG: u64 = 1 << 63;

impl WidgetId {
	/// The id of the root of every tree.
	pub const ROOT: WidgetId = WidgetId(TAG | 0x6c69_6e74_656c);

	/// The raw number, for the accessibility tree and for logs.
	pub const fn get(self) -> u64 {
		self.0
	}

	/// The id of the child at `index`, when it has no key.
	pub fn child(self, index: usize) -> WidgetId {
		WidgetId(mix(self.0, index as u64, 0x69))
	}

	/// The id of the child that carries `key`. The same key gives the same id wherever the child
	/// sits among its siblings.
	pub fn keyed(self, key: u64) -> WidgetId {
		WidgetId(mix(self.0, key, 0x6b))
	}

	/// An id for a part of this widget that is not a child (the text run inside a text field), so
	/// it can have its own accessibility node.
	pub fn part(self, part: u64) -> WidgetId {
		WidgetId(mix(self.0, part, 0x70))
	}
}

/// Hashes anything into the number a keyed child uses.
pub fn key_of(key: impl Hash) -> u64 {
	let mut hasher = Fnv::default();
	key.hash(&mut hasher);
	hasher.finish()
}

fn mix(parent: u64, value: u64, tag: u8) -> u64 {
	let mut hasher = Fnv::default();
	hasher.write_u64(parent);
	hasher.write_u8(tag);
	hasher.write_u64(value);
	hasher.finish() | TAG
}

/// FNV-1a, which is stable across runs and machines (the default hasher is not), so an id in a
/// golden is the same everywhere.
pub(crate) struct Fnv(u64);

impl Default for Fnv {
	fn default() -> Self {
		Fnv(0xcbf2_9ce4_8422_2325)
	}
}

impl Hasher for Fnv {
	fn finish(&self) -> u64 {
		// One round of finalising so ids differing in a low bit do not cluster.
		let mut value = self.0;
		value ^= value >> 33;
		value = value.wrapping_mul(0xff51_afd7_ed55_8ccd);
		value ^= value >> 33;
		value
	}

	fn write(&mut self, bytes: &[u8]) {
		for byte in bytes {
			self.0 ^= u64::from(*byte);
			self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
		}
	}
}

/// Passes an id through as its own hash: ids are already well mixed.
#[derive(Default)]
pub(crate) struct IdHasher(u64);

impl Hasher for IdHasher {
	fn finish(&self) -> u64 {
		self.0
	}

	fn write(&mut self, bytes: &[u8]) {
		for byte in bytes {
			self.0 = self.0.rotate_left(8) ^ u64::from(*byte);
		}
	}

	fn write_u64(&mut self, value: u64) {
		self.0 = value;
	}
}

/// A hash map keyed by [`WidgetId`] that does not hash the key again.
pub(crate) type IdMap<V> = std::collections::HashMap<WidgetId, V, BuildHasherDefault<IdHasher>>;

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_same_path_gives_the_same_id() {
		let first = WidgetId::ROOT.child(2).child(0);
		let again = WidgetId::ROOT.child(2).child(0);
		assert_eq!(first, again);
		assert_ne!(first, WidgetId::ROOT.child(2).child(1));
		assert_ne!(first, WidgetId::ROOT.child(3).child(0));
	}

	#[test]
	fn a_key_follows_the_child_not_its_position() {
		let key = key_of("row-7");
		assert_eq!(WidgetId::ROOT.keyed(key), WidgetId::ROOT.keyed(key));
		assert_ne!(WidgetId::ROOT.keyed(key), WidgetId::ROOT.child(0));
		assert_ne!(
			WidgetId::ROOT.keyed(key),
			WidgetId::ROOT.keyed(key_of("row-8"))
		);
	}

	#[test]
	fn ids_are_stable_numbers() {
		// A change here changes every id in every golden.
		assert_eq!(WidgetId::ROOT.child(0).get(), 0x9a71_e319_ba84_5154);
	}

	#[test]
	fn every_id_has_the_top_bit() {
		assert!(WidgetId::ROOT.child(5).get() & TAG != 0);
		assert!(WidgetId::ROOT.part(1).get() & TAG != 0);
	}
}
