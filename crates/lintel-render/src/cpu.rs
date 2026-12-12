// The CPU backend: vello_cpu, presented through softbuffer.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The CPU backend: vello_cpu, presented through softbuffer.
//!
//! [`CpuBackend`] draws a display list into a pixel buffer. It has two modes:
//!
//! - [`CpuMode::Golden`] uses the f32 pipeline at vello_cpu's baseline SIMD level, single
//!   threaded, so the bytes are the same on every CPU and every machine. Goldens and the GPU
//!   parity check use it.
//! - [`CpuMode::Fast`] uses the u8 pipeline and the best SIMD the CPU has. Windows use it.
//!
//! [`Presenter`] puts a finished [`Frame`] in a window through softbuffer.

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;

use lintel_scene::image::{Image, ImageFilter, LiveTag, NineSlice};
use lintel_scene::{Brush, DisplayList, Insets, Item, Rect, Shape};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use vello_cpu::kurbo::{Affine, Cap, Join, Shape as _, Stroke};
use vello_cpu::peniko::{self, ImageAlphaType, ImageFormat};
use vello_cpu::{
	ImageSource, Level, PaintType, PixelMetadata, Pixmap, RasterizerSettings, RenderContext,
	RenderMode, RenderSettings, Resources,
};

use crate::backend::{Backend, BackendKind, Frame, RenderError, Target};

/// How closely curves are flattened, in logical pixels.
const TOLERANCE: f64 = 0.05;

/// How many decoded images the backend keeps before it starts again.
const IMAGE_CACHE_LIMIT: usize = 256;

/// An image not drawn in this many renders is dropped, so the limit is reached only by images that
/// are in use.
const STALE_AFTER: u64 = 120;

/// How the CPU backend rasterises.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CpuMode {
	/// The f32 pipeline with the baseline SIMD level: slower, and the same bytes on every CPU.
	/// Goldens use this.
	Golden,
	/// The u8 pipeline with the best SIMD the CPU has: for the screen.
	Fast,
}

/// What identifies a prepared image: the address of its bytes, its size, and then either, for a
/// nine-slice, its insets in whole image pixels (kind 1), or, for a plain image, the size it was
/// averaged down to (kind 0). A live image (kind 2) is keyed by its id alone, and by the size it was
/// averaged down to when that is smaller than itself, so a resize that keeps its drawn size keeps
/// its entry.
type ImageKey = (u64, u32, u32, [u32; 4], u8);

/// An image ready to draw. A nine-slice is cut into its nine cells so that sampling one cell never
/// reads its neighbour's pixels, which would soften the edge of a border.
#[derive(Clone)]
enum Prepared {
	Whole(Arc<Pixmap>),
	Cells([Option<Arc<Pixmap>>; 9]),
}

/// What a live image's entry was made from: the generation, and the size of the source.
struct LiveState {
	generation: u64,
	source: (u32, u32),
}

/// A prepared image kept for the next frame, with the source bytes it was made from so the cache
/// key (their address) cannot be reused while it lives. A live image has no source to hold: its
/// key is its id.
struct Cached {
	_source: Option<Arc<[u8]>>,
	prepared: Prepared,
	/// The render that last drew it.
	last_used: u64,
	live: Option<LiveState>,
}

fn key_of(image: &Image, insets: Option<Insets>) -> ImageKey {
	let whole = |value: f64| value.round().max(0.0) as u32;
	(
		Arc::as_ptr(&image.pixels).cast::<u8>() as usize as u64,
		image.width,
		image.height,
		insets.map_or([0; 4], |i| {
			[whole(i.x0), whole(i.y0), whole(i.x1), whole(i.y1)]
		}),
		1,
	)
}

/// The key of a plain image drawn at `shrunk` pixels, which is its own size when it is not shrunk.
fn key_of_whole(image: &Image, shrunk: (u32, u32)) -> ImageKey {
	(
		Arc::as_ptr(&image.pixels).cast::<u8>() as usize as u64,
		image.width,
		image.height,
		[shrunk.0, shrunk.1, 0, 0],
		0,
	)
}

/// The CPU backend.
pub struct CpuBackend {
	mode: CpuMode,
	context: Option<RenderContext>,
	resources: Resources,
	pixmap: Pixmap,
	images: HashMap<ImageKey, Cached>,
	drawn: bool,
	/// How many renders have started.
	frame: u64,
	/// How many output rows of live images have been prepared.
	rows_prepared: u64,
}

impl CpuBackend {
	/// A backend in `mode`.
	pub fn new(mode: CpuMode) -> CpuBackend {
		CpuBackend {
			mode,
			context: None,
			resources: Resources::new(),
			pixmap: Pixmap::new(1, 1),
			images: HashMap::new(),
			drawn: false,
			frame: 0,
			rows_prepared: 0,
		}
	}

	/// A backend for goldens: the same bytes everywhere.
	pub fn golden() -> CpuBackend {
		CpuBackend::new(CpuMode::Golden)
	}

	/// A backend for the screen.
	pub fn fast() -> CpuBackend {
		CpuBackend::new(CpuMode::Fast)
	}

	/// The mode this backend was made in.
	pub fn mode(&self) -> CpuMode {
		self.mode
	}

	/// The premultiplied RGBA bytes of the last frame, or `None` before the first.
	pub fn pixels(&self) -> Option<&[u8]> {
		self.drawn.then(|| self.pixmap.data_as_u8_slice())
	}

	/// How many prepared images the cache holds.
	pub fn cached_images(&self) -> usize {
		self.images.len()
	}

	/// How many output rows of live images the backend has prepared so far: a whole image counts
	/// all its rows, an update only the rows its changed bands reach.
	pub fn live_rows_prepared(&self) -> u64 {
		self.rows_prepared
	}

	/// The first half of drawing an image: readies it, and updates its cache entry, exactly as
	/// [`render`](Backend::render) does for an `Item::Image` of `width` by `height` logical pixels
	/// at `scale`, without drawing it. Returns whether the image could be prepared. It is the step
	/// the live image budget times and watches for allocations.
	pub fn prepare_image(
		&mut self,
		image: &Image,
		filter: ImageFilter,
		width: f64,
		height: f64,
		scale: f64,
	) -> bool {
		let shrunk = filter.resample_size(image, width, height, scale);
		self.prepare(image, None, shrunk).is_some()
	}

	/// Drops the entries not drawn in the last [`STALE_AFTER`] renders.
	fn sweep(&mut self) {
		let frame = self.frame;
		self.images
			.retain(|_, cached| frame - cached.last_used < STALE_AFTER);
	}

	/// Room for one more entry: stale ones go first, and everything goes only if that is not enough.
	fn make_room(&mut self) {
		if self.images.len() >= IMAGE_CACHE_LIMIT {
			self.sweep();
		}
		if self.images.len() >= IMAGE_CACHE_LIMIT {
			self.images.clear();
		}
	}

	/// Readies an image for drawing: a plain image averaged down to `shrunk` pixels (its own size
	/// when it is not shrunk), or a nine-slice cut along `insets`.
	fn prepare(
		&mut self,
		image: &Image,
		insets: Option<Insets>,
		shrunk: (u32, u32),
	) -> Option<Prepared> {
		if insets.is_none()
			&& let Some(tag) = image.live()
		{
			return self.prepare_live(image, tag, shrunk);
		}
		let key = match insets {
			Some(_) => key_of(image, insets),
			None => key_of_whole(image, shrunk),
		};
		if let Some(cached) = self.images.get_mut(&key) {
			cached.last_used = self.frame;
			return Some(cached.prepared.clone());
		}
		let prepared = match insets {
			None if shrunk == (image.width, image.height) => {
				Prepared::Whole(Arc::new(to_pixmap(image)?))
			}
			None => Prepared::Whole(Arc::new(to_pixmap(&image.downscaled(shrunk.0, shrunk.1)?)?)),
			Some(_) => Prepared::Cells(cut_cells(image, key.3)?),
		};
		self.make_room();
		self.images.insert(
			key,
			Cached {
				_source: Some(image.pixels.clone()),
				prepared: prepared.clone(),
				last_used: self.frame,
				live: None,
			},
		);
		Some(prepared)
	}

	/// Readies a live image drawn at `shrunk` pixels. Its one entry is updated in place: only the
	/// output rows the changed bands reach are prepared again, when the entry is the same shape
	/// and not more than the history behind; otherwise the whole picture is.
	fn prepare_live(
		&mut self,
		image: &Image,
		tag: &LiveTag,
		shrunk: (u32, u32),
	) -> Option<Prepared> {
		let own = (image.width, image.height);
		let (width, height) = (u16::try_from(shrunk.0).ok()?, u16::try_from(shrunk.1).ok()?);
		if width == 0 || height == 0 || image.pixels.len() != own.0 as usize * own.1 as usize * 4 {
			return None;
		}
		let class = if shrunk == own {
			[0; 2]
		} else {
			[shrunk.0, shrunk.1]
		};
		let key = (tag.id, 0, 0, [class[0], class[1], 0, 0], 2);
		let frame = self.frame;
		if let Some(cached) = self.images.get_mut(&key) {
			cached.last_used = frame;
			if let (Some(state), Prepared::Whole(pixmap)) = (&mut cached.live, &mut cached.prepared)
			{
				let same_shape =
					state.source == own && (pixmap.width(), pixmap.height()) == (width, height);
				if same_shape && state.generation == tag.generation {
					return Some(Prepared::Whole(pixmap.clone()));
				}
				let bands = if same_shape && state.generation < tag.generation {
					tag.changed_since(state.generation)
				} else {
					None
				};
				// A pixmap still held (a frame being drawn) is copied before it changes.
				let target = if bands.is_some() {
					Arc::make_mut(pixmap)
				} else {
					match Arc::get_mut(pixmap) {
						Some(target) => target,
						None => {
							*pixmap = Arc::new(Pixmap::new(width, height));
							Arc::get_mut(pixmap).expect("a new pixmap is not shared")
						}
					}
				};
				target.resize(width, height);
				self.rows_prepared += update_rows(target, image, shrunk, bands);
				*state = LiveState {
					generation: tag.generation,
					source: own,
				};
				return Some(Prepared::Whole(pixmap.clone()));
			}
		}
		let mut pixmap = Pixmap::new(width, height);
		self.rows_prepared += update_rows(&mut pixmap, image, shrunk, None);
		let prepared = Prepared::Whole(Arc::new(pixmap));
		self.make_room();
		self.images.insert(
			key,
			Cached {
				_source: None,
				prepared: prepared.clone(),
				last_used: frame,
				live: Some(LiveState {
					generation: tag.generation,
					source: own,
				}),
			},
		);
		Some(prepared)
	}
}

/// Writes into `pixmap`, which is `drawn` pixels, the rows of `image` (drawn at that size) that the
/// source row bands reach, or all of them with `None`. The pixels are the ones a full prepare
/// gives, byte for byte: a copy when the picture is drawn at its own size, else the same area
/// average. Returns how many output rows it wrote.
fn update_rows(
	pixmap: &mut Pixmap,
	image: &Image,
	drawn: (u32, u32),
	bands: Option<lintel_scene::image::RowBands>,
) -> u64 {
	pixmap.set_may_have_transparency(true);
	let source = (image.width, image.height);
	let out = pixmap.data_as_u8_slice_mut();
	let mut written = 0_u64;
	let mut start_at = 0_u32;
	let mut one = |rows: std::ops::Range<u32>| {
		if rows.is_empty() {
			return;
		}
		written += u64::from(rows.end - rows.start);
		if drawn == source {
			let stride = source.0 as usize * 4;
			let (from, to) = (rows.start as usize * stride, rows.end as usize * stride);
			out[from..to].copy_from_slice(&image.pixels[from..to]);
		} else {
			image.downscaled_rows(drawn.0, drawn.1, rows, out);
		}
	};
	match bands {
		None => one(0..drawn.1),
		Some(bands) => {
			for band in bands.iter() {
				// The output rows whose source rows meet the band, not repeating rows already done.
				let first =
					(u64::from(band.start) * u64::from(drawn.1) / u64::from(source.1)) as u32;
				let end = (u64::from(band.end) * u64::from(drawn.1)).div_ceil(u64::from(source.1));
				let end = (end as u32).min(drawn.1);
				let first = first.max(start_at);
				start_at = start_at.max(end);
				one(first..end);
			}
		}
	}
	written
}

impl Default for CpuBackend {
	fn default() -> Self {
		CpuBackend::fast()
	}
}

impl Backend for CpuBackend {
	fn kind(&self) -> BackendKind {
		BackendKind::Cpu
	}

	fn describe(&self) -> String {
		match self.mode {
			CpuMode::Golden => "CPU (golden)".to_string(),
			CpuMode::Fast => "CPU".to_string(),
		}
	}

	fn render(&mut self, list: &DisplayList, target: Target) -> Result<(), RenderError> {
		let bad = || RenderError::BadTarget {
			width: target.width,
			height: target.height,
		};
		let width = u16::try_from(target.width).map_err(|_| bad())?;
		let height = u16::try_from(target.height).map_err(|_| bad())?;
		if width == 0 || height == 0 || target.scale.is_nan() || target.scale <= 0.0 {
			return Err(bad());
		}

		let needs_new = self
			.context
			.as_ref()
			.is_none_or(|context| context.width() != width || context.height() != height);
		if needs_new {
			let level = match self.mode {
				CpuMode::Golden => Level::baseline(),
				CpuMode::Fast => Level::new(),
			};
			self.context = Some(RenderContext::new_with(
				width,
				height,
				RenderSettings {
					level,
					num_threads: 0,
				},
			));
			self.pixmap = Pixmap::new(width, height);
		}

		self.frame += 1;
		// Decode what the list needs first, so drawing does not need the cache.
		let mut pixmaps = HashMap::new();
		let scale = f64::from(target.scale);
		for item in list.items() {
			let (image, insets, shrunk) = match item {
				Item::Image {
					image,
					dest,
					filter,
				} => (
					image,
					None,
					filter.resample_size(image, dest.width(), dest.height(), scale),
				),
				Item::NineSlice { slice, .. } => (&slice.image, Some(slice.insets), (0, 0)),
				_ => continue,
			};
			if let Some(prepared) = self.prepare(image, insets, shrunk) {
				let key = match insets {
					Some(_) => key_of(image, insets),
					None => key_of_whole(image, shrunk),
				};
				pixmaps.insert(key, prepared);
			}
		}

		let render_mode = self.render_mode();
		let mut context = self.context.take().expect("the context was just made");
		context.reset();
		draw(
			&mut context,
			&mut self.resources,
			list,
			f64::from(target.scale),
			target.origin,
			&pixmaps,
		);
		context.flush();
		context.render_with(
			&mut self.pixmap,
			&mut self.resources,
			RasterizerSettings {
				render_mode,
				..Default::default()
			},
		);
		// The context keeps the pictures it was given until its next reset, which would hold every
		// live image's pixmap and make the next update copy it.
		context.reset();
		self.context = Some(context);
		self.drawn = true;
		self.sweep();
		Ok(())
	}

	fn read_frame(&mut self) -> Result<Frame, RenderError> {
		let pixels = self.pixels().ok_or(RenderError::NoFrame)?;
		Ok(Frame {
			width: u32::from(self.pixmap.width()),
			height: u32::from(self.pixmap.height()),
			rgba: pixels.to_vec(),
		})
	}
}

impl CpuBackend {
	fn render_mode(&self) -> RenderMode {
		match self.mode {
			CpuMode::Golden => RenderMode::OptimizeQuality,
			CpuMode::Fast => RenderMode::OptimizeSpeed,
		}
	}
}

/// A pixmap from an image of premultiplied RGBA8, or `None` if it is too big for one.
fn to_pixmap(image: &Image) -> Option<Pixmap> {
	let width = u16::try_from(image.width).ok()?;
	let height = u16::try_from(image.height).ok()?;
	Some(Pixmap::from_parts(
		image.pixels.to_vec(),
		width,
		height,
		PixelMetadata {
			may_have_transparency: true,
			alpha_type: ImageAlphaType::AlphaPremultiplied,
		},
	))
}

fn draw(
	context: &mut RenderContext,
	resources: &mut Resources,
	list: &DisplayList,
	scale: f64,
	origin: [f32; 2],
	pixmaps: &HashMap<ImageKey, Prepared>,
) {
	let base =
		Affine::translate((f64::from(origin[0]), f64::from(origin[1]))) * Affine::scale(scale);
	context.set_transform(base);
	let mut clips = 0_usize;
	let mut layers = 0_usize;
	for item in list.items() {
		match item {
			Item::Fill { shape, brush } => {
				if set_brush(context, brush) {
					fill(context, shape);
				}
			}
			Item::Stroke {
				shape,
				width,
				brush,
			} => {
				if set_brush(context, brush) {
					// Paths are icons and rules: round ends and joins. Boxes keep their corners.
					let stroke = match shape {
						Shape::Path(_) => Stroke::new(*width)
							.with_caps(Cap::Round)
							.with_join(Join::Round),
						_ => Stroke::new(*width),
					};
					context.set_stroke(stroke);
					match shape {
						Shape::Rect(rect) => context.stroke_rect(rect),
						Shape::RoundedRect(rect) => context.stroke_path(&rect.to_path(TOLERANCE)),
						Shape::Path(path) => context.stroke_path(path),
					}
				}
			}
			Item::Glyphs(run) => {
				if run.font.data.is_empty() || run.glyphs.is_empty() {
					continue;
				}
				if !set_brush(context, &run.brush) {
					continue;
				}
				context.set_transform(base * Affine::translate((run.origin.x, run.origin.y)));
				let glyphs = run.glyphs.iter().map(|glyph| vello_cpu::Glyph {
					id: glyph.id,
					x: glyph.x,
					y: glyph.y,
				});
				let _ = context
					.glyph_run(resources, &run.font)
					.font_size(run.size)
					.hint(false)
					.fill_glyphs(glyphs);
				context.set_transform(base);
			}
			Item::Image {
				image,
				dest,
				filter,
			} => {
				let shrunk = filter.resample_size(image, dest.width(), dest.height(), scale);
				let Some(Prepared::Whole(pixmap)) = pixmaps.get(&key_of_whole(image, shrunk))
				else {
					continue;
				};
				let (width, height) = (f64::from(pixmap.width()), f64::from(pixmap.height()));
				if dest.is_zero_area() || width == 0.0 || height == 0.0 {
					continue;
				}
				context.set_paint(image_paint(pixmap, *filter));
				context.set_paint_transform(
					Affine::translate((dest.x0, dest.y0))
						* Affine::scale_non_uniform(dest.width() / width, dest.height() / height),
				);
				context.fill_rect(dest);
				context.reset_paint_transform();
			}
			Item::NineSlice { slice, dest } => {
				let Some(Prepared::Cells(cells)) =
					pixmaps.get(&key_of(&slice.image, Some(slice.insets)))
				else {
					continue;
				};
				draw_nine_slice(context, cells, slice, *dest, scale);
			}
			Item::PushClip(shape) => {
				match shape {
					Shape::Rect(rect) => context.push_clip_path(&rect.to_path(TOLERANCE)),
					Shape::RoundedRect(rect) => context.push_clip_path(&rect.to_path(TOLERANCE)),
					Shape::Path(path) => context.push_clip_path(path),
				}
				clips += 1;
			}
			Item::PopClip => {
				if clips > 0 {
					context.pop_clip();
					clips -= 1;
				}
			}
			Item::PushLayer(layer) => {
				context.push_opacity_layer(layer.opacity);
				layers += 1;
			}
			Item::PopLayer => {
				if layers > 0 {
					context.pop_layer();
					layers -= 1;
				}
			}
		}
	}
	// A list that forgot to pop must not leave the context unbalanced.
	for _ in 0..layers {
		context.pop_layer();
	}
	for _ in 0..clips {
		context.pop_clip();
	}
}

fn fill(context: &mut RenderContext, shape: &Shape) {
	match shape {
		Shape::Rect(rect) => context.fill_rect(rect),
		Shape::RoundedRect(rect) => context.fill_path(&rect.to_path(TOLERANCE)),
		Shape::Path(path) => context.fill_path(path),
	}
}

/// Makes `brush` the current paint. False if it cannot be drawn.
fn set_brush(context: &mut RenderContext, brush: &Brush) -> bool {
	match brush {
		Brush::Solid(colour) => context.set_paint(*colour),
		Brush::Gradient(gradient) => context.set_paint(gradient.clone()),
		Brush::Image(image) => {
			let ImageFormat::Rgba8 = image.image.format else {
				return false;
			};
			let (Ok(width), Ok(height)) = (
				u16::try_from(image.image.width),
				u16::try_from(image.image.height),
			) else {
				return false;
			};
			let pixmap = Pixmap::from_parts(
				image.image.data.data().to_vec(),
				width,
				height,
				PixelMetadata {
					may_have_transparency: true,
					alpha_type: image.image.alpha_type,
				},
			);
			context.set_paint(PaintType::Image(peniko::ImageBrush {
				image: ImageSource::Pixmap(Arc::new(pixmap)),
				sampler: image.sampler,
			}));
		}
	}
	context.reset_paint_transform();
	true
}

fn image_paint(pixmap: &Arc<Pixmap>, filter: ImageFilter) -> PaintType {
	let mut sampler = peniko::ImageSampler::default();
	if filter == ImageFilter::Nearest {
		sampler.quality = peniko::ImageQuality::Low;
	}
	PaintType::Image(peniko::ImageBrush {
		image: ImageSource::Pixmap(pixmap.clone()),
		sampler,
	})
}

/// The whole-pixel edges of the nine cells of an image: where each column and row starts.
fn cell_edges(size: u32, near: u32, far: u32) -> [u32; 4] {
	let near = near.min(size);
	let far = far.min(size - near);
	[0, near, size - far, size]
}

/// Cuts an image into nine pixmaps along its insets, row by row. An empty cell is `None`.
fn cut_cells(image: &Image, insets: [u32; 4]) -> Option<[Option<Arc<Pixmap>>; 9]> {
	let columns = cell_edges(image.width, insets[0], insets[2]);
	let rows = cell_edges(image.height, insets[1], insets[3]);
	let stride = image.width as usize * 4;
	let mut cells: [Option<Arc<Pixmap>>; 9] = Default::default();
	for row in 0..3 {
		for column in 0..3 {
			let (x0, x1) = (columns[column] as usize, columns[column + 1] as usize);
			let (y0, y1) = (rows[row] as usize, rows[row + 1] as usize);
			if x1 <= x0 || y1 <= y0 {
				continue;
			}
			let mut bytes = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
			for y in y0..y1 {
				bytes.extend_from_slice(&image.pixels[y * stride + x0 * 4..y * stride + x1 * 4]);
			}
			let pixmap = Pixmap::from_parts(
				bytes,
				u16::try_from(x1 - x0).ok()?,
				u16::try_from(y1 - y0).ok()?,
				PixelMetadata {
					may_have_transparency: true,
					alpha_type: ImageAlphaType::AlphaPremultiplied,
				},
			);
			cells[row * 3 + column] = Some(Arc::new(pixmap));
		}
	}
	Some(cells)
}

/// Draws a nine-slice image. Every edge is moved to a whole physical pixel, so the nine pieces
/// meet without a seam, and each piece is sampled from its own pixels, so a border keeps its edge.
/// The image is one logical pixel to one image pixel, with its insets in whole image pixels; if
/// the destination is smaller than the fixed edges, the edges shrink together to fit.
fn draw_nine_slice(
	context: &mut RenderContext,
	cells: &[Option<Arc<Pixmap>>; 9],
	slice: &NineSlice,
	dest: Rect,
	scale: f64,
) {
	let snap = |value: f64| (value * scale).round() / scale;
	let dest = Rect::new(snap(dest.x0), snap(dest.y0), snap(dest.x1), snap(dest.y1));
	if dest.is_zero_area() {
		return;
	}
	let key = key_of(&slice.image, Some(slice.insets)).3;
	let columns = cell_edges(slice.image.width, key[0], key[2]);
	let rows = cell_edges(slice.image.height, key[1], key[3]);
	let (left, top) = (f64::from(columns[1]), f64::from(rows[1]));
	let right = f64::from(slice.image.width - columns[2]);
	let bottom = f64::from(slice.image.height - rows[2]);
	let shrink = |fixed: f64, room: f64| {
		if fixed > room && fixed > 0.0 {
			room / fixed
		} else {
			1.0
		}
	};
	let across = shrink(left + right, dest.width());
	let down = shrink(top + bottom, dest.height());

	let dest_x = [
		dest.x0,
		snap(dest.x0 + left * across),
		snap(dest.x1 - right * across),
		dest.x1,
	];
	let dest_y = [
		dest.y0,
		snap(dest.y0 + top * down),
		snap(dest.y1 - bottom * down),
		dest.y1,
	];

	for row in 0..3 {
		for column in 0..3 {
			let Some(pixmap) = &cells[row * 3 + column] else {
				continue;
			};
			let cell = Rect::new(
				dest_x[column],
				dest_y[row],
				dest_x[column + 1],
				dest_y[row + 1],
			);
			if cell.is_zero_area() {
				continue;
			}
			let source_width = f64::from(columns[column + 1] - columns[column]);
			let source_height = f64::from(rows[row + 1] - rows[row]);
			context.set_paint(image_paint(pixmap, ImageFilter::Smooth));
			context.set_paint_transform(
				Affine::translate((cell.x0, cell.y0))
					* Affine::scale_non_uniform(
						cell.width() / source_width,
						cell.height() / source_height,
					),
			);
			context.fill_rect(&cell);
		}
	}
	context.reset_paint_transform();
}

/// Packs premultiplied RGBA into the `0RGB` words softbuffer wants. The alpha byte is kept in
/// the top byte, where a platform that reads it finds it and one that does not ignores it.
pub fn pack_for_softbuffer(rgba: &[u8], out: &mut [u32]) {
	for (word, pixel) in out.iter_mut().zip(rgba.as_chunks::<4>().0) {
		*word = (u32::from(pixel[3]) << 24)
			| (u32::from(pixel[0]) << 16)
			| (u32::from(pixel[1]) << 8)
			| u32::from(pixel[2]);
	}
}

/// Shows a CPU frame in a window through softbuffer.
///
/// On Wayland softbuffer presents `XRGB`, so a frame's transparent margin (the shadow) shows as
/// black there: the CPU backend gets a square, shadowless window on Wayland (UIK-36). The shell
/// should draw an opaque frame for it.
pub struct Presenter<D, W> {
	surface: softbuffer::Surface<D, W>,
}

impl<D: HasDisplayHandle, W: HasWindowHandle> Presenter<D, W> {
	/// A presenter for `window`, on `display`.
	pub fn new(display: D, window: W) -> Result<Presenter<D, W>, RenderError> {
		let context = softbuffer::Context::new(display)
			.map_err(|error| RenderError::Failed(format!("softbuffer context: {error}")))?;
		let surface = softbuffer::Surface::new(&context, window)
			.map_err(|error| RenderError::Failed(format!("softbuffer surface: {error}")))?;
		Ok(Presenter { surface })
	}

	/// Shows `frame`, resizing the surface to it first.
	pub fn present(&mut self, frame: &Frame) -> Result<(), RenderError> {
		let (Some(width), Some(height)) =
			(NonZeroU32::new(frame.width), NonZeroU32::new(frame.height))
		else {
			return Err(RenderError::BadTarget {
				width: frame.width,
				height: frame.height,
			});
		};
		self.surface
			.resize(width, height)
			.map_err(|error| RenderError::Failed(format!("softbuffer resize: {error}")))?;
		let mut buffer = self
			.surface
			.buffer_mut()
			.map_err(|error| RenderError::Failed(format!("softbuffer buffer: {error}")))?;
		pack_for_softbuffer(&frame.rgba, &mut buffer);
		buffer
			.present()
			.map_err(|error| RenderError::Failed(format!("softbuffer present: {error}")))
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use lintel_scene::Vec2;
	use lintel_scene::paint::rgba8;

	use crate::shadow::{ShadowCache, ShadowSpec};

	fn render(mode: CpuMode, list: &DisplayList, width: u32, height: u32, scale: f32) -> Frame {
		let mut backend = CpuBackend::new(mode);
		backend
			.render(
				list,
				Target {
					width,
					height,
					scale,
					origin: [0.0, 0.0],
				},
			)
			.expect("renders");
		backend.read_frame().expect("a frame")
	}

	fn pixel(frame: &Frame, x: u32, y: u32) -> [u8; 4] {
		let at = ((y * frame.width + x) * 4) as usize;
		[
			frame.rgba[at],
			frame.rgba[at + 1],
			frame.rgba[at + 2],
			frame.rgba[at + 3],
		]
	}

	#[test]
	fn a_fill_covers_its_rectangle_and_nothing_else() {
		let mut list = DisplayList::new();
		list.fill(Rect::new(2.0, 2.0, 6.0, 6.0), rgba8(255, 0, 0, 255));
		let frame = render(CpuMode::Golden, &list, 8, 8, 1.0);
		assert_eq!(pixel(&frame, 3, 3), [255, 0, 0, 255]);
		assert_eq!(pixel(&frame, 1, 3), [0, 0, 0, 0]);
		assert_eq!(pixel(&frame, 6, 3), [0, 0, 0, 0]);
	}

	#[test]
	fn the_scale_turns_logical_pixels_into_physical_ones() {
		let mut list = DisplayList::new();
		list.fill(Rect::new(1.0, 1.0, 3.0, 3.0), rgba8(0, 255, 0, 255));
		let frame = render(CpuMode::Golden, &list, 8, 8, 2.0);
		assert_eq!(pixel(&frame, 2, 2), [0, 255, 0, 255]);
		assert_eq!(pixel(&frame, 5, 5), [0, 255, 0, 255]);
		assert_eq!(pixel(&frame, 6, 6), [0, 0, 0, 0]);
	}

	#[test]
	fn a_clip_hides_what_is_outside_it() {
		let mut list = DisplayList::new();
		list.push_clip(Rect::new(0.0, 0.0, 4.0, 8.0));
		list.fill(Rect::new(0.0, 0.0, 8.0, 8.0), rgba8(0, 0, 255, 255));
		list.pop_clip();
		let frame = render(CpuMode::Golden, &list, 8, 8, 1.0);
		assert_eq!(pixel(&frame, 3, 4), [0, 0, 255, 255]);
		assert_eq!(pixel(&frame, 4, 4), [0, 0, 0, 0]);
	}

	#[test]
	fn a_rounded_clip_cuts_the_corner() {
		let mut list = DisplayList::new();
		list.push_clip(Shape::rounded(Rect::new(0.0, 0.0, 16.0, 16.0), 8.0));
		list.fill(Rect::new(0.0, 0.0, 16.0, 16.0), rgba8(255, 255, 255, 255));
		list.pop_clip();
		let frame = render(CpuMode::Golden, &list, 16, 16, 1.0);
		assert_eq!(pixel(&frame, 0, 0)[3], 0);
		assert_eq!(pixel(&frame, 8, 8), [255, 255, 255, 255]);
	}

	#[test]
	fn a_layer_composites_its_items_as_one_piece() {
		let mut list = DisplayList::new();
		list.push_layer(0.5);
		list.fill(Rect::new(0.0, 0.0, 6.0, 6.0), rgba8(255, 0, 0, 255));
		list.fill(Rect::new(2.0, 2.0, 8.0, 8.0), rgba8(255, 0, 0, 255));
		list.pop_layer();
		let frame = render(CpuMode::Golden, &list, 8, 8, 1.0);
		// The overlap is no stronger than the rest: the group fades together.
		assert_eq!(pixel(&frame, 1, 1), pixel(&frame, 3, 3));
		let alpha = pixel(&frame, 3, 3)[3];
		assert!((126..=129).contains(&alpha), "alpha {alpha}");
	}

	#[test]
	fn a_stroke_is_centred_on_the_edge() {
		let mut list = DisplayList::new();
		list.stroke(
			Rect::new(2.0, 2.0, 10.0, 10.0),
			2.0,
			rgba8(255, 255, 255, 255),
		);
		let frame = render(CpuMode::Golden, &list, 12, 12, 1.0);
		assert_eq!(pixel(&frame, 1, 5)[3], 255);
		assert_eq!(pixel(&frame, 2, 5)[3], 255);
		assert_eq!(pixel(&frame, 5, 5)[3], 0);
		assert_eq!(pixel(&frame, 0, 5)[3], 0);
	}

	#[test]
	fn an_image_is_stretched_to_its_destination() {
		let mut pixels = Vec::new();
		for colour in [[255, 0, 0, 255], [0, 0, 255, 255]] {
			pixels.extend_from_slice(&colour);
		}
		let image = Image::new(2, 1, pixels).unwrap();
		let mut list = DisplayList::new();
		list.image(image, Rect::new(0.0, 0.0, 8.0, 4.0));
		let frame = render(CpuMode::Golden, &list, 8, 4, 1.0);
		let left = pixel(&frame, 0, 2);
		let right = pixel(&frame, 7, 2);
		assert!(left[0] > 200 && left[2] < 60, "{left:?}");
		assert!(right[2] > 200 && right[0] < 60, "{right:?}");
	}

	#[test]
	fn a_shadow_darkens_around_the_box_and_not_far_away() {
		let mut cache = ShadowCache::new();
		let mut list = DisplayList::new();
		let spec = ShadowSpec::new(6.0, 10.0, lintel_scene::Colour::from_rgba8(0, 0, 0, 255));
		cache.draw(
			&mut list,
			Rect::new(40.0, 40.0, 80.0, 70.0),
			spec,
			Vec2::new(0.0, 0.0),
		);
		for scale in [1.0_f32, 2.0] {
			let side = (120.0 * scale) as u32;
			let frame = render(CpuMode::Golden, &list, side, side, scale);
			let at = |x: f32, y: f32| pixel(&frame, (x * scale) as u32, (y * scale) as u32)[3];
			assert!(at(60.0, 55.0) > 240, "inside {}", at(60.0, 55.0));
			assert!(at(60.0, 36.0) > 20, "near edge {}", at(60.0, 36.0));
			assert!(at(60.0, 36.0) < at(60.0, 55.0));
			assert_eq!(at(5.0, 5.0), 0);
			assert_eq!(at(60.0, 118.0), 0);
		}
	}

	#[test]
	fn a_nine_slice_has_no_seams() {
		// A flat opaque slice must draw as one flat opaque rectangle at any size and scale.
		let side = 21_u32;
		let image = Image::new(
			side,
			side,
			[10_u8, 20, 30, 255].repeat((side * side) as usize),
		)
		.unwrap();
		let slice = NineSlice {
			image,
			insets: lintel_scene::Insets::uniform(8.0),
		};
		for scale in [1.0_f32, 1.5, 2.0] {
			let mut list = DisplayList::new();
			list.nine_slice(slice.clone(), Rect::new(3.3, 2.7, 40.2, 31.9));
			let frame = render(
				CpuMode::Golden,
				&list,
				(48.0 * scale) as u32,
				(40.0 * scale) as u32,
				scale,
			);
			for y in (6.0 * scale) as u32..(28.0 * scale) as u32 {
				for x in (6.0 * scale) as u32..(36.0 * scale) as u32 {
					assert_eq!(
						pixel(&frame, x, y),
						[10, 20, 30, 255],
						"{x},{y} at {scale}x"
					);
				}
			}
		}
	}

	#[test]
	fn each_frame_starts_clean() {
		let mut backend = CpuBackend::golden();
		let target = Target {
			width: 8,
			height: 8,
			scale: 1.0,
			origin: [0.0, 0.0],
		};
		let mut first = DisplayList::new();
		first.fill(Rect::new(0.0, 0.0, 8.0, 8.0), rgba8(255, 255, 255, 255));
		backend.render(&first, target).unwrap();
		let mut second = DisplayList::new();
		second.fill(Rect::new(0.0, 0.0, 2.0, 2.0), rgba8(255, 0, 0, 255));
		backend.render(&second, target).unwrap();
		let frame = backend.read_frame().unwrap();
		assert_eq!(pixel(&frame, 6, 6), [0, 0, 0, 0]);
	}

	#[test]
	fn the_same_list_gives_the_same_bytes_every_time() {
		let mut list = DisplayList::new();
		list.fill(
			Shape::rounded(Rect::new(1.5, 1.5, 30.2, 20.7), 5.0),
			rgba8(200, 90, 20, 255),
		);
		list.stroke(
			Shape::rounded(Rect::new(1.5, 1.5, 30.2, 20.7), 5.0),
			1.0,
			rgba8(0, 0, 0, 200),
		);
		let first = render(CpuMode::Golden, &list, 32, 24, 2.0);
		let second = render(CpuMode::Golden, &list, 32, 24, 2.0);
		assert_eq!(first, second);
	}

	#[test]
	fn the_fast_mode_agrees_with_the_golden_mode_to_within_rounding() {
		let mut list = DisplayList::new();
		list.fill(
			Shape::rounded(Rect::new(2.5, 2.5, 40.0, 30.0), 6.0),
			rgba8(40, 120, 200, 255),
		);
		let golden = render(CpuMode::Golden, &list, 48, 36, 1.0);
		let fast = render(CpuMode::Fast, &list, 48, 36, 1.0);
		let worst = golden
			.rgba
			.iter()
			.zip(&fast.rgba)
			.map(|(a, b)| a.abs_diff(*b))
			.max()
			.unwrap();
		assert!(worst <= 3, "worst channel difference {worst}");
	}

	#[test]
	fn an_empty_target_is_an_error() {
		let mut backend = CpuBackend::golden();
		let list = DisplayList::new();
		for (width, height) in [(0, 8), (8, 0), (70_000, 8)] {
			let result = backend.render(
				&list,
				Target {
					width,
					height,
					scale: 1.0,
					origin: [0.0, 0.0],
				},
			);
			assert_eq!(result, Err(RenderError::BadTarget { width, height }));
		}
		assert_eq!(backend.read_frame(), Err(RenderError::NoFrame));
	}

	#[test]
	fn an_unbalanced_list_does_not_break_the_next_frame() {
		let mut backend = CpuBackend::golden();
		let target = Target {
			width: 8,
			height: 8,
			scale: 1.0,
			origin: [0.0, 0.0],
		};
		let mut list = DisplayList::new();
		list.push_clip(Rect::new(0.0, 0.0, 2.0, 2.0));
		list.push_layer(0.5);
		list.pop_clip();
		list.pop_clip();
		backend.render(&list, target).unwrap();
		let mut next = DisplayList::new();
		next.fill(Rect::new(0.0, 0.0, 8.0, 8.0), rgba8(1, 2, 3, 255));
		backend.render(&next, target).unwrap();
		assert_eq!(pixel(&backend.read_frame().unwrap(), 7, 7), [1, 2, 3, 255]);
	}

	#[test]
	fn softbuffer_words_hold_the_channels() {
		let mut words = [0_u32; 2];
		pack_for_softbuffer(&[1, 2, 3, 255, 4, 5, 6, 128], &mut words);
		assert_eq!(words, [0xff01_0203, 0x8004_0506]);
	}
}
