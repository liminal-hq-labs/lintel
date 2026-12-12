// The canvas page.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The canvas page: one section for each widget, each in its own file.

pub(crate) mod image_view;
pub(crate) mod tile_grid;
pub(crate) mod toolbar;

use lintel_core::element::Element;

use crate::app::{Gallery, Msg};

impl Gallery {
	pub(super) fn canvas_page(&self) -> Vec<Element<Msg>> {
		vec![
			self.toolbar_section(),
			self.image_view_section(),
			self.tile_grid_section(),
		]
	}
}
