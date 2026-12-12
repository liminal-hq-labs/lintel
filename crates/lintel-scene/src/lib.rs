// The display list: shapes, text runs, images, clips and layers.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The display list. Core paints into it; the CPU and GPU backends both draw it. No platform
//! dependency.
//!
//! The list holds fills, strokes, rounded rectangles, paths, glyph runs, images, nine-slice
//! images, clips and opacity layers, on Linebender's plain geometry and paint types (kurbo and
//! peniko, which vello and vello_cpu both take). It is data only: nothing here draws.

pub mod clip;
pub mod image;
pub mod layer;
pub mod list;
pub mod live;
pub mod paint;
pub mod shape;
pub mod text_run;

pub use list::{DisplayList, Item};
pub use paint::{Brush, Colour};
pub use shape::{BezPath, Insets, Point, Rect, RoundedRect, Shape, Size, Vec2};
pub use text_run::{Glyph, GlyphRun};
