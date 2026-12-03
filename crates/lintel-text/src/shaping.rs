// Shaping through parley, with the measurement cache.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Shaping through parley, with the shaping cache.
//!
//! [`TextSystem`] owns the font and layout contexts behind a mutex, so it can be shared by
//! reference (core's `TextMeasure::measure` takes `&self`). Shaped text is cached by text, style
//! and wrap width, and handed out as `Arc<ShapedText>`: the layout, its size, and the caret,
//! selection and glyph-run queries on it.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard};

use parley::{
	Alignment, AlignmentOptions, BaseDirection, FontFamily, Layout, LayoutContext, LineHeight,
	StyleProperty,
};

use crate::fonts::{Face, FontOptions, font_context};
use parley::FontContext;

/// How many shaped texts one cache generation holds before the older generation is dropped.
pub const CACHE_GENERATION_SIZE: usize = 4096;

/// The paragraph's base direction. `Auto` follows the first strong character; a host with a
/// right-to-left locale passes `Rtl` for text with no strong character (numbers, punctuation).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Direction {
	/// First strong character decides.
	#[default]
	Auto,
	/// Left to right.
	Ltr,
	/// Right to left.
	Rtl,
}

/// Where lines sit in the layout's width. `Start` and `End` follow the paragraph's direction, so a
/// right-to-left paragraph with `Start` is flush right.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextAlign {
	/// The start edge of the paragraph's direction.
	#[default]
	Start,
	/// The end edge of the paragraph's direction.
	End,
	/// Centred.
	Center,
}

/// Everything about how a piece of text looks except its colour.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct TextStyle {
	/// The house font stack.
	pub face: Face,
	/// The size in logical pixels.
	pub size: f32,
	/// The line height as a multiple of the size, or `None` for the font's own line height.
	pub line_height: Option<f32>,
	/// Line alignment, applied when there is a wrap width.
	pub align: TextAlign,
	/// The paragraph's base direction.
	pub direction: Direction,
}

impl TextStyle {
	/// A style in `face` at `size` logical pixels, with the font's own line height.
	pub const fn new(face: Face, size: f32) -> TextStyle {
		TextStyle {
			face,
			size,
			line_height: None,
			align: TextAlign::Start,
			direction: Direction::Auto,
		}
	}

	/// The house body style: Inter at 13 px, line height 1.45 as the Studio uses.
	pub const fn body() -> TextStyle {
		TextStyle {
			face: Face::Body,
			size: 13.0,
			line_height: Some(1.45),
			align: TextAlign::Start,
			direction: Direction::Auto,
		}
	}

	/// Returns the style with `line_height` (a multiple of the size).
	pub const fn with_line_height(mut self, line_height: f32) -> TextStyle {
		self.line_height = Some(line_height);
		self
	}

	/// Returns the style with `align`.
	pub const fn with_align(mut self, align: TextAlign) -> TextStyle {
		self.align = align;
		self
	}

	/// Returns the style with `direction`.
	pub const fn with_direction(mut self, direction: Direction) -> TextStyle {
		self.direction = direction;
		self
	}

	fn key(&self) -> StyleKey {
		StyleKey {
			face: self.face,
			size: self.size.to_bits(),
			line_height: self.line_height.map(f32::to_bits),
			align: self.align,
			direction: self.direction,
		}
	}
}

impl Default for TextStyle {
	fn default() -> TextStyle {
		TextStyle::body()
	}
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
struct StyleKey {
	face: Face,
	size: u32,
	line_height: Option<u32>,
	align: TextAlign,
	direction: Direction,
}

/// Text that has been shaped and broken into lines, with its size.
///
/// Coordinates are logical pixels from the layout's top-left corner. The caret, selection, bidi
/// and glyph-run queries are methods on this type in their own modules.
pub struct ShapedText {
	pub(crate) layout: Layout<()>,
	text: Box<str>,
	style: TextStyle,
	max_width: Option<f32>,
	width: f32,
	height: f32,
}

impl std::fmt::Debug for ShapedText {
	fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		formatter
			.debug_struct("ShapedText")
			.field("text", &self.text)
			.field("style", &self.style)
			.field("max_width", &self.max_width)
			.field("width", &self.width)
			.field("height", &self.height)
			.finish()
	}
}

impl ShapedText {
	/// The text that was shaped.
	pub fn text(&self) -> &str {
		&self.text
	}

	/// The style it was shaped with.
	pub fn style(&self) -> TextStyle {
		self.style
	}

	/// The wrap width it was broken at, if any.
	pub fn max_width(&self) -> Option<f32> {
		self.max_width
	}

	/// The width of the widest line, in logical pixels.
	pub fn width(&self) -> f32 {
		self.width
	}

	/// The height of all lines, in logical pixels.
	pub fn height(&self) -> f32 {
		self.height
	}

	/// The number of lines.
	pub fn line_count(&self) -> usize {
		self.layout.len()
	}

	/// Whether the paragraph as a whole runs right to left.
	pub fn is_rtl(&self) -> bool {
		self.layout.is_rtl()
	}

	/// The parley layout, for callers that need more than this crate wraps.
	pub fn layout(&self) -> &Layout<()> {
		&self.layout
	}
}

/// Cache counters, for tests and the gallery's diagnostics.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
	/// Lookups answered from the cache.
	pub hits: u64,
	/// Lookups that shaped text.
	pub misses: u64,
	/// Texts held now, across both generations.
	pub entries: usize,
}

/// A map keyed by a precomputed hash, so a lookup needs no allocation: the entries compare their
/// own text and style.
type Bucket = Vec<Arc<ShapedText>>;
type Map = HashMap<u64, Bucket, BuildHasherDefault<PassThrough>>;

#[derive(Default)]
struct PassThrough(u64);

impl Hasher for PassThrough {
	fn finish(&self) -> u64 {
		self.0
	}

	fn write(&mut self, bytes: &[u8]) {
		// Only `write_u64` is used; keep a sane fallback.
		for byte in bytes {
			self.0 = self.0.rotate_left(8) ^ u64::from(*byte);
		}
	}

	fn write_u64(&mut self, value: u64) {
		self.0 = value;
	}
}

struct Inner {
	font_cx: FontContext,
	layout_cx: LayoutContext<()>,
	system_fallback: bool,
	current: Map,
	previous: Map,
	generation_size: usize,
	stats: CacheStats,
}

/// The text engine: fonts, shaping and the cache. Share it by reference; it locks internally.
pub struct TextSystem {
	inner: Mutex<Inner>,
}

impl std::fmt::Debug for TextSystem {
	fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		formatter.debug_struct("TextSystem").finish_non_exhaustive()
	}
}

impl Default for TextSystem {
	fn default() -> TextSystem {
		TextSystem::new(FontOptions::bundled_only())
	}
}

fn hash_of(text: &str, style: &StyleKey, max_width: Option<u32>) -> u64 {
	let mut hasher = DefaultHasher::new();
	text.hash(&mut hasher);
	style.hash(&mut hasher);
	max_width.hash(&mut hasher);
	hasher.finish()
}

fn matches(entry: &ShapedText, text: &str, style: &StyleKey, max_width: Option<u32>) -> bool {
	entry.text.as_ref() == text
		&& entry.style.key() == *style
		&& entry.max_width.map(f32::to_bits) == max_width
}

impl Inner {
	fn find(
		&mut self,
		hash: u64,
		text: &str,
		style: &StyleKey,
		max_width: Option<u32>,
	) -> Option<Arc<ShapedText>> {
		if let Some(found) = self
			.current
			.get(&hash)
			.and_then(|bucket| bucket.iter().find(|e| matches(e, text, style, max_width)))
		{
			return Some(Arc::clone(found));
		}
		let found = self
			.previous
			.get(&hash)
			.and_then(|bucket| bucket.iter().find(|e| matches(e, text, style, max_width)))
			.map(Arc::clone)?;
		// Promote: it is in use, so it survives the next generation swap.
		self.insert(hash, Arc::clone(&found));
		Some(found)
	}

	fn insert(&mut self, hash: u64, entry: Arc<ShapedText>) {
		if self.current.len() >= self.generation_size {
			self.previous = std::mem::take(&mut self.current);
		}
		self.current.entry(hash).or_default().push(entry);
	}

	fn shape(&mut self, text: &str, style: &TextStyle, max_width: Option<f32>) -> ShapedText {
		let mut builder = self
			.layout_cx
			.ranged_builder(&mut self.font_cx, text, 1.0, false);
		builder.push_default(StyleProperty::FontFamily(FontFamily::Source(
			style.face.stack(self.system_fallback).into(),
		)));
		builder.push_default(StyleProperty::FontSize(style.size));
		builder.push_default(StyleProperty::FontWeight(style.face.weight()));
		if let Some(multiple) = style.line_height {
			builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
				multiple,
			)));
		}
		builder.set_base_direction(match style.direction {
			Direction::Auto => BaseDirection::Auto,
			Direction::Ltr => BaseDirection::Ltr,
			Direction::Rtl => BaseDirection::Rtl,
		});
		let mut layout = builder.build(text);
		layout.set_alignment(
			match style.align {
				TextAlign::Start => Alignment::Start,
				TextAlign::End => Alignment::End,
				TextAlign::Center => Alignment::Center,
			},
			AlignmentOptions::default(),
		);
		layout.break_all_lines(max_width);
		let (width, height) = (layout.width(), layout.height());
		ShapedText {
			layout,
			text: text.into(),
			style: *style,
			max_width,
			width,
			height,
		}
	}
}

impl TextSystem {
	/// A text system over the bundled fonts, with the host's fonts only if `options` asks.
	pub fn new(options: FontOptions) -> TextSystem {
		TextSystem::with_generation_size(options, CACHE_GENERATION_SIZE)
	}

	/// As [`TextSystem::new`], with the cache generation size set (for tests of eviction).
	pub fn with_generation_size(options: FontOptions, generation_size: usize) -> TextSystem {
		TextSystem {
			inner: Mutex::new(Inner {
				font_cx: font_context(options),
				layout_cx: LayoutContext::new(),
				system_fallback: options.system_fallback(),
				current: Map::default(),
				previous: Map::default(),
				generation_size: generation_size.max(1),
				stats: CacheStats::default(),
			}),
		}
	}

	fn lock(&self) -> MutexGuard<'_, Inner> {
		// A panic while shaping leaves the contexts usable; carry on rather than poison every
		// later frame.
		self.inner
			.lock()
			.unwrap_or_else(|poisoned| poisoned.into_inner())
	}

	/// Shapes `text` in `style`, wrapping at `max_width` if given. Answered from the cache when the
	/// same text, style and width were shaped before.
	pub fn shape(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> Arc<ShapedText> {
		let max_width = max_width.map(sanitise_width);
		let mut inner = self.lock();
		inner.shape_cached(text, style, max_width)
	}

	/// The size of `text` in `style` within `max_width`, as core's layout wants it: the width
	/// rounded up to a whole pixel (and never past `max_width`) so a box this wide never clips or
	/// re-wraps its text, and the height of its lines. Empty text is one line high and no wide.
	///
	/// Text that fits on one line shares the cache entry of its unwrapped shaping, so measuring
	/// the same label at many widths shapes it once.
	pub fn measure(&self, text: &str, style: &TextStyle, max_width: Option<f32>) -> (f32, f32) {
		let max_width = max_width.map(sanitise_width);
		let measure_style = TextStyle {
			// Alignment never changes the size, so every alignment shares one entry.
			align: TextAlign::Start,
			..*style
		};
		let mut inner = self.lock();
		if text.is_empty() {
			let line = inner.shape_cached(" ", &measure_style, None);
			return (0.0, line.height.ceil());
		}
		if let Some(limit) = max_width {
			let natural = inner.shape_cached(text, &measure_style, None);
			if natural.width <= limit && natural.line_count() == 1 {
				return round_size(natural.width, natural.height, max_width);
			}
		}
		let shaped = inner.shape_cached(text, &measure_style, max_width);
		round_size(shaped.width, shaped.height, max_width)
	}

	/// Cache hits, misses and size so far.
	pub fn cache_stats(&self) -> CacheStats {
		let inner = self.lock();
		CacheStats {
			entries: inner.current.values().map(Vec::len).sum::<usize>()
				+ inner.previous.values().map(Vec::len).sum::<usize>(),
			..inner.stats
		}
	}

	/// Forgets every cached shaping. Call after registering a font or changing the locale.
	pub fn clear_cache(&self) {
		let mut inner = self.lock();
		inner.current.clear();
		inner.previous.clear();
	}

	/// A measurer for `style`, which implements core's `TextMeasure`.
	pub fn measurer(&self, style: TextStyle) -> crate::measure::Measurer<'_> {
		crate::measure::Measurer::new(self, style)
	}
}

impl Inner {
	fn shape_cached(
		&mut self,
		text: &str,
		style: &TextStyle,
		max_width: Option<f32>,
	) -> Arc<ShapedText> {
		let key = style.key();
		let width_bits = max_width.map(f32::to_bits);
		let hash = hash_of(text, &key, width_bits);
		if let Some(found) = self.find(hash, text, &key, width_bits) {
			self.stats.hits += 1;
			return found;
		}
		self.stats.misses += 1;
		let shaped = Arc::new(self.shape(text, style, max_width));
		self.insert(hash, Arc::clone(&shaped));
		shaped
	}
}

/// A wrap width that is finite and not negative; a bad width wraps nowhere rather than panicking.
fn sanitise_width(width: f32) -> f32 {
	if width.is_nan() {
		f32::MAX
	} else {
		width.max(0.0)
	}
}

fn round_size(width: f32, height: f32, max_width: Option<f32>) -> (f32, f32) {
	let rounded = width.ceil();
	let rounded = match max_width {
		Some(limit) if rounded > limit && width <= limit => limit,
		_ => rounded,
	};
	(rounded, height.ceil())
}
