// Rendering: one display list, a CPU backend and a GPU backend.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Rendering for Lintel. One display list, two backends: `cpu` (vello_cpu through softbuffer, used
//! for goldens and as the fallback) and `gpu` (vello on wgpu, behind the default `gpu` feature).
//!
//! A stub: the modules below are registered so the work packages that fill them do not contend over
//! this file.

pub mod backend;
pub mod choose;
pub mod cpu;
#[cfg(feature = "gpu")]
pub mod gpu;
pub mod shadow;

pub use backend::{Backend, BackendKind, RenderError, Target};
