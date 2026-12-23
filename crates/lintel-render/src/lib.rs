// Rendering: one display list, a CPU backend and a GPU backend.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Rendering for Lintel. One display list, two backends: `cpu` (vello_cpu through softbuffer, used
//! for goldens and as the fallback) and `gpu` (vello on wgpu, behind the default `gpu` feature).
//!
//! - [`backend`]: the [`Backend`] trait and the [`Frame`] a backend hands back.
//! - [`cpu`]: [`CpuBackend`] (scene to a vello_cpu pixmap, golden and fast modes) and the softbuffer
//!   [`Presenter`](cpu::Presenter).
//! - [`shadow`]: the nine-slice shadow images and their cache.
//! - [`choose`]: the `auto`, `cpu` and `gpu` choice.
//! - `picture` (feature `png`): a display list drawn with no window, and written as a PNG.

pub mod backend;
pub mod choose;
pub mod cpu;
#[cfg(feature = "gpu")]
pub mod gpu;
#[cfg(feature = "png")]
pub mod picture;
pub mod shadow;

pub use backend::{Backend, BackendKind, Frame, RenderError, Target};
pub use choose::{ChooseError, Decision, GpuProbe, RendererChoice, choose, probe_gpu};
pub use cpu::{CpuBackend, CpuMode};
pub use shadow::{ShadowCache, ShadowSpec};
