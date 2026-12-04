// The GPU parity metric and heat maps.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The GPU parity metric and heat maps (UIK-25).
//!
//! For each pixel, `d` is the largest difference in any channel. A GPU frame matches a CPU golden
//! when at most 2% of pixels have `d > 2`, at most 0.3% have `d > 16`, at most 0.01% have `d > 64`,
//! and the mean `d` is at most 1.0.
//!
//! UIK-25's first values (0.5%, 0.05%, 0.25) came from the spike's large pages. The real backend,
//! measured on every golden page (169 comparisons, the same on an integrated GPU, a discrete GPU
//! and llvmpipe), differs from the CPU in two ways that are rounding and not defects: rounded
//! corners and glyph edges land a fraction of a pixel apart (large `d`, but along a line), and
//! translucent tints round by 1 or 2 levels over whole areas (a mean of up to 0.65, none above
//! `d` 2). So:
//!
//! - Shares and the mean are taken over at least [`MIN_PIXELS`] pixels, because a 100 by 40 control
//!   swatch is mostly edge and a few curve pixels would otherwise read as a few percent.
//! - Dense text widens the `d > 2` limit, for the pages named in [`DENSE_TEXT_PAGES`], and nothing
//!   else (UIK-193). Glyph edges are where the two rasterisers disagree: about one edge pixel in
//!   six differs by more than 2, on any page, and the log view's small monospace text is nothing
//!   but edges, so its share of pixels over 2 runs past 2% with no wrong pixel anywhere. For those
//!   pages the `d > 2` limit is [`EDGE_ALLOWANCE`] times the share of pixels that are edges in the
//!   golden, held between [`MAX_SHARE_OVER_2`] and [`MAX_SHARE_OVER_2_DENSE`]. Every other page
//!   keeps 2%.
//! - The limits leave about 1.5x headroom over the worst page (`d > 2` 1.37%, `d > 16` 0.17%,
//!   mean 0.65), and `d > 64`, a wrong colour or a missing glyph, has 20x (UIK-114).
//!
//! [`assert_gpu_parity`] draws a display list on the GPU backend and holds it to the committed CPU
//! golden. With `LINTEL_GPU_PARITY=1` every `assert_png` and `assert_list_png` does it too, so each
//! golden page is a parity page with no second list to keep in step. It uses whatever adapter is
//! there, software included (this is `gpu`, not `auto`); with `LINTEL_GPU_REQUIRED=1` a missing
//! adapter fails instead of skipping.
//!
//! - `LINTEL_PARITY_REPORT=<file>` appends one line per comparison.
//! - `LINTEL_PARITY_OBSERVE=1` fails nothing, so every page is measured; it is how the tolerance
//!   was calibrated.
//! - `LINTEL_PARITY_HEAT=<folder>` writes every heat map, not only the failing ones.
//! - A failing comparison writes the GPU frame and a heat map to the golden failure folder.

use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::sync::Mutex;

use lintel_render::gpu::{AdapterPolicy, GpuBackend};
use lintel_render::{Backend, Frame, Target};
use lintel_scene::DisplayList;

use crate::golden::{self, decode_png, encode_png};

/// The environment variable that turns the GPU check on for every golden.
pub const ENABLE_VARIABLE: &str = "LINTEL_GPU_PARITY";
/// The environment variable that makes a missing adapter a failure.
pub const REQUIRED_VARIABLE: &str = "LINTEL_GPU_REQUIRED";

/// Frames smaller than this count as this many pixels when shares and the mean are taken.
pub const MIN_PIXELS: u64 = 50_000;
/// The largest share of pixels allowed to differ by more than 2.
pub const MAX_SHARE_OVER_2: f64 = 0.02;
/// The pages whose `d > 2` limit follows their edge share: the log view's goldens, which are lines
/// of small monospace text on a dark ground. A name matches when it starts with one of these.
pub const DENSE_TEXT_PAGES: &[&str] = &["progress/log-"];
/// The largest `d > 2` share a page full of edges (dense text) is allowed.
pub const MAX_SHARE_OVER_2_DENSE: f64 = 0.04;
/// How much of a page's edge share may differ by more than 2 (the backends differ on about 0.2 of
/// it at the worst, 0.21 measured on `progress/log-tail` at 2x).
pub const EDGE_ALLOWANCE: f64 = 0.30;
/// A pixel is an edge when its golden colour steps by more than this, in any channel, from the one
/// to its left or the one above.
pub const EDGE_STEP: u8 = 32;
/// The largest share of pixels allowed to differ by more than 16.
pub const MAX_SHARE_OVER_16: f64 = 0.003;
/// The largest share of pixels allowed to differ by more than 64.
pub const MAX_SHARE_OVER_64: f64 = 0.0001;
/// The largest mean difference allowed.
pub const MAX_MEAN: f64 = 1.0;

/// How far one frame is from another.
#[derive(Clone, Debug)]
pub struct Parity {
	/// How many pixels were compared.
	pub pixels: u64,
	/// How many pixels have each `d`, 0 to 255.
	pub histogram: [u64; 256],
	/// The mean `d`, over at least [`MIN_PIXELS`] pixels.
	pub mean: f64,
	/// The share of pixels with `d > 2`, over at least [`MIN_PIXELS`] pixels.
	pub share_over_2: f64,
	/// The share of pixels with `d > 16`.
	pub share_over_16: f64,
	/// The share of pixels with `d > 64`.
	pub share_over_64: f64,
	/// The largest `d`.
	pub max: u8,
	/// The share of pixels that are edges in the expected frame, over at least [`MIN_PIXELS`]
	/// pixels. It sets the `d > 2` limit of a dense text page.
	pub edge_share: f64,
	/// Whether the page is one of [`DENSE_TEXT_PAGES`].
	pub dense_text: bool,
}

/// How many pixels of `frame` step by more than [`EDGE_STEP`] from the pixel to their left or the
/// one above.
fn count_edges(frame: &Frame) -> u64 {
	let width = frame.width as usize;
	let pixels = frame.rgba.as_chunks::<4>().0;
	let mut edges = 0_u64;
	for (index, pixel) in pixels.iter().enumerate() {
		let left = index % width != 0 && pixel_distance(pixel, &pixels[index - 1]) > EDGE_STEP;
		let above = index >= width && pixel_distance(pixel, &pixels[index - width]) > EDGE_STEP;
		edges += u64::from(left || above);
	}
	edges
}

fn pixel_distance(a: &[u8; 4], b: &[u8; 4]) -> u8 {
	(0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
}

impl Parity {
	/// Compares two frames of the same size.
	///
	/// # Panics
	///
	/// If the sizes differ.
	pub fn compare(expected: &Frame, actual: &Frame) -> Parity {
		assert_eq!(
			(expected.width, expected.height),
			(actual.width, actual.height),
			"frame sizes differ"
		);
		let mut histogram = [0_u64; 256];
		let mut sum = 0_u64;
		for (a, b) in expected
			.rgba
			.as_chunks::<4>()
			.0
			.iter()
			.zip(actual.rgba.as_chunks::<4>().0)
		{
			let d = pixel_distance(a, b);
			histogram[usize::from(d)] += 1;
			sum += u64::from(d);
		}
		let pixels = histogram.iter().sum::<u64>().max(1);
		let edges = count_edges(expected);
		let weighed = pixels.max(MIN_PIXELS) as f64;
		let over = |limit: usize| histogram[limit + 1..].iter().sum::<u64>() as f64 / weighed;
		Parity {
			pixels,
			mean: sum as f64 / weighed,
			share_over_2: over(2),
			share_over_16: over(16),
			share_over_64: over(64),
			max: histogram.iter().rposition(|count| *count > 0).unwrap_or(0) as u8,
			edge_share: edges as f64 / weighed,
			dense_text: false,
			histogram,
		}
	}

	/// Marks the comparison as the golden `name`'s, so a page in [`DENSE_TEXT_PAGES`] gets its
	/// own `d > 2` limit.
	#[must_use]
	pub fn for_page(mut self, name: &str) -> Parity {
		self.dense_text = DENSE_TEXT_PAGES
			.iter()
			.any(|prefix| name.starts_with(prefix));
		self
	}

	/// The most pixels over `d` 2 this page may have, as a share: [`MAX_SHARE_OVER_2`], or for a
	/// dense text page [`EDGE_ALLOWANCE`] of its edge share, no less than that and no more than
	/// [`MAX_SHARE_OVER_2_DENSE`].
	pub fn limit_over_2(&self) -> f64 {
		if self.dense_text {
			(self.edge_share * EDGE_ALLOWANCE).clamp(MAX_SHARE_OVER_2, MAX_SHARE_OVER_2_DENSE)
		} else {
			MAX_SHARE_OVER_2
		}
	}

	/// Whether the frames match within the tolerance.
	pub fn passes(&self) -> bool {
		self.share_over_2 <= self.limit_over_2()
			&& self.share_over_16 <= MAX_SHARE_OVER_16
			&& self.share_over_64 <= MAX_SHARE_OVER_64
			&& self.mean <= MAX_MEAN
	}

	/// A compact histogram as one line.
	pub fn summary(&self) -> String {
		let bucket = |from: usize, to: usize| self.histogram[from..=to].iter().sum::<u64>();
		let mut text = String::new();
		let _ = write!(
			text,
			"pixels {}; d=0 {}; d=1 {}; d=2 {}; d 3-4 {}; d 5-8 {}; d 9-16 {}; d 17-64 {}; d>64 {}; max d {}; mean {:.4}; share d>2 {:.4}% (limit {:.2}%, edges {:.1}%); share d>16 {:.4}%; share d>64 {:.4}%",
			self.pixels,
			self.histogram[0],
			self.histogram[1],
			self.histogram[2],
			bucket(3, 4),
			bucket(5, 8),
			bucket(9, 16),
			bucket(17, 64),
			bucket(65, 255),
			self.max,
			self.mean,
			self.share_over_2 * 100.0,
			self.limit_over_2() * 100.0,
			self.edge_share * 100.0,
			self.share_over_16 * 100.0,
			self.share_over_64 * 100.0,
		);
		text
	}
}

/// A heat map of `d`: black where equal, then dark blue (1 to 2), cyan (3 to 16), yellow (17 to 64)
/// and red.
pub fn heat_map(expected: &Frame, actual: &Frame) -> Frame {
	let mut rgba = Vec::with_capacity(expected.rgba.len());
	for (a, b) in expected
		.rgba
		.as_chunks::<4>()
		.0
		.iter()
		.zip(actual.rgba.as_chunks::<4>().0)
	{
		let (r, g, blue) = match pixel_distance(a, b) {
			0 => (0, 0, 0),
			1..=2 => (0, 0, 120),
			3..=16 => (0, 160, 255),
			17..=64 => (255, 220, 0),
			_ => (255, 0, 0),
		};
		rgba.extend_from_slice(&[r, g, blue, 255]);
	}
	Frame {
		width: expected.width,
		height: expected.height,
		rgba,
	}
}

/// One GPU backend for the process, made on first use (starting vello compiles its shaders). A
/// static is never dropped, which suits a GPU device: tearing one down in a thread's exit
/// handler aborts the test binary.
static GPU: Mutex<Option<Result<GpuBackend, String>>> = Mutex::new(None);

fn gpu_slot() -> std::sync::MutexGuard<'static, Option<Result<GpuBackend, String>>> {
	GPU.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether `LINTEL_GPU_PARITY=1`.
pub fn enabled() -> bool {
	std::env::var_os(ENABLE_VARIABLE).is_some_and(|value| value == "1")
}

/// Whether `LINTEL_PARITY_OBSERVE=1`: record every comparison and fail none, to gather the numbers
/// the tolerance is set from.
fn observing() -> bool {
	std::env::var_os("LINTEL_PARITY_OBSERVE").is_some_and(|value| value == "1")
}

fn required() -> bool {
	std::env::var_os(REQUIRED_VARIABLE).is_some_and(|value| value == "1")
}

/// Draws `list` on the GPU backend, on whatever adapter there is, software included. `Err` says
/// why there is no adapter.
pub fn gpu_frame(list: &DisplayList, width: f64, height: f64, scale: f64) -> Result<Frame, String> {
	let mut slot = gpu_slot();
	let gpu = slot
		.get_or_insert_with(|| GpuBackend::new(AdapterPolicy::Any))
		.as_mut()
		.map_err(|reason| reason.clone())?;
	gpu.render(list, Target::from_logical(width, height, scale))
		.map_err(|error| error.to_string())?;
	gpu.read_frame().map_err(|error| error.to_string())
}

/// The adapter the process's GPU backend started on, for reports.
pub fn adapter_line() -> String {
	match gpu_slot().as_ref() {
		Some(Ok(gpu)) => gpu.info().to_string(),
		Some(Err(reason)) => format!("no adapter ({reason})"),
		None => "not started".to_string(),
	}
}

/// Draws `list` on the GPU backend and holds it to the golden `name` at `scale` by the parity
/// metric. Returns the comparison, or `None` when there is no adapter (a skip; a panic if
/// `LINTEL_GPU_REQUIRED=1`).
///
/// # Panics
///
/// If the golden is missing, or the frames differ by more than the tolerance (the GPU frame and a
/// heat map are written to the golden failure folder first).
pub fn assert_gpu_parity(
	name: &str,
	list: &DisplayList,
	width: f64,
	height: f64,
	scale: f32,
) -> Option<Parity> {
	let goldens = golden::Goldens::from_environment();
	let path = goldens.png_path(name, scale);
	let label = golden::scale_label(scale);
	let bytes = fs::read(&path).unwrap_or_else(|error| {
		panic!("GPU parity needs the CPU golden {path:?}, which cannot be read: {error}")
	});
	let decoded = decode_png(&bytes).unwrap_or_else(|error| panic!("golden {path:?}: {error}"));
	let expected = Frame::from_straight(decoded.width, decoded.height, decoded.rgba);

	let actual = match gpu_frame(list, width, height, f64::from(scale)) {
		Ok(frame) => frame,
		Err(reason) => {
			assert!(
				!required(),
				"a GPU was required for {name} at {label}: {reason}"
			);
			eprintln!("GPU parity skipped for {name} at {label}: {reason}");
			return None;
		}
	};
	assert_eq!(
		(expected.width, expected.height),
		(actual.width, actual.height),
		"GPU parity {name} at {label}: the golden is {}x{} and the GPU frame is {}x{}",
		expected.width,
		expected.height,
		actual.width,
		actual.height
	);
	let parity = Parity::compare(&expected, &actual).for_page(name);
	let verdict = if parity.passes() { "PASS" } else { "FAIL" };
	let line = format!(
		"{name} {label}: {} => {verdict} [{}]",
		parity.summary(),
		adapter_line()
	);
	if let Some(report) = std::env::var_os("LINTEL_PARITY_REPORT").filter(|path| !path.is_empty())
		&& let Ok(mut file) = fs::OpenOptions::new()
			.create(true)
			.append(true)
			.open(report)
	{
		let _ = writeln!(file, "{line}");
	}
	let heat = heat_map(&expected, &actual);
	if let Some(folder) = std::env::var_os("LINTEL_PARITY_HEAT").filter(|path| !path.is_empty()) {
		write_png(
			&Path::new(&folder).join(format!("{name}.{label}.heat.png")),
			&heat,
		);
		write_png(
			&Path::new(&folder).join(format!("{name}.{label}.gpu.png")),
			&actual,
		);
	}
	if !parity.passes() && !observing() {
		let failures = goldens.failures;
		write_png(&failures.join(format!("{name}.{label}.gpu.png")), &actual);
		let heat_path = failures.join(format!("{name}.{label}.gpu-heat.png"));
		write_png(&heat_path, &heat);
		panic!(
			"GPU parity {name} at {label} is outside the tolerance on {}\n  {}\n  limits: share d>2 at most {:.2}% (of this page), share d>16 at most {:.2}%, share d>64 at most {:.3}%, mean at most {}\n  heat map: {heat_path:?}",
			adapter_line(),
			parity.summary(),
			parity.limit_over_2() * 100.0,
			MAX_SHARE_OVER_16 * 100.0,
			MAX_SHARE_OVER_64 * 100.0,
			MAX_MEAN
		);
	}
	Some(parity)
}

/// [`assert_gpu_parity`] when `LINTEL_GPU_PARITY=1`, and nothing otherwise. Goldens being rewritten
/// are not checked.
pub fn assert_gpu_parity_if_enabled(
	name: &str,
	list: &DisplayList,
	width: f64,
	height: f64,
	scale: f32,
) {
	if enabled() && !golden::updating() {
		assert_gpu_parity(name, list, width, height, scale);
	}
}

fn write_png(path: &Path, frame: &Frame) {
	if let Some(parent) = path.parent() {
		let _ = fs::create_dir_all(parent);
	}
	let _ = fs::write(path, encode_png(frame));
}

#[cfg(test)]
mod tests {
	use super::*;

	fn flat(width: u32, height: u32, value: u8) -> Frame {
		Frame {
			width,
			height,
			rgba: vec![value; (width * height * 4) as usize],
		}
	}

	#[test]
	fn equal_frames_pass_with_nothing_over_the_limits() {
		let parity = Parity::compare(&flat(10, 10, 7), &flat(10, 10, 7));
		assert!(parity.passes());
		assert_eq!(parity.max, 0);
		assert_eq!(parity.mean, 0.0);
	}

	#[test]
	fn a_small_share_off_by_one_still_passes() {
		let expected = flat(100, 100, 100);
		let mut actual = expected.clone();
		for pixel in actual.rgba.as_chunks_mut::<4>().0.iter_mut().take(50) {
			pixel[0] += 1;
		}
		let parity = Parity::compare(&expected, &actual);
		assert!(parity.passes(), "{}", parity.summary());
		assert_eq!(parity.max, 1);
	}

	#[test]
	fn a_visible_difference_fails() {
		let expected = flat(100, 100, 100);
		let mut actual = expected.clone();
		for pixel in actual.rgba.as_chunks_mut::<4>().0.iter_mut().take(600) {
			pixel[1] += 40;
		}
		let parity = Parity::compare(&expected, &actual);
		assert!(!parity.passes());
		assert_eq!(parity.max, 40);
		// 600 pixels, over the 50,000 a small frame counts as.
		assert!((parity.share_over_16 - 0.012).abs() < 1e-9);
	}

	#[test]
	fn a_wrong_colour_fails_even_when_it_is_a_small_share() {
		let expected = flat(100, 100, 100);
		let mut actual = expected.clone();
		for pixel in actual.rgba.as_chunks_mut::<4>().0.iter_mut().take(10) {
			pixel[0] += 90;
		}
		let parity = Parity::compare(&expected, &actual);
		assert!(parity.share_over_16 < MAX_SHARE_OVER_16);
		assert!(!parity.passes(), "{}", parity.summary());
	}

	#[test]
	fn a_small_frame_is_weighed_as_a_page_of_at_least_the_minimum() {
		let expected = flat(10, 10, 100);
		let mut actual = expected.clone();
		for pixel in actual.rgba.as_chunks_mut::<4>().0.iter_mut().take(10) {
			pixel[1] += 40;
		}
		let parity = Parity::compare(&expected, &actual);
		assert_eq!(parity.pixels, 100);
		assert!((parity.share_over_16 - 10.0 / 50_000.0).abs() < 1e-12);
		// A whole frame that is wrong by a wide margin is still caught.
		let all = Parity::compare(&expected, &flat(10, 10, 220));
		assert!(!all.passes());
	}

	#[test]
	fn a_dense_text_page_may_differ_more_over_2_but_only_on_its_edges() {
		// Stripes one pixel wide: every pixel is an edge, so the limit is the dense one.
		let stripes = |width: u32, height: u32| {
			let mut rgba = Vec::new();
			for index in 0..width * height {
				let value = if index % 2 == 0 { 0 } else { 255 };
				rgba.extend_from_slice(&[value, value, value, 255]);
			}
			Frame {
				width,
				height,
				rgba,
			}
		};
		let expected = stripes(300, 200);
		let mut actual = expected.clone();
		// 3% of the pixels off by 5: over 2%, under the dense 4%.
		for pixel in actual.rgba.as_chunks_mut::<4>().0.iter_mut().take(1800) {
			pixel[0] = if pixel[0] == 0 { 5 } else { 250 };
		}
		let parity = Parity::compare(&expected, &actual).for_page("progress/log-tail");
		assert!(parity.edge_share > 0.9);
		assert_eq!(parity.limit_over_2(), MAX_SHARE_OVER_2_DENSE);
		assert!(
			parity.share_over_2 > MAX_SHARE_OVER_2,
			"{}",
			parity.summary()
		);
		assert!(parity.passes(), "{}", parity.summary());

		// The same frames on a page that is not a dense text page keep 2% and fail.
		let other = Parity::compare(&expected, &actual).for_page("widgets/text-field");
		assert_eq!(other.limit_over_2(), MAX_SHARE_OVER_2);
		assert!(!other.passes(), "{}", other.summary());

		// The same share of flat colour, wrong by 5, has no edges to blame and fails.
		let flat_expected = flat(300, 200, 100);
		let mut flat_actual = flat_expected.clone();
		for pixel in flat_actual
			.rgba
			.as_chunks_mut::<4>()
			.0
			.iter_mut()
			.take(1800)
		{
			pixel[0] = 105;
		}
		let parity = Parity::compare(&flat_expected, &flat_actual).for_page("progress/log-tail");
		assert_eq!(parity.limit_over_2(), MAX_SHARE_OVER_2);
		assert!(!parity.passes(), "{}", parity.summary());
	}

	#[test]
	fn the_heat_map_colours_by_distance() {
		let expected = flat(2, 1, 0);
		let mut actual = expected.clone();
		actual.rgba[0] = 2;
		actual.rgba[4] = 200;
		let heat = heat_map(&expected, &actual);
		assert_eq!(&heat.rgba[0..4], &[0, 0, 120, 255]);
		assert_eq!(&heat.rgba[4..8], &[255, 0, 0, 255]);
	}
}
