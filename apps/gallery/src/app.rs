// The gallery's model, its messages and how they change it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The gallery's model, its messages and how they change it.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::task::{Command, Task};
use lintel_i18n::{UiText, msg, t};
use lintel_shell::dialog_window::{
	AnswerSlot, DialogWindow, FileDialogRequest, FileKind, open, pick_in_background,
};
use lintel_shell::proxy::ShellProxy;
use lintel_text::SharedText;
use lintel_tokens::Theme;
use lintel_widgets::about::{ABOUT_WINDOW, AboutDialog};
use lintel_widgets::checkbox::CheckState;
use lintel_widgets::dialog::{DialogAnswer, DialogSpec, MessageDialog};
use lintel_widgets::list::{ItemId, Selection};
use lintel_widgets::log_view::{BatchSummary, LogBuffer, Severity};
use lintel_widgets::menu_model::{MenuEvent, MenuState, MnemonicMode, Session, Source};
use lintel_widgets::progress::ticker;
use lintel_widgets::ribbon::{RibbonEvent, RibbonState};
use lintel_widgets::toast::{Toast, ToastId, ToastQueue, ToastTone};
use lintel_widgets::window_buttons::ControlsStyle;

use crate::jobs::Job;
use crate::pages::Page;
use crate::settings::{CommandsRow, Settings};
use crate::view::canvas::{image_view, tile_grid, toolbar};
use crate::view::inputs::{number_field, slider};
use crate::view::layout::{scroll, section_split};

/// The title bar's controls style on this platform.
#[cfg(windows)]
pub const STYLE: ControlsStyle = ControlsStyle::Win11;
/// The title bar's controls style on this platform.
#[cfg(not(windows))]
pub const STYLE: ControlsStyle = ControlsStyle::Gnome;

/// Starts the gallery again with other settings. The binary's is a new process; the tests' records
/// the call.
pub type Launcher = Box<dyn Fn(&Settings, Page)>;

/// Saves the settings the app menu changes. The binary's writes the settings file.
pub type Saver = Box<dyn Fn(&Settings)>;

/// The lists on the lists page, so one message can say which changed.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ListId {
	/// The 10,000 virtual rows.
	Licences,
	/// The ticked files.
	Files,
	/// The recipe tree.
	Tree,
}

/// What a context menu or the app menu chose, shown on the menus page.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Picked {
	/// Cut.
	Cut,
	/// Copy.
	Copy,
	/// Paste.
	Paste,
	/// Toggle the sidebar.
	Sidebar,
	/// About.
	About,
}

/// The message dialogs the dialogs page opens.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DialogKind {
	/// Information.
	Info,
	/// Confirmation.
	Confirm,
	/// Destructive confirmation.
	Danger,
	/// About.
	About,
}

impl DialogKind {
	/// Every kind, in the order the page lists them.
	pub const ALL: [DialogKind; 4] = [
		DialogKind::Info,
		DialogKind::Confirm,
		DialogKind::Danger,
		DialogKind::About,
	];

	/// The dialog's content.
	pub fn spec(self) -> DialogSpec {
		match self {
			DialogKind::Info => DialogSpec::info(
				t(msg::DIALOGS_CONFIRM_TITLE),
				t(msg::DIALOGS_CONFIRM_MESSAGE),
			),
			DialogKind::Confirm => DialogSpec::confirm(
				t(msg::DIALOGS_CONFIRM_TITLE),
				t(msg::DIALOGS_CONFIRM_MESSAGE),
				t(msg::DIALOGS_CONFIRM_ACTION),
			)
			.detail(t(msg::DIALOGS_CONFIRM_DETAIL)),
			DialogKind::Danger => DialogSpec::danger(
				t(msg::DIALOGS_DANGER_TITLE),
				t(msg::DIALOGS_DANGER_MESSAGE),
				t(msg::DIALOGS_DANGER_ACTION),
			)
			.detail(t(msg::DIALOGS_DANGER_DETAIL)),
			DialogKind::About => DialogSpec::about(
				t(msg::DIALOGS_ABOUT_TITLE),
				t(msg::DIALOGS_ABOUT_MESSAGE),
				t(msg::DIALOGS_ABOUT_DETAIL).arg("version", env!("CARGO_PKG_VERSION")),
			),
		}
	}

	/// The catalogue message on the button that opens it.
	pub const fn label(self) -> lintel_i18n::Msg {
		match self {
			DialogKind::Info => msg::GALLERY_DIALOG_INFO,
			DialogKind::Confirm => msg::GALLERY_DIALOG_CONFIRM,
			DialogKind::Danger => msg::GALLERY_DIALOG_DANGER,
			DialogKind::About => msg::GALLERY_DIALOG_ABOUT,
		}
	}
}

/// Everything that happens in the gallery.
#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
	/// Nothing: a button whose job is to be looked at.
	Noop,
	/// Show another page.
	Show(Page),
	/// A menu opened, moved or closed.
	Menu(MenuEvent),
	/// Start again with other settings.
	Relaunch(Settings),
	/// Show the window controls in this style (`None` is the system's own).
	Controls(Option<ControlsStyle>),
	/// Show the marked letters of menu labels in this way.
	Mnemonics(MnemonicMode),
	/// Show or hide the menu bar.
	MenuBar(bool),
	/// Show or hide the title bar.
	TitleBar(bool),
	/// Choose what sits under the menu bar.
	Commands(CommandsRow),
	/// The ribbon or the classic toolbar reported.
	Ribbon(RibbonEvent),
	/// Open the window menu at this point, from a right click on the title bar or Alt+Space.
	WindowMenu(lintel_core::geometry::Point),
	/// The window menu closed.
	CloseWindowMenu,
	/// The always on top pin was set from the title bar or the window menu.
	AlwaysOnTop(bool),
	/// Close the window.
	Quit,
	/// A menu item on the menus page was chosen.
	Picked(Picked),
	// Forms.
	/// The name field changed.
	Name(String),
	/// The checkbox changed.
	Check(bool),
	/// The switch changed.
	Switch(bool),
	/// A radio option was chosen.
	Radio(usize),
	/// The dropdown opened or closed.
	DropdownOpen(bool),
	/// A dropdown option was chosen.
	DropdownPick(usize),
	// Lists.
	/// A list's selection changed.
	Select(ListId, Selection),
	/// A list row was activated.
	Activate(ItemId),
	/// A tree row opened or closed.
	Toggle(ItemId, bool),
	/// The filter text changed.
	Filter(String),
	/// A tab was chosen.
	Tab(usize),
	/// A step was chosen.
	Step(usize),
	// Progress.
	/// Start the pretend build.
	StartBuild,
	/// The build got this far, with these lines.
	Built(f32, Vec<(Severity, String)>),
	/// The log's follow mode changed.
	Follow(bool),
	// Tasks.
	/// Start the background job, or replace the one that runs.
	StartJob,
	/// Stop the background job.
	CancelJob,
	/// The background job got this far (0 to 1).
	JobStep(f32),
	/// The background job finished.
	JobDone,
	// Toasts.
	/// Show a toast of this tone.
	Notify(ToastTone),
	/// Dismiss a toast.
	Dismiss(ToastId),
	/// A quarter of a second passed.
	Tick,
	// Dialogs.
	/// Open a message dialog.
	OpenDialog(DialogKind),
	/// A message dialog was answered.
	Answered(DialogKind, DialogAnswer),
	/// The folder field changed.
	Path(String),
	/// Open the system's folder chooser.
	Browse,
	/// The chooser answered.
	PathPicked(Option<String>),
	// Canvas, inputs and layout: each section's own messages.
	/// The toolbar section.
	Toolbar(toolbar::Event),
	/// The image viewer section.
	ImageView(image_view::Event),
	/// The tile grid section.
	TileGrid(tile_grid::Event),
	/// The number field section.
	NumberField(number_field::Event),
	/// The slider section.
	Slider(slider::Event),
	/// The sections and split panes section.
	SectionSplit(section_split::Event),
	/// The two-axis scrolling section.
	Scroll(scroll::Event),
}

/// The gallery.
pub struct Gallery {
	pub(crate) settings: Settings,
	pub(crate) page: Page,
	launcher: Launcher,
	shell: Arc<OnceLock<Arc<ShellProxy>>>,
	pub(crate) menus: MenuState,
	pub(crate) sidebar: bool,
	pub(crate) picked: Option<Picked>,
	pub(crate) name: String,
	pub(crate) checked: CheckState,
	pub(crate) on: bool,
	pub(crate) radio: Option<usize>,
	pub(crate) dropdown_open: bool,
	pub(crate) dropdown_pick: Option<usize>,
	pub(crate) licences: Selection,
	pub(crate) files: Selection,
	pub(crate) tree: Selection,
	pub(crate) filter: String,
	pub(crate) expanded: BTreeSet<ItemId>,
	pub(crate) tab: usize,
	pub(crate) step: usize,
	pub(crate) buffer: LogBuffer,
	pub(crate) following: bool,
	pub(crate) built: f32,
	pub(crate) job: Job,
	pub(crate) building: bool,
	pub(crate) toasts: ToastQueue<Msg>,
	ticking: Option<Arc<AtomicBool>>,
	pub(crate) path: String,
	pub(crate) answer: Option<DialogAnswer>,
	pub(crate) style: ControlsStyle,
	pub(crate) scale_switch: bool,
	/// The real shell can show the system's own window menu (More options…) on this system. Off in
	/// tests, so the goldens are the same bytes everywhere.
	pub(crate) shell_system_menu: bool,
	/// The real shell can size the window from the window menu. Off in tests, as above.
	pub(crate) shell_sizing: bool,
	pub(crate) ribbon: RibbonState,
	/// The window's width, which the ribbon fits its groups to.
	pub(crate) width: f32,
	pub(crate) window_menu: Option<lintel_core::geometry::Point>,
	pub(crate) always_on_top: bool,
	pub(crate) toolbar: toolbar::State,
	pub(crate) image_view: image_view::State,
	pub(crate) tile_grid: tile_grid::State,
	pub(crate) number_field: number_field::State,
	pub(crate) slider: slider::State,
	pub(crate) section_split: section_split::State,
	pub(crate) scroll: scroll::State,
	persist: Option<Saver>,
}

impl Gallery {
	/// A gallery showing `page` with `settings`. `launcher` starts it again when a switch changes.
	pub fn new(settings: Settings, page: Page, launcher: Launcher) -> Gallery {
		Gallery {
			settings,
			page,
			launcher,
			shell: Arc::new(OnceLock::new()),
			menus: MenuState::new(),
			sidebar: true,
			picked: None,
			name: String::new(),
			checked: CheckState::Checked,
			on: true,
			radio: Some(1),
			dropdown_open: false,
			dropdown_pick: Some(2),
			licences: Selection::new(),
			files: Selection::new(),
			tree: Selection::new(),
			filter: String::new(),
			expanded: BTreeSet::from([0, 3]),
			tab: 0,
			step: 2,
			buffer: {
				let buffer = LogBuffer::new();
				buffer.extend(sample_lines(0, 60));
				buffer
			},
			following: true,
			built: 0.45,
			job: Job::new(),
			building: false,
			toasts: ToastQueue::new(),
			ticking: None,
			path: String::new(),
			answer: None,
			style: STYLE,
			scale_switch: cfg!(not(windows)),
			shell_system_menu: false,
			shell_sizing: false,
			ribbon: RibbonState::default(),
			width: 0.0,
			window_menu: None,
			always_on_top: false,
			toolbar: toolbar::State::default(),
			image_view: image_view::State::default(),
			tile_grid: tile_grid::State::default(),
			number_field: number_field::State::default(),
			slider: slider::State::default(),
			section_split: section_split::State::default(),
			scroll: scroll::State,
			persist: None,
		}
	}

	/// Calls `save` with the settings whenever the app menu or the View menu changes one that is
	/// kept in the settings file. The binary writes the file; a test records the calls.
	pub fn with_persistence(mut self, save: Saver) -> Gallery {
		self.persist = Some(save);
		self
	}

	fn save(&self) {
		if let Some(save) = &self.persist {
			save(&self.settings);
		}
	}

	/// Shows the window controls in `style` and the scale items enabled or not, instead of this
	/// platform's: the goldens use one of each, so they are the same bytes on every platform.
	pub fn on_platform(mut self, style: ControlsStyle, scale_switch: bool) -> Gallery {
		self.style = style;
		self.scale_switch = scale_switch;
		self
	}

	/// The tasks page's job.
	pub fn job(&self) -> &Job {
		&self.job
	}

	/// Sets what the tasks page's job does before each of its steps, on its own thread: tests hold
	/// the job at a step with it, and the page's job takes about a tenth of a second a step without
	/// it.
	pub fn with_job_pace(mut self, pace: impl Fn(usize) + Send + Sync + 'static) -> Gallery {
		self.job.set_pace(pace);
		self
	}

	/// Says the shell can show the system's window menu, so the window menu offers More options…
	/// (Windows always does; the Linux shell does through `show_window_menu`).
	pub fn with_system_menu(mut self, available: bool) -> Gallery {
		self.shell_system_menu = available;
		self
	}

	/// Says the shell can size the window from the window menu (Windows).
	pub fn with_sizing(mut self, available: bool) -> Gallery {
		self.shell_sizing = available;
		self
	}

	/// The place the shell hands its proxy to once the window exists, so the gallery can open
	/// dialog windows. A gallery in a test never fills it.
	pub fn shell_slot(&self) -> Arc<OnceLock<Arc<ShellProxy>>> {
		Arc::clone(&self.shell)
	}

	/// What menu is open, if any: for tests of where the keyboard opens one.
	pub fn menu_source(&self) -> Option<Source> {
		self.menus.session().map(|session| session.source)
	}

	/// The page showing.
	pub fn page(&self) -> Page {
		self.page
	}

	/// The window controls in force: the setting, or this system's own.
	pub fn controls_style(&self) -> ControlsStyle {
		self.settings.controls.unwrap_or(self.style)
	}

	/// The settings in force.
	pub fn settings(&self) -> &Settings {
		&self.settings
	}

	/// How many toasts are queued.
	pub fn toast_count(&self) -> usize {
		self.toasts.len()
	}

	/// The text in the lists page's filter.
	pub fn filter(&self) -> &str {
		&self.filter
	}

	/// Whether the pretend build is running.
	pub fn is_building(&self) -> bool {
		self.building
	}

	/// The last dialog answer.
	pub fn last_answer(&self) -> Option<DialogAnswer> {
		self.answer
	}

	fn start_ticker(&mut self) -> Task<Msg> {
		if self.ticking.is_some() {
			return Task::none();
		}
		let stop = Arc::new(AtomicBool::new(false));
		self.ticking = Some(Arc::clone(&stop));
		ticker(Duration::from_millis(250), stop, || Msg::Tick)
	}

	/// Opens the About window: the toolkit's `AboutDialog` in a modal child window.
	fn open_about(&self) -> Task<Msg> {
		let Some(shell) = self.shell.get().cloned() else {
			return Task::none();
		};
		let theme = Theme::load(self.settings.theme).expect("a shipped theme loads");
		let model = crate::about::model(&self.settings);
		Task::spawn(move |proxy| {
			let window = DialogWindow::new(ABOUT_WINDOW);
			let slot = AnswerSlot::new(move |answer: DialogAnswer| {
				proxy.send(Msg::Answered(DialogKind::About, answer));
			});
			open(
				&shell,
				window,
				theme,
				SharedText::new,
				slot.clone(),
				DialogAnswer::Dismissed,
				move |_slot| AboutDialog::new(model, STYLE, Arc::new(crate::about::open_url)),
			);
		})
	}

	fn open_dialog(&self, kind: DialogKind) -> Task<Msg> {
		if kind == DialogKind::About {
			return self.open_about();
		}
		let Some(shell) = self.shell.get().cloned() else {
			return Task::none();
		};
		let theme = Theme::load(self.settings.theme).expect("a shipped theme loads");
		Task::spawn(move |proxy| {
			let spec = kind.spec();
			let window = DialogWindow::new(spec.window_size()).focus_on(spec.default_label());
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

	fn build(&self) -> Task<Msg> {
		Task::spawn(|proxy| {
			const STEPS: usize = 20;
			for step in 1..=STEPS {
				std::thread::sleep(Duration::from_millis(150));
				let lines = sample_lines(step * 25, 25);
				if !proxy.send(Msg::Built(step as f32 / STEPS as f32, lines)) {
					return;
				}
			}
		})
	}
}

impl App for Gallery {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::Noop => {}
			Msg::Show(page) => self.page = page,
			Msg::Menu(event) => self.menus.apply(event),
			Msg::Relaunch(settings) => {
				(self.launcher)(&settings, self.page);
				self.settings = settings;
				return Task::command(Command::Quit);
			}
			Msg::Controls(style) => {
				self.settings.controls = style;
				self.save();
			}
			Msg::Mnemonics(mode) => {
				self.settings.mnemonics = mode;
				self.save();
			}
			Msg::MenuBar(on) => {
				self.settings.menu_bar = on;
				self.settings.keep_a_row(false);
				self.save();
			}
			Msg::TitleBar(on) => {
				self.settings.title_bar = on;
				self.settings.keep_a_row(true);
				self.save();
			}
			Msg::Commands(row) => {
				self.settings.commands = row;
				self.save();
			}
			Msg::Ribbon(event) => {
				self.ribbon.apply(&event);
				match event {
					RibbonEvent::File { x, y } => {
						// The File button drops the file menu from its own corner.
						let at = lintel_core::geometry::Point::new(f64::from(x), f64::from(y));
						self.menus.apply(MenuEvent::Set(Some(Session::new(
							Source::Context {
								id: crate::view::FILE_MENU,
								at,
							},
							None,
						))));
					}
					RibbonEvent::Command(id) => {
						if let Some(message) = self.command_message(id) {
							return self.update(message);
						}
					}
					_ => {}
				}
			}
			Msg::WindowMenu(at) => {
				// One menu at a time: the window menu closes any open menu.
				self.menus.apply(MenuEvent::Set(None));
				self.window_menu = Some(at);
			}
			Msg::CloseWindowMenu => self.window_menu = None,
			Msg::AlwaysOnTop(on_top) => self.always_on_top = on_top,
			Msg::Quit => return Task::command(Command::Quit),
			Msg::Picked(picked) => {
				self.picked = Some(picked);
				if picked == Picked::Sidebar {
					self.sidebar = !self.sidebar;
				}
				if picked == Picked::About {
					return self.open_dialog(DialogKind::About);
				}
			}
			Msg::Name(name) => self.name = name,
			Msg::Check(checked) => self.checked = checked.into(),
			Msg::Switch(on) => self.on = on,
			Msg::Radio(index) => self.radio = Some(index),
			Msg::DropdownOpen(open) => self.dropdown_open = open,
			Msg::DropdownPick(index) => {
				self.dropdown_pick = Some(index);
				self.dropdown_open = false;
			}
			Msg::Select(list, selection) => match list {
				ListId::Licences => self.licences = selection,
				ListId::Files => self.files = selection,
				ListId::Tree => self.tree = selection,
			},
			Msg::Activate(_) => {}
			Msg::Toggle(id, open) => {
				if open {
					self.expanded.insert(id);
				} else {
					self.expanded.remove(&id);
				}
			}
			Msg::Filter(text) => self.filter = text,
			Msg::Tab(tab) => self.tab = tab,
			Msg::Step(step) => self.step = step,
			Msg::StartBuild => {
				if self.building {
					return Task::none();
				}
				self.building = true;
				self.built = 0.0;
				self.buffer.clear();
				return self.build();
			}
			Msg::Built(fraction, lines) => {
				let summary: BatchSummary = self.buffer.extend(lines);
				self.built = fraction;
				if fraction >= 1.0 {
					self.building = false;
				}
				if let Some(text) = summary.announcement() {
					return Task::command(Command::Announce(text));
				}
			}
			Msg::Follow(follow) => self.following = follow,
			Msg::StartJob => return self.job.start(),
			Msg::CancelJob => self.job.cancel(),
			Msg::JobStep(fraction) => self.job.step(fraction),
			Msg::JobDone => self.job.finish(),
			Msg::Notify(tone) => {
				let (text, label) = match tone {
					ToastTone::Info => (msg::TOAST_SAMPLE_PIN, msg::TOAST_SAMPLE_OPEN_LOG),
					ToastTone::Success => (msg::TOAST_SAMPLE_FINISHED, msg::TOAST_SAMPLE_OPEN_LOG),
					ToastTone::Warning => (msg::TOAST_SAMPLE_WARNING, msg::TOAST_SAMPLE_UNDO),
					ToastTone::Error => (msg::TOAST_SAMPLE_ERROR, msg::TOAST_SAMPLE_OPEN_LOG),
				};
				let action = if label == msg::TOAST_SAMPLE_UNDO {
					Msg::Noop
				} else {
					Msg::Show(Page::Progress)
				};
				let (_, announce) = self
					.toasts
					.push(Toast::new(tone, t(text)).action(t(label), action));
				return announce.and(self.start_ticker());
			}
			Msg::Dismiss(id) => self.toasts.dismiss(id),
			Msg::Tick => {
				self.toasts.tick(250);
				if !self.toasts.is_timed()
					&& let Some(stop) = self.ticking.take()
				{
					stop.store(true, Ordering::Relaxed);
				}
			}
			Msg::OpenDialog(kind) => return self.open_dialog(kind),
			Msg::Answered(_, answer) => self.answer = Some(answer),
			Msg::Path(path) => self.path = path,
			Msg::Browse => {
				let request = FileDialogRequest {
					kind: FileKind::Folder,
					title: t(msg::GALLERY_DIALOGS_CHOOSE_FOLDER).resolve(),
					..FileDialogRequest::default()
				};
				return Task::spawn(|proxy| {
					pick_in_background(request, move |path| {
						proxy.send(Msg::PathPicked(
							path.map(|path| path.to_string_lossy().into_owned()),
						));
					});
				});
			}
			Msg::PathPicked(path) => {
				if let Some(path) = path {
					self.path = path;
				}
			}
			Msg::Toolbar(event) => return self.toolbar.update(event),
			Msg::ImageView(event) => return self.image_view.update(event),
			Msg::TileGrid(event) => return self.tile_grid.update(event),
			Msg::NumberField(event) => return self.number_field.update(event),
			Msg::Slider(event) => return self.slider.update(event),
			Msg::SectionSplit(event) => return self.section_split.update(event),
			Msg::Scroll(event) => return self.scroll.update(event),
		}
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		self.window()
	}

	/// The ribbon fits its groups to the width, so the view follows it.
	fn width_changed(&mut self, width: f32) -> bool {
		self.width = width;
		true
	}

	/// The app's name: the window's title falls back to it, and the app menu's header shows it.
	fn title(&self) -> UiText {
		t(msg::GALLERY_TITLE)
	}

	/// The view on show is the gallery's document: the title bar's centre, and the title the window
	/// manager shows in its task bar and switcher.
	fn instance_title(&self) -> Option<UiText> {
		Some(t(self.page.title()))
	}
}

/// What a build prints: ordinary lines with a few warnings and an error, from line `start`.
pub(crate) fn sample_lines(start: usize, count: usize) -> Vec<(Severity, String)> {
	(start..start + count)
		.map(|number| {
			let text = match number % 17 {
				3 => format!("warning: unused import in module_{number}"),
				11 => format!("error[E0425]: cannot find value `x{number}` in this scope"),
				7 => format!("   Compiling crate-{number} v0.{number}.0"),
				_ => format!("    Checking package-{number} v1.{number}.0"),
			};
			(Severity::classify(&text), text)
		})
		.collect()
}
