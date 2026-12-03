// The display list: shapes, text runs, images, clips and layers.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The display list. Core paints into it; the CPU and GPU backends both draw it. No platform dependency.
//!
//! A stub: the modules below are registered so the work packages that fill them do not contend over
//! this file.

pub mod clip;
pub mod image;
pub mod layer;
pub mod list;
pub mod paint;
pub mod shape;
pub mod text_run;

pub use list::DisplayList;
