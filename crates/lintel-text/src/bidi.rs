// Bidirectional text and line breaking.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Bidirectional text and line breaking, read back from a shaped layout.
//!
//! Parley runs the Unicode bidirectional algorithm and the line breaker while it shapes. This
//! module exposes the result: the runs of each line in the order they sit on screen, and the text
//! as it reads on screen.

use std::ops::Range;

use parley::PositionedLayoutItem;

use crate::shaping::ShapedText;

/// A run of text of one direction, as placed on its line.
#[derive(Clone, Debug, PartialEq)]
pub struct VisualRun {
	/// The line it is on.
	pub line: usize,
	/// The bytes of the shaped text it covers.
	pub text_range: Range<usize>,
	/// Whether it runs right to left.
	pub is_rtl: bool,
	/// Its left edge, in logical pixels.
	pub x: f32,
	/// Its width.
	pub width: f32,
}

impl ShapedText {
	/// The runs of every line, each line left to right as it appears on screen.
	pub fn visual_runs(&self) -> Vec<VisualRun> {
		let mut runs = Vec::new();
		for (line_index, line) in self.layout.lines().enumerate() {
			for item in line.items() {
				let PositionedLayoutItem::GlyphRun(run) = item else {
					continue;
				};
				runs.push(VisualRun {
					line: line_index,
					text_range: run.run().text_range(),
					is_rtl: run.run().is_rtl(),
					x: run.offset(),
					width: run.advance(),
				});
			}
		}
		runs
	}

	/// [`ShapedText::visual_runs`] with neighbours of one direction merged: a space that fell to a
	/// different font than the words beside it does not split a run. Merged runs cover the union
	/// of their byte ranges, which abut.
	pub fn direction_runs(&self) -> Vec<VisualRun> {
		let mut merged: Vec<VisualRun> = Vec::new();
		for run in self.visual_runs() {
			if let Some(last) = merged.last_mut() {
				let abuts = last.text_range.end == run.text_range.start
					|| run.text_range.end == last.text_range.start;
				if last.line == run.line && last.is_rtl == run.is_rtl && abuts {
					last.text_range = last.text_range.start.min(run.text_range.start)
						..last.text_range.end.max(run.text_range.end);
					last.width += run.width;
					continue;
				}
			}
			merged.push(run);
		}
		merged
	}

	/// The byte ranges of each line, in logical order. Lines break at the line breaker's
	/// opportunities (spaces, hyphens, ideographs) and at newlines.
	pub fn line_ranges(&self) -> Vec<Range<usize>> {
		self.layout.lines().map(|line| line.text_range()).collect()
	}

	/// The text as it reads on screen, left to right: each line's runs in visual order, the
	/// characters of a right-to-left run reversed. Useful for tests and diagnostics; not text to
	/// show a user, since combining marks and ligatures reverse with their characters.
	pub fn visual_text(&self) -> String {
		let mut out = String::new();
		let mut current_line = None;
		for run in self.visual_runs() {
			if current_line.is_some_and(|line| line != run.line) {
				out.push('\n');
			}
			current_line = Some(run.line);
			let slice = &self.text()[run.text_range.clone()];
			if run.is_rtl {
				out.extend(slice.chars().rev());
			} else {
				out.push_str(slice);
			}
		}
		out
	}
}
