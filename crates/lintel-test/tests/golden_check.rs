// The golden checks themselves: missing, matching, different and rewritten goldens.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tests of [`Goldens`], in a scratch folder so the committed goldens are never touched.

use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use lintel_render::Frame;
use lintel_test::golden::Goldens;

/// A scratch folder that is removed when the test ends, even by a failure.
struct Scratch(PathBuf);

impl Scratch {
	fn new(label: &str) -> Scratch {
		let dir =
			std::env::temp_dir().join(format!("lintel-golden-{label}-{}", std::process::id()));
		let _ = fs::remove_dir_all(&dir);
		fs::create_dir_all(&dir).unwrap();
		Scratch(dir)
	}

	fn goldens(&self, update: bool) -> Goldens {
		Goldens {
			dir: self.0.join("golden"),
			failures: self.0.join("failures"),
			update,
		}
	}
}

impl Drop for Scratch {
	fn drop(&mut self) {
		let _ = fs::remove_dir_all(&self.0);
	}
}

fn frame(shade: u8) -> Frame {
	let mut rgba = Vec::new();
	for index in 0..16_u8 {
		rgba.extend_from_slice(&[shade, index * 8, 40, 255]);
	}
	Frame {
		width: 4,
		height: 4,
		rgba,
	}
}

fn message(result: Result<(), Box<dyn std::any::Any + Send>>) -> String {
	let error = result.expect_err("the check should have failed");
	error
		.downcast_ref::<String>()
		.cloned()
		.or_else(|| error.downcast_ref::<&str>().map(|text| (*text).to_string()))
		.unwrap_or_default()
}

#[test]
fn a_missing_golden_fails_unless_updating() {
	let scratch = Scratch::new("missing");
	let text = message(catch_unwind(AssertUnwindSafe(|| {
		scratch.goldens(false).assert_frame("shot", 1.0, &frame(10));
	})));
	assert!(text.contains("does not exist"), "{text}");
	assert!(scratch.0.join("failures/shot.1x.actual.png").exists());
	assert!(!scratch.0.join("golden/shot.1x.png").exists());

	scratch.goldens(true).assert_frame("shot", 1.0, &frame(10));
	assert!(scratch.0.join("golden/shot.1x.png").exists());
	scratch.goldens(false).assert_frame("shot", 1.0, &frame(10));
}

#[test]
fn a_different_frame_fails_with_the_count_and_a_heat_map() {
	let scratch = Scratch::new("different");
	scratch.goldens(true).assert_frame("shot", 2.0, &frame(10));
	let mut changed = frame(10);
	changed.rgba[0] = 90;
	changed.rgba[8] = 11;
	let text = message(catch_unwind(AssertUnwindSafe(|| {
		scratch.goldens(false).assert_frame("shot", 2.0, &changed);
	})));
	assert!(text.contains("2 pixels differ, by up to 80"), "{text}");
	assert!(text.contains("the first is at (0, 0)"), "{text}");
	assert!(scratch.0.join("failures/shot.2x.actual.png").exists());
	assert!(scratch.0.join("failures/shot.2x.diff.png").exists());
}

#[test]
fn a_different_size_fails() {
	let scratch = Scratch::new("size");
	scratch.goldens(true).assert_frame("shot", 1.0, &frame(10));
	let wide = Frame {
		width: 8,
		height: 2,
		rgba: frame(10).rgba,
	};
	let text = message(catch_unwind(AssertUnwindSafe(|| {
		scratch.goldens(false).assert_frame("shot", 1.0, &wide);
	})));
	assert!(
		text.contains("the golden is 4x4 and the frame is 8x2"),
		"{text}"
	);
}

#[test]
fn updating_leaves_a_matching_golden_alone_and_rewrites_a_different_one() {
	let scratch = Scratch::new("update");
	let goldens = scratch.goldens(true);
	goldens.assert_frame("shot", 1.0, &frame(10));
	let path = scratch.0.join("golden/shot.1x.png");
	let first = fs::read(&path).unwrap();
	// A matching frame is left alone, so a re-run of an update leaves nothing to commit.
	goldens.assert_frame("shot", 1.0, &frame(10));
	assert_eq!(fs::read(&path).unwrap(), first);
	goldens.assert_frame("shot", 1.0, &frame(200));
	assert_ne!(fs::read(&path).unwrap(), first);
	scratch
		.goldens(false)
		.assert_frame("shot", 1.0, &frame(200));
}

#[test]
fn text_goldens_compare_exactly_and_ignore_line_endings() {
	let scratch = Scratch::new("text");
	scratch
		.goldens(true)
		.assert_text("tree", "Window\n  Button\n");
	scratch
		.goldens(false)
		.assert_text("tree", "Window\n  Button\n");
	let path = scratch.0.join("golden/tree.a11y.txt");
	fs::write(&path, "Window\r\n  Button\r\n").unwrap();
	scratch
		.goldens(false)
		.assert_text("tree", "Window\n  Button\n");
	let text = message(catch_unwind(AssertUnwindSafe(|| {
		scratch
			.goldens(false)
			.assert_text("tree", "Window\n  Link\n");
	})));
	assert!(text.contains("differs"), "{text}");
	assert!(text.contains("Link"), "{text}");
}

#[test]
fn goldens_in_folders_are_made_on_demand() {
	let scratch = Scratch::new("folders");
	scratch
		.goldens(true)
		.assert_frame("a/b/shot", 1.5, &frame(1));
	assert!(scratch.0.join("golden/a/b/shot.1.5x.png").exists());
}
