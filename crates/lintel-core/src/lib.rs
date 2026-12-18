// Core: the widget tree, the app loop, events, focus, layout and the accessibility tree.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Core of Lintel: the Elm-style app loop, the element tree, events, focus, layout and the
//! accessibility tree. No platform dependency: no winit, wgpu, softbuffer or OS crate.
//!
//! An app implements [`app::App`]; a [`runtime::Runtime`] owns it, rebuilds its view after each
//! message, routes events, and produces a `lintel-scene` display list and an AccessKit tree.
//! Widgets implement [`widget::Widget`]; `reference` holds the two the toolkit's tests are built on.

pub mod a11y;
pub mod anim;
pub mod app;
pub mod appearance;
pub mod cursor;
pub mod element;
pub mod event;
pub mod exec;
pub mod focus;
pub mod geometry;
pub mod id;
pub mod layout;
pub mod overlay;
pub mod popup;
pub mod proxy;
pub mod reference;
pub mod region;
pub mod runtime;
pub mod state;
pub mod task;
pub mod testing;
pub mod text_measure;
mod tree;
pub mod widget;
pub mod window_controls;
