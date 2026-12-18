// A window with buttons that open dialogs, for the window test of modal dialogs.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The dialog window test's app: a main window with four buttons (Confirm, Danger, About and Quit)
//! and the widgets crate's message dialogs, opened through `lintel_shell::dialog_window`. It prints
//! a line for each thing that happens (`open: confirm`, `answer: Button(3)`) so `scripts/shell-linux/
//! dialog.sh` can check what the real input did.
//!
//! The four buttons are 140 by 36 logical pixels in a row at (20, 48), 12 apart, in a 640 by 400
//! window, with room below for a dialog to sit over without covering them.

use std::sync::{Arc, OnceLock};

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Dim, Padding, Space, row};
use lintel_core::task::{Command, Task};
use lintel_i18n::{UiText, msg, t};
use lintel_shell::app::ShellOptions;
use lintel_shell::dialog_window::{AnswerSlot, DialogWindow, open};
use lintel_shell::proxy::ShellProxy;
use lintel_shell::window::WindowConfig;
use lintel_test::SharedText;
use lintel_tokens::{Theme, ThemeId};
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::dialog::{DialogAnswer, DialogSpec, MessageDialog};
use lintel_widgets::window_buttons::ControlsStyle;

#[derive(Clone, Debug)]
enum Msg {
	Open(Kind),
	Answered(Kind, DialogAnswer),
	Quit,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
	Confirm,
	Danger,
	About,
}

impl Kind {
	fn name(self) -> &'static str {
		match self {
			Kind::Confirm => "confirm",
			Kind::Danger => "danger",
			Kind::About => "about",
		}
	}

	fn spec(self) -> DialogSpec {
		match self {
			Kind::Confirm => DialogSpec::confirm(
				t(msg::DIALOGS_CONFIRM_TITLE),
				t(msg::DIALOGS_CONFIRM_MESSAGE),
				t(msg::DIALOGS_CONFIRM_ACTION),
			)
			.detail(t(msg::DIALOGS_CONFIRM_DETAIL)),
			Kind::Danger => DialogSpec::danger(
				t(msg::DIALOGS_DANGER_TITLE),
				t(msg::DIALOGS_DANGER_MESSAGE),
				t(msg::DIALOGS_DANGER_ACTION),
			)
			.detail(t(msg::DIALOGS_DANGER_DETAIL)),
			Kind::About => DialogSpec::about(
				t(msg::DIALOGS_ABOUT_TITLE),
				t(msg::DIALOGS_ABOUT_MESSAGE),
				t(msg::DIALOGS_ABOUT_DETAIL).arg("version", "0.0.0"),
			),
		}
	}
}

#[cfg(windows)]
const STYLE: ControlsStyle = ControlsStyle::Win11;
#[cfg(not(windows))]
const STYLE: ControlsStyle = ControlsStyle::Gnome;

struct Demo {
	shell: Arc<OnceLock<Arc<ShellProxy>>>,
}

impl App for Demo {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::Quit => Task::command(Command::Quit),
			Msg::Answered(kind, answer) => {
				println!("answer: {} {answer:?}", kind.name());
				Task::none()
			}
			Msg::Open(kind) => {
				println!("open: {}", kind.name());
				let Some(shell) = self.shell.get().cloned() else {
					return Task::none();
				};
				Task::spawn(move |proxy| {
					let spec = kind.spec();
					let window =
						DialogWindow::new(spec.window_size()).focus_on(spec.default_label());
					let theme = Theme::load(ThemeId::Afterglow).expect("the Afterglow theme");
					let slot = AnswerSlot::new(move |answer| {
						proxy.send(Msg::Answered(kind, answer));
					});
					open(
						&shell,
						window,
						theme,
						SharedText::new,
						slot.clone(),
						DialogAnswer::Dismissed,
						move |slot| {
							MessageDialog::new(
								spec,
								STYLE,
								Arc::new(move |answer| {
									slot.send(answer);
								}),
							)
						},
					);
				})
			}
		}
	}

	fn view(&self) -> Element<Msg> {
		let button = |label: UiText, variant, message| -> Element<Msg> {
			Element::from(Button::new(label).variant(variant).on_press(message))
				.width(Dim::Px(140.0))
				.height(Dim::Px(36.0))
		};
		row([
			button(
				UiText::data("Confirm"), // check-i18n: allow
				ButtonVariant::Primary,
				Msg::Open(Kind::Confirm),
			),
			button(
				UiText::data("Danger"), // check-i18n: allow
				ButtonVariant::Danger,
				Msg::Open(Kind::Danger),
			),
			button(
				UiText::data("About"), // check-i18n: allow
				ButtonVariant::Secondary,
				Msg::Open(Kind::About),
			),
			button(t(msg::COMMON_CLOSE), ButtonVariant::Ghost, Msg::Quit),
		])
		// The top 48 px stay clear: on Windows the shell treats the top of the window as its caption.
		.padding(Padding {
			start: Space::S5,
			end: Space::S5,
			top: Space::S12,
			bottom: Space::S5,
		})
		.gap(Space::S3)
	}

	fn title(&self) -> UiText {
		UiText::data("Lintel dialogs") // check-i18n: allow
	}
}

fn main() {
	let theme = Theme::load(ThemeId::Afterglow).expect("the Afterglow theme");
	let shell = Arc::new(OnceLock::new());
	let app = Demo {
		shell: Arc::clone(&shell),
	};
	let options = ShellOptions {
		window: WindowConfig {
			title: "Lintel dialogs".to_string(),
			app_id: "lintel-dialogs".to_string(),
			size: (640.0, 400.0),
			min_size: (640.0, 400.0),
			resizable: false,
			..WindowConfig::default()
		},
		theme,
		follow_system_theme: false,
		theme_override: None,
		#[cfg(feature = "drive")]
		drive: None,
		on_ready: Some(Box::new(move |proxy| {
			let _ = shell.set(proxy);
		})),
	};
	if let Err(error) = lintel_shell::run(app, SharedText::new(), options) {
		eprintln!("{error}");
		std::process::exit(1);
	}
}
