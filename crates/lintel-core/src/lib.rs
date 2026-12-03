// Core: the widget tree, the app loop, events, focus, layout and the accessibility tree.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Core of Lintel: the Elm-style app loop, the element tree, events, focus, layout and the
//! accessibility tree. No platform dependency: no winit, wgpu, softbuffer or OS crate.
//!
//! A stub: the modules below are registered so the work packages that fill them do not contend over
//! this file.

pub mod a11y;
pub mod app;
pub mod element;
pub mod event;
pub mod focus;
pub mod id;
pub mod layout;
pub mod proxy;
pub mod state;
pub mod task;
pub mod text_measure;
pub mod window_controls;
