// The bundled fonts match `fonts/PROVENANCE.md`: hashes, licences and the bytes compiled in.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The bundled fonts match `fonts/PROVENANCE.md`: hashes, licences and the bytes compiled in.

use std::fs;
use std::path::{Path, PathBuf};

use lintel_text::fonts::BUNDLED;
#[cfg(all(feature = "mono-font", feature = "heading-font"))]
use lintel_text::fonts::bundled_size;
use lintel_text::{Face, FontOptions, TextStyle, TextSystem};
use sha2::{Digest, Sha256};

fn fonts_dir() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fonts")
}

fn hex(bytes: &[u8]) -> String {
	Sha256::digest(bytes)
		.iter()
		.map(|byte| format!("{byte:02x}"))
		.collect()
}

/// The provenance table's rows: the cells between pipes, with the backticks removed.
fn rows(provenance: &str) -> Vec<Vec<String>> {
	provenance
		.lines()
		.filter(|line| line.starts_with("| `") && line.contains(".ttf`"))
		.map(|line| {
			line.trim_matches('|')
				.split('|')
				.map(|cell| cell.trim().replace('`', ""))
				.collect::<Vec<String>>()
		})
		.filter(|cells| cells.len() >= 7)
		.collect()
}

#[test]
fn every_bundled_font_matches_its_provenance_row() {
	let provenance = fs::read_to_string(fonts_dir().join("PROVENANCE.md")).expect("PROVENANCE.md");
	let rows = rows(&provenance);
	// One row per font in `fonts/`, whether or not this build carries it.
	assert_eq!(rows.len(), 4, "one row per bundled font");

	for font in BUNDLED {
		let row = rows
			.iter()
			.find(|row| row[0] == font.file)
			.unwrap_or_else(|| panic!("{} has no provenance row", font.file));
		let file = fs::read(fonts_dir().join(font.file)).expect("the font file");
		assert_eq!(
			file.as_slice(),
			font.bytes,
			"{} compiled in is not the file in fonts/",
			font.file
		);
		let hash = &row[5];
		assert_eq!(hash.len(), 64, "{} needs a SHA-256", font.file);
		assert_eq!(
			&hex(&file),
			hash,
			"{} does not match its recorded hash",
			font.file
		);
		assert_eq!(row[1], font.family, "the family name in the table");
		assert!(
			row[3].starts_with("<https://"),
			"{} needs an upstream URL",
			font.file
		);
		assert!(!row[4].is_empty(), "{} needs a version", font.file);

		let licence = fs::read_to_string(fonts_dir().join(&row[6])).expect("the licence file");
		assert!(
			licence.contains("SIL OPEN FONT LICENSE Version 1.1"),
			"{} is not the OFL 1.1",
			row[6]
		);
		assert!(
			licence.contains("Copyright"),
			"{} has no copyright line",
			row[6]
		);
	}
}

#[test]
fn no_reserved_font_name_is_claimed() {
	// A subset or a rename is only licence-clean while the copyright lines claim no Reserved Font
	// Name. If an upstream refresh adds one, this fails and the subsetting note must be revisited.
	for font in BUNDLED {
		let family = font.family.replace(' ', "");
		let licence = fs::read_dir(fonts_dir())
			.expect("fonts dir")
			.filter_map(Result::ok)
			.map(|entry| entry.path())
			.find(|path| {
				path.file_name()
					.and_then(|name| name.to_str())
					.is_some_and(|name| name.starts_with("OFL-") && name.contains(&family))
			})
			.expect("a licence file for the family");
		let text = fs::read_to_string(licence).expect("licence");
		let first_lines: String = text.lines().take(3).collect();
		assert!(
			!first_lines.contains("with Reserved Font Name"),
			"{} claims a Reserved Font Name",
			font.family
		);
	}
}

#[test]
#[cfg(all(feature = "mono-font", feature = "heading-font"))]
fn the_fonts_add_about_a_megabyte() {
	let size = bundled_size();
	assert!(
		(1_000_000..=1_100_000).contains(&size),
		"bundled fonts are {size} bytes; update fonts/PROVENANCE.md and the size decision"
	);
}

/// `mono-font` and `heading-font` decide which faces a build carries, and text that asks for a
/// face left out is still drawn.
#[test]
fn a_build_carries_the_faces_it_asked_for_and_draws_the_others_in_inter() {
	let files: Vec<&str> = BUNDLED.iter().map(|font| font.file).collect();
	assert_eq!(
		files.contains(&"JetBrainsMono-Regular.ttf"),
		cfg!(feature = "mono-font")
	);
	assert_eq!(
		files.contains(&"SpaceGrotesk-Bold.ttf"),
		cfg!(feature = "heading-font")
	);
	let system = TextSystem::new(FontOptions::bundled_only());
	for face in [Face::Body, Face::Heading, Face::Mono] {
		let shaped = system.shape("Setup 123", &TextStyle::new(face, 13.0), None);
		let glyphs: Vec<_> = shaped
			.glyph_runs()
			.into_iter()
			.flat_map(|run| run.glyphs.to_vec())
			.collect();
		assert!(!glyphs.is_empty(), "{face:?}");
		assert!(
			glyphs.iter().all(|glyph| glyph.id != 0),
			"{face:?} drew a missing glyph"
		);
	}
}
