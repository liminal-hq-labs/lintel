// PNG and accessibility-text goldens, with `LINTEL_UPDATE_GOLDEN=1`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! PNG and accessibility-text goldens, with `LINTEL_UPDATE_GOLDEN=1`.
//!
//! Goldens live in `tests/golden/` at the workspace root, as `<name>.<scale>x.png` for a frame and
//! `<name>.a11y.txt` for an accessibility tree. A name may hold slashes to group goldens in folders.
//!
//! - A frame matches when its straight-alpha RGBA bytes equal the golden's, so the PNG encoder's
//!   own choices never matter.
//! - With `LINTEL_UPDATE_GOLDEN=1` a golden is written when it is missing or differs, and left
//!   alone (not rewritten) when it matches, so a re-run leaves no changes to commit.
//! - On a mismatch the frame it drew is written as `<name>.<scale>x.actual.png` and a heat map as
//!   `<name>.<scale>x.diff.png` under `target/golden-failures/` (or `LINTEL_GOLDEN_FAILURES`), for
//!   CI to keep as artefacts.
//! - `LINTEL_GOLDEN_DIR` moves the golden folder, for the harness's own tests.

use std::fs;
use std::path::{Component, Path, PathBuf};

use lintel_render::Frame;

use crate::parity::heat_map;

/// The environment variable that turns a failing golden into a rewritten one.
pub const UPDATE_VARIABLE: &str = "LINTEL_UPDATE_GOLDEN";

/// Whether goldens are being rewritten: `LINTEL_UPDATE_GOLDEN=1`.
pub fn updating() -> bool {
	std::env::var_os(UPDATE_VARIABLE).is_some_and(|value| value == "1")
}

fn workspace_root() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("../..")
		.components()
		.collect()
}

/// The folder the goldens are read from and written to.
pub fn golden_dir() -> PathBuf {
	match std::env::var_os("LINTEL_GOLDEN_DIR") {
		Some(dir) if !dir.is_empty() => PathBuf::from(dir),
		_ => workspace_root().join("tests/golden"),
	}
}

/// Where the frames of a failed comparison go.
pub fn failure_dir() -> PathBuf {
	match std::env::var_os("LINTEL_GOLDEN_FAILURES") {
		Some(dir) if !dir.is_empty() => PathBuf::from(dir),
		_ => workspace_root().join("target/golden-failures"),
	}
}

/// The scale as it appears in a file name: `1x`, `2x` or `1.5x`.
pub fn scale_label(scale: f32) -> String {
	let text = format!("{scale:.2}");
	let text = text.trim_end_matches('0').trim_end_matches('.');
	format!("{text}x")
}

fn checked_name(name: &str) -> &str {
	let path = Path::new(name);
	assert!(
		!name.is_empty()
			&& path
				.components()
				.all(|part| matches!(part, Component::Normal(_))),
		"golden name {name:?} must be a relative path without `..`"
	);
	name
}

/// Where goldens are read, where failures are written and whether they are rewritten. The free
/// functions [`assert_frame`] and [`assert_text`] use [`Goldens::from_environment`]; a test of the
/// harness itself builds its own.
#[derive(Clone, Debug)]
pub struct Goldens {
	/// The folder the goldens are in.
	pub dir: PathBuf,
	/// The folder a failed comparison writes to.
	pub failures: PathBuf,
	/// Whether to rewrite goldens that are missing or differ.
	pub update: bool,
}

impl Goldens {
	/// The workspace's goldens, moved by `LINTEL_GOLDEN_DIR` and `LINTEL_GOLDEN_FAILURES`, and
	/// rewritten when `LINTEL_UPDATE_GOLDEN=1`.
	pub fn from_environment() -> Goldens {
		Goldens {
			dir: golden_dir(),
			failures: failure_dir(),
			update: updating(),
		}
	}

	/// The path of the PNG golden for `name` at `scale`.
	pub fn png_path(&self, name: &str, scale: f32) -> PathBuf {
		self.dir
			.join(format!("{}.{}.png", checked_name(name), scale_label(scale)))
	}

	/// The path of the accessibility golden for `name`.
	pub fn text_path(&self, name: &str) -> PathBuf {
		self.dir.join(format!("{}.a11y.txt", checked_name(name)))
	}
}

/// Encodes a frame as an RGBA PNG with straight alpha.
pub fn encode_png(frame: &Frame) -> Vec<u8> {
	let mut out = Vec::new();
	let mut encoder = png::Encoder::new(&mut out, frame.width, frame.height);
	encoder.set_color(png::ColorType::Rgba);
	encoder.set_depth(png::BitDepth::Eight);
	encoder.set_compression(png::Compression::Default);
	let mut writer = encoder.write_header().expect("a PNG header");
	writer
		.write_image_data(&frame.to_straight())
		.expect("PNG data");
	writer.finish().expect("a finished PNG");
	out
}

/// A decoded PNG: its size and its straight-alpha RGBA bytes.
#[derive(Debug, PartialEq, Eq)]
pub struct Decoded {
	/// Width in pixels.
	pub width: u32,
	/// Height in pixels.
	pub height: u32,
	/// `width * height * 4` straight-alpha bytes.
	pub rgba: Vec<u8>,
}

/// Decodes an 8-bit RGBA PNG.
pub fn decode_png(bytes: &[u8]) -> Result<Decoded, String> {
	let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
	let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
	let mut buffer = vec![0; reader.output_buffer_size()];
	let info = reader
		.next_frame(&mut buffer)
		.map_err(|error| error.to_string())?;
	if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
		return Err(format!(
			"goldens are 8-bit RGBA, this is {:?} {:?}",
			info.color_type, info.bit_depth
		));
	}
	buffer.truncate(info.buffer_size());
	Ok(Decoded {
		width: info.width,
		height: info.height,
		rgba: buffer,
	})
}

fn write_file(path: &Path, bytes: &[u8]) {
	if let Some(parent) = path.parent() {
		fs::create_dir_all(parent).unwrap_or_else(|error| panic!("create {parent:?}: {error}"));
	}
	fs::write(path, bytes).unwrap_or_else(|error| panic!("write {path:?}: {error}"));
}

/// Checks `frame` against the golden `name` at `scale` in the workspace's goldens.
///
/// # Panics
///
/// If the golden is missing or differs (unless updating), with a message saying how.
pub fn assert_frame(name: &str, scale: f32, frame: &Frame) {
	Goldens::from_environment().assert_frame(name, scale, frame);
}

/// Checks `text` against the golden `name` (`<name>.a11y.txt`) in the workspace's goldens.
///
/// # Panics
///
/// If the golden is missing or differs (unless updating).
pub fn assert_text(name: &str, text: &str) {
	Goldens::from_environment().assert_text(name, text);
}

impl Goldens {
	/// Checks `frame` against the golden `name` at `scale`.
	///
	/// # Panics
	///
	/// If the golden is missing or differs (unless updating), with a message saying how.
	pub fn assert_frame(&self, name: &str, scale: f32, frame: &Frame) {
		let path = self.png_path(name, scale);
		let actual = frame.to_straight();
		let golden = fs::read(&path).ok().map(|bytes| decode_png(&bytes));

		let difference = match &golden {
			Some(Ok(golden)) => {
				if (golden.width, golden.height) == (frame.width, frame.height)
					&& golden.rgba == actual
				{
					return;
				}
				Some(Self::describe_difference(golden, frame, &actual))
			}
			Some(Err(error)) => Some(format!("the golden cannot be read: {error}")),
			None => None,
		};

		if self.update {
			write_file(&path, &encode_png(frame));
			return;
		}

		let label = scale_label(scale);
		let failures = self.failures.clone();
		let actual_path = failures.join(format!("{name}.{label}.actual.png"));
		write_file(&actual_path, &encode_png(frame));
		let mut message = match difference {
			Some(difference) => format!("golden {name} at {label} differs: {difference}"),
			None => format!("golden {name} at {label} does not exist ({path:?})"),
		};
		if let Some(Ok(golden)) = &golden
			&& (golden.width, golden.height) == (frame.width, frame.height)
		{
			let expected = Frame::from_straight(golden.width, golden.height, golden.rgba.clone());
			let diff_path = failures.join(format!("{name}.{label}.diff.png"));
			write_file(&diff_path, &encode_png(&heat_map(&expected, frame)));
			message.push_str(&format!("\n  heat map: {diff_path:?}"));
		}
		message.push_str(&format!(
			"\n  frame drawn: {actual_path:?}\n  rewrite it with {UPDATE_VARIABLE}=1 if the change is meant"
		));
		panic!("{message}");
	}

	fn describe_difference(golden: &Decoded, frame: &Frame, actual: &[u8]) -> String {
		if (golden.width, golden.height) != (frame.width, frame.height) {
			return format!(
				"the golden is {}x{} and the frame is {}x{}",
				golden.width, golden.height, frame.width, frame.height
			);
		}
		let mut count = 0_u64;
		let mut worst = 0_u8;
		let mut first = None;
		for (index, (a, b)) in golden
			.rgba
			.as_chunks::<4>()
			.0
			.iter()
			.zip(actual.as_chunks::<4>().0)
			.enumerate()
		{
			if a != b {
				count += 1;
				worst = worst.max((0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0));
				first.get_or_insert(index as u32);
			}
		}
		let first = first.unwrap_or(0);
		format!(
			"{count} pixels differ, by up to {worst}; the first is at ({}, {})",
			first % frame.width,
			first / frame.width
		)
	}

	/// Checks `text` against the golden `name` (`<name>.a11y.txt`), ignoring line-ending style.
	///
	/// # Panics
	///
	/// If the golden is missing or differs (unless updating).
	pub fn assert_text(&self, name: &str, text: &str) {
		let path = self.text_path(name);
		let golden = fs::read_to_string(&path)
			.ok()
			.map(|text| text.replace("\r\n", "\n"));
		if golden.as_deref() == Some(text) {
			return;
		}
		if self.update {
			write_file(&path, text.as_bytes());
			return;
		}
		let actual_path = self.failures.join(format!("{name}.a11y.actual.txt"));
		write_file(&actual_path, text.as_bytes());
		match golden {
			Some(golden) => panic!(
				"accessibility golden {name} differs\n--- golden\n{golden}--- actual\n{text}---\n  actual written to {actual_path:?}\n  rewrite it with {UPDATE_VARIABLE}=1 if the change is meant"
			),
			None => panic!(
				"accessibility golden {name} does not exist ({path:?})\n--- actual\n{text}---\n  rewrite it with {UPDATE_VARIABLE}=1"
			),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn scales_read_as_a_short_label() {
		assert_eq!(scale_label(1.0), "1x");
		assert_eq!(scale_label(2.0), "2x");
		assert_eq!(scale_label(1.5), "1.5x");
		assert_eq!(scale_label(1.25), "1.25x");
	}

	#[test]
	fn a_png_round_trips_its_straight_pixels() {
		let straight: Vec<u8> = (0..4 * 4 * 4).map(|i| (i * 7 % 256) as u8).collect();
		let frame = Frame::from_straight(4, 4, straight);
		let decoded = decode_png(&encode_png(&frame)).unwrap();
		assert_eq!((decoded.width, decoded.height), (4, 4));
		assert_eq!(decoded.rgba, frame.to_straight());
	}

	#[test]
	#[should_panic(expected = "without `..`")]
	fn a_name_cannot_climb_out_of_the_folder() {
		let _ = Goldens::from_environment().png_path("../outside", 1.0);
	}
}
