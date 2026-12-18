// The chrome page: title bars in the four controls styles, and the status bar.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The chrome page: the title bar in each of the four controls styles, drawn disabled so a click
//! on a sample never acts on the gallery's own window, and the status bar.

use lintel_core::element::Element;
use lintel_core::layout::Space;
use lintel_core::layout::column;
use lintel_i18n::{Msg as Text, msg, t};
use lintel_widgets::label::{Label, LabelTone};
use lintel_widgets::quick_actions::{QuickAction, QuickActions};
use lintel_widgets::ribbon::RibbonIcon;
use lintel_widgets::shortcuts::Shortcut;
use lintel_widgets::status_bar::StatusBar;
use lintel_widgets::title_bar::{TitleAlign, TitleBar};
use lintel_widgets::window_buttons::ControlsStyle;

use super::{caption, section};
use crate::app::{Gallery, Msg};

pub(super) fn style_name(style: ControlsStyle) -> Text {
	match style {
		ControlsStyle::Gnome => msg::GALLERY_STYLE_GNOME,
		ControlsStyle::Kde => msg::GALLERY_STYLE_KDE,
		ControlsStyle::Cinnamon => msg::GALLERY_STYLE_CINNAMON,
		ControlsStyle::Win11 => msg::GALLERY_STYLE_WIN11,
		ControlsStyle::Win10 => msg::GALLERY_STYLE_WIN10,
		ControlsStyle::MacOs => msg::GALLERY_STYLE_MACOS,
	}
}

impl Gallery {
	pub(super) fn chrome_page(&self) -> Vec<Element<Msg>> {
		let mut bars = Vec::new();
		for style in ControlsStyle::ALL {
			let bar = TitleBar::new()
				.title(t(msg::GALLERY_TITLE))
				.subtitle(t(style_name(style)))
				.controls_style(style)
				.title_align(if style.is_flush() {
					TitleAlign::Start
				} else {
					TitleAlign::Center
				})
				.show_always_on_top(style == ControlsStyle::Gnome);
			bars.push(caption(style_name(style)));
			bars.push(Element::from(bar).disabled(true));
		}
		// The names rule: the centre holds the document's name, the app's name lives on the app menu
		// button, and the quick actions sit right of that button. Each sample bar is inert.
		let quick = |width: Option<f32>| {
			let mut bar = TitleBar::new()
				.controls_style(ControlsStyle::Gnome)
				.start(
					Label::new(t(msg::GALLERY_TITLE))
						.style("ui-base")
						.tone(LabelTone::Primary),
				)
				.quick_actions(QuickActions::new(
					t(msg::GALLERY_QUICK_ACTIONS),
					vec![
						QuickAction::new(
							"save",
							t(msg::GALLERY_CHROME_SAMPLE_SAVE),
							RibbonIcon::Save,
							Msg::Noop,
						)
						.shortcut(Shortcut::ctrl('s'))
						.badge(t(msg::GALLERY_CHROME_SAMPLE_UNSAVED)),
						QuickAction::new(
							"undo",
							t(msg::GALLERY_CHROME_SAMPLE_UNDO),
							RibbonIcon::Undo,
							Msg::Noop,
						)
						.shortcut(Shortcut::ctrl('z'))
						.disabled(true),
						QuickAction::new(
							"grid",
							t(msg::GALLERY_CHROME_SAMPLE_GRID),
							RibbonIcon::Page,
							Msg::Noop,
						)
						.pressed(true),
					],
				));
			if let Some(width) = width {
				bar = bar.available_width(width);
			}
			bar
		};
		bars.push(caption(msg::GALLERY_CHROME_QUICK_BAR));
		bars.push(
			Element::from(quick(None).instance_title(Some(t(msg::GALLERY_CHROME_SAMPLE_DOC))))
				.disabled(true),
		);
		bars.push(caption(msg::GALLERY_CHROME_NO_NAME_BAR));
		bars.push(Element::from(quick(None)).disabled(true));
		bars.push(caption(msg::GALLERY_CHROME_COLLAPSED_BAR));
		bars.push(
			Element::from(
				quick(Some(260.0)).instance_title(Some(t(msg::GALLERY_CHROME_SAMPLE_DOC))),
			)
			.width(lintel_core::layout::Dim::Px(260.0))
			.disabled(true),
		);
		let status = Element::from(
			StatusBar::new()
				.text(t(msg::GALLERY_CHROME_READY))
				.end(
					Label::new(t(msg::GALLERY_CHROME_END))
						.style("ui-sm")
						.tone(LabelTone::Muted),
				)
				.rounded(true),
		);
		vec![
			section(msg::GALLERY_CHROME_BARS, [column(bars).gap(Space::S2)]),
			section(msg::GALLERY_CHROME_STATUS, [status]),
		]
	}
}
