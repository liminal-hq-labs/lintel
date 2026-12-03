// File dialogs through the XDG desktop portal.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! File dialogs through the XDG desktop portal (UIK-20).
//!
//! `rfd` is built with only its `xdg-portal` feature, so there is no GTK dependency: the desktop's
//! own file chooser opens, in the desktop's own style, and it is modal to the window it is given.
//! The calls block until the person answers, so run them on a background thread (a core
//! [`Task::spawn`](lintel_core::task::Task::spawn)) and send the answer back through the app's
//! proxy. The dialog's text (its title, the filter names) is the caller's, from the catalogue.

use std::path::PathBuf;

use winit::window::Window;

/// A named set of file extensions, such as "Images" with `["png", "jpg"]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
	/// What the chooser calls the set.
	pub name: String,
	/// Extensions without the dot.
	pub extensions: Vec<String>,
}

/// What a file dialog is asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DialogRequest {
	/// The dialog's title.
	pub title: String,
	/// The folder it opens in, if the caller has one.
	pub directory: Option<PathBuf>,
	/// The file types offered.
	pub filters: Vec<Filter>,
	/// For a save dialog, the file name offered.
	pub file_name: Option<String>,
}

fn build(request: &DialogRequest, parent: Option<&Window>) -> rfd::FileDialog {
	let mut dialog = rfd::FileDialog::new().set_title(&request.title);
	if let Some(directory) = &request.directory {
		dialog = dialog.set_directory(directory);
	}
	if let Some(name) = &request.file_name {
		dialog = dialog.set_file_name(name);
	}
	for filter in &request.filters {
		dialog = dialog.add_filter(&filter.name, &filter.extensions);
	}
	match parent {
		Some(window) => dialog.set_parent(window),
		None => dialog,
	}
}

/// Asks for one file to open. `None` when the person cancels or no portal answers.
pub fn pick_file(request: &DialogRequest, parent: Option<&Window>) -> Option<PathBuf> {
	build(request, parent).pick_file()
}

/// Asks for a place to save. `None` when the person cancels or no portal answers.
pub fn save_file(request: &DialogRequest, parent: Option<&Window>) -> Option<PathBuf> {
	build(request, parent).save_file()
}

/// Asks for a folder. `None` when the person cancels or no portal answers.
pub fn pick_folder(request: &DialogRequest, parent: Option<&Window>) -> Option<PathBuf> {
	build(request, parent).pick_folder()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_request_builds_without_a_window() {
		// Building does not open anything; this checks the filter and title plumbing compiles and
		// runs. Opening a dialog needs a desktop portal, which the owner's check covers.
		let request = DialogRequest {
			title: "Open".into(),
			directory: Some(PathBuf::from("/tmp")),
			filters: vec![Filter {
				name: "Images".into(),
				extensions: vec!["png".into(), "jpg".into()],
			}],
			file_name: Some("a.png".into()),
		};
		let _dialog = build(&request, None);
	}
}
