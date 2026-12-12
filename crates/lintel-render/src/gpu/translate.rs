// The display list as a vello scene.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Turns a [`DisplayList`] into a vello scene, item for item as the CPU backend draws it, so the
//! two agree.
//!
//! The CPU backend is the reference. Where it makes a choice (round caps on path strokes, butt caps
//! on boxes, whole-pixel nine-slice cells, one logical pixel to one image pixel) this does the same.

use std::collections::HashMap;
use std::sync::Arc;

use lintel_scene::image::{Image, ImageFilter, NineSlice};
use lintel_scene::{Brush, DisplayList, Insets, Item, Rect, Shape};
use vello::kurbo::{Affine, Cap, Join, Shape as _, Stroke};
use vello::peniko::{
	BlendMode, Blob, Fill, ImageAlphaType, ImageBrush, ImageData, ImageFormat, ImageQuality,
	ImageSampler,
};

/// How closely curves are flattened, in logical pixels. The CPU backend's value.
const TOLERANCE: f64 = 0.05;

/// How many prepared images are kept before the cache starts again.
const IMAGE_CACHE_LIMIT: usize = 256;

/// An image not drawn in this many builds is dropped, so the limit is reached only by images that
/// are in use. The CPU backend's value.
const STALE_AFTER: u64 = 120;

/// What identifies a prepared image: the address of its bytes, its size, and then either, for a
/// nine-slice, its insets in whole image pixels (kind 1), or, for a plain image, the size it was
/// averaged down to (kind 0). A live image (kind 2) is keyed by its id alone, and by the size it was
/// averaged down to when that is smaller than itself.
type ImageKey = (u64, u32, u32, [u32; 4], u8);

#[derive(Clone)]
enum Prepared {
	Whole(ImageBrush),
	Cells(Box<[Option<ImageBrush>; 9]>),
}

struct Cached {
	/// Keeps the bytes alive, so their address cannot be reused while the entry lives. A live
	/// image has none: its key is its id.
	_source: Option<Arc<[u8]>>,
	prepared: Prepared,
	/// The build that last drew it.
	last_used: u64,
	/// The generation and source size of a live image's entry.
	live: Option<(u64, (u32, u32))>,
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

/// Builds vello scenes from display lists, and keeps the images it prepared for the next frame.
#[derive(Default)]
pub(crate) struct Translator {
	images: HashMap<ImageKey, Cached>,
	/// How many builds have started.
	frame: u64,
	/// A transparent pixel, drawn off screen in a frame that has no gradient or image (see
	/// [`Translator::build`]).
	keep_alive: Option<ImageBrush>,
}

impl Translator {
	/// Fills `out` with `list` drawn at `scale` into a target of `width` by `height` pixels.
	pub(crate) fn build(
		&mut self,
		out: &mut vello::Scene,
		list: &DisplayList,
		scale: f64,
		origin: [f32; 2],
		width: u32,
		height: u32,
	) {
		out.reset();
		self.frame += 1;
		let mut patched = false;
		let base =
			Affine::translate((f64::from(origin[0]), f64::from(origin[1]))) * Affine::scale(scale);
		let window = vello::kurbo::Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
		let mut clips = 0_usize;
		let mut layers = 0_usize;
		for item in list.items() {
			match item {
				Item::Fill { shape, brush } => {
					if usable(brush) {
						patched |= needs_resolving(brush);
						fill(out, base, shape, brush);
					}
				}
				Item::Stroke {
					shape,
					width,
					brush,
				} => {
					if usable(brush) {
						patched |= needs_resolving(brush);
						stroke(out, base, shape, *width, brush);
					}
				}
				Item::Glyphs(run) => {
					if run.font.data.is_empty() || run.glyphs.is_empty() || !usable(&run.brush) {
						continue;
					}
					out.draw_glyphs(&run.font)
						.transform(base * Affine::translate((run.origin.x, run.origin.y)))
						.font_size(run.size)
						.hint(false)
						.brush(&run.brush)
						.draw(
							Fill::NonZero,
							run.glyphs.iter().map(|glyph| vello::Glyph {
								id: glyph.id,
								x: glyph.x,
								y: glyph.y,
							}),
						);
				}
				Item::Image {
					image,
					dest,
					filter,
				} => {
					let shrunk = filter.resample_size(image, dest.width(), dest.height(), scale);
					let Some(Prepared::Whole(mut brush)) = self.prepare(image, None, shrunk) else {
						continue;
					};
					if *filter == ImageFilter::Nearest {
						brush.sampler.quality = ImageQuality::Low;
					}
					patched = true;
					let (source_width, source_height) =
						(f64::from(brush.image.width), f64::from(brush.image.height));
					if dest.is_zero_area() || source_width == 0.0 || source_height == 0.0 {
						continue;
					}
					out.fill(
						Fill::NonZero,
						base,
						&brush,
						Some(
							Affine::translate((dest.x0, dest.y0))
								* Affine::scale_non_uniform(
									dest.width() / source_width,
									dest.height() / source_height,
								),
						),
						dest,
					);
				}
				Item::NineSlice { slice, dest } => {
					let Some(Prepared::Cells(cells)) =
						self.prepare(&slice.image, Some(slice.insets), (0, 0))
					else {
						continue;
					};
					patched = true;
					draw_nine_slice(out, base, &cells, slice, *dest, scale);
				}
				Item::PushClip(shape) => {
					match shape {
						Shape::Rect(rect) => out.push_clip_layer(Fill::NonZero, base, rect),
						Shape::RoundedRect(rect) => {
							out.push_clip_layer(Fill::NonZero, base, &rect.to_path(TOLERANCE));
						}
						Shape::Path(path) => out.push_clip_layer(Fill::NonZero, base, path),
					}
					clips += 1;
				}
				Item::PopClip => {
					if clips > 0 {
						out.pop_layer();
						clips -= 1;
					}
				}
				Item::PushLayer(layer) => {
					out.push_layer(
						Fill::NonZero,
						BlendMode::default(),
						layer.opacity,
						Affine::IDENTITY,
						&window,
					);
					layers += 1;
				}
				Item::PopLayer => {
					if layers > 0 {
						out.pop_layer();
						layers -= 1;
					}
				}
			}
		}
		// A list that forgot to pop must not leave the scene unbalanced.
		for _ in 0..clips + layers {
			out.pop_layer();
		}
		let frame = self.frame;
		self.images
			.retain(|_, cached| frame - cached.last_used < STALE_AFTER);
		// vello 0.12 throws its image atlas away in a frame with no gradient or image in it, yet its
		// cache still counts the images as uploaded, so the next frame that uses one draws nothing.
		// A transparent pixel drawn off screen is enough to keep the atlas.
		if !patched {
			let pixel = self.keep_alive.get_or_insert_with(|| {
				brush_of(vec![0_u8; 4], 1, 1).expect("a one pixel image has pixels")
			});
			out.fill(
				Fill::NonZero,
				Affine::IDENTITY,
				&*pixel,
				None,
				&vello::kurbo::Rect::new(-2.0, -2.0, -1.0, -1.0),
			);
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
		// A live image is uploaded whole when its generation changes. vello 0.12 has no partial
		// update through its image API: an `ImageData` is a blob the atlas writes in full, keyed by
		// the blob's id (so a new generation is a new blob), and the one other route,
		// `Renderer::override_image` with a `wgpu::Texture`, needs a device and a texture of the
		// app's own that this translator does not have.
		let live = image.live().filter(|_| insets.is_none());
		let own = (image.width, image.height);
		let key = match (insets, live) {
			(Some(_), _) => key_of(image, insets),
			(None, Some(tag)) => {
				let class = if shrunk == own {
					[0; 2]
				} else {
					[shrunk.0, shrunk.1]
				};
				(tag.id, 0, 0, [class[0], class[1], 0, 0], 2)
			}
			(None, None) => key_of_whole(image, shrunk),
		};
		let frame = self.frame;
		if let Some(cached) = self.images.get_mut(&key) {
			cached.last_used = frame;
			// A live image's entry is current only at the generation (and size) it was made at.
			let current = match (live, cached.live) {
				(Some(tag), Some((generation, source))) => {
					generation == tag.generation && source == own
				}
				_ => true,
			};
			if current {
				return Some(cached.prepared.clone());
			}
		}
		let prepared = match insets {
			None if shrunk == own => {
				Prepared::Whole(brush_of(image.pixels.clone(), image.width, image.height)?)
			}
			None => {
				let small = image.downscaled(shrunk.0, shrunk.1)?;
				Prepared::Whole(brush_of(small.pixels, small.width, small.height)?)
			}
			Some(_) => Prepared::Cells(cut_cells(image, key.3)?),
		};
		// A live image's entry is replaced in place, so a fast-changing picture never adds one.
		if !self.images.contains_key(&key) && self.images.len() >= IMAGE_CACHE_LIMIT {
			self.images
				.retain(|_, cached| frame - cached.last_used < STALE_AFTER);
			if self.images.len() >= IMAGE_CACHE_LIMIT {
				self.images.clear();
			}
		}
		self.images.insert(
			key,
			Cached {
				_source: live.is_none().then(|| image.pixels.clone()),
				prepared: prepared.clone(),
				last_used: frame,
				live: live.map(|tag| (tag.generation, own)),
			},
		);
		Some(prepared)
	}
}

/// Whether drawing with `brush` makes vello resolve a late-bound resource (a gradient ramp or an
/// image).
fn needs_resolving(brush: &Brush) -> bool {
	!matches!(brush, Brush::Solid(_))
}

/// Whether a brush can be drawn: an image brush must be 8-bit RGBA, as on the CPU.
fn usable(brush: &Brush) -> bool {
	match brush {
		Brush::Image(image) => image.image.format == ImageFormat::Rgba8,
		_ => true,
	}
}

fn brush_of(bytes: impl Into<Arc<[u8]>>, width: u32, height: u32) -> Option<ImageBrush> {
	let bytes: Arc<[u8]> = bytes.into();
	if width == 0 || height == 0 {
		return None;
	}
	Some(ImageBrush {
		image: ImageData {
			data: Blob::new(Arc::new(bytes)),
			format: ImageFormat::Rgba8,
			alpha_type: ImageAlphaType::AlphaPremultiplied,
			width,
			height,
		},
		sampler: ImageSampler::default(),
	})
}

fn fill(out: &mut vello::Scene, base: Affine, shape: &Shape, brush: &Brush) {
	match shape {
		Shape::Rect(rect) => out.fill(Fill::NonZero, base, brush, None, rect),
		// The same Bezier path the CPU backend flattens, not vello's own coarser one.
		Shape::RoundedRect(rect) => {
			out.fill(Fill::NonZero, base, brush, None, &rect.to_path(TOLERANCE))
		}
		Shape::Path(path) => out.fill(Fill::NonZero, base, brush, None, path),
	}
}

fn stroke(out: &mut vello::Scene, base: Affine, shape: &Shape, width: f64, brush: &Brush) {
	// Paths are icons and rules: round ends and joins. Boxes keep their corners.
	match shape {
		Shape::Rect(rect) => out.stroke(&Stroke::new(width), base, brush, None, rect),
		Shape::RoundedRect(rect) => out.stroke(
			&Stroke::new(width),
			base,
			brush,
			None,
			&rect.to_path(TOLERANCE),
		),
		Shape::Path(path) => {
			let style = Stroke::new(width)
				.with_caps(Cap::Round)
				.with_join(Join::Round);
			out.stroke(&style, base, brush, None, path);
		}
	}
}

/// The whole-pixel edges of the nine cells of an image: where each column and row starts.
fn cell_edges(size: u32, near: u32, far: u32) -> [u32; 4] {
	let near = near.min(size);
	let far = far.min(size - near);
	[0, near, size - far, size]
}

/// Cuts an image into nine along its insets, row by row, so that sampling one cell never reads its
/// neighbour's pixels. An empty cell is `None`.
fn cut_cells(image: &Image, insets: [u32; 4]) -> Option<Box<[Option<ImageBrush>; 9]>> {
	let columns = cell_edges(image.width, insets[0], insets[2]);
	let rows = cell_edges(image.height, insets[1], insets[3]);
	let stride = image.width as usize * 4;
	let mut cells: [Option<ImageBrush>; 9] = Default::default();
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
			cells[row * 3 + column] = brush_of(bytes, (x1 - x0) as u32, (y1 - y0) as u32);
		}
	}
	Some(Box::new(cells))
}

/// Draws a nine-slice image the way the CPU backend does: every edge moves to a whole physical
/// pixel so the pieces meet without a seam, and edges shrink together if the destination is
/// smaller than the fixed edges.
fn draw_nine_slice(
	out: &mut vello::Scene,
	base: Affine,
	cells: &[Option<ImageBrush>; 9],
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
			let Some(brush) = &cells[row * 3 + column] else {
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
			out.fill(
				Fill::NonZero,
				base,
				brush,
				Some(
					Affine::translate((cell.x0, cell.y0))
						* Affine::scale_non_uniform(
							cell.width() / source_width,
							cell.height() / source_height,
						),
				),
				&cell,
			);
		}
	}
}
