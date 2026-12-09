// Dialog contents for the child windows.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Dialog contents for the child windows: message boxes (information, confirmation and destructive
//! confirmation) and a frame for a dialog with a form of its own inside.
//!
//! A dialog is a window of its own (UIK-77), so this module draws what is inside that window: a
//! title bar with only Close, the message, and a row of buttons at the end. The shell makes the
//! window, centres it and blocks its parent; `lintel_shell::dialog_window` opens one.
//!
//! - **Answers.** Every way out sends one [`DialogAnswer`]: a button, or [`DialogAnswer::Dismissed`]
//!   for Escape and the title bar's Close. A confirmation's Cancel button and a dismissal both
//!   leave [`DialogAnswer::confirmed`] false, so code that only asks "did they agree?" needs no
//!   third case.
//! - **Keys (UIK-135).** Enter presses the focused button, or the dialog's default button when
//!   the focus is on something that does not take Enter. Escape dismisses. A destructive
//!   confirmation's default is Cancel, so a reflexive Enter does not delete anything. Tab and
//!   Shift+Tab wrap among the dialog's own controls: the dialog is its own window with its own
//!   focus order, and its parent takes no input while it is open, so focus cannot leave it.
//! - **Names.** The dialog is an alert dialog (a custom one, a dialog) named by its title and
//!   described by its message and detail; its buttons are named by their labels.

use std::sync::Arc;

use accesskit::{Node, Role};
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Key, WidgetEvent};
use lintel_core::layout::{Align, Dim, Justify, Padding, Space, column, row, spacer};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::task::{Command, Task};
use lintel_core::widget::{Access, AccessCx, EventCx, Widget};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::{UiText, msg, t};

use crate::button::{Button, ButtonVariant};
use crate::title_bar::TitleBar;
use crate::window_buttons::{ButtonLayout, ChromeButton, ControlsStyle};

/// The id of an OK button: the one way out of an information dialog.
pub const OK: u32 = 1;
/// The id of a Cancel button.
pub const CANCEL: u32 = 2;
/// The id of the action button of a confirmation: Replace, Delete, Continue.
pub const ACTION: u32 = 3;

/// How a dialog was answered.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DialogAnswer {
	/// The button with this id was pressed.
	Button(u32),
	/// Escape, or the title bar's Close: nothing was chosen.
	Dismissed,
}

impl DialogAnswer {
	/// Whether the person agreed: [`OK`] or [`ACTION`] was pressed.
	pub fn confirmed(self) -> bool {
		matches!(self, DialogAnswer::Button(OK | ACTION))
	}
}

/// What a dialog is for.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DialogKind {
	/// Tells the person something; one OK button.
	Info,
	/// Asks whether to go ahead.
	Confirm,
	/// Asks whether to go ahead with something that cannot be undone.
	Danger,
	/// A frame around the app's own content.
	Custom,
}

/// The window size of an information dialog, in logical pixels.
pub const INFO_SIZE: (f64, f64) = (420.0, 200.0);
/// The window size of an About dialog: the Studio's.
pub const ABOUT_SIZE: (f64, f64) = (440.0, 300.0);
/// The window size of a confirmation.
pub const CONFIRM_SIZE: (f64, f64) = (420.0, 220.0);
/// The window size of a dialog with a form: the Studio's New Project.
pub const FORM_SIZE: (f64, f64) = (500.0, 420.0);

/// One button of a dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct DialogButton {
	/// What [`DialogAnswer::Button`] carries when it is pressed.
	pub id: u32,
	/// Its label.
	pub label: UiText,
	/// Its look.
	pub variant: ButtonVariant,
}

impl DialogButton {
	/// A secondary button.
	pub fn new(id: u32, label: UiText) -> DialogButton {
		DialogButton {
			id,
			label,
			variant: ButtonVariant::Secondary,
		}
	}

	/// The button's look.
	pub fn variant(mut self, variant: ButtonVariant) -> DialogButton {
		self.variant = variant;
		self
	}
}

/// What a dialog says and offers.
#[derive(Clone, Debug, PartialEq)]
pub struct DialogSpec {
	kind: DialogKind,
	title: UiText,
	message: Option<UiText>,
	detail: Option<UiText>,
	buttons: Vec<DialogButton>,
	default: Option<u32>,
	size: (f64, f64),
}

impl DialogSpec {
	/// An information dialog with one OK button.
	pub fn info(title: UiText, message: UiText) -> DialogSpec {
		DialogSpec {
			kind: DialogKind::Info,
			title,
			message: Some(message),
			detail: None,
			buttons: vec![DialogButton::new(OK, t(msg::COMMON_OK)).variant(ButtonVariant::Primary)],
			default: Some(OK),
			size: INFO_SIZE,
		}
	}

	/// An About dialog: an information dialog at the Studio's About size, with a second line.
	pub fn about(title: UiText, message: UiText, detail: UiText) -> DialogSpec {
		DialogSpec {
			size: ABOUT_SIZE,
			..DialogSpec::info(title, message).detail(detail)
		}
	}

	/// A confirmation: Cancel and an action button named `action`, which is the default.
	pub fn confirm(title: UiText, message: UiText, action: UiText) -> DialogSpec {
		DialogSpec {
			kind: DialogKind::Confirm,
			title,
			message: Some(message),
			detail: None,
			buttons: vec![
				DialogButton::new(CANCEL, t(msg::COMMON_CANCEL)),
				DialogButton::new(ACTION, action).variant(ButtonVariant::Primary),
			],
			default: Some(ACTION),
			size: CONFIRM_SIZE,
		}
	}

	/// A destructive confirmation: the action button is red and the default is Cancel.
	pub fn danger(title: UiText, message: UiText, action: UiText) -> DialogSpec {
		DialogSpec {
			kind: DialogKind::Danger,
			buttons: vec![
				DialogButton::new(CANCEL, t(msg::COMMON_CANCEL)),
				DialogButton::new(ACTION, action).variant(ButtonVariant::Danger),
			],
			default: Some(CANCEL),
			..DialogSpec::confirm(title, message, t(msg::COMMON_OK))
		}
	}

	/// A frame with no buttons yet, for the app's own content; add them with
	/// [`button`](DialogSpec::button).
	pub fn custom(title: UiText) -> DialogSpec {
		DialogSpec {
			kind: DialogKind::Custom,
			title,
			message: None,
			detail: None,
			buttons: Vec::new(),
			default: None,
			size: FORM_SIZE,
		}
	}

	/// A line below the message, in muted text.
	pub fn detail(mut self, detail: UiText) -> DialogSpec {
		self.detail = Some(detail);
		self
	}

	/// The message line of a custom dialog, above its content.
	pub fn message(mut self, message: UiText) -> DialogSpec {
		self.message = Some(message);
		self
	}

	/// Adds a button at the end of the row.
	pub fn button(mut self, button: DialogButton) -> DialogSpec {
		self.buttons.push(button);
		self
	}

	/// The button Enter presses when the focus is on something that does not take Enter.
	pub fn default_button(mut self, id: u32) -> DialogSpec {
		self.default = Some(id);
		self
	}

	/// The window's logical size, when the kind's is not right.
	pub fn size(mut self, size: (f64, f64)) -> DialogSpec {
		self.size = size;
		self
	}

	/// The window's logical size.
	pub fn window_size(&self) -> (f64, f64) {
		self.size
	}

	/// What the dialog is for.
	pub fn kind(&self) -> DialogKind {
		self.kind
	}

	/// The title.
	pub fn title(&self) -> &UiText {
		&self.title
	}

	/// The buttons, in the order they are drawn.
	pub fn buttons(&self) -> &[DialogButton] {
		&self.buttons
	}

	/// The id of the default button, if there is one.
	pub fn default_id(&self) -> Option<u32> {
		self.default
	}

	/// The label of the default button, which the shell moves the focus to when the dialog opens
	/// (it presses Tab until the focus is on a node with this name).
	pub fn default_label(&self) -> Option<String> {
		let id = self.default?;
		self.buttons
			.iter()
			.find(|button| button.id == id)
			.map(|button| button.label.resolve())
	}
}

/// A dialog's contents, as an element.
pub struct Dialog<Msg> {
	spec: DialogSpec,
	content: Option<Element<Msg>>,
	on_answer: fn(DialogAnswer) -> Msg,
	style: ControlsStyle,
}

impl<Msg: Clone + 'static> Dialog<Msg> {
	/// A dialog whose answers reach the app as `on_answer(answer)`.
	pub fn new(spec: DialogSpec, on_answer: fn(DialogAnswer) -> Msg) -> Dialog<Msg> {
		Dialog {
			spec,
			content: None,
			on_answer,
			style: ControlsStyle::Gnome,
		}
	}

	/// The app's own content, between the message and the buttons.
	pub fn content(mut self, content: impl Into<Element<Msg>>) -> Dialog<Msg> {
		self.content = Some(content.into());
		self
	}

	/// How the title bar's Close button looks: Windows 11's on Windows, GNOME's elsewhere.
	pub fn controls_style(mut self, style: ControlsStyle) -> Dialog<Msg> {
		self.style = style;
		self
	}
}

impl<Msg: Clone + 'static> From<Dialog<Msg>> for Element<Msg> {
	fn from(dialog: Dialog<Msg>) -> Self {
		let Dialog {
			spec,
			content,
			on_answer,
			style,
		} = dialog;
		let bar = TitleBar::new()
			.title(spec.title.clone())
			.controls_style(style)
			.button_layout(ButtonLayout {
				start: Vec::new(),
				end: vec![ChromeButton::Close],
			});
		let mut body: Vec<Element<Msg>> = Vec::new();
		if let Some(message) = &spec.message {
			body.push(
				Label::new(message.clone())
					.style("app-subheading")
					.tone(LabelTone::Bright)
					.into(),
			);
		}
		if let Some(detail) = &spec.detail {
			body.push(Label::new(detail.clone()).tone(LabelTone::Muted).into());
		}
		if let Some(content) = content {
			body.push(content.grow(1.0));
		} else {
			body.push(spacer());
		}
		let buttons = spec.buttons.iter().map(|button| {
			Button::new(button.label.clone())
				.variant(button.variant)
				.on_press(on_answer(DialogAnswer::Button(button.id)))
				.into()
		});
		body.push(
			row(buttons)
				.gap(Space::S2)
				.justify(Justify::End)
				.align(Align::Center),
		);
		let description = [spec.message.as_ref(), spec.detail.as_ref()]
			.into_iter()
			.flatten()
			.map(UiText::resolve)
			.collect::<Vec<_>>()
			.join(" ");
		let root = Root {
			title: spec.title.clone(),
			description: (!description.is_empty()).then_some(description),
			kind: spec.kind,
			default: spec.default,
			on_answer,
		};
		Element::new(root).child(
			column([
				bar.into(),
				// A flex item never shrinks below its content unless it says it may, so the body says it may:
				// content that scrolls (a `scroll_view`) can then give way to the buttons under it.
				column(body)
					.padding(Padding::all(Space::S5))
					.gap(Space::S3)
					.grow(1.0)
					.min_height(Dim::Px(0.0)),
			])
			.grow(1.0)
			.min_height(Dim::Px(0.0))
			.height(Dim::Percent(100.0)),
		)
	}
}

/// The dialog's root: it answers Escape and Enter, and names the dialog for assistive technology.
struct Root<Msg> {
	title: UiText,
	description: Option<String>,
	kind: DialogKind,
	default: Option<u32>,
	on_answer: fn(DialogAnswer) -> Msg,
}

impl<Msg: Clone + 'static> Widget<Msg> for Root<Msg> {
	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let WidgetEvent::Key(key) = event else {
			return;
		};
		if !key.pressed || key.repeat || key.modifiers.ctrl || key.modifiers.alt {
			return;
		}
		let answer = match key.key {
			Key::Escape => Some(DialogAnswer::Dismissed),
			Key::Enter => self.default.map(DialogAnswer::Button),
			_ => None,
		};
		if let Some(answer) = answer {
			cx.emit((self.on_answer)(answer));
			cx.consume();
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let role = match self.kind {
			DialogKind::Custom => Role::Dialog,
			_ => Role::AlertDialog,
		};
		let mut node = Node::new(role);
		node.set_label(self.title.resolve());
		if let Some(description) = &self.description {
			node.set_description(description.clone());
		}
		node.set_modal();
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// The `Msg` of [`MessageDialog`]: the answer itself.
pub type MessageMsg = DialogAnswer;

/// Where a message dialog sends its answer.
pub type AnswerSink = Arc<dyn Fn(DialogAnswer) + Send + Sync>;

fn answer_itself(answer: DialogAnswer) -> DialogAnswer {
	answer
}

/// An app that shows one message dialog and reports its answer, then closes its window. Open it
/// with `lintel_shell::dialog_window::open_message`.
pub struct MessageDialog {
	spec: DialogSpec,
	style: ControlsStyle,
	sink: AnswerSink,
}

impl MessageDialog {
	/// A dialog showing `spec`, telling `sink` how it was answered.
	pub fn new(spec: DialogSpec, style: ControlsStyle, sink: AnswerSink) -> MessageDialog {
		MessageDialog { spec, style, sink }
	}
}

impl App for MessageDialog {
	type Msg = MessageMsg;

	fn update(&mut self, answer: MessageMsg) -> Task<MessageMsg> {
		(self.sink)(answer);
		Task::command(Command::Window(WindowAction::Close))
	}

	fn view(&self) -> Element<MessageMsg> {
		Dialog::new(self.spec.clone(), answer_itself)
			.controls_style(self.style)
			.into()
	}

	fn title(&self) -> UiText {
		self.spec.title.clone()
	}
}
