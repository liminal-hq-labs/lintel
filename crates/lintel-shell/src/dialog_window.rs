// Dialog windows and the system's file dialogs.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Dialog windows and the system's file dialogs.
//!
//! **Dialog windows.** [`open`] puts an app in a modal child window (UIK-77, UIK-78) and reports
//! how it was answered: [`AnswerSlot`] delivers the first answer an app sends and, when the window
//! closes without one (the person used the window's own Close, or the system closed it), a
//! `dismissed` value instead, so the caller hears exactly once. The widgets crate's `Dialog`
//! and `MessageDialog` are the usual apps to open; this module knows nothing of them.
//!
//! **Modal on Windows (UIK-136).** The parent is made modal two ways. The shell drops the parent's
//! input events everywhere, as on Linux. On Windows the dialog is also given the parent as its
//! *owner* ([`own`]), so it stays above the parent, hides and shows with it and has no taskbar
//! button of its own, and the parent is disabled with `EnableWindow(FALSE)`
//! ([`set_parent_enabled`]), so the system itself refuses its clicks and keys and gives the
//! parent its disabled look in the Alt+Tab list. It is enabled again before the dialog is
//! destroyed, or the system would activate another program's window instead of the parent. On
//! other systems both calls do nothing.
//!
//! **Transient on Linux.** The dialog is also declared a child of its parent to the window system
//! ([`WindowHooks::transient`](crate::app::WindowHooks::transient)): `xdg_toplevel.set_parent` on
//! Wayland and `WM_TRANSIENT_FOR` on X11, so the compositor or window manager keeps it above the
//! parent and gives the parent the focus when it closes.
//!
//! **File dialogs (UIK-20, UIK-134).** [`FileDialogRequest`] describes an open, save or folder
//! dialog. [`pick`] opens it and waits; [`pick_in_background`] runs it on its own thread and calls
//! back when the person answers, which is what an app wants (post the path through its `Proxy`).
//! `rfd` opens the XDG desktop portal's chooser on Linux and the common item dialogs on Windows;
//! both are modal to the window they are given. Without a parent they are modal to the process.
//! The dialog's title and filter names are the caller's, from the catalogue.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use lintel_core::app::App;
use lintel_core::event::{Event, Key, KeyEvent};
use lintel_core::runtime::Runtime;
use lintel_core::text_measure::TextMeasure;
use lintel_tokens::Theme;
use winit::window::{Window, WindowAttributes};

use crate::child::{ChildId, ChildRequest, ChildSpec, Host, Wake};
use crate::proxy::ShellProxy;

// --- Dialog windows -------------------------------------------------------------------------

type Done<T> = Box<dyn FnOnce(T) + Send>;

/// Delivers a dialog's answer to its caller once, whichever way the dialog ends.
pub struct AnswerSlot<T> {
	inner: Arc<Mutex<Option<Done<T>>>>,
}

impl<T> Clone for AnswerSlot<T> {
	fn clone(&self) -> Self {
		AnswerSlot {
			inner: Arc::clone(&self.inner),
		}
	}
}

impl<T: 'static> AnswerSlot<T> {
	/// A slot that calls `done` with the first value sent.
	pub fn new(done: impl FnOnce(T) + Send + 'static) -> AnswerSlot<T> {
		AnswerSlot {
			inner: Arc::new(Mutex::new(Some(Box::new(done)))),
		}
	}

	/// Sends `answer`. Does nothing if an answer was already sent. Returns whether this one was
	/// delivered.
	pub fn send(&self, answer: T) -> bool {
		let done = self
			.inner
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.take();
		match done {
			Some(done) => {
				done(answer);
				true
			}
			None => false,
		}
	}

	/// Whether an answer was already delivered.
	pub fn answered(&self) -> bool {
		self.inner
			.lock()
			.unwrap_or_else(PoisonError::into_inner)
			.is_none()
	}
}

/// How a dialog window is made.
pub struct DialogWindow {
	/// The window's logical size.
	pub size: (f64, f64),
	/// The window that is blocked while it is open.
	pub parent: crate::child::WindowKey,
	/// The name of the control that has the focus when the dialog opens, usually the default
	/// button (`DialogSpec::default_label`). `None` leaves nothing focused.
	pub focus: Option<String>,
}

impl DialogWindow {
	/// A dialog of `size` over the main window, with nothing focused.
	pub fn new(size: (f64, f64)) -> DialogWindow {
		DialogWindow {
			size,
			parent: crate::child::WindowKey::Main,
			focus: None,
		}
	}

	/// Puts the focus on the control named `name` when the dialog opens.
	pub fn focus_on(mut self, name: Option<String>) -> DialogWindow {
		self.focus = name;
		self
	}
}

/// The most Tab presses [`focus_on_name`] makes looking for a control.
const MOST_TABS: usize = 64;

/// Moves the focus of a runtime that has nothing focused to the control named `name`, by pressing
/// Tab as a person would, so the ring shows as it does for someone who opened the dialog with the
/// keyboard. Returns whether the control was found; if not the focus is where the last Tab left it
/// (the first control wraps back round after one lap).
pub fn focus_on_name(host: &mut dyn Host, name: &str) -> bool {
	let found = (0..MOST_TABS).any(|_| {
		host.handle_event(Event::Key(KeyEvent::press(Key::Tab)));
		let update = host.accessibility();
		update
			.nodes
			.iter()
			.find(|(id, _)| *id == update.focus)
			.is_some_and(|(_, node)| node.label() == Some(name))
	});
	// Reading the tree used up its "described once" mark; the screen reader's first read must
	// describe everything.
	host.reset_accessibility();
	found
}

/// Opens `app` in a modal dialog window over `window.parent`, and returns its id.
///
/// `make` builds the app, and `text` the text measurer, on the event loop's thread (a measurer
/// need not be `Send`); `make` is given the slot the app should answer through (clone it into the
/// app). `dismissed` is delivered through the slot if the window closes
/// without an answer. Returns `false` in the second place when the loop has ended.
pub fn open<A, T, M>(
	shell: &ShellProxy,
	window: DialogWindow,
	theme: Theme,
	text: impl FnOnce() -> M + Send + 'static,
	slot: AnswerSlot<T>,
	dismissed: T,
	make: impl FnOnce(AnswerSlot<T>) -> A + Send + 'static,
) -> (ChildId, bool)
where
	A: App,
	T: Send + 'static,
	M: TextMeasure + 'static,
{
	let mut spec = ChildSpec::dialog(window.size);
	spec.parent = window.parent;
	let id = spec.id;
	let focus = window.focus;
	let build_slot = slot.clone();
	let sent = shell.open_child(ChildRequest {
		spec,
		build: Box::new(move |wake: Wake| {
			let app = make(build_slot);
			let mut runtime = Runtime::with_waker(app, theme, text(), move || wake());
			if let Some(name) = focus {
				focus_on_name(&mut runtime, &name);
			}
			Box::new(runtime) as Box<dyn Host>
		}),
		on_close: Some(Box::new(move || {
			slot.send(dismissed);
		})),
	});
	(id, sent)
}

// --- Modal parents --------------------------------------------------------------------------

/// Makes `attributes` describe a window owned by `parent`, on Windows; elsewhere returns them
/// unchanged.
#[cfg(windows)]
pub fn own(attributes: WindowAttributes, parent: Option<&Window>) -> WindowAttributes {
	use raw_window_handle::{HasWindowHandle, RawWindowHandle};
	use winit::platform::windows::WindowAttributesExtWindows;

	let Some(parent) = parent else {
		return attributes;
	};
	match parent.window_handle().map(|handle| handle.as_raw()) {
		Ok(RawWindowHandle::Win32(handle)) => attributes.with_owner_window(handle.hwnd.get()),
		_ => attributes,
	}
}

/// Makes `attributes` describe a window owned by `parent`, on Windows; elsewhere returns them
/// unchanged.
#[cfg(not(windows))]
pub fn own(attributes: WindowAttributes, _parent: Option<&Window>) -> WindowAttributes {
	attributes
}

/// Enables or disables `parent` for input, on Windows; elsewhere does nothing (the shell drops a
/// blocked window's events itself).
#[cfg(windows)]
pub fn set_parent_enabled(parent: &Window, enabled: bool) {
	use winit::platform::windows::WindowExtWindows;

	parent.set_enable(enabled);
}

/// Enables or disables `parent` for input, on Windows; elsewhere does nothing (the shell drops a
/// blocked window's events itself).
#[cfg(not(windows))]
pub fn set_parent_enabled(_parent: &Window, _enabled: bool) {}

// --- File dialogs ---------------------------------------------------------------------------

/// What a file dialog asks for.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum FileKind {
	/// One existing file.
	#[default]
	OpenFile,
	/// A place to save a file.
	SaveFile,
	/// One folder.
	Folder,
}

/// A named set of file extensions, such as "Images" with `["png", "jpg"]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFilter {
	/// What the chooser calls the set.
	pub name: String,
	/// Extensions without the dot.
	pub extensions: Vec<String>,
}

/// What a file dialog is asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileDialogRequest {
	/// Open, save or folder.
	pub kind: FileKind,
	/// The dialog's title.
	pub title: String,
	/// The folder it opens in, if the caller has one.
	pub directory: Option<PathBuf>,
	/// The file types offered (not used for a folder).
	pub filters: Vec<FileFilter>,
	/// For a save dialog, the file name offered.
	pub file_name: Option<String>,
}

/// The extensions of a filter as the chooser should match them. The portal matches globs and the
/// desktop's choosers are case sensitive, so `png` alone hides `PHOTO.PNG`: each extension is
/// offered in lower and upper case, and `*` (any file) is left alone.
fn with_case_variants(extensions: &[String]) -> Vec<String> {
	let mut all: Vec<String> = Vec::new();
	for extension in extensions {
		for variant in [extension.to_lowercase(), extension.to_uppercase()] {
			if !all.contains(&variant) {
				all.push(variant);
			}
		}
	}
	all
}

fn build(request: &FileDialogRequest, parent: Option<&Window>) -> rfd::FileDialog {
	let mut dialog = rfd::FileDialog::new().set_title(&request.title);
	if let Some(directory) = &request.directory {
		dialog = dialog.set_directory(directory);
	}
	if let Some(name) = &request.file_name {
		dialog = dialog.set_file_name(name);
	}
	if request.kind != FileKind::Folder {
		for filter in &request.filters {
			dialog = dialog.add_filter(&filter.name, &with_case_variants(&filter.extensions));
		}
	}
	match parent {
		Some(window) => dialog.set_parent(window),
		None => dialog,
	}
}

/// Opens the dialog and waits for the answer. `None` when the person cancels or no chooser
/// answers. Blocks, so call it from a background thread, or use [`pick_in_background`].
pub fn pick(request: &FileDialogRequest, parent: Option<&Window>) -> Option<PathBuf> {
	let dialog = build(request, parent);
	match request.kind {
		FileKind::OpenFile => dialog.pick_file(),
		FileKind::SaveFile => dialog.save_file(),
		FileKind::Folder => dialog.pick_folder(),
	}
}

/// Opens the dialog on a thread of its own and calls `done` there with the answer. Post the path
/// into the app through its `Proxy` from `done`.
pub fn pick_in_background(
	request: FileDialogRequest,
	done: impl FnOnce(Option<PathBuf>) + Send + 'static,
) {
	std::thread::spawn(move || done(pick(&request, None)));
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicUsize, Ordering};

	use super::*;

	#[test]
	fn the_first_answer_is_delivered_and_no_other() {
		let heard = Arc::new(Mutex::new(Vec::new()));
		let slot = AnswerSlot::new({
			let heard = Arc::clone(&heard);
			move |answer: u32| heard.lock().expect("lock").push(answer)
		});
		let copy = slot.clone();
		assert!(!slot.answered());
		assert!(copy.send(3));
		assert!(slot.answered());
		// The window closing afterwards sends the dismissal, which is dropped.
		assert!(!slot.send(0));
		assert_eq!(*heard.lock().expect("lock"), vec![3]);
	}

	#[test]
	fn a_dismissal_is_delivered_when_nothing_was_answered() {
		let calls = Arc::new(AtomicUsize::new(0));
		let slot = AnswerSlot::new({
			let calls = Arc::clone(&calls);
			move |_: u32| {
				calls.fetch_add(1, Ordering::SeqCst);
			}
		});
		assert!(slot.send(0));
		assert_eq!(calls.load(Ordering::SeqCst), 1);
	}

	#[test]
	fn a_request_builds_without_a_window() {
		// Building opens nothing; this checks the plumbing for each kind. Opening a chooser needs a
		// portal or a desktop, which the owner's check and the VM run cover.
		for kind in [FileKind::OpenFile, FileKind::SaveFile, FileKind::Folder] {
			let request = FileDialogRequest {
				kind,
				title: "Open".into(),
				directory: Some(PathBuf::from("/tmp")),
				filters: vec![FileFilter {
					name: "Images".into(),
					extensions: vec!["png".into(), "jpg".into()],
				}],
				file_name: Some("a.png".into()),
			};
			let _dialog = build(&request, None);
		}
	}

	#[test]
	fn a_filter_matches_either_case_of_an_extension() {
		let given = ["png".to_string(), "Jpg".to_string(), "*".to_string()];
		assert_eq!(
			with_case_variants(&given),
			["png", "PNG", "jpg", "JPG", "*"]
		);
	}

	#[test]
	fn a_dialog_window_starts_with_nothing_focused() {
		let window = DialogWindow::new((420.0, 200.0));
		assert_eq!(window.focus, None);
		assert_eq!(
			window.focus_on(Some("OK".into())).focus.as_deref(),
			Some("OK")
		);
	}
}
