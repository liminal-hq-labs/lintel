// The gallery's pages.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The gallery's pages, in the order the sidebar lists them.

use lintel_i18n::{Msg, msg};

/// One page of the gallery.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Page {
	/// Title bars in the four controls styles, and the status bar.
	#[default]
	Chrome,
	/// Buttons, fields, choices, badges and cards.
	Forms,
	/// The menu bar, the app menu and the context menu.
	Menus,
	/// Lists, the tree, tabs, the step sidebar and the scroll view.
	Lists,
	/// Progress bars, the phase list and the log view.
	Progress,
	/// Toasts of each tone.
	Toasts,
	/// Dialogs and the file picker.
	Dialogs,
	/// The ribbon and the classic toolbar.
	Ribbon,
	/// The toolbar, the image viewer and the tile grid.
	Canvas,
	/// The number field and the slider.
	Inputs,
	/// Sections, split panes and two-axis scrolling.
	Layout,
}

impl Page {
	/// Every page, in sidebar order.
	pub const ALL: [Page; 11] = [
		Page::Chrome,
		Page::Forms,
		Page::Menus,
		Page::Lists,
		Page::Progress,
		Page::Toasts,
		Page::Dialogs,
		Page::Ribbon,
		Page::Canvas,
		Page::Inputs,
		Page::Layout,
	];

	/// The name `--page` takes, and the golden folder uses.
	pub const fn name(self) -> &'static str {
		match self {
			Page::Chrome => "chrome",
			Page::Forms => "forms",
			Page::Menus => "menus",
			Page::Lists => "lists",
			Page::Progress => "progress",
			Page::Toasts => "toasts",
			Page::Dialogs => "dialogs",
			Page::Ribbon => "ribbon",
			Page::Canvas => "canvas",
			Page::Inputs => "inputs",
			Page::Layout => "layout",
		}
	}

	/// The page called `name`.
	pub fn from_name(name: &str) -> Option<Page> {
		Page::ALL.into_iter().find(|page| page.name() == name)
	}

	/// Where the page is in [`Page::ALL`].
	pub fn index(self) -> usize {
		Page::ALL.iter().position(|page| *page == self).unwrap_or(0)
	}

	/// The catalogue message that names the page.
	pub const fn title(self) -> Msg {
		match self {
			Page::Chrome => msg::GALLERY_PAGE_CHROME,
			Page::Forms => msg::GALLERY_PAGE_FORMS,
			Page::Menus => msg::GALLERY_PAGE_MENUS,
			Page::Lists => msg::GALLERY_PAGE_LISTS,
			Page::Progress => msg::GALLERY_PAGE_PROGRESS,
			Page::Toasts => msg::GALLERY_PAGE_TOASTS,
			Page::Dialogs => msg::GALLERY_PAGE_DIALOGS,
			Page::Ribbon => msg::GALLERY_PAGE_RIBBON,
			Page::Canvas => msg::GALLERY_PAGE_CANVAS,
			Page::Inputs => msg::GALLERY_PAGE_INPUTS,
			Page::Layout => msg::GALLERY_PAGE_LAYOUT,
		}
	}

	/// The catalogue message that says what the page shows.
	pub const fn intro(self) -> Msg {
		match self {
			Page::Chrome => msg::GALLERY_INTRO_CHROME,
			Page::Forms => msg::GALLERY_INTRO_FORMS,
			Page::Menus => msg::GALLERY_INTRO_MENUS,
			Page::Lists => msg::GALLERY_INTRO_LISTS,
			Page::Progress => msg::GALLERY_INTRO_PROGRESS,
			Page::Toasts => msg::GALLERY_INTRO_TOASTS,
			Page::Dialogs => msg::GALLERY_INTRO_DIALOGS,
			Page::Ribbon => msg::GALLERY_INTRO_RIBBON,
			Page::Canvas => msg::GALLERY_INTRO_CANVAS,
			Page::Inputs => msg::GALLERY_INTRO_INPUTS,
			Page::Layout => msg::GALLERY_INTRO_LAYOUT,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::Page;

	#[test]
	fn every_page_is_found_by_its_name_and_its_place() {
		for (index, page) in Page::ALL.into_iter().enumerate() {
			assert_eq!(Page::from_name(page.name()), Some(page));
			assert_eq!(page.index(), index);
		}
		assert_eq!(Page::from_name("nope"), None);
	}
}
