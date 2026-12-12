// The inputs page.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The inputs page: one section for each widget, each in its own file.

pub(crate) mod number_field;
pub(crate) mod slider;

use lintel_core::element::Element;

use crate::app::{Gallery, Msg};

impl Gallery {
	pub(super) fn inputs_page(&self) -> Vec<Element<Msg>> {
		vec![self.number_field_section(), self.slider_section()]
	}
}
