// The layout page.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The layout page: one section for each widget, each in its own file.

pub(crate) mod scroll;
pub(crate) mod section_split;

use lintel_core::element::Element;

use crate::app::{Gallery, Msg};

impl Gallery {
	pub(super) fn layout_page(&self) -> Vec<Element<Msg>> {
		vec![self.section_split_section(), self.scroll_section()]
	}
}
