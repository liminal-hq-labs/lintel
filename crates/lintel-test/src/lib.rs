// The headless harness: scripted input, PNG goldens, accessibility goldens and GPU parity.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The headless test harness. It depends on everything except `lintel-shell`, so every widget test
//! runs without a window.
//!
//! A stub: the modules below are registered and empty.

pub mod golden;
pub mod harness;
pub mod parity;
