// Text: parley and fontique behind a measurement trait, with the bundled fonts.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Text for Lintel: shaping, bidi, line breaking, caret geometry and the bundled fonts. No platform
//! dependency.
//!
//! A stub: the modules below are registered so the work packages that fill them do not contend over
//! this file.

pub mod bidi;
pub mod caret;
pub mod fonts;
pub mod glyph_runs;
pub mod measure;
pub mod shaping;
