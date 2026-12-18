// Design tokens for Lintel: the vendored Liminal HQ Design System, resolved into typed themes.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Design tokens for Lintel.
//!
//! Loads the vendored Liminal HQ Design System export (`themes/tokens.json`), resolves its
//! `{reference}` values and per-theme overrides, and returns a typed [`Theme`] for each of the five
//! shipped themes: `afterglow`, `afterglow-dark`, `afterglow-charcoal`, `afterglow-light` and the
//! opt-in `afterglow-classic`.
//!
//! Widgets read roles (`theme.surface.app`, `theme.text.primary`, `theme.chrome.accent`), never hex
//! values, so changing the theme changes data only.

mod colour;
mod error;
mod metrics;
mod overrides;
mod roles;
mod source;
mod theme;

pub use colour::{Rgba, contrast};
pub use error::TokenError;
pub use metrics::{
	Blur, Easing, FontSizes, Fonts, Layout, Motion, Radius, Shadow, Shadows, Spacing, TypeStyle,
	WindowMetrics,
};
pub use overrides::{ContrastFinding, OverrideError, ThemeOverride, contrast_findings};
pub use roles::{Accents, Borders, Chrome, Editor, Status, Surfaces, Syntax, TextColours};
pub use theme::{Scheme, Theme, ThemeId};

/// The theme every unthemed token value belongs to.
pub const BASE_THEME: &str = "afterglow";
