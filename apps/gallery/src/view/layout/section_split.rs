// The sections and split panes section of the layout page.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The sections and split panes section of the layout page. Empty until the widget's package fills it in: it
//! holds the section's own state and messages, and the page forwards both here.

use lintel_core::element::Element;
use lintel_core::task::Task;
use lintel_i18n::msg;

use crate::app::{Gallery, Msg};
use crate::view::section;

/// What this section remembers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State;

/// What happens in this section.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {}

impl State {
	/// Applies `event` to the section's state.
	pub fn update(&mut self, event: Event) -> Task<Msg> {
		match event {}
	}
}

impl Gallery {
	pub(in crate::view) fn section_split_section(&self) -> Element<Msg> {
		section(msg::GALLERY_LAYOUT_SECTION_SPLIT, [])
	}
}
