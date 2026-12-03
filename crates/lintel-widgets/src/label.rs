// The label: static text, re-exported from core.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The label: static text.
//!
//! Core already ships `Label` with its tones and text styles as the reference every widget copies,
//! and it is exactly the toolkit's label, so it is re-exported here rather than written twice.
//! Apps name it as `lintel_widgets::label::Label`.

pub use lintel_core::reference::{Label, LabelTone};
