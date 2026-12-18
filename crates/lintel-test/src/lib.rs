// The headless harness: scripted input, PNG goldens, accessibility goldens and GPU parity.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The headless test harness. It depends on everything except `lintel-shell`, so every widget test
//! runs without a window.
//!
//! - [`Harness`] builds an app in a `lintel-core` runtime with real text, scripts input into it
//!   (`click`, `press`, `type_text`, `tab`, `wheel`, and by accessible name), and draws it on the
//!   CPU backend in its golden mode.
//! - [`Harness::assert_png`] and [`Harness::assert_a11y`] compare the frame and the accessibility
//!   tree with the files in `tests/golden/`. `LINTEL_UPDATE_GOLDEN=1` rewrites them.
//! - [`golden`] has the same checks for a hand-built display list, and [`parity`] the metric that
//!   decides whether a GPU frame matches a CPU golden.
//!
//! Goldens are CPU f32 frames: byte-identical on every machine. A GPU frame is never committed.

pub mod drive;
pub mod golden;
pub mod harness;
pub mod parity;
pub mod text;

pub use harness::{Announced, Harness, HarnessBuilder, assert_list_png, render_list};
pub use text::SharedText;
