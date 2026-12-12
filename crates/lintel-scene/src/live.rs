// Live images: pictures changed a band of rows at a time.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Live images: a picture the app changes a part of at a time (scan rows arriving, a live adjusted
//! preview), which the backends update without starting over.
//!
//! A [`LiveImage`] keeps a never-reused id, a generation that each write bumps and the row bands
//! the last [`HISTORY`] writes touched. [`LiveImage::image`] gives an [`Image`] snapshot that shares
//! the pixels and carries a [`LiveTag`] with the id, the generation and those bands, so a backend
//! that last saw generation 40 can ask which rows changed since and prepare only those.
//!
//! The pixels are copy on write, with one spare buffer. A write while a snapshot still holds the
//! current buffer moves to the spare when nothing holds it any more, copying the current pixels
//! into it first unless the write covers the whole image. A picture rewritten many times a second
//! therefore swaps between two buffers and allocates nothing once both exist.
//!
//! An [`Image`]'s pixels are an `Arc<[u8]>`, whose length is its allocation, so a buffer is reused
//! by [`LiveImage::resize`] only when the new size has the same number of bytes; any other size
//! allocates one new buffer.

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::image::{Image, premultiplied};

/// How many generations of changes a live image remembers. A backend further behind than this
/// prepares the whole image again.
pub const HISTORY: usize = 32;

/// Ids are never reused within a process.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// The rows one generation changed.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
struct Change {
	generation: u64,
	first: u32,
	end: u32,
}

/// What a backend needs to update its copy of a live image: which image it is, which generation
/// the snapshot is and which rows changed in the last [`HISTORY`] generations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveTag {
	/// The live image's id, never reused.
	pub id: u64,
	/// The generation the snapshot was taken at. Every write is a new generation.
	pub generation: u64,
	history: [Change; HISTORY],
}

impl LiveTag {
	/// The rows that changed after generation `since`, as sorted, separate bands, or `None` when
	/// that is more than [`HISTORY`] generations ago and the whole image must be prepared again.
	/// A `since` at or past this tag's generation has no changed rows.
	pub fn changed_since(&self, since: u64) -> Option<RowBands> {
		let mut bands = RowBands::default();
		if since >= self.generation {
			return Some(bands);
		}
		if self.generation - since > HISTORY as u64 {
			return None;
		}
		for generation in since + 1..=self.generation {
			let change = self.history[(generation - 1) as usize % HISTORY];
			if change.generation != generation {
				return None;
			}
			bands.add(change.first, change.end);
		}
		Some(bands)
	}
}

/// Row bands, sorted and merged where they overlap or touch. At most [`HISTORY`] of them, kept
/// inline so asking for them allocates nothing.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct RowBands {
	bands: [(u32, u32); HISTORY],
	len: usize,
}

impl RowBands {
	/// Adds the rows `first..end`, merging with the bands it overlaps or touches. Never more than
	/// [`HISTORY`] rows of bands are added to one set, so the array cannot overflow.
	fn add(&mut self, first: u32, end: u32) {
		if first >= end {
			return;
		}
		// Insert in order of start, then fold neighbours that overlap or touch into one.
		let mut at = self.len;
		while at > 0 && self.bands[at - 1].0 > first {
			self.bands[at] = self.bands[at - 1];
			at -= 1;
		}
		self.bands[at] = (first, end);
		self.len += 1;
		let mut kept = 0;
		for index in 1..self.len {
			let (a, b) = self.bands[index];
			if a <= self.bands[kept].1 {
				self.bands[kept].1 = self.bands[kept].1.max(b);
			} else {
				kept += 1;
				self.bands[kept] = (a, b);
			}
		}
		self.len = kept + 1;
	}

	/// The bands, in order from the top.
	pub fn iter(&self) -> impl Iterator<Item = Range<u32>> + '_ {
		self.bands[..self.len].iter().map(|(a, b)| *a..*b)
	}

	/// Whether no row changed.
	pub fn is_empty(&self) -> bool {
		self.len == 0
	}

	/// How many rows the bands hold in all.
	pub fn rows(&self) -> u32 {
		self.iter().map(|band| band.end - band.start).sum()
	}
}

/// A picture the app changes a part of at a time.
///
/// Pixels are straight RGBA8 on the way in and premultiplied inside. See the module documentation
/// for the generation, the history and the spare buffer.
#[derive(Debug)]
pub struct LiveImage {
	id: u64,
	width: u32,
	height: u32,
	pixels: Arc<[u8]>,
	spare: Option<Arc<[u8]>>,
	generation: u64,
	history: [Change; HISTORY],
}

/// The byte count of a `width` by `height` image.
fn byte_len(width: u32, height: u32) -> usize {
	(width as usize)
		.checked_mul(height as usize)
		.and_then(|pixels| pixels.checked_mul(4))
		.expect("a live image's size fits in memory")
}

impl LiveImage {
	/// An image of `width` by `height` pixels, every pixel `fill` (straight RGBA).
	pub fn new(width: u32, height: u32, fill: [u8; 4]) -> LiveImage {
		let mut image = LiveImage {
			id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
			width,
			height,
			pixels: std::iter::repeat_n(0_u8, byte_len(width, height)).collect(),
			spare: None,
			generation: 0,
			history: [Change::default(); HISTORY],
		};
		image.fill_all(fill);
		image
	}

	/// The id, never reused in this process. It is the same after [`resize`](LiveImage::resize).
	pub fn id(&self) -> u64 {
		self.id
	}

	/// Width in pixels.
	pub fn width(&self) -> u32 {
		self.width
	}

	/// Height in pixels.
	pub fn height(&self) -> u32 {
		self.height
	}

	/// The generation: 0 when made, and one more for every write that changed something.
	pub fn generation(&self) -> u64 {
		self.generation
	}

	/// Writes whole rows of straight RGBA8, premultiplying them on the way in, starting at
	/// `first_row`. Returns the rows written. A trailing part of a row is ignored, and rows past the
	/// bottom are cut off. Nothing written (no whole row, or `first_row` at or past the bottom)
	/// changes nothing and does not bump the generation.
	pub fn write_rows(&mut self, first_row: u32, straight: &[u8]) -> Range<u32> {
		let stride = self.width as usize * 4;
		if stride == 0 || first_row >= self.height {
			return first_row..first_row;
		}
		let rows = (straight.len() / stride).min((self.height - first_row) as usize) as u32;
		if rows == 0 {
			return first_row..first_row;
		}
		let end = first_row + rows;
		self.make_writable(self.pixels.len(), rows == self.height);
		let at = first_row as usize * stride;
		let target = self.bytes_mut();
		for (to, from) in target[at..at + rows as usize * stride]
			.as_chunks_mut::<4>()
			.0
			.iter_mut()
			.zip(straight.as_chunks::<4>().0)
		{
			*to = premultiplied(*from);
		}
		self.record(first_row, end);
		first_row..end
	}

	/// Writes the rectangle `(x, y, width, height)` from `straight`, `width * height` pixels of
	/// straight RGBA8 in rows of `width`, premultiplying on the way in. A rectangle that reaches
	/// past the image is cut off at its edge; the changed rows are recorded as whole rows. A byte
	/// count that is not `width * height * 4`, an empty rectangle or one wholly outside the image
	/// writes nothing and does not bump the generation.
	pub fn write_rect(&mut self, rect: (u32, u32, u32, u32), straight: &[u8]) {
		let (x, y, width, height) = rect;
		let wanted = (width as usize)
			.checked_mul(height as usize)
			.and_then(|pixels| pixels.checked_mul(4));
		if width == 0
			|| height == 0
			|| x >= self.width
			|| y >= self.height
			|| wanted != Some(straight.len())
		{
			return;
		}
		let columns = width.min(self.width - x) as usize;
		let rows = height.min(self.height - y);
		let whole = columns == self.width as usize && rows == self.height;
		self.make_writable(self.pixels.len(), whole);
		let stride = self.width as usize * 4;
		let source_stride = width as usize * 4;
		let target = self.bytes_mut();
		for row in 0..rows as usize {
			let to = (y as usize + row) * stride + x as usize * 4;
			let from = row * source_stride;
			for (to, from) in target[to..to + columns * 4]
				.as_chunks_mut::<4>()
				.0
				.iter_mut()
				.zip(straight[from..from + columns * 4].as_chunks::<4>().0)
			{
				*to = premultiplied(*from);
			}
		}
		self.record(y, y + rows);
	}

	/// Changes the size to `width` by `height`, every pixel `fill` (straight RGBA), keeping the id.
	/// All rows count as changed. A buffer of the same byte count is reused, the current one when no
	/// snapshot holds it and the spare when none holds that; any other size allocates a buffer.
	pub fn resize(&mut self, width: u32, height: u32, fill: [u8; 4]) {
		self.width = width;
		self.height = height;
		self.make_writable(byte_len(width, height), false);
		self.fill_all(fill);
		self.record(0, height);
	}

	/// A snapshot: an [`Image`] that shares the pixels and carries the id, the generation and the
	/// recent changes. It allocates the small tag, not the pixels.
	pub fn image(&self) -> Image {
		Image {
			width: self.width,
			height: self.height,
			pixels: self.pixels.clone(),
			live: Some(Arc::new(LiveTag {
				id: self.id,
				generation: self.generation,
				history: self.history,
			})),
		}
	}

	fn bytes_mut(&mut self) -> &mut [u8] {
		Arc::get_mut(&mut self.pixels).expect("make_writable left the pixels unshared")
	}

	/// Leaves `self.pixels` a buffer of `len` bytes that nothing else holds. The current buffer
	/// stays when it is that, else the spare is switched in, else a new one is allocated. The
	/// buffer put aside becomes the spare. With `whole` false the contents come across: copied from
	/// the current buffer when the length is the same.
	fn make_writable(&mut self, len: usize, overwritten: bool) {
		let reusable =
			|buffer: &mut Arc<[u8]>| buffer.len() == len && Arc::get_mut(buffer).is_some();
		if reusable(&mut self.pixels) {
			return;
		}
		let keep = !overwritten && self.pixels.len() == len;
		if let Some(mut spare) = self.spare.take_if(reusable) {
			if keep {
				Arc::get_mut(&mut spare)
					.expect("the spare was just checked")
					.copy_from_slice(&self.pixels);
			}
			self.spare = Some(std::mem::replace(&mut self.pixels, spare));
			return;
		}
		let fresh: Arc<[u8]> = if keep {
			Arc::from(&self.pixels[..])
		} else {
			std::iter::repeat_n(0_u8, len).collect()
		};
		self.spare = Some(std::mem::replace(&mut self.pixels, fresh));
	}

	fn fill_all(&mut self, fill: [u8; 4]) {
		let fill = premultiplied(fill);
		for pixel in self.bytes_mut().as_chunks_mut::<4>().0 {
			*pixel = fill;
		}
	}

	/// Starts the next generation with the rows `first..end` changed.
	fn record(&mut self, first: u32, end: u32) {
		self.generation += 1;
		self.history[(self.generation - 1) as usize % HISTORY] = Change {
			generation: self.generation,
			first,
			end,
		};
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn rgba(width: u32, height: u32, seed: u8) -> Vec<u8> {
		(0..width * height * 4)
			.map(|n| (n as u8).wrapping_mul(7).wrapping_add(seed))
			.collect()
	}

	fn bands(tag: &LiveTag, since: u64) -> Vec<Range<u32>> {
		tag.changed_since(since)
			.expect("in history")
			.iter()
			.collect()
	}

	#[test]
	fn ids_are_never_reused() {
		let a = LiveImage::new(1, 1, [0; 4]);
		let b = LiveImage::new(1, 1, [0; 4]);
		assert_ne!(a.id(), b.id());
	}

	#[test]
	fn a_new_image_is_filled_and_premultiplied() {
		let live = LiveImage::new(2, 1, [200, 100, 50, 128]);
		let image = live.image();
		assert_eq!(&*image.pixels, &[100, 50, 25, 128, 100, 50, 25, 128]);
		assert_eq!(live.generation(), 0);
		let tag = image.live().expect("a snapshot is live");
		assert_eq!((tag.id, tag.generation), (live.id(), 0));
	}

	#[test]
	fn writing_rows_premultiplies_and_records_the_band() {
		let mut live = LiveImage::new(2, 4, [0; 4]);
		let rows = live.write_rows(
			1,
			&[
				200, 100, 50, 128, 255, 255, 255, 0, 10, 20, 30, 255, 1, 2, 3, 255,
			],
		);
		assert_eq!(rows, 1..3);
		assert_eq!(live.generation(), 1);
		let image = live.image();
		assert_eq!(&image.pixels[8..16], &[100, 50, 25, 128, 0, 0, 0, 0]);
		assert_eq!(&image.pixels[16..24], &[10, 20, 30, 255, 1, 2, 3, 255]);
		assert_eq!(&image.pixels[..8], &[0; 8]);
		assert_eq!(bands(image.live().unwrap(), 0), vec![1..3]);
	}

	#[test]
	fn rows_that_do_not_fit_are_cut_off_or_ignored() {
		let mut live = LiveImage::new(1, 2, [0; 4]);
		assert_eq!(live.write_rows(1, &rgba(1, 3, 0)), 1..2);
		assert_eq!(live.write_rows(2, &rgba(1, 1, 0)), 2..2);
		assert_eq!(live.write_rows(0, &[1, 2, 3]), 0..0);
		assert_eq!(live.generation(), 1);
	}

	#[test]
	fn writing_a_rectangle_touches_only_its_pixels() {
		let mut live = LiveImage::new(4, 3, [9, 9, 9, 255]);
		let patch = rgba(2, 2, 3);
		live.write_rect((1, 1, 2, 2), &patch);
		let image = live.image();
		let at = |x: usize, y: usize| &image.pixels[(y * 4 + x) * 4..(y * 4 + x) * 4 + 4];
		assert_eq!(at(0, 1), &[9, 9, 9, 255]);
		assert_eq!(at(3, 2), &[9, 9, 9, 255]);
		assert_eq!(
			at(1, 1),
			&premultiplied([patch[0], patch[1], patch[2], patch[3]])
		);
		assert_eq!(
			at(2, 2),
			&premultiplied([patch[12], patch[13], patch[14], patch[15]])
		);
		assert_eq!(bands(image.live().unwrap(), 0), vec![1..3]);
	}

	#[test]
	fn a_rectangle_past_the_edge_is_cut_and_a_bad_one_changes_nothing() {
		let mut live = LiveImage::new(3, 3, [0; 4]);
		live.write_rect((2, 2, 3, 3), &rgba(3, 3, 1));
		assert_eq!(live.generation(), 1);
		let image = live.image();
		let corner = &image.pixels[(2 * 3 + 2) * 4..];
		let source = rgba(3, 3, 1);
		assert_eq!(
			corner,
			&premultiplied([source[0], source[1], source[2], source[3]])
		);
		assert_eq!(bands(image.live().unwrap(), 0), vec![2..3]);
		live.write_rect((0, 0, 2, 2), &rgba(2, 2, 0)[..15]);
		live.write_rect((3, 0, 1, 1), &[1, 2, 3, 4]);
		live.write_rect((0, 0, 0, 1), &[]);
		assert_eq!(live.generation(), 1);
	}

	#[test]
	fn a_snapshot_is_not_changed_by_a_later_write() {
		let mut live = LiveImage::new(2, 2, [1, 2, 3, 255]);
		let before = live.image();
		let copy = before.pixels.to_vec();
		live.write_rows(0, &rgba(2, 2, 5));
		assert_eq!(&*before.pixels, &copy[..]);
		assert_ne!(&*live.image().pixels, &copy[..]);
		assert_eq!(before.live().unwrap().generation, 0);
	}

	#[test]
	fn bands_merge_where_they_touch_or_overlap_and_stay_sorted() {
		let mut live = LiveImage::new(1, 100, [0; 4]);
		for (first, rows) in [
			(50_u32, 5_usize),
			(10, 5),
			(55, 5),
			(12, 10),
			(90, 2),
			(0, 1),
		] {
			live.write_rows(first, &rgba(1, rows as u32, 0));
		}
		let image = live.image();
		assert_eq!(
			bands(image.live().unwrap(), 0),
			vec![0..1, 10..22, 50..60, 90..92]
		);
		assert_eq!(
			bands(image.live().unwrap(), 2),
			vec![0..1, 12..22, 55..60, 90..92]
		);
		assert_eq!(bands(image.live().unwrap(), 4), vec![0..1, 90..92]);
		assert_eq!(image.live().unwrap().changed_since(6).unwrap().rows(), 0);
	}

	#[test]
	fn a_backend_further_behind_than_the_history_must_start_again() {
		let mut live = LiveImage::new(1, 4, [0; 4]);
		for n in 0..HISTORY as u64 + 3 {
			live.write_rows((n % 4) as u32, &[1, 2, 3, 255]);
		}
		let image = live.image();
		let tag = image.live().unwrap();
		assert_eq!(tag.generation, HISTORY as u64 + 3);
		assert!(tag.changed_since(2).is_none());
		assert!(tag.changed_since(3).is_some());
		assert!(tag.changed_since(tag.generation + 5).unwrap().is_empty());
	}

	#[test]
	fn the_spare_buffer_is_reused_once_the_old_snapshot_is_dropped() {
		let mut live = LiveImage::new(8, 8, [0; 4]);
		let mut first = live.image();
		let a = Arc::as_ptr(&first.pixels).cast::<u8>();
		live.write_rect((0, 0, 1, 1), &[9, 9, 9, 255]);
		let second = live.image();
		let b = Arc::as_ptr(&second.pixels).cast::<u8>();
		assert_ne!(a, b, "a held buffer is never written");
		assert_eq!(first.pixels[0], 0);
		// The partial write kept the rest of the picture across.
		assert_eq!(second.pixels[4..], first.pixels[4..]);
		drop(first.clone());
		first = second;
		let mut seen = vec![a, b];
		for n in 0..6_u8 {
			live.write_rect((0, 0, 1, 1), &[n, 0, 0, 255]);
			let next = live.image();
			seen.push(Arc::as_ptr(&next.pixels).cast::<u8>());
			first = next;
		}
		drop(first);
		seen.sort();
		seen.dedup();
		assert_eq!(seen.len(), 2, "two buffers are all a steady stream needs");
	}

	#[test]
	fn a_buffer_nobody_holds_is_written_in_place() {
		let mut live = LiveImage::new(2, 2, [0; 4]);
		let before = Arc::as_ptr(&live.pixels).cast::<u8>();
		live.write_rows(0, &rgba(2, 2, 1));
		live.write_rows(0, &rgba(2, 2, 2));
		assert_eq!(Arc::as_ptr(&live.pixels).cast::<u8>(), before);
		assert!(live.spare.is_none());
	}

	#[test]
	fn resize_keeps_the_id_marks_everything_changed_and_fills() {
		let mut live = LiveImage::new(4, 4, [0; 4]);
		let id = live.id();
		live.write_rows(0, &rgba(4, 1, 1));
		live.resize(2, 8, [255, 0, 0, 255]);
		assert_eq!((live.id(), live.width(), live.height()), (id, 2, 8));
		let image = live.image();
		assert_eq!(image.pixels.len(), 2 * 8 * 4);
		assert!(
			image
				.pixels
				.as_chunks::<4>()
				.0
				.iter()
				.all(|p| p == &[255, 0, 0, 255])
		);
		assert_eq!(bands(image.live().unwrap(), 1), vec![0..8]);
	}

	#[test]
	fn resize_reuses_a_buffer_of_the_same_size_and_allocates_for_another() {
		let mut live = LiveImage::new(4, 4, [0; 4]);
		let held = live.image();
		live.resize(2, 8, [1, 1, 1, 255]);
		let moved = Arc::as_ptr(&live.pixels).cast::<u8>();
		assert_ne!(moved, Arc::as_ptr(&held.pixels).cast::<u8>());
		drop(held);
		// The first buffer is the spare, free again and the same size: it comes back.
		let held = live.image();
		live.resize(4, 4, [2, 2, 2, 255]);
		let spare_ptr = Arc::as_ptr(&live.pixels).cast::<u8>();
		assert_ne!(spare_ptr, Arc::as_ptr(&held.pixels).cast::<u8>());
		assert_eq!(live.image().pixels[0], 2);
		drop(held);
		assert_eq!(live.width() * live.height(), 16);
	}
}
