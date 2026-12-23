// The bundled fonts (Inter, Space Grotesk, JetBrains Mono, Noto Sans Arabic) and the optional system fallback.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The bundled fonts and the font context built from them.
//!
//! Up to four OFL 1.1 fonts are embedded in the binary (the `mono-font` and `heading-font`
//! features leave the other two out) (their provenance is in `fonts/PROVENANCE.md`,
//! checked by `tests/fonts.rs`). By default nothing else is ever read: no system font lookup, so
//! shaping, measurement and goldens are the same on every host. A host fallback is opt-in twice
//! over: build with the `system-fonts` feature, then ask for it with
//! [`FontOptions::with_system_fallback`].

use std::sync::Arc;

use fontique::{Blob, Collection, CollectionOptions, SourceCache};
use parley::FontContext;

/// One bundled font file.
#[derive(Copy, Clone, Debug)]
pub struct BundledFont {
	/// The file name in the repository's `fonts/` folder.
	pub file: &'static str,
	/// The family name the font registers under.
	pub family: &'static str,
	/// The font file's bytes.
	pub bytes: &'static [u8],
}

/// Inter Regular: body text.
pub const INTER: &[u8] = include_bytes!("../../../fonts/Inter-Regular.ttf");
/// Space Grotesk Bold: headings.
#[cfg(feature = "heading-font")]
pub const SPACE_GROTESK: &[u8] = include_bytes!("../../../fonts/SpaceGrotesk-Bold.ttf");
/// JetBrains Mono Regular: code and shortcuts.
#[cfg(feature = "mono-font")]
pub const JETBRAINS_MONO: &[u8] = include_bytes!("../../../fonts/JetBrainsMono-Regular.ttf");
/// Noto Sans Arabic Regular: the Arabic fallback in every stack.
pub const NOTO_SANS_ARABIC: &[u8] = include_bytes!("../../../fonts/NotoSansArabic-Regular.ttf");

/// Every bundled font this build carries, in the order they are registered.
pub const BUNDLED: &[BundledFont] = &[
	BundledFont {
		file: "Inter-Regular.ttf",
		family: "Inter",
		bytes: INTER,
	},
	#[cfg(feature = "heading-font")]
	BundledFont {
		file: "SpaceGrotesk-Bold.ttf",
		family: "Space Grotesk",
		bytes: SPACE_GROTESK,
	},
	#[cfg(feature = "mono-font")]
	BundledFont {
		file: "JetBrainsMono-Regular.ttf",
		family: "JetBrains Mono",
		bytes: JETBRAINS_MONO,
	},
	BundledFont {
		file: "NotoSansArabic-Regular.ttf",
		family: "Noto Sans Arabic",
		bytes: NOTO_SANS_ARABIC,
	},
];

/// The total size of the bundled font files, in bytes: what the fonts add to the binary.
pub fn bundled_size() -> usize {
	BUNDLED.iter().map(|font| font.bytes.len()).sum()
}

/// Which house font stack a run of text uses. Arabic falls through to Noto Sans Arabic in all of
/// them.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Face {
	/// Inter: body text and controls.
	#[default]
	Body,
	/// Space Grotesk Bold: headings.
	Heading,
	/// JetBrains Mono: code, shortcuts and numbers that must line up.
	Mono,
}

impl Face {
	/// The CSS-style family list for this face. `fallback` appends the host's emoji and sans-serif
	/// families, which only resolve when system fonts were loaded.
	pub(crate) fn stack(self, fallback: bool) -> &'static str {
		match (self, fallback) {
			(Face::Body, false) => "Inter, 'Noto Sans Arabic'",
			(Face::Heading, false) => "'Space Grotesk', Inter, 'Noto Sans Arabic'",
			(Face::Mono, false) if cfg!(feature = "mono-font") => {
				"'JetBrains Mono', 'Noto Sans Arabic'"
			}
			(Face::Mono, false) => "Inter, 'Noto Sans Arabic'",
			(Face::Body, true) => "Inter, 'Noto Sans Arabic', emoji, sans-serif",
			(Face::Heading, true) => {
				"'Space Grotesk', Inter, 'Noto Sans Arabic', emoji, sans-serif"
			}
			(Face::Mono, true) if cfg!(feature = "mono-font") => {
				"'JetBrains Mono', 'Noto Sans Arabic', emoji, monospace"
			}
			(Face::Mono, true) => "Inter, 'Noto Sans Arabic', emoji, monospace",
		}
	}

	/// The weight asked for: the heading font is bundled in Bold only.
	pub(crate) fn weight(self) -> parley::FontWeight {
		match self {
			Face::Heading => parley::FontWeight::BOLD,
			_ => parley::FontWeight::NORMAL,
		}
	}
}

/// How a [`FontContext`] is built.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct FontOptions {
	system_fallback: bool,
}

impl FontOptions {
	/// The bundled fonts and nothing else. This is the default.
	pub const fn bundled_only() -> FontOptions {
		FontOptions {
			system_fallback: false,
		}
	}

	/// The bundled fonts first, then the host's installed fonts for anything they lack (emoji,
	/// scripts not bundled). Output then depends on the host, so goldens never use it.
	#[cfg(feature = "system-fonts")]
	pub const fn with_system_fallback() -> FontOptions {
		FontOptions {
			system_fallback: true,
		}
	}

	/// Whether the host's fonts are consulted.
	pub const fn system_fallback(self) -> bool {
		self.system_fallback
	}
}

/// Builds a font context holding the bundled fonts. Unless `options` asks for the system fallback,
/// no host font is read.
pub(crate) fn font_context(options: FontOptions) -> FontContext {
	let mut collection = Collection::new(CollectionOptions {
		shared: false,
		system_fonts: options.system_fallback,
	});
	for font in BUNDLED {
		collection.register_fonts(Blob::new(Arc::new(font.bytes)), None);
	}
	FontContext {
		collection,
		source_cache: SourceCache::default(),
	}
}
