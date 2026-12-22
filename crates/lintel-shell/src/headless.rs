// The headless runner: the app's windows with no display connection.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The headless runner (`LINTEL_HEADLESS=1`).
//!
//! It drives the same [`Host`]s as the winit loop, with a channel where winit's event loop proxy
//! would be, so an app runs as it does in production — real clock, real background tasks, child
//! windows, a clipboard — with no surface and no connection to X11, Wayland or anything else. It
//! runs on a CI box with no display.
//!
//! - **Windows.** The main window is a virtual surface of `WindowConfig::size` at
//!   `LINTEL_HEADLESS_SCALE` (default 1). A child window opens as a further virtual surface with
//!   its own id, and closes the way a real one does.
//! - **Clock.** The loop blocks while nothing wants a frame and no timer is waiting (no wake-ups
//!   at all), wakes at the earliest timer's deadline, and ticks at 60 Hz while an animation wants
//!   frames.
//! - **Popups** are not supported, so menus, tooltips and dropdowns draw inside the window, as in
//!   the goldens.
//! - **Clipboard** is in memory. **Quit** ends the loop, as does closing the main window.
//!
//! Nothing is painted except on request: a screenshot or a frame an animation asks for. In a build
//! with the drive interface a window whose view changed is also built, so each state the app shows is
//! recorded in the frame log with its `frame_stamp`.

use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use lintel_core::app::App;
use lintel_core::cursor::CursorShape;
use lintel_core::event::Event;
use lintel_core::geometry::Size;
use lintel_core::runtime::Runtime;
use lintel_core::task::Command;
use lintel_core::text_measure::TextMeasure;
use lintel_core::window_controls::WindowControls;

use crate::app::{ShellError, ShellOptions, frame_time};
use crate::child::{ChildRequest, Host, ModalStack, Wake, WindowKey};
use crate::proxy::{ShellEvent, ShellProxy};

/// Whether `LINTEL_HEADLESS=1` asks for a run with no display.
pub(crate) fn requested() -> bool {
	std::env::var_os("LINTEL_HEADLESS").is_some_and(|value| value == "1")
}

/// A window with no surface. Its size and scale are read by the drive interface.
#[cfg_attr(not(feature = "drive"), allow(dead_code))]
struct Virtual {
	key: WindowKey,
	host: Box<dyn Host>,
	width: f64,
	height: f64,
	scale: f64,
	focused: bool,
	maximised: bool,
	/// The cursor the host last asked for: there is no window to put it on, but a driver can read it.
	cursor: CursorShape,
	on_close: Option<Box<dyn FnOnce() + Send>>,
}

/// What the title bar's buttons do to a window that has no surface: they change its state.
struct VirtualControls<'a> {
	maximised: &'a mut bool,
	focused: bool,
	close_requested: bool,
}

impl WindowControls for VirtualControls<'_> {
	fn minimise(&mut self) {}

	fn toggle_maximise(&mut self) {
		*self.maximised = !*self.maximised;
	}

	fn close(&mut self) {
		self.close_requested = true;
	}

	fn start_dragging(&mut self) {}

	fn is_maximised(&self) -> bool {
		*self.maximised
	}

	fn is_focused(&self) -> bool {
		self.focused
	}
}

struct Loop {
	surfaces: Vec<Virtual>,
	modal: ModalStack,
	proxy: Arc<ShellProxy>,
	wake: Wake,
	clipboard: String,
	scale: f64,
	quit: bool,
	#[cfg(feature = "drive")]
	drive: Option<crate::drive::DriveState>,
}

fn scale_from_env() -> f64 {
	std::env::var("LINTEL_HEADLESS_SCALE")
		.ok()
		.and_then(|text| text.parse::<f64>().ok())
		.filter(|scale| (0.5..=4.0).contains(scale))
		.unwrap_or(1.0)
}

/// Runs `app` with no display until it quits.
pub(crate) fn run<A: App>(
	app: A,
	text: impl TextMeasure + 'static,
	options: ShellOptions,
) -> Result<(), ShellError> {
	let (sender, events) = mpsc::channel::<ShellEvent>();
	let proxy = ShellProxy::channel(sender);
	let wake: Wake = {
		let proxy = Arc::clone(&proxy);
		Arc::new(move || {
			proxy.wake();
		})
	};
	let mut runtime = Runtime::with_waker(app, options.theme.clone(), text, {
		let wake = Arc::clone(&wake);
		move || wake()
	});
	if let Some(theme_override) = options.theme_override.clone() {
		// A failure is reported by the runtime (standard error, and the app's hook).
		let _ = runtime.set_theme_override(Some(theme_override));
	}
	let ShellOptions {
		window,
		on_ready,
		#[cfg(feature = "drive")]
			drive: drive_actions,
		..
	} = options;
	if let Some(on_ready) = on_ready {
		on_ready(Arc::clone(&proxy));
	}
	let scale = scale_from_env();
	#[cfg(feature = "drive")]
	let drive = crate::drive::start(&proxy, &window.title, &window.app_id, true, drive_actions);
	let mut state = Loop {
		surfaces: Vec::new(),
		modal: ModalStack::default(),
		proxy,
		wake,
		clipboard: String::new(),
		scale,
		quit: false,
		#[cfg(feature = "drive")]
		drive,
	};
	state.open(
		WindowKey::Main,
		Box::new(runtime),
		window.size,
		window.resizable,
		None,
	);
	loop {
		let wants_frame = state
			.surfaces
			.iter()
			.any(|surface| surface.host.wants_frame());
		// Sleep until the earliest of the next frame and the next timer; with neither, block.
		let until_timer = state
			.surfaces
			.iter()
			.filter_map(|surface| surface.host.next_deadline())
			.min()
			.map(|deadline| deadline.saturating_sub(frame_time()));
		let wait = match (
			wants_frame.then_some(Duration::from_millis(16)),
			until_timer,
		) {
			(Some(frame), Some(timer)) => Some(frame.min(timer)),
			(frame, timer) => frame.or(timer),
		};
		let first = match wait {
			Some(wait) => events.recv_timeout(wait),
			None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
		};
		match first {
			Ok(event) => state.handle(event),
			Err(RecvTimeoutError::Timeout) => state.fire_timers(),
			Err(RecvTimeoutError::Disconnected) => break,
		}
		while let Ok(event) = events.try_recv() {
			state.handle(event);
		}
		state.tick();
		state.run_commands();
		if state.quit {
			break;
		}
	}
	// Window close callbacks run as the app ends.
	for surface in &mut state.surfaces {
		if let Some(on_close) = surface.on_close.take() {
			on_close();
		}
	}
	Ok(())
}

impl Loop {
	fn index_of(&self, key: WindowKey) -> Option<usize> {
		self.surfaces.iter().position(|surface| surface.key == key)
	}

	fn open(
		&mut self,
		key: WindowKey,
		mut host: Box<dyn Host>,
		size: (f64, f64),
		resizable: bool,
		on_close: Option<Box<dyn FnOnce() + Send>>,
	) {
		host.set_resizable(resizable);
		host.set_viewport(Size::new(size.0, size.1), self.scale);
		host.handle_event(Event::WindowFocused(true));
		host.handle_event(Event::Appearance(Default::default()));
		self.surfaces.push(Virtual {
			key,
			host,
			width: size.0,
			height: size.1,
			scale: self.scale,
			focused: true,
			maximised: false,
			cursor: CursorShape::Default,
			on_close,
		});
	}

	fn handle(&mut self, event: ShellEvent) {
		match event {
			ShellEvent::Wake => self.fire_timers(),
			ShellEvent::Access(_) => {}
			ShellEvent::Appearance(appearance) => {
				for surface in &mut self.surfaces {
					surface
						.host
						.handle_event(Event::Appearance((*appearance).clone()));
				}
			}
			ShellEvent::OpenChild(request) => self.open_child(*request),
			ShellEvent::CloseChild(id) => self.close_child(id),
			ShellEvent::Quit => self.quit = true,
			#[cfg(feature = "drive")]
			ShellEvent::Drive(job) => self.drive_job(*job),
		}
	}

	/// What a wake does: moves each window's clock on, which fires the timers that are due, then
	/// polls the woken tasks and runs `update` for what they posted.
	fn fire_timers(&mut self) {
		for surface in &mut self.surfaces {
			surface.host.set_clock(frame_time());
			surface.host.pump();
			surface.cursor = surface.host.cursor();
		}
	}

	fn open_child(&mut self, request: ChildRequest) {
		let ChildRequest {
			spec,
			build,
			on_close,
		} = request;
		let host = build(Arc::clone(&self.wake));
		self.modal.opened(spec.id, spec.parent, spec.modal);
		self.open(
			WindowKey::Child(spec.id),
			host,
			spec.size,
			spec.resizable,
			on_close,
		);
	}

	fn close_child(&mut self, id: crate::child::ChildId) {
		let Some(index) = self.index_of(WindowKey::Child(id)) else {
			return;
		};
		let mut surface = self.surfaces.remove(index);
		self.modal.closed(id);
		if let Some(on_close) = surface.on_close.take() {
			on_close();
		}
	}

	/// Gives every window that wants a frame its next one, so an animation keeps moving. In a build
	/// with the drive interface a window whose view changed is painted too, so each state the app
	/// shows leaves a frame record carrying its stamp, as a presented frame does in a window.
	fn tick(&mut self) {
		for surface in &mut self.surfaces {
			if surface.host.wants_frame() {
				surface.host.advance(frame_time());
				#[cfg(feature = "drive")]
				crate::drive::paint_and_record(
					surface.host.as_mut(),
					crate::drive::window_id(surface.key),
				);
				#[cfg(not(feature = "drive"))]
				let _ = surface.host.frame();
			} else {
				#[cfg(feature = "drive")]
				if surface.host.outcome().redraw {
					crate::drive::paint_and_record(
						surface.host.as_mut(),
						crate::drive::window_id(surface.key),
					);
				}
			}
		}
	}

	/// Applies what the hosts asked of the shell. Window actions change the virtual window.
	fn run_commands(&mut self) {
		for _ in 0..8 {
			let mut any = false;
			for index in 0..self.surfaces.len() {
				let commands = self.surfaces[index].host.take_commands();
				any |= !commands.is_empty();
				for command in commands {
					self.command(index, command);
				}
			}
			if !any {
				break;
			}
		}
	}

	fn command(&mut self, index: usize, command: Command) {
		match command {
			Command::Window(action) => {
				let surface = &mut self.surfaces[index];
				let before = surface.maximised;
				let mut controls = VirtualControls {
					maximised: &mut surface.maximised,
					focused: surface.focused,
					close_requested: false,
				};
				action.apply(&mut controls);
				let close = controls.close_requested;
				if surface.maximised != before {
					let maximised = surface.maximised;
					surface.host.handle_event(Event::WindowMaximised(maximised));
				}
				if close {
					match surface.key {
						WindowKey::Main => {
							if surface.host.close_allowed() {
								self.quit = true;
							}
						}
						WindowKey::Child(id) => {
							self.proxy.close_child(id);
						}
					}
				}
			}
			Command::SetClipboard(text) => self.clipboard = text,
			Command::RequestClipboard => {
				let text = self.clipboard.clone();
				self.surfaces[index].host.handle_event(Event::Paste(text));
			}
			Command::Quit => self.quit = true,
			Command::Announce(_)
			| Command::AnnounceWith(..)
			| Command::FocusRegion(_)
			| Command::SetTheme(_)
			| Command::SetThemeOverride(_)
			| Command::RequestFrame => {}
		}
	}

	#[cfg(feature = "drive")]
	fn drive_job(&mut self, job: lintel_drive::server::Job) {
		let Some(state) = self.drive.as_ref() else {
			let _ = job.reply.send(Err(lintel_drive::DriveError::new(
				lintel_drive::ErrorCode::Quitting,
				"the drive interface is not running",
			)));
			return;
		};
		let windows = self
			.surfaces
			.iter_mut()
			.map(|surface| crate::drive::WindowRef {
				id: crate::drive::window_id(surface.key),
				key: surface.key,
				modal: self.modal.blocks(surface.key),
				focused: surface.focused,
				scale: surface.scale,
				width: surface.width,
				height: surface.height,
				host: surface.host.as_mut(),
			})
			.collect();
		let mut target = crate::drive::HostTarget {
			windows,
			resizable: true,
			quit: false,
			clock: frame_time,
			actions: state.actions.as_deref(),
		};
		let result = state.driver.handle(&mut target, job.request);
		let crate::drive::HostTarget {
			quit,
			windows: refs,
			..
		} = target;
		// A `set` may have resized or refocused a window; keep what it did.
		let sizes: Vec<(u64, f64, f64, f64, bool)> = refs
			.iter()
			.map(|window| {
				(
					window.id,
					window.width,
					window.height,
					window.scale,
					window.focused,
				)
			})
			.collect();
		for (id, width, height, scale, focused) in sizes {
			if let Some(surface) = self
				.surfaces
				.iter_mut()
				.find(|surface| crate::drive::window_id(surface.key) == id)
			{
				surface.width = width;
				surface.height = height;
				surface.scale = scale;
				surface.focused = focused;
			}
		}
		for surface in &mut self.surfaces {
			surface.cursor = surface.host.cursor();
		}
		let _ = job.reply.send(result);
		self.quit |= quit;
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::sync::Mutex;

	use lintel_core::appearance::Appearance;
	use lintel_core::element::Element;
	use lintel_core::task::Task;
	use lintel_core::testing::FakeMeasure;
	use lintel_i18n::{UiText, msg, t};
	use lintel_tokens::{Theme, ThemeId};

	/// An app that starts a blocking job in `started` and quits when its answer arrives.
	struct Starter {
		calls: Arc<Mutex<Vec<&'static str>>>,
	}

	enum Msg {
		Answer,
	}

	impl App for Starter {
		type Msg = Msg;

		fn update(&mut self, _: Msg) -> Task<Msg> {
			self.calls.lock().expect("lock").push("answer");
			Task::command(Command::Quit)
		}

		fn view(&self) -> Element<Msg> {
			lintel_core::layout::column([])
		}

		fn title(&self) -> UiText {
			t(msg::COMMON_OK)
		}

		fn appearance_changed(&mut self, _: &Appearance) -> Task<Msg> {
			self.calls.lock().expect("lock").push("appearance");
			Task::none()
		}

		fn width_changed(&mut self, _: f32) -> bool {
			self.calls.lock().expect("lock").push("width");
			false
		}

		fn started(&mut self) -> Task<Msg> {
			self.calls.lock().expect("lock").push("started");
			Task::blocking(|_| Msg::Answer)
		}
	}

	/// The headless runner tells the app it started once, after the first appearance and width, and
	/// runs the task `started` returned: its answer comes back through `update` on the loop.
	#[test]
	fn the_headless_runner_starts_the_app_once_and_runs_its_task() {
		let calls = Arc::new(Mutex::new(Vec::new()));
		let app = Starter {
			calls: Arc::clone(&calls),
		};
		let options = ShellOptions {
			window: crate::window::WindowConfig::default(),
			theme: Theme::load(ThemeId::Afterglow).expect("a theme"),
			follow_system_theme: false,
			theme_override: None,
			on_ready: None,
			#[cfg(feature = "drive")]
			drive: None,
		};
		run(app, FakeMeasure, options).expect("the runner ends when the app quits");
		assert_eq!(
			*calls.lock().expect("lock"),
			vec!["appearance", "width", "started", "answer"]
		);
	}

	/// An app that asks for a 50 ms timer in `started` and quits when it fires.
	struct Waiter {
		fired: Arc<Mutex<Option<std::time::Instant>>>,
	}

	enum Fire {
		Now,
	}

	impl App for Waiter {
		type Msg = Fire;

		fn update(&mut self, _: Fire) -> Task<Fire> {
			*self.fired.lock().expect("lock") = Some(std::time::Instant::now());
			Task::command(Command::Quit)
		}

		fn view(&self) -> Element<Fire> {
			lintel_core::layout::column([])
		}

		fn title(&self) -> UiText {
			t(msg::COMMON_OK)
		}

		fn started(&mut self) -> Task<Fire> {
			Task::after(Duration::from_millis(50), Fire::Now)
		}
	}

	/// A loop with nothing to do but wait blocks on its channel, and a timer wakes it at its
	/// deadline: the 50 ms timer fires after 50 ms and within a frame or so, with no other event.
	#[test]
	fn a_timer_wakes_the_sleeping_headless_loop_at_its_deadline() {
		let fired = Arc::new(Mutex::new(None));
		let options = ShellOptions {
			window: crate::window::WindowConfig::default(),
			theme: Theme::load(ThemeId::Afterglow).expect("a theme"),
			follow_system_theme: false,
			theme_override: None,
			on_ready: None,
			#[cfg(feature = "drive")]
			drive: None,
		};
		let began = std::time::Instant::now();
		run(
			Waiter {
				fired: Arc::clone(&fired),
			},
			FakeMeasure,
			options,
		)
		.expect("the runner ends when the app quits");
		let at = fired.lock().expect("lock").expect("the timer fired");
		let late = at.duration_since(began);
		assert!(
			late >= Duration::from_millis(50),
			"fired early, after {late:?}"
		);
		assert!(
			late < Duration::from_millis(250),
			"fired late, after {late:?}"
		);
	}
}
