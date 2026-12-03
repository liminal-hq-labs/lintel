// The file picker field: a path field and a Browse button.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The file picker field: a path field and a Browse button.
//!
//! The field holds a path the person can type or paste. The Browse button asks the app to open the
//! system's file chooser (UIK-134): this crate does not touch the operating system, so the app
//! answers [`FilePicker::on_browse`] by calling `lintel_shell::dialog_window::pick_in_background`
//! (the XDG portal on Linux, the Win32 common dialogs on Windows) and sends the path it gets back
//! into its model. There is no in-app file browser: the native chooser is what people already know,
//! and it knows their bookmarks, devices and remote places.
//!
//! The two controls sit in a group named after the field, so a screen reader announces "Output
//! folder, file chooser" and then each control.

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::layout::{Align, Space, row};
use lintel_core::widget::{Access, AccessCx, Widget};
use lintel_i18n::{UiText, msg, t};

use crate::button::Button;
use crate::text_field::TextField;

/// A path field with a Browse button.
pub struct FilePicker<Msg> {
	label: UiText,
	value: String,
	placeholder: Option<UiText>,
	description: Option<UiText>,
	invalid: bool,
	on_change: Option<fn(String) -> Msg>,
	on_submit: Option<Msg>,
	on_browse: Option<Msg>,
}

impl<Msg: Clone + 'static> FilePicker<Msg> {
	/// A picker named `label` (what is being chosen: "Output folder") holding `value`.
	pub fn new(label: UiText, value: impl Into<String>) -> FilePicker<Msg> {
		FilePicker {
			label,
			value: value.into(),
			placeholder: None,
			description: None,
			invalid: false,
			on_change: None,
			on_submit: None,
			on_browse: None,
		}
	}

	/// What shows, muted, while the path is empty. The default is "No file chosen".
	pub fn placeholder(mut self, placeholder: UiText) -> FilePicker<Msg> {
		self.placeholder = Some(placeholder);
		self
	}

	/// Text a screen reader reads after the name: a hint, or why the path is not valid.
	pub fn description(mut self, description: UiText) -> FilePicker<Msg> {
		self.description = Some(description);
		self
	}

	/// Marks the path as not valid: the field's border is the error colour.
	pub fn invalid(mut self, invalid: bool) -> FilePicker<Msg> {
		self.invalid = invalid;
		self
	}

	/// What the app receives after each edit of the path: the whole new value.
	pub fn on_change(mut self, message: fn(String) -> Msg) -> FilePicker<Msg> {
		self.on_change = Some(message);
		self
	}

	/// What the app receives when Enter is pressed in the field.
	pub fn on_submit(mut self, message: Msg) -> FilePicker<Msg> {
		self.on_submit = Some(message);
		self
	}

	/// What the app receives when Browse is pressed: it opens the chooser.
	pub fn on_browse(mut self, message: Msg) -> FilePicker<Msg> {
		self.on_browse = Some(message);
		self
	}
}

impl<Msg: Clone + 'static> From<FilePicker<Msg>> for Element<Msg> {
	fn from(picker: FilePicker<Msg>) -> Self {
		let mut field = TextField::new(picker.label.clone(), picker.value)
			.placeholder(
				picker
					.placeholder
					.unwrap_or_else(|| t(msg::FILE_PICKER_PLACEHOLDER)),
			)
			.invalid(picker.invalid);
		if let Some(description) = picker.description {
			field = field.description(description);
		}
		if let Some(on_change) = picker.on_change {
			field = field.on_change(on_change);
		}
		if let Some(on_submit) = picker.on_submit {
			field = field.on_submit(on_submit);
		}
		let mut browse = Button::new(t(msg::FILE_PICKER_BROWSE));
		if let Some(on_browse) = picker.on_browse {
			browse = browse.on_press(on_browse);
		}
		let group = Group {
			label: t(msg::FILE_PICKER_GROUP).arg("label", picker.label.resolve()),
		};
		Element::new(group).child(
			row([Element::from(field).grow(1.0), Element::from(browse)])
				.gap(Space::S2)
				.align(Align::Center)
				.grow(1.0),
		)
	}
}

/// The group that names the field and its button together.
struct Group {
	label: UiText,
}

impl<Msg: 'static> Widget<Msg> for Group {
	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Group);
		node.set_label(self.label.resolve());
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[derive(Clone, Debug, PartialEq)]
	enum Msg {
		Text(String),
		Browse,
	}

	#[test]
	fn a_picker_is_a_group_holding_a_row() {
		let picker = FilePicker::new(UiText::data("Output"), "/tmp") // check-i18n: allow
			.on_change(Msg::Text)
			.on_browse(Msg::Browse);
		let element: Element<Msg> = picker.into();
		// The group, the row, the field and the button.
		assert_eq!(element.count(), 4);
	}
}
