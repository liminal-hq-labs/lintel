// The drive interface in the shell: the windows as a drive target, the server and the frame log.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The drive interface in the shell (feature `drive`, run-time switch `LINTEL_DRIVE=1`).
//!
//! The server thread of `lintel-drive` parses and forwards; each request arrives here as a
//! [`ShellEvent::Drive`](crate::proxy::ShellEvent::Drive) and runs on the UI thread between
//! frames. [`HostTarget`] presents the shell's windows (or the headless runner's virtual ones) as
//! a [`DriveTarget`]: input becomes core events and AccessKit actions, never OS input, so driving
//! never moves the owner's pointer or focus.
//!
//! With the feature off none of this is compiled. With it on and `LINTEL_DRIVE` unset, the only
//! cost is one environment read at start-up.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use accesskit::{Action, NodeId, TreeUpdate};
use lintel_core::event::Event;
use lintel_core::geometry::Size;
use lintel_drive::protocol::{DriveError, ErrorCode, SetParams, WindowInfo, WindowKind};
use lintel_drive::server::{Forward, Job, ServerHandle, ServerOptions, Transport};
use lintel_drive::{
	ActionInfo, ActionRegistry, Counters, Drawing, DriveTarget, Driver, SessionInfo,
};

use crate::child::{Host, WindowKey};
use crate::proxy::{ShellEvent, ShellProxy};

/// Whether the drive server is running, for the window title.
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// The window id of a surface: the main window is 1 and a child is its number plus one.
pub(crate) fn window_id(key: WindowKey) -> u64 {
	match key {
		WindowKey::Main => lintel_drive::protocol::MAIN_WINDOW,
		WindowKey::Child(id) => id.get() + 1,
	}
}

/// The title as shown: with ` — driven` after it while the server runs in a real window, so a
/// driven window is never mistaken for a normal run.
pub(crate) fn shown_title(title: &str, headless: bool) -> String {
	if !headless && ACTIVE.load(Ordering::Relaxed) {
		format!("{title} — driven")
	} else {
		title.to_string()
	}
}

/// The running server and the dispatcher that answers it.
pub(crate) struct DriveState {
	pub driver: Driver,
	/// The actions the app registered, if any.
	pub actions: Option<Box<dyn ActionRegistry>>,
	_server: ServerHandle,
}

/// Starts the server when `LINTEL_DRIVE=1`. Returns `None` otherwise: no thread, no socket.
pub(crate) fn start(
	proxy: &Arc<ShellProxy>,
	title: &str,
	app_id: &str,
	headless: bool,
	actions: Option<Box<dyn ActionRegistry>>,
) -> Option<DriveState> {
	if std::env::var_os("LINTEL_DRIVE").is_none_or(|value| value != "1") {
		return None;
	}
	let info = SessionInfo {
		app_id: app_id.to_string(),
		title: title.to_string(),
		headless,
		pid: std::process::id(),
	};
	let forward: Forward = {
		let proxy = Arc::clone(proxy);
		Arc::new(move |job: Job| proxy.send(ShellEvent::Drive(Box::new(job))))
	};
	match lintel_drive::server::start(ServerOptions {
		info: info.clone(),
		forward,
		transport: Transport::Auto,
		dir: None,
	}) {
		Ok(server) => {
			ACTIVE.store(true, Ordering::Relaxed);
			Some(DriveState {
				driver: Driver::new(info),
				actions,
				_server: server,
			})
		}
		Err(error) => {
			eprintln!("lintel-drive: could not start: {error}");
			None
		}
	}
}

/// Builds a window's frame and records it in the frame log with the app's stamp, as the headless
/// runner does for a frame it has no surface to present. `t_us` is read after the frame is built.
pub(crate) fn paint_and_record(host: &mut dyn Host, window: u64) {
	let started = std::time::Instant::now();
	let _ = host.frame();
	let total = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
	lintel_drive::log::record_frame(
		window,
		lintel_drive::log::FrameRecord {
			total_us: total,
			stamp: host.frame_stamp(),
			..Default::default()
		},
	);
}

/// One window, borrowed for the length of a request.
pub(crate) struct WindowRef<'a> {
	/// The protocol's id.
	pub id: u64,
	/// Main or a child.
	pub key: WindowKey,
	/// The window's host.
	pub host: &'a mut dyn Host,
	/// The host's logical size.
	pub width: f64,
	/// The host's logical height.
	pub height: f64,
	/// Device pixels per logical pixel.
	pub scale: f64,
	/// Has the keyboard focus.
	pub focused: bool,
	/// Takes no input because a modal child is open.
	pub modal: bool,
}

/// The shell's windows as a [`DriveTarget`].
pub(crate) struct HostTarget<'a> {
	pub windows: Vec<WindowRef<'a>>,
	/// Whether size and scale can be changed (the headless runner can; a real window cannot).
	pub resizable: bool,
	/// The app was asked to quit.
	pub quit: bool,
	/// The shell's frame clock.
	pub clock: fn() -> Duration,
	/// The app's registered actions; they run against the main window's runtime.
	pub actions: Option<&'a dyn ActionRegistry>,
}

impl<'a> HostTarget<'a> {
	fn window(&mut self, id: u64) -> Option<&mut WindowRef<'a>> {
		self.windows.iter_mut().find(|window| window.id == id)
	}
}

impl DriveTarget for HostTarget<'_> {
	fn windows(&mut self) -> Vec<WindowInfo> {
		self.windows
			.iter()
			.map(|window| WindowInfo {
				window: window.id,
				kind: match window.key {
					WindowKey::Main => WindowKind::Main,
					WindowKey::Child(_) => WindowKind::Child,
				},
				title: window.host.title(),
				width: window.width,
				height: window.height,
				scale: window.scale,
				focused: window.focused,
				modal: window.modal,
				rtl: window.host.rtl(),
			})
			.collect()
	}

	fn accessibility(&mut self, window: u64) -> Option<TreeUpdate> {
		self.window(window)
			.map(|window| window.host.accessibility())
	}

	fn event(&mut self, window: u64, event: Event) -> bool {
		let Some(window) = self.window(window) else {
			return false;
		};
		// A window below a modal child takes no input, as in the shell's own event path.
		if window.modal {
			return false;
		}
		window.host.handle_event(event);
		true
	}

	fn access_action(
		&mut self,
		window: u64,
		node: u64,
		action: Action,
		value: Option<String>,
	) -> bool {
		let Some(window) = self.window(window) else {
			return false;
		};
		window.host.access_action(NodeId(node), action, value);
		true
	}

	fn drawing(&mut self, window: u64, scale: f64, popups: bool) -> Option<Drawing> {
		let clock = self.clock;
		let window = self.window(window)?;
		let size = Size::new(window.width, window.height);
		window.host.set_viewport(size, scale);
		window.host.advance(clock());
		let ground = window.host.ground().map(|[r, g, b]| [r, g, b, 255]);
		let main = window.host.frame().clone();
		let popups = if popups {
			window
				.host
				.popup_frames()
				.into_iter()
				.map(|frame| frame.list)
				.collect()
		} else {
			Vec::new()
		};
		window.host.set_viewport(size, window.scale);
		Some(Drawing {
			width: window.width,
			height: window.height,
			ground,
			main,
			popups,
		})
	}

	fn focus_order(&mut self, window: u64) -> Vec<u64> {
		self.window(window)
			.map_or_else(Vec::new, |window| window.host.focus_order())
	}

	fn pump(&mut self) {
		let clock = self.clock;
		// A headless window is painted when its view changed, so a request that waits (and holds the
		// loop) still sees each state the app shows as a recorded frame. A real window is left to
		// its own redraw, which presents it.
		let paint = self.resizable;
		for window in &mut self.windows {
			window.host.set_clock(clock());
			window.host.pump();
			window.host.advance(clock());
			if paint && window.host.outcome().redraw {
				paint_and_record(window.host, window_id(window.key));
			}
		}
	}

	fn idle(&mut self, ms: u64) {
		std::thread::sleep(Duration::from_millis(ms));
		self.pump();
	}

	fn is_settled(&mut self) -> bool {
		self.windows
			.iter_mut()
			.all(|window| window.host.is_settled())
	}

	fn frame(&mut self) -> u64 {
		lintel_drive::log::frame_count()
	}

	fn counters(&mut self, window: u64) -> Option<Counters> {
		let window = self.window(window)?;
		Some(Counters {
			stats: window.host.stats().unwrap_or_default(),
			wants_frame: window.host.wants_frame(),
			pending: window.host.pending_len(),
		})
	}

	fn set(&mut self, params: &SetParams) -> Result<(), DriveError> {
		let id = params.window.unwrap_or(lintel_drive::protocol::MAIN_WINDOW);
		if (params.size.is_some() || params.scale.is_some()) && !self.resizable {
			return Err(DriveError::bad(
				"size and scale can only be changed in a headless run (LINTEL_HEADLESS=1); a real window is the window manager's",
			));
		}
		let resizable = self.resizable;
		let window = self
			.window(id)
			.ok_or_else(|| DriveError::new(ErrorCode::NoWindow, format!("no window {id}")))?;
		if let Some(theme) = &params.theme
			&& window.host.set_theme(theme).is_none()
		{
			return Err(DriveError::bad(format!("unknown theme {theme:?}")));
		}
		if let Some(reduced) = params.reduced_motion {
			window.host.set_reduced_motion(reduced);
		}
		if let Some(focused) = params.window_focused {
			window.focused = focused;
			window.host.handle_event(Event::WindowFocused(focused));
		}
		if resizable && (params.size.is_some() || params.scale.is_some()) {
			let window = self
				.window(id)
				.ok_or_else(|| DriveError::bad("the window went away"))?;
			if let Some([width, height]) = params.size {
				window.width = width.clamp(1.0, 8192.0);
				window.height = height.clamp(1.0, 8192.0);
			}
			if let Some(scale) = params.scale {
				window.scale = scale.clamp(0.5, 4.0);
			}
			let size = Size::new(window.width, window.height);
			window.host.set_viewport(size, window.scale);
		}
		Ok(())
	}

	fn actions(&mut self) -> Vec<ActionInfo> {
		self.actions.map_or_else(Vec::new, |actions| actions.list())
	}

	fn call_action(
		&mut self,
		name: &str,
		params: lintel_drive::Value,
	) -> Result<lintel_drive::Value, DriveError> {
		let Some(actions) = self.actions else {
			return Err(DriveError::new(
				ErrorCode::NotFound,
				format!("this app registers no action called {name:?}"),
			));
		};
		let main = self
			.windows
			.iter_mut()
			.find(|window| window.key == WindowKey::Main)
			.ok_or_else(|| DriveError::new(ErrorCode::NoWindow, "there is no main window"))?;
		let host = main
			.host
			.as_any_mut()
			.ok_or_else(|| DriveError::bad("the main window does not take actions"))?;
		actions.call(host, name, params)
	}

	fn quit(&mut self) {
		self.quit = true;
	}
}

#[cfg(test)]
mod tests {
	use lintel_core::app::App;
	use lintel_core::element::Element;
	use lintel_core::runtime::Runtime;
	use lintel_core::task::Task;
	use lintel_core::testing::FakeMeasure;
	use lintel_drive::protocol::{Condition, Request};
	use lintel_i18n::{UiText, msg, t};
	use lintel_tokens::{Theme, ThemeId};

	use super::*;

	/// An app whose stamp is a counter its messages bump.
	struct Counter(u64);

	impl App for Counter {
		type Msg = u64;

		fn update(&mut self, message: u64) -> Task<u64> {
			self.0 = message;
			Task::none()
		}

		fn view(&self) -> Element<u64> {
			lintel_core::layout::column([])
		}

		fn title(&self) -> UiText {
			t(msg::COMMON_OK)
		}

		fn frame_stamp(&self) -> u64 {
			self.0
		}
	}

	fn runtime() -> Runtime<Counter> {
		let theme = Theme::load(ThemeId::Afterglow).expect("a theme");
		let mut runtime = Runtime::new(Counter(0), theme, FakeMeasure);
		runtime.set_viewport(Size::new(200.0, 100.0), 1.0);
		runtime
	}

	/// Runs `wait_for` `stamp_at_least` inside the headless target, as the drive server does.
	fn wait(runtime: &mut Runtime<Counter>, stamp: u64, timeout_ms: u64) -> lintel_drive::Value {
		let driver = Driver::new(SessionInfo {
			app_id: "test".into(),
			title: "test".into(),
			headless: true,
			pid: 0,
		});
		let mut target = HostTarget {
			windows: vec![WindowRef {
				id: lintel_drive::protocol::MAIN_WINDOW,
				key: WindowKey::Main,
				host: runtime,
				width: 200.0,
				height: 100.0,
				scale: 1.0,
				focused: true,
				modal: false,
			}],
			resizable: true,
			quit: false,
			clock: crate::app::frame_time,
			actions: None,
		};
		driver
			.handle(
				&mut target,
				Request::WaitFor {
					condition: Condition::StampAtLeast {
						stamp_at_least: stamp,
					},
					timeout_ms: Some(timeout_ms),
				},
			)
			.expect("the wait answers")
	}

	/// A `wait_for` held inside the headless target sees each state the app shows as a recorded
	/// frame carrying its stamp, and gets the first one at or past the stamp it waits for.
	#[test]
	fn a_headless_wait_for_a_stamp_returns_the_first_frame_that_carries_it() {
		let mut app = runtime();
		lintel_drive::log::frame_summary(true);
		let before = lintel_drive::log::now_us();
		app.dispatch(7_000_001);
		let reply = wait(&mut app, 7_000_001, 1000);
		assert_eq!(reply["met"], true);
		let record = &reply["frame_record"];
		assert_eq!(record["stamp"], 7_000_001);
		assert!(record["t_us"].as_u64().expect("a time") >= before);
		// A stamp the app has not reached is not met, and does not hang.
		assert_eq!(wait(&mut app, u64::MAX, 30)["met"], false);
	}
}
