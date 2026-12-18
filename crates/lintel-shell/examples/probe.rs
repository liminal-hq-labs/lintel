// A small app for driving the Linux shell by hand and from the Xvfb test.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A probe app for the Linux shell: the Liminal title bar (the app menu button at its start, the
//! desktop's own window button layout and actions), three buttons (OK maximises, Cancel opens a
//! dialog, Close quits) and a text field that takes typing, the clipboard and the input method. In
//! the field, Ctrl+O opens the desktop's file chooser through the portal and prints the choice.
//! The page is the root of `Menus::host`, so the app menu opens over it (File has Open and Quit;
//! F10 or a lone Alt opens it from the keyboard).
//!
//! The layout is fixed so a test can click it: with the window at its default 960 by 640, the
//! title bar is the top 40 rows, the buttons are 120 by 36 at y 56 (x 16, 144 and 272), and the field is
//! 400 by 32 at (16, 108). The labels come from the message catalogue, so they read "OK", "Cancel"
//! and "Close". Every state change prints one line to standard output.
//!
//! `LINTEL_SHELL_LOG=1` adds the shell's own log lines on standard error.

use std::sync::{Arc, OnceLock};

use lintel_core::app::App;
use lintel_core::appearance::Appearance;
use lintel_core::element::Element;
use lintel_core::event::{Key, WidgetEvent};
use lintel_core::geometry::{Rect, Size};
use lintel_core::layout::{Dim, Padding, Space, column, row};
use lintel_core::reference::{Button, ButtonKind};
use lintel_core::runtime::Runtime;
use lintel_core::task::{Command, Task};
use lintel_core::widget::{Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::{UiText, msg, t};
use lintel_shell::app::ShellOptions;
use lintel_shell::child::{ChildRequest, ChildSpec, Host};
#[cfg(target_os = "linux")]
use lintel_shell::linux::dialog::{self, DialogRequest};
use lintel_shell::proxy::ShellProxy;
use lintel_shell::window::WindowConfig;
use lintel_test::SharedText;
use lintel_tokens::{Theme, ThemeId};
use lintel_widgets::menu_model::{Menu, MenuEvent, MenuItem, MenuModel, MenuState, Menus};
use lintel_widgets::shortcuts::Shortcut;
use lintel_widgets::title_bar::TitleBar;

#[derive(Clone, Debug)]
enum Msg {
	Menu(MenuEvent),
	About,
	Maximise,
	OpenDialog,
	Quit,
	Insert(String),
	Backspace,
	Preedit(String),
	CloseDialog,
	/// A click in the field, with the modifiers core says are held.
	Clicked {
		shift: bool,
		ctrl: bool,
	},
	PickFile,
	#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
	Picked(Option<String>),
}

struct Probe {
	menus: MenuState,
	/// What the system last said about how the app looks; the title bar takes its button layout and
	/// actions from it.
	appearance: Appearance,
	text: String,
	preedit: String,
	shell: Arc<OnceLock<Arc<ShellProxy>>>,
}

impl Probe {
	/// File: Open (the desktop's file chooser) and Quit. Help: About.
	fn model(&self) -> MenuModel<Msg> {
		let item = |label: UiText, message: Msg| MenuItem::new(label, message);
		MenuModel::new([
			Menu::new(
				t(msg::MENUS_FILE),
				[
					item(t(msg::MENUS_FILE_OPEN), Msg::PickFile).into(),
					item(t(msg::MENUS_FILE_QUIT), Msg::Quit)
						.shortcut(Shortcut::ctrl('q'))
						.into(),
				],
			),
			Menu::new(
				t(msg::MENUS_HELP),
				[item(t(msg::MENUS_HELP_ABOUT), Msg::About).into()],
			),
		])
	}
}

impl App for Probe {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		let task = match message {
			Msg::Menu(event) => {
				self.menus.apply(event);
				return Task::none();
			}
			Msg::About => {
				println!("menu: about");
				Task::none()
			}
			Msg::Maximise => Task::command(Command::Window(WindowAction::ToggleMaximise)),
			Msg::Quit => Task::command(Command::Quit),
			Msg::OpenDialog => {
				if let Some(shell) = self.shell.get() {
					let mut spec = ChildSpec::dialog((360.0, 160.0));
					spec.parent = lintel_shell::child::WindowKey::Main;
					println!("dialog opened");
					shell.open_child(ChildRequest {
						spec,
						build: Box::new(|wake| {
							let theme = Theme::load(ThemeId::AfterglowLight).expect("theme");
							Box::new(Runtime::with_waker(
								Dialog,
								theme,
								SharedText::new(),
								move || wake(),
							)) as Box<dyn Host>
						}),
						on_close: Some(Box::new(|| println!("dialog closed"))),
					});
				}
				Task::none()
			}
			Msg::Insert(text) => {
				self.text.push_str(&text);
				self.preedit.clear();
				Task::none()
			}
			Msg::Backspace => {
				self.text.pop();
				Task::none()
			}
			Msg::Preedit(text) => {
				self.preedit = text;
				Task::none()
			}
			Msg::CloseDialog => Task::none(),
			Msg::Clicked { shift, ctrl } => {
				println!("click: shift={shift} ctrl={ctrl}");
				Task::none()
			}
			#[cfg(target_os = "linux")]
			Msg::PickFile => Task::spawn(|proxy| {
				let request = DialogRequest {
					title: "Lintel probe".to_string(),
					..DialogRequest::default()
				};
				let picked =
					dialog::pick_file(&request, None).map(|path| path.display().to_string());
				proxy.send(Msg::Picked(picked));
			}),
			// The file chooser is the Linux portal's; the Windows dialog comes with its own package.
			#[cfg(not(target_os = "linux"))]
			Msg::PickFile => Task::none(),
			Msg::Picked(path) => {
				println!("picked: {path:?}");
				Task::none()
			}
		};
		println!("state: field={:?} preedit={:?}", self.text, self.preedit);
		task
	}

	fn view(&self) -> Element<Msg> {
		let menus = Menus::new(self.model(), &self.menus, Msg::Menu).bar_visible(false);
		let bar = TitleBar::new()
			.start(menus.app_button(t(msg::MENU_APP)))
			.title(UiText::data("Lintel probe")) // check-i18n: allow
			.appearance(&self.appearance);
		let page = column([
			Element::from(bar).height(Dim::Px(40.0)),
			row([
				Button::new(t(msg::COMMON_OK))
					.kind(ButtonKind::Primary)
					.on_press(Msg::Maximise)
					.into_element()
					.width(Dim::Px(120.0))
					.height(Dim::Px(36.0)),
				Button::new(t(msg::COMMON_CANCEL))
					.on_press(Msg::OpenDialog)
					.into_element()
					.width(Dim::Px(120.0))
					.height(Dim::Px(36.0)),
				Button::new(t(msg::COMMON_CLOSE))
					.kind(ButtonKind::Danger)
					.on_press(Msg::Quit)
					.into_element()
					.width(Dim::Px(120.0))
					.height(Dim::Px(36.0)),
			])
			.gap(Space::S2)
			.padding(Padding::all(Space::S4))
			.height(Dim::Px(68.0)),
			column([Element::new(Field {
				value: self.text.clone(),
				preedit: self.preedit.clone(),
			})
			.width(Dim::Px(400.0))
			.height(Dim::Px(32.0))])
			.padding(Padding::symmetric(Space::S4, Space::None))
			.height(Dim::Px(32.0)),
		]);
		menus.host(page)
	}

	fn appearance_changed(&mut self, appearance: &Appearance) -> Task<Msg> {
		println!(
			"appearance: scheme={:?} accent={:?} reduced_motion={} text_scale={} high_contrast={} layout={:?} actions={:?}",
			appearance.scheme,
			appearance.accent,
			appearance.reduced_motion,
			appearance.text_scale,
			appearance.high_contrast,
			appearance.button_layout,
			appearance.titlebar_actions,
		);
		self.appearance = appearance.clone();
		Task::none()
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_OK)
	}
}

trait IntoElement<Msg> {
	fn into_element(self) -> Element<Msg>;
}

impl<Msg: Clone + 'static> IntoElement<Msg> for Button<Msg> {
	fn into_element(self) -> Element<Msg> {
		self.into()
	}
}

/// A text field that takes typing, Ctrl+C, Ctrl+V and the input method.
struct Field {
	value: String,
	preedit: String,
}

impl Widget<Msg> for Field {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(400.0, 32.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect: Rect = cx.rect();
		let border = cx.theme().border.default;
		let fill = cx.theme().chrome.control_bg;
		cx.fill(rect, fill);
		cx.stroke(rect, 1.0, border);
		let style = cx.text_style("ui-base");
		let colour = cx.theme().text.primary;
		let shown = format!("{}{}", self.value, self.preedit);
		cx.draw_text(&shown, &style, rect.inset(-8.0), colour, TextAlign::Start);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown { .. } => {
				let modifiers = cx.modifiers();
				cx.emit(Msg::Clicked {
					shift: modifiers.shift,
					ctrl: modifiers.ctrl,
				});
				cx.consume();
			}
			WidgetEvent::Key(key) if key.pressed => {
				if key.modifiers.ctrl {
					match &key.key {
						Key::Character(c) if c.eq_ignore_ascii_case("c") => {
							cx.command(Command::SetClipboard(self.value.clone()));
							cx.consume();
						}
						Key::Character(c) if c.eq_ignore_ascii_case("o") => {
							cx.emit(Msg::PickFile);
							cx.consume();
						}
						Key::Character(c) if c.eq_ignore_ascii_case("v") => {
							cx.command(Command::RequestClipboard);
							cx.consume();
						}
						_ => {}
					}
				} else if key.key == Key::Backspace {
					cx.emit(Msg::Backspace);
					cx.consume();
				} else if let Some(text) = &key.text {
					cx.emit(Msg::Insert(text.clone()));
					cx.consume();
				}
			}
			WidgetEvent::Paste(text) => {
				cx.emit(Msg::Insert(text.clone()));
				cx.consume();
			}
			WidgetEvent::Ime(lintel_core::event::ImeEvent::Commit(text)) => {
				cx.emit(Msg::Insert(text.clone()));
				cx.consume();
			}
			WidgetEvent::Ime(lintel_core::event::ImeEvent::Preedit { text, .. }) => {
				cx.emit(Msg::Preedit(text.clone()));
				cx.consume();
			}
			_ => {}
		}
	}

	fn focusable(&self) -> bool {
		true
	}

	fn wants_ime(&self) -> bool {
		true
	}
}

/// The dialog: one Close button.
struct Dialog;

impl App for Dialog {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::CloseDialog => Task::command(Command::Window(WindowAction::Close)),
			_ => Task::none(),
		}
	}

	fn view(&self) -> Element<Msg> {
		column([Button::new(t(msg::COMMON_CLOSE))
			.on_press(Msg::CloseDialog)
			.into_element()
			.width(Dim::Px(120.0))
			.height(Dim::Px(36.0))])
		.padding(Padding::all(Space::S4))
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_CANCEL)
	}
}

fn main() {
	// `--renderer auto|cpu|gpu`, which wins over `LINTEL_RENDERER`.
	let mut arguments = std::env::args().skip(1);
	while let Some(argument) = arguments.next() {
		if argument == "--renderer" {
			match arguments.next() {
				Some(value) => lintel_shell::render::set_renderer_flag(&value),
				None => {
					eprintln!("--renderer needs auto, cpu or gpu");
					std::process::exit(2);
				}
			}
		}
	}
	// The default theme, which follows the system's light or dark setting.
	let theme = Theme::load(ThemeId::Afterglow).expect("the Afterglow theme");
	let shell = Arc::new(OnceLock::new());
	let app = Probe {
		menus: MenuState::new(),
		appearance: Appearance::default(),
		text: String::new(),
		preedit: String::new(),
		shell: Arc::clone(&shell),
	};
	let options = ShellOptions {
		window: WindowConfig {
			title: "Lintel probe".to_string(),
			app_id: "lintel-probe".to_string(),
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
