// Text: parley and fontique behind a measurement trait, with the bundled fonts.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Text for Lintel: shaping, bidi, line breaking, caret geometry and the bundled fonts. No platform
//! dependency.
//!
//! - [`fonts`]: the four bundled OFL fonts, and the opt-in host fallback.
//! - [`shaping`]: [`TextSystem`], the shaping cache and [`ShapedText`].
//! - [`measure`]: [`Measurer`], core's `TextMeasure` over a style.
//! - [`shared`]: [`SharedText`], core's `TextMeasure` with every style and the glyph runs.
//! - [`bidi`], [`caret`], [`glyph_runs`]: queries on shaped text.
//!
//! ```
//! use lintel_core::text_measure::TextMeasure;
//! use lintel_text::{TextStyle, TextSystem};
//!
//! let system = TextSystem::default();
//! let (width, height) = system.measurer(TextStyle::body()).measure("Save", None);
//! assert!(width > 0.0 && height > 0.0);
//! ```

pub mod bidi;
pub mod caret;
pub mod fonts;
pub mod glyph_runs;
pub mod measure;
pub mod shaping;
pub mod shared;

pub use caret::{Affinity, Caret, CaretStop, Rect};
pub use fonts::{Face, FontOptions};
pub use glyph_runs::{Glyph, GlyphRun};
pub use measure::Measurer;
pub use shaping::{CacheStats, Direction, ShapedText, TextAlign, TextStyle, TextSystem};
pub use shared::SharedText;
