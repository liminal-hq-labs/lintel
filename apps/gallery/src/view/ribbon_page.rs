// The ribbon page: every variant and density, and the classic toolbar.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The ribbon page. The live ribbon is the one under the menu bar; the page shows the others as
//! disabled samples, so a click on one never acts on the gallery: full and compact, simplified,
//! collapsed with its panel dropped, and the classic toolbar.

use lintel_core::element::Element;
use lintel_core::layout::{Align, column};
use lintel_i18n::{Msg as Text, msg, t};
use lintel_widgets::ribbon::{
	Ribbon, RibbonDensity, RibbonIcon, RibbonItem, RibbonMode, RibbonState, RibbonVariant,
	classic_toolbar,
};

use super::{caption, section};
use crate::app::{Gallery, Msg};

/// The width a sample is given: the page's column, so a wide ribbon cannot widen the window.
const SAMPLE_WIDTH: f32 = 600.0;

/// The width the fitted sample is given: narrow enough that the Look tab's groups shrink.
const FIT_WIDTH: f32 = 330.0;

impl Gallery {
	pub(super) fn ribbon_page(&self) -> Vec<Element<Msg>> {
		let sample = |caption_text: Text, state: RibbonState| -> Element<Msg> {
			let mut state = state;
			let width = *state.width.get_or_insert(SAMPLE_WIDTH);
			let ribbon: Element<Msg> =
				Ribbon::new(self.ribbon_model(), &state, |_| Msg::Noop).into();
			column([caption(caption_text), ribbon.disabled(true)])
				.width(lintel_core::layout::Dim::Px(width))
				.gap(lintel_core::layout::Space::S2)
				.align(Align::Stretch)
		};
		let state = |edit: &dyn Fn(&mut RibbonState)| {
			let mut state = RibbonState::default();
			edit(&mut state);
			state
		};
		let toolbar: Element<Msg> = classic_toolbar(
			&[
				vec![
					RibbonItem::new("a", t(msg::GALLERY_RIBBON_MENU_BAR), RibbonIcon::MenuBar),
					RibbonItem::new("b", t(msg::GALLERY_RIBBON_TITLE_BAR), RibbonIcon::TitleBar)
						.toggle(true),
				],
				vec![RibbonItem::new(
					"c",
					t(msg::GALLERY_RIBBON_ABOUT),
					RibbonIcon::Help,
				)],
			],
			|_| Msg::Noop,
		);
		vec![section(
			msg::GALLERY_PAGE_RIBBON,
			[
				sample(msg::GALLERY_RIBBON_CAPTION_FULL, state(&|_| {})),
				sample(
					msg::GALLERY_RIBBON_CAPTION_COMPACT,
					state(&|s| {
						s.density = RibbonDensity::Compact;
						s.mode = RibbonMode::Expert;
					}),
				),
				sample(
					msg::GALLERY_RIBBON_CAPTION_SIMPLIFIED,
					state(&|s| s.variant = RibbonVariant::Simplified),
				),
				sample(
					msg::GALLERY_RIBBON_CAPTION_COLLAPSED,
					state(&|s| {
						s.variant = RibbonVariant::Collapsed;
						s.dropped = true;
						s.inline_panel = true;
					}),
				),
				sample(
					msg::GALLERY_RIBBON_CAPTION_FIT,
					state(&|s| {
						s.tab = 2;
						s.mode = RibbonMode::Expert;
						s.width = Some(FIT_WIDTH);
					}),
				),
				column([
					caption(msg::GALLERY_RIBBON_CAPTION_CLASSIC),
					toolbar.disabled(true),
				])
				.width(lintel_core::layout::Dim::Px(SAMPLE_WIDTH))
				.gap(lintel_core::layout::Space::S2)
				.align(Align::Stretch),
			],
		)]
	}
}
