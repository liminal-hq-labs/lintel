// The Lintel gallery: every widget in every state, as an app on the real shell.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Lintel gallery: every widget, in every state, on pages, in every theme, locale, scale and
//! renderer. It is the app the evidence screenshots come from and the source of the gallery
//! goldens.
//!
//! [`Gallery`] is an ordinary core [`App`](lintel_core::app::App), so the goldens drive it in the
//! test harness and the binary runs it on the shell. `docs/gallery.md` says what each page shows.

pub mod about;
pub mod app;
#[cfg(feature = "drive")]
pub mod drive;
pub mod jobs;
pub mod pages;
pub mod settings;
mod text;
mod view;

pub use app::{Gallery, Launcher, Msg};
pub use pages::Page;
pub use settings::{Renderer, Settings};
pub use text::ShellText;
