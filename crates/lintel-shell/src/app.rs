// The app runner: the event loop that drives a core app.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The app runner: the winit event loop that drives a core app.
//!
//! [`run`] builds an undecorated window for the app, feeds core the pointer, keyboard, input method,
//! clipboard and window events already translated, applies the commands core hands back (drag,
//! maximise, clipboard, quit), bridges the accessibility tree through `accesskit_winit`, and shows
//! each frame through a [`Presenter`]. The main window and every child window go through one path:
//! a [`Surface`] is a window, its presenter, its accessibility adapter and a [`Host`].
//!
//! What differs by operating system is behind [`WindowHooks`], so the Linux and Windows halves share
//! this loop: the session (Wayland or X11), window attributes only one platform has, the presenter
//! and the clipboard. The `Platform` trait itself is unchanged (UIK-54).

use std::sync::Arc;

use lintel_core::app::App;
use lintel_core::cursor::CursorShape;
use lintel_core::event::{Event, Key, KeyEvent, Modifiers, PointerButton};
use lintel_core::geometry::{Point, Size, Vec2};
use lintel_core::runtime::{Outcome, Runtime};
use lintel_core::task::Command;
use lintel_core::text_measure::TextMeasure;
use lintel_core::window_controls::{WindowAction, WindowControls};
use lintel_tokens::Theme;
use raw_window_handle::HasDisplayHandle;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey};
use winit::window::{
	CursorIcon, ResizeDirection, Window, WindowAttributes, WindowButtons, WindowId, WindowLevel,
};

use crate::child::{
	ChildId, ChildRequest, ChildSpec, Host, ModalStack, Wake, WindowKey, centre_on,
};
use crate::clipboard::Clipboard;
use crate::ime::{self, ImeState};
use crate::proxy::{ShellEvent, ShellProxy};
use crate::window::{
	Edge, FrameInfo, Hit, Presenter, Session, WindowConfig, effective_margin, hit_test,
};

/// The time of a frame on a monotonic clock that starts when the first frame asks for it, which
/// is what core's frame clock counts from.
pub(crate) fn frame_time() -> std::time::Duration {
	clock_epoch().elapsed()
}

fn clock_epoch() -> std::time::Instant {
	static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
	*EPOCH.get_or_init(std::time::Instant::now)
}

/// The moment a time on the frame clock falls.
fn clock_instant(time: std::time::Duration) -> std::time::Instant {
	clock_epoch() + time
}

/// A rectangle of the screen, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenArea {
	/// The left edge.
	pub x: i32,
	/// The top edge.
	pub y: i32,
	/// The width.
	pub width: u32,
	/// The height.
	pub height: u32,
}

impl ScreenArea {
	/// Whether the point is inside.
	pub fn contains(&self, x: i32, y: i32) -> bool {
		x >= self.x
			&& y >= self.y
			&& i64::from(x) < i64::from(self.x) + i64::from(self.width)
			&& i64::from(y) < i64::from(self.y) + i64::from(self.height)
	}

	/// Where the top left corner of a window of `size` goes to sit in the middle. A window larger
	/// than the area starts at the area's corner, so its title bar is on screen.
	pub fn centre(&self, size: (u32, u32)) -> (i32, i32) {
		let (x, y) = centre_on((self.x, self.y), (self.width, self.height), size);
		(x.max(self.x), y.max(self.y))
	}
}

/// Logical pixels one wheel notch scrolls.
pub const LINE_PIXELS: f64 = 40.0;

/// What a platform's appearance watcher calls with each changed appearance.
pub type AppearanceNotify = Box<dyn Fn(lintel_core::appearance::Appearance) + Send + 'static>;

/// What differs between operating systems, for the shared loop.
pub trait WindowHooks: 'static {
	/// Which windowing system `display` is.
	fn session(&self, display: &dyn HasDisplayHandle) -> Session;
	/// The area a centred window goes in: the monitor under the pointer, or its work area, in
	/// physical pixels. `monitors` are the event loop's monitors. `None` where the window system
	/// does not say or does not let a client place its window.
	fn pointer_area(&self, _monitors: &[ScreenArea]) -> Option<ScreenArea> {
		None
	}

	/// Adds the attributes only this platform has (an application id, an X11 window type). `child`
	/// is `Some` for a child window.
	fn configure(
		&self,
		attributes: WindowAttributes,
		_config: &WindowConfig,
		_child: Option<&ChildSpec>,
	) -> WindowAttributes {
		attributes
	}

	/// The presenter for `window`, clearing to `ground` (red, green, blue) behind the frame. `child`
	/// is true for a child window.
	fn presenter(
		&self,
		window: Arc<Window>,
		ground: [u8; 3],
		child: bool,
	) -> Result<Box<dyn Presenter>, String>;

	/// The clipboard for the app.
	fn clipboard(&self, window: &Window) -> Box<dyn Clipboard>;

	/// The popup surfaces of `window` (UIK-210), or `None` when this platform has none, in which
	/// case menus are drawn inside the window.
	fn popup_host(&self, _window: &Arc<Window>) -> Option<Box<dyn crate::popup::PopupHost>> {
		None
	}

	/// What the system says about how the app should look, as core takes it. Read when a window
	/// opens, in the first window's case before it is shown.
	fn appearance(&self) -> lintel_core::appearance::Appearance {
		lintel_core::appearance::Appearance::default()
	}

	/// Starts telling `notify` when the system's appearance changes from `initial`, from a thread of
	/// the platform's own. The returned guard stops it when dropped, at the end of the app. `None`
	/// when the platform has no change notification.
	fn watch_appearance(
		&self,
		_initial: &lintel_core::appearance::Appearance,
		_notify: AppearanceNotify,
	) -> Option<Box<dyn Send>> {
		None
	}

	/// Declares `window`, a dialog, a child of `parent`, so the window system keeps it stacked above
	/// it and gives `parent` the focus when it closes (on Linux, `xdg_toplevel.set_parent` and
	/// `WM_TRANSIENT_FOR`). Called before the dialog is shown. Windows owns the dialog through
	/// [`own`](crate::dialog_window::own) instead.
	fn transient(&self, _window: &Window, _parent: &Window) {}

	/// Hooks the platform into a window just after it is made, for what only the platform can do
	/// (on Windows, the caption subclass). `child` is `Some` for a child window. The returned
	/// value lives as long as the window.
	fn attach(
		&self,
		_window: &Window,
		_config: &WindowConfig,
		_child: Option<&ChildSpec>,
	) -> Option<Box<dyn NativeWindow>> {
		None
	}
}

/// A window's platform state, made by [`WindowHooks::attach`].
pub trait NativeWindow {
	/// Controls that act on the window with the platform's own commands, which the shell uses for
	/// every [`WindowAction`] instead of winit's. `None` keeps winit's.
	fn controls(&self) -> Option<Box<dyn WindowControls>> {
		None
	}
}

/// What the app gives the shell.
pub struct ShellOptions {
	/// The main window.
	pub window: WindowConfig,
	/// The theme the app draws with; its ground colour is what the presenter clears to.
	pub theme: Theme,
	/// Whether the window follows the desktop's light or dark setting from the start, as if the app
	/// had asked for [`ThemeRequest::System`](lintel_core::task::ThemeRequest::System): `theme` is
	/// then only the first frame's. An app that names its theme leaves it `false`.
	pub follow_system_theme: bool,
	/// An app-level colour override, laid over `theme` and every theme after it (`None` for none).
	/// `theme` is the first frame's, so an app that wants it drawn with the override loads it
	/// with [`Theme::load_with`]. An override that breaks the minimum contrast of text or the focus
	/// ring is written to standard error and not applied.
	pub theme_override: Option<lintel_tokens::ThemeOverride>,
	/// Called once on the event loop's thread with the shell's proxy, before the first event, so the
	/// app can open child windows and quit.
	pub on_ready: Option<Box<dyn FnOnce(Arc<ShellProxy>)>>,
	/// The actions the app lets a driver call (feature `drive`): `None` exposes none. Only read
	/// when `LINTEL_DRIVE=1`.
	#[cfg(feature = "drive")]
	pub drive: Option<Box<dyn lintel_drive::ActionRegistry>>,
}

/// Why the shell stopped with an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellError {
	/// The event loop could not start or ended with an error.
	EventLoop(String),
	/// A window could not be made.
	Window(String),
	/// The presenter could not be made.
	Presenter(String),
}

impl std::fmt::Display for ShellError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			ShellError::EventLoop(reason) => write!(f, "event loop: {reason}"),
			ShellError::Window(reason) => write!(f, "window: {reason}"),
			ShellError::Presenter(reason) => write!(f, "presenter: {reason}"),
		}
	}
}

impl std::error::Error for ShellError {}

pub(crate) fn logging() -> bool {
	static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
	*ON.get_or_init(|| std::env::var_os("LINTEL_SHELL_LOG").is_some())
}

macro_rules! log {
	($($arg:tt)*) => {
		if logging() {
			eprintln!("shell: {}", format!($($arg)*));
		}
		#[cfg(feature = "drive")]
		lintel_drive::log::push(lintel_drive::protocol::LogLevel::Debug, "shell", format!($($arg)*));
	};
}

/// Runs `app` in a window until it closes.
pub fn run<A: App, H: WindowHooks>(
	app: A,
	text: impl TextMeasure + 'static,
	options: ShellOptions,
	hooks: H,
) -> Result<(), ShellError> {
	if crate::headless::requested() {
		return crate::headless::run(app, text, options);
	}
	let event_loop = EventLoop::<ShellEvent>::with_user_event()
		.build()
		.map_err(|error| ShellError::EventLoop(error.to_string()))?;
	event_loop.set_control_flow(ControlFlow::Wait);
	let winit_proxy = event_loop.create_proxy();
	let proxy = ShellProxy::new(winit_proxy.clone());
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
	// An app that asks for the system's theme follows the desktop's light or dark setting (SPEC,
	// Settings and defaults); a theme the app named keeps itself.
	runtime.follow_system_theme(options.follow_system_theme);
	if let Some(theme_override) = options.theme_override.clone() {
		// A failure is reported by the runtime (standard error, and the app's hook).
		let _ = runtime.set_theme_override(Some(theme_override));
	}
	let ShellOptions {
		window,
		theme,
		follow_system_theme: _,
		theme_override: _,
		on_ready,
		#[cfg(feature = "drive")]
			drive: drive_actions,
	} = options;
	if let Some(on_ready) = on_ready {
		on_ready(Arc::clone(&proxy));
	}
	#[cfg(feature = "drive")]
	let drive = crate::drive::start(&proxy, &window.title, &window.app_id, false, drive_actions);
	let mut shell = Shell {
		hooks,
		#[cfg(feature = "drive")]
		drive,
		config: window,
		ground: ground_of(&theme),
		winit_proxy,
		proxy,
		pending_main: Some(Box::new(runtime)),
		surfaces: Vec::new(),
		modal: ModalStack::default(),
		clipboard: None,
		appearance: None,
		appearance_watch: None,
		failure: None,
	};
	event_loop
		.run_app(&mut shell)
		.map_err(|error| ShellError::EventLoop(error.to_string()))?;
	match shell.failure {
		Some(error) => Err(error),
		None => Ok(()),
	}
}

fn ground_of(theme: &Theme) -> [u8; 3] {
	let ground = theme.ground();
	[ground.r, ground.g, ground.b]
}

/// Tells a Wayland window the margin its shadow is drawn in (winit, patched: UIK-202).
#[cfg(all(unix, not(target_os = "macos")))]
fn wayland_set_margin(window: &Window, margin: u32) {
	use winit::platform::wayland::WindowExtWayland;
	window.set_shadow_margin(margin);
}

/// Whether the compositor says a Wayland window is tiled, which drops its margin and corners.
#[cfg(all(unix, not(target_os = "macos")))]
fn wayland_tiled(window: &Window) -> bool {
	use winit::platform::wayland::WindowExtWayland;
	window.is_tiled()
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn wayland_set_margin(_window: &Window, _margin: u32) {}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn wayland_tiled(_window: &Window) -> bool {
	false
}

struct Surface {
	key: WindowKey,
	window: Arc<Window>,
	host: Box<dyn Host>,
	presenter: Box<dyn Presenter>,
	stats: Option<crate::frame_stats::FrameStats>,
	adapter: accesskit_winit::Adapter,
	ime: ImeState,
	session: Session,
	configured_margin: f64,
	resizable: bool,
	scale: f64,
	/// The pointer in logical window coordinates, if it is over the window.
	pointer: Option<(f64, f64)>,
	modifiers: ModifiersState,
	maximised: bool,
	focused: bool,
	access_dirty: bool,
	last_title: String,
	on_close: Option<Box<dyn FnOnce() + Send>>,
	native: Option<Box<dyn NativeWindow>>,
	/// The window's popup surfaces, when the platform has them.
	popups: Option<crate::popup::Popups>,
	/// The cursor last set on the window, so it is set again only when it changes.
	cursor: Option<CursorIcon>,
	/// The stamp of the model the last frame was built from and when that frame was presented, for
	/// the frame log.
	#[cfg(feature = "drive")]
	presented: (u64, u64),
}

impl Surface {
	fn margin(&self) -> f64 {
		effective_margin(
			self.configured_margin,
			self.session,
			self.window.is_maximized(),
			self.window.fullscreen().is_some(),
			wayland_tiled(&self.window),
			self.presenter.can_be_transparent(),
		)
	}

	fn logical_size(&self) -> (f64, f64) {
		let size = self.window.inner_size();
		(
			f64::from(size.width) / self.scale,
			f64::from(size.height) / self.scale,
		)
	}

	fn hit(&self) -> Option<Hit> {
		let pointer = self.pointer?;
		Some(hit_test(
			pointer,
			self.logical_size(),
			self.margin(),
			self.resizable,
			self.window.is_maximized(),
		))
	}

	/// Feeds events to the host and notes what changed.
	fn feed(&mut self, events: impl IntoIterator<Item = Event>) {
		for event in events {
			let outcome = self.host.handle_event(event);
			self.note(outcome);
		}
		self.sync_cursor();
	}

	/// Puts the cursor the host asks for on the window, unless the pointer is on a resize edge,
	/// which always wins. Sets it only when it differs from what is showing.
	fn sync_cursor(&mut self) {
		let icon = match self.hit() {
			Some(Hit::Resize(edge)) => cursor_for(edge),
			_ => icon_for(self.host.cursor()),
		};
		if self.cursor != Some(icon) {
			self.window.set_cursor(icon);
			self.cursor = Some(icon);
		}
	}

	fn note(&mut self, outcome: Outcome) {
		if outcome.redraw {
			self.window.request_redraw();
		}
		// A new tree is sent on the next frame, so an announcement or a change only the tree has
		// still reaches a screen reader when nothing needs drawing.
		if outcome.access {
			self.access_dirty = true;
			self.window.request_redraw();
		}
	}

	fn update_ime(&mut self) {
		let margin = self.margin();
		let change = self.ime.update(self.host.ime_area(), margin);
		if let Some(allowed) = change.allowed {
			self.window.set_ime_allowed(allowed);
		}
		if let Some(area) = change.area {
			self.window.set_ime_cursor_area(
				LogicalPosition::new(area.x0, area.y0),
				LogicalSize::new(area.width().max(1.0), area.height().max(1.0)),
			);
		}
	}

	/// Keeps the popup surfaces as the frame asks, after the window's own frame is shown.
	fn sync_popups(&mut self, event_loop: &ActiveEventLoop) {
		if self.popups.is_none() {
			return;
		}
		let frames = self.host.popup_frames();
		let look = crate::popup::PopupLook {
			scale: self.scale,
			ground: self.host.ground().unwrap_or([0, 0, 0]),
			gpu: self.presenter.uses_gpu(),
		};
		let Some(popups) = self.popups.as_mut() else {
			return;
		};
		let synced = popups.sync(Some(event_loop), &frames, &look);
		let again = synced.again;
		self.feed(synced.events);
		if again {
			self.window.request_redraw();
		}
	}

	/// What the platform heard from the popups, as events for the host.
	fn popup_input(&mut self, inputs: Vec<crate::popup::PopupInput>) {
		use crate::popup::PopupInput;
		for input in inputs {
			let events = match input {
				PopupInput::Placed { key, rect } => self
					.popups
					.as_mut()
					.and_then(|popups| popups.placed(key, rect))
					.into_iter()
					.collect(),
				PopupInput::Pointer { key, what, pos } => {
					vec![Event::PopupPointer { key, what, pos }]
				}
				PopupInput::Done { key } => self
					.popups
					.as_mut()
					.map(|popups| popups.done(key))
					.unwrap_or_default(),
			};
			self.feed(events);
		}
	}

	/// The window moved, was resized or lost the focus: popups with a grab close.
	fn disturb_popups(&mut self) {
		let Some(popups) = self.popups.as_mut() else {
			return;
		};
		if !popups.is_open() {
			return;
		}
		let closed = popups.close_all();
		self.feed(closed);
		self.feed([Event::WindowDisturbed]);
	}

	fn redraw(&mut self) {
		let started = std::time::Instant::now();
		#[cfg(feature = "drive")]
		let before = self.host.stats().unwrap_or_default();
		self.redraw_frame();
		#[cfg(feature = "drive")]
		{
			let after = self.host.stats().unwrap_or_default();
			let total = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
			let view = after.view_micros.saturating_sub(before.view_micros);
			let layout = after.layout_micros.saturating_sub(before.layout_micros);
			let paint = after.paint_micros.saturating_sub(before.paint_micros);
			lintel_drive::log::record_frame(
				crate::drive::window_id(self.key),
				lintel_drive::log::FrameRecord {
					total_us: total,
					view_us: view,
					layout_us: layout,
					paint_us: paint,
					present_us: total.saturating_sub(view + layout + paint),
					stamp: self.presented.0,
					t_us: self.presented.1,
					..Default::default()
				},
			);
		}
		if let Some(stats) = self.stats.as_mut() {
			let renderer = self.presenter.describe();
			stats.redraw(
				started.elapsed(),
				self.presenter.last_times(),
				self.host.stats(),
				&renderer,
			);
		}
	}

	fn redraw_frame(&mut self) {
		let physical = self.window.inner_size();
		if physical.width == 0 || physical.height == 0 {
			return;
		}
		let margin = self.margin();
		let (width, height) = self.logical_size();
		let (_, _, frame_width, frame_height) = crate::window::frame_in((width, height), margin);
		let outcome = self
			.host
			.set_viewport(Size::new(frame_width, frame_height), self.scale);
		self.access_dirty |= outcome.access;
		self.host.advance(frame_time());
		let title = self.host.title();
		if title != self.last_title {
			#[cfg(feature = "drive")]
			self.window
				.set_title(&crate::drive::shown_title(&title, false));
			#[cfg(not(feature = "drive"))]
			self.window.set_title(&title);
			self.last_title = title;
		}
		let info = FrameInfo {
			width: physical.width,
			height: physical.height,
			scale: self.scale,
			margin,
			focused: self.focused,
			ground: self.host.ground(),
		};
		self.window.pre_present_notify();
		let list = self.host.frame();
		if let Err(error) = self.presenter.present(list, info) {
			log!("present failed: {error:?}");
		}
		#[cfg(feature = "drive")]
		{
			self.presented = (self.host.frame_stamp(), lintel_drive::log::now_us());
		}
		if self.access_dirty {
			self.access_dirty = false;
			let host = &mut self.host;
			let mut sent = false;
			self.adapter.update_if_active(|| {
				sent = true;
				host.accessibility()
			});
			if !sent {
				// No screen reader: the tree is described afresh when one connects, so the
				// pending change is dropped and does not keep asking for frames.
				host.discard_accessibility();
			}
		}
		self.update_ime();
		// An animation that wants another frame gets one at the next vsync.
		if self.host.outcome().redraw {
			self.window.request_redraw();
		}
	}
}

struct Shell<H: WindowHooks> {
	hooks: H,
	/// The drive server, when `LINTEL_DRIVE=1` and the feature is compiled in.
	#[cfg(feature = "drive")]
	drive: Option<crate::drive::DriveState>,
	config: WindowConfig,
	ground: [u8; 3],
	winit_proxy: winit::event_loop::EventLoopProxy<ShellEvent>,
	proxy: Arc<ShellProxy>,
	pending_main: Option<Box<dyn Host>>,
	surfaces: Vec<Surface>,
	modal: ModalStack,
	clipboard: Option<Box<dyn Clipboard>>,
	/// The appearance the windows were last told of, which a new window starts with.
	appearance: Option<lintel_core::appearance::Appearance>,
	/// Keeps the platform's appearance watcher alive for the life of the loop.
	appearance_watch: Option<Box<dyn Send>>,
	failure: Option<ShellError>,
}

impl<H: WindowHooks> Shell<H> {
	fn open(
		&mut self,
		event_loop: &ActiveEventLoop,
		key: WindowKey,
		host: Box<dyn Host>,
		config: &WindowConfig,
		child: Option<&ChildSpec>,
		on_close: Option<Box<dyn FnOnce() + Send>>,
	) -> Result<(), ShellError> {
		let session = self.hooks.session(event_loop);
		let margin = if session == Session::Wayland {
			config.shadow_margin.max(0.0)
		} else {
			0.0
		};
		let (frame_width, frame_height) = config.size;
		let mut attributes = Window::default_attributes()
			.with_title(config.title.clone())
			.with_decorations(false)
			.with_visible(false)
			.with_resizable(config.resizable)
			.with_transparent(margin > 0.0)
			.with_min_inner_size(LogicalSize::new(
				config.min_size.0 + 2.0 * margin,
				config.min_size.1 + 2.0 * margin,
			))
			.with_inner_size(LogicalSize::new(
				frame_width + 2.0 * margin,
				frame_height + 2.0 * margin,
			));
		// A centred window: the area under the pointer and the scale of the monitor it is on.
		let area = (config.centred && child.is_none())
			.then(|| {
				let monitors: Vec<(ScreenArea, f64)> = event_loop
					.available_monitors()
					.map(|monitor| {
						let at = monitor.position();
						let size = monitor.size();
						let area = ScreenArea {
							x: at.x,
							y: at.y,
							width: size.width,
							height: size.height,
						};
						(area, monitor.scale_factor())
					})
					.collect();
				let areas: Vec<ScreenArea> = monitors.iter().map(|(area, _)| *area).collect();
				let area = self.hooks.pointer_area(&areas)?;
				let middle = (
					area.x.saturating_add((area.width / 2) as i32),
					area.y.saturating_add((area.height / 2) as i32),
				);
				let scale = monitors
					.iter()
					.find(|(monitor, _)| monitor.contains(middle.0, middle.1))
					.map_or(1.0, |(_, scale)| *scale);
				Some((area, scale))
			})
			.flatten();
		if let Some((area, scale)) = area {
			let at = area.centre((
				((frame_width + 2.0 * margin) * scale).round() as u32,
				((frame_height + 2.0 * margin) * scale).round() as u32,
			));
			attributes = attributes.with_position(PhysicalPosition::new(at.0, at.1));
		}
		if !config.resizable {
			// `resizable` alone leaves Windows' maximise box, and with it the double click on the
			// caption and Win+Up.
			attributes =
				attributes.with_enabled_buttons(WindowButtons::CLOSE | WindowButtons::MINIMIZE);
		}
		if let Some(child) = child
			&& child.centre
			&& let Some(parent) = self
				.surfaces
				.iter()
				.find(|surface| surface.key == child.parent)
			// Only X11 lets a client place a window; elsewhere this is refused and the compositor
			// places it.
			&& let Ok(position) = parent.window.outer_position()
		{
			let size = parent.window.outer_size();
			let at = centre_on(
				(position.x, position.y),
				(size.width, size.height),
				(
					((frame_width + 2.0 * margin) * parent.scale) as u32,
					((frame_height + 2.0 * margin) * parent.scale) as u32,
				),
			);
			attributes = attributes.with_position(PhysicalPosition::new(at.0, at.1));
		}
		// The icon is set before the hooks run, so a platform hook can still replace it.
		let icon = child
			.and_then(|child| child.icon.as_ref())
			.or(config.icon.as_ref())
			.and_then(|icon| {
				winit::window::Icon::from_rgba(icon.rgba().to_vec(), icon.width(), icon.height())
					.ok()
			});
		let attributes = attributes.with_window_icon(icon);
		let attributes = self.hooks.configure(attributes, config, child);
		// On Windows a dialog is owned by its parent (a no-op elsewhere).
		let attributes = match child {
			Some(child) => crate::dialog_window::own(
				attributes,
				self.surfaces
					.iter()
					.find(|surface| surface.key == child.parent)
					.map(|surface| &*surface.window),
			),
			None => attributes,
		};
		let window = Arc::new(
			event_loop
				.create_window(attributes)
				.map_err(|error| ShellError::Window(error.to_string()))?,
		);
		if let Some(child) = child
			&& let Some(parent) = self
				.surfaces
				.iter()
				.find(|surface| surface.key == child.parent)
		{
			self.hooks.transient(&window, &parent.window);
		}
		let presenter = self
			.hooks
			.presenter(Arc::clone(&window), self.ground, child.is_some())
			.map_err(ShellError::Presenter)?;
		log!("presenter: {}", presenter.describe());
		let mut configured_margin = margin;
		if margin > 0.0 && !presenter.can_be_transparent() {
			// The presenter cannot show alpha on this window (a GPU surface with no premultiplied
			// mode and no shared-memory path): shrink to the frame and drop the margin.
			log!("shadow margin dropped: the presenter cannot show a transparent surface");
			window.set_transparent(false);
			let _ = window.request_inner_size(LogicalSize::new(frame_width, frame_height));
			configured_margin = 0.0;
		} else if margin > 0.0 {
			// The window geometry is the surface less the margin, so the compositor's snapping,
			// tiling and sizes leave the shadow out (UIK-202).
			wayland_set_margin(&window, margin as u32);
			log!("shadow margin {margin} px, window geometry inset by it");
		}
		if self.clipboard.is_none() {
			let clipboard = self.hooks.clipboard(&window);
			self.clipboard = Some(clipboard);
		}
		let native = self.hooks.attach(&window, config, child);
		let adapter = accesskit_winit::Adapter::with_event_loop_proxy(
			event_loop,
			&window,
			self.winit_proxy.clone(),
		);
		if let Some((area, _)) = area {
			// Again with the size the window really has.
			let size = window.outer_size();
			let at = area.centre((size.width, size.height));
			window.set_outer_position(PhysicalPosition::new(at.0, at.1));
		}
		window.set_visible(true);
		let scale = window.scale_factor();
		log!("session: {session:?}, scale {scale}");
		let mut surface = Surface {
			key,
			window,
			host,
			stats: (config.frame_stats || crate::frame_stats::from_environment())
				.then(|| crate::frame_stats::FrameStats::new(None)),
			presenter,
			adapter,
			ime: ImeState::default(),
			session,
			configured_margin,
			resizable: config.resizable,
			scale,
			pointer: None,
			modifiers: ModifiersState::empty(),
			maximised: false,
			focused: true,
			access_dirty: true,
			last_title: config.title.clone(),
			on_close,
			native,
			popups: None,
			cursor: None,
			#[cfg(feature = "drive")]
			presented: (0, 0),
		};
		if child.is_none() && std::env::var("LINTEL_POPUPS").as_deref() != Ok("off") {
			surface.popups = self
				.hooks
				.popup_host(&surface.window)
				.map(crate::popup::Popups::new);
			if surface.popups.is_some() {
				log!("popups: native surfaces");
				surface.host.set_popups(true);
			}
		}
		surface.host.set_resizable(config.resizable);
		let appearance = self.current_appearance();
		surface.feed([Event::Appearance(appearance)]);
		surface.window.request_redraw();
		if let Some(child) = child {
			self.modal.opened(child.id, child.parent, child.modal);
			if child.modal
				&& let Some(parent) = self.index_of(child.parent)
			{
				// On Windows the system itself refuses the parent's input (a no-op elsewhere).
				crate::dialog_window::set_parent_enabled(&self.surfaces[parent].window, false);
			}
			// Every window the new modal child blocks stops hearing input, so a key or a button held
			// when it opened would never be released.
			for index in 0..self.surfaces.len() {
				if self.modal.blocks(self.surfaces[index].key) {
					self.surfaces[index].feed([Event::InputInterrupted]);
				}
			}
		}
		self.surfaces.push(surface);
		Ok(())
	}

	/// The appearance a window opening now starts with. The first window reads it from the system
	/// and starts the platform's watcher; later windows take what the windows were last told.
	fn current_appearance(&mut self) -> lintel_core::appearance::Appearance {
		if let Some(known) = &self.appearance {
			return known.clone();
		}
		let read = self.hooks.appearance();
		self.appearance = Some(read.clone());
		let proxy = Arc::clone(&self.proxy);
		self.appearance_watch = self.hooks.watch_appearance(
			&read,
			Box::new(move |appearance| {
				proxy.send(ShellEvent::Appearance(Box::new(appearance)));
			}),
		);
		read
	}

	fn index_of(&self, key: WindowKey) -> Option<usize> {
		self.surfaces.iter().position(|surface| surface.key == key)
	}

	fn open_child(&mut self, event_loop: &ActiveEventLoop, request: ChildRequest) {
		let ChildRequest {
			spec,
			build,
			on_close,
		} = request;
		let wake: Wake = {
			let proxy = Arc::clone(&self.proxy);
			Arc::new(move || {
				proxy.wake();
			})
		};
		let host = build(wake);
		let config = WindowConfig {
			title: host.title(),
			size: spec.size,
			min_size: spec.size,
			resizable: spec.resizable,
			centred: false,
			..self.config.clone()
		};
		let config = WindowConfig {
			min_size: if spec.resizable {
				(240.0, 160.0)
			} else {
				spec.size
			},
			..config
		};
		if let Err(error) = self.open(
			event_loop,
			WindowKey::Child(spec.id),
			host,
			&config,
			Some(&spec),
			on_close,
		) {
			log!("could not open a child window: {error}");
		}
	}

	fn close_child(&mut self, id: ChildId) {
		let Some(index) = self.index_of(WindowKey::Child(id)) else {
			return;
		};
		let mut surface = self.surfaces.remove(index);
		self.modal.closed(id);
		// A parent no modal child blocks any more takes input again, before the dialog is destroyed
		// so the system activates the parent and not another program's window.
		for other in &self.surfaces {
			if !self.modal.blocks(other.key) {
				crate::dialog_window::set_parent_enabled(&other.window, true);
			}
		}
		if let Some(on_close) = surface.on_close.take() {
			on_close();
		}
		// The focus goes back to the window below, or to the next modal child.
		let target = self
			.modal
			.top()
			.and_then(|child| self.index_of(WindowKey::Child(child)))
			.or_else(|| self.index_of(WindowKey::Main));
		if let Some(target) = target {
			self.surfaces[target].window.focus_window();
		}
	}

	/// Applies the commands the host of surface `index` has queued. Returns `true` to quit.
	fn run_commands(&mut self, index: usize) -> bool {
		let mut quit = false;
		for _ in 0..8 {
			let commands = self.surfaces[index].host.take_commands();
			if commands.is_empty() {
				break;
			}
			for command in commands {
				match command {
					Command::Window(action) => {
						let surface = &mut self.surfaces[index];
						if action == WindowAction::ToggleMaximise && !surface.resizable {
							continue;
						}
						// The platform's own controls, when it has them, close by asking the window,
						// which comes back as `CloseRequested`.
						let native_controls =
							surface.native.as_ref().and_then(|native| native.controls());
						if let Some(mut native_controls) = native_controls {
							action.apply(native_controls.as_mut());
							continue;
						}
						let mut controls = WinitControls {
							window: &surface.window,
							focused: surface.focused,
							close_requested: false,
							margin: surface.margin(),
						};
						action.apply(&mut controls);
						if controls.close_requested {
							if self.surfaces[index].key == WindowKey::Main {
								if self.surfaces[index].host.close_allowed() {
									quit = true;
								} else {
									self.surfaces[index].window.request_redraw();
								}
							}
							if let WindowKey::Child(id) = self.surfaces[index].key {
								self.proxy.close_child(id);
							}
						}
					}
					Command::SetClipboard(text) => {
						if let Some(clipboard) = self.clipboard.as_mut() {
							clipboard.set_text(&text);
						}
					}
					Command::RequestClipboard => {
						let text = self
							.clipboard
							.as_mut()
							.and_then(|clipboard| clipboard.get_text());
						if let Some(text) = text {
							self.surfaces[index].feed([Event::Paste(text)]);
						}
					}
					Command::Announce(_)
					| Command::AnnounceWith(..)
					| Command::FocusRegion(_)
					| Command::SetTheme(_)
					| Command::SetThemeOverride(_)
					| Command::RequestFrame => {
						// Core turns an announcement into a live region in its tree and flags the
						// tree changed, and keeps a frame request to itself, so neither reaches the
						// shell as a command; the redraw that follows carries them (UIK-99). Kept so
						// the match stays exhaustive.
					}
					Command::Quit => quit = true,
				}
			}
		}
		quit
	}

	/// What a wake does for every window: moves the clock on (which fires the timers that are due),
	/// polls the woken tasks and runs `update` for what they and the threads posted.
	fn pump_all(&mut self, event_loop: &ActiveEventLoop) {
		for index in 0..self.surfaces.len() {
			self.surfaces[index].host.set_clock(frame_time());
			let outcome = self.surfaces[index].host.pump();
			self.surfaces[index].note(outcome);
			self.finish(event_loop, index);
		}
	}

	fn finish(&mut self, event_loop: &ActiveEventLoop, index: usize) {
		if self.run_commands(index) {
			event_loop.exit();
		}
	}

	fn window_event_for(&mut self, event_loop: &ActiveEventLoop, index: usize, event: WindowEvent) {
		{
			let surface = &mut self.surfaces[index];
			surface.adapter.process_event(&surface.window, &event);
		}
		let key = self.surfaces[index].key;
		let blocked = self.modal.blocks(key);
		match event {
			WindowEvent::CloseRequested => match key {
				WindowKey::Main => {
					if self.surfaces[index].host.close_allowed() {
						event_loop.exit();
					} else {
						self.surfaces[index].window.request_redraw();
					}
				}
				WindowKey::Child(id) => self.close_child(id),
			},
			WindowEvent::RedrawRequested => {
				self.surfaces[index].redraw();
				self.surfaces[index].sync_cursor();
				self.surfaces[index].sync_popups(event_loop);
				self.finish(event_loop, index);
			}
			WindowEvent::Resized(size) => {
				let surface = &mut self.surfaces[index];
				let maximised = surface.window.is_maximized();
				log!(
					"resized: {}x{} physical, margin {}, tiled {}, maximised={maximised}",
					size.width,
					size.height,
					surface.margin(),
					wayland_tiled(&surface.window)
				);
				if maximised != surface.maximised {
					surface.maximised = maximised;
					surface.feed([Event::WindowMaximised(maximised)]);
				}
				surface.disturb_popups();
				surface.window.request_redraw();
			}
			WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
				let surface = &mut self.surfaces[index];
				surface.scale = scale_factor;
				surface.window.request_redraw();
			}
			WindowEvent::Focused(focused) => {
				let surface = &mut self.surfaces[index];
				log!("focused: {focused}");
				surface.focused = focused;
				if !focused {
					surface.disturb_popups();
				}
				if !blocked {
					surface.feed([Event::WindowFocused(focused)]);
				} else if !focused {
					// A window a modal dialog blocks hears no releases, so what it holds ends now.
					surface.feed([Event::InputInterrupted]);
				}
				if focused && blocked {
					// A blocked window took the focus: give it back to the modal child.
					if let Some(top) = self
						.modal
						.top()
						.and_then(|id| self.index_of(WindowKey::Child(id)))
					{
						self.surfaces[top].window.focus_window();
					}
				}
			}
			WindowEvent::Moved(_) => self.surfaces[index].disturb_popups(),
			WindowEvent::ModifiersChanged(modifiers) => {
				// The state is the shell's own too (key presses carry it), and core is told even
				// for a window a modal dialog blocks, so a held Shift is not stale when the
				// dialog closes.
				let surface = &mut self.surfaces[index];
				let before = std::mem::replace(&mut surface.modifiers, modifiers.state());
				if let Some(event) = modifiers_event(before, surface.modifiers) {
					surface.feed([event]);
				}
			}
			WindowEvent::CursorMoved { position, .. } => {
				let surface = &mut self.surfaces[index];
				let logical = (position.x / surface.scale, position.y / surface.scale);
				surface.pointer = Some(logical);
				if blocked {
					return;
				}
				match surface.hit() {
					Some(Hit::Resize(_)) => surface.feed([Event::PointerLeft]),
					_ => {
						let margin = surface.margin();
						surface.feed([Event::PointerMoved {
							pos: Point::new(logical.0 - margin, logical.1 - margin),
						}]);
					}
				}
				self.finish(event_loop, index);
			}
			WindowEvent::CursorLeft { .. } => {
				let surface = &mut self.surfaces[index];
				surface.pointer = None;
				surface.feed([Event::PointerLeft]);
			}
			WindowEvent::MouseInput { state, button, .. } => {
				if blocked {
					if state == ElementState::Pressed
						&& let Some(top) = self
							.modal
							.top()
							.and_then(|id| self.index_of(WindowKey::Child(id)))
					{
						self.surfaces[top].window.focus_window();
					}
					return;
				}
				let surface = &mut self.surfaces[index];
				let Some(button) = pointer_button(button) else {
					return;
				};
				let Some((x, y)) = surface.pointer else {
					return;
				};
				match (surface.hit(), state, button) {
					(Some(Hit::Resize(edge)), ElementState::Pressed, PointerButton::Primary) => {
						log!("resize drag from {edge:?}");
						let _ = surface.window.drag_resize_window(to_winit_edge(edge));
					}
					(Some(Hit::Resize(_) | Hit::Outside) | None, _, _) => {}
					(Some(Hit::Client), _, _) => {
						let margin = surface.margin();
						let pos = Point::new(x - margin, y - margin);
						surface.feed([match state {
							ElementState::Pressed => Event::PointerPressed { pos, button },
							ElementState::Released => Event::PointerReleased { pos, button },
						}]);
					}
				}
				self.finish(event_loop, index);
			}
			WindowEvent::MouseWheel { delta, .. } => {
				if blocked {
					return;
				}
				let surface = &mut self.surfaces[index];
				let Some((x, y)) = surface.pointer else {
					return;
				};
				let margin = surface.margin();
				let scale = surface.scale;
				// winit: positive y is the wheel rolled away from the user. Core: positive y reveals
				// what is below.
				let delta = match delta {
					MouseScrollDelta::LineDelta(dx, dy) => {
						Vec2::new(-f64::from(dx) * LINE_PIXELS, -f64::from(dy) * LINE_PIXELS)
					}
					MouseScrollDelta::PixelDelta(pixels) => {
						Vec2::new(-pixels.x / scale, -pixels.y / scale)
					}
				};
				surface.feed([Event::Wheel {
					pos: Point::new(x - margin, y - margin),
					delta,
				}]);
				self.finish(event_loop, index);
			}
			WindowEvent::KeyboardInput {
				event,
				is_synthetic,
				..
			} => {
				// A window that gains the focus while a key is held is told of the key as a fresh
				// press. Enter on a dialog's OK closes the dialog and would press the parent's
				// focused button again, so synthetic presses are not typed (UIK-137).
				if blocked || is_synthetic {
					return;
				}
				let surface = &mut self.surfaces[index];
				let modifiers = modifiers_of(surface.modifiers);
				if let Some(key_event) = translate_key(
					&event.logical_key,
					event.state == ElementState::Pressed,
					event.repeat,
					modifiers,
					event.text.as_deref(),
				) {
					surface.feed([Event::Key(key_event)]);
				}
				surface.update_ime();
				self.finish(event_loop, index);
			}
			WindowEvent::Ime(event) => {
				if blocked {
					return;
				}
				let surface = &mut self.surfaces[index];
				surface.feed([Event::Ime(ime::translate(event))]);
				surface.update_ime();
				self.finish(event_loop, index);
			}
			_ => {}
		}
	}
}

impl<H: WindowHooks> ApplicationHandler<ShellEvent> for Shell<H> {
	fn resumed(&mut self, event_loop: &ActiveEventLoop) {
		let Some(host) = self.pending_main.take() else {
			return;
		};
		let config = self.config.clone();
		if let Err(error) = self.open(event_loop, WindowKey::Main, host, &config, None, None) {
			self.failure = Some(error);
			event_loop.exit();
		}
	}

	fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
		// The loop slept until a timer's deadline: fire it, then poll what it woke.
		if matches!(cause, StartCause::ResumeTimeReached { .. }) {
			self.pump_all(event_loop);
		}
	}

	fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
		for index in 0..self.surfaces.len() {
			let inputs = match self.surfaces[index].popups.as_mut() {
				Some(popups) => popups.host_mut().poll(),
				None => continue,
			};
			if !inputs.is_empty() {
				self.surfaces[index].popup_input(inputs);
				self.finish(event_loop, index);
			}
		} // Sleep until the earliest timer of any window; with none the loop waits as it always did.
		let deadline = self
			.surfaces
			.iter()
			.filter_map(|surface| surface.host.next_deadline())
			.min();
		event_loop.set_control_flow(match deadline {
			Some(deadline) => ControlFlow::WaitUntil(clock_instant(deadline)),
			None => ControlFlow::Wait,
		});
	}

	fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
		// A window a popup host made for itself (X11) is the host's.
		for index in 0..self.surfaces.len() {
			let handled = self.surfaces[index]
				.popups
				.as_mut()
				.and_then(|popups| popups.host_mut().window_event(id, &event));
			if let Some(inputs) = handled {
				self.surfaces[index].popup_input(inputs);
				self.finish(event_loop, index);
				return;
			}
		}
		if let Some(index) = self
			.surfaces
			.iter()
			.position(|surface| surface.window.id() == id)
		{
			self.window_event_for(event_loop, index, event);
		}
	}

	fn user_event(&mut self, event_loop: &ActiveEventLoop, event: ShellEvent) {
		match event {
			ShellEvent::Wake => self.pump_all(event_loop),
			ShellEvent::Access(event) => {
				let Some(index) = self
					.surfaces
					.iter()
					.position(|surface| surface.window.id() == event.window_id)
				else {
					return;
				};
				match event.window_event {
					accesskit_winit::WindowEvent::InitialTreeRequested => {
						let surface = &mut self.surfaces[index];
						let host = &mut surface.host;
						// A reader that connects after another one left starts with no tree, so
						// the first update must describe the whole tree again (UIK-100).
						host.reset_accessibility();
						surface.adapter.update_if_active(|| host.accessibility());
						surface.access_dirty = false;
					}
					accesskit_winit::WindowEvent::ActionRequested(request) => {
						let value = match request.data {
							Some(accesskit::ActionData::Value(value)) => Some(value.to_string()),
							_ => None,
						};
						let surface = &mut self.surfaces[index];
						let outcome =
							surface
								.host
								.access_action(request.target_node, request.action, value);
						surface.note(outcome);
						self.finish(event_loop, index);
					}
					accesskit_winit::WindowEvent::AccessibilityDeactivated => {
						self.surfaces[index].host.reset_accessibility();
					}
				}
			}
			ShellEvent::Appearance(appearance) => {
				let appearance = *appearance;
				if self.appearance.as_ref() == Some(&appearance) {
					return;
				}
				log!("appearance changed: {appearance:?}");
				self.appearance = Some(appearance.clone());
				for index in 0..self.surfaces.len() {
					self.surfaces[index].feed([Event::Appearance(appearance.clone())]);
					self.finish(event_loop, index);
				}
			}
			ShellEvent::OpenChild(request) => self.open_child(event_loop, *request),
			ShellEvent::CloseChild(id) => self.close_child(id),
			ShellEvent::Quit => event_loop.exit(),
			#[cfg(feature = "drive")]
			ShellEvent::Drive(job) => self.drive_job(event_loop, *job),
		}
	}
}

#[cfg(feature = "drive")]
impl<H: WindowHooks> Shell<H> {
	/// Runs one request from the drive server, here on the UI thread, between frames.
	fn drive_job(&mut self, event_loop: &ActiveEventLoop, job: lintel_drive::server::Job) {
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
			.map(|surface| {
				let margin = surface.margin();
				let (width, height) = surface.logical_size();
				let (_, _, frame_width, frame_height) =
					crate::window::frame_in((width, height), margin);
				crate::drive::WindowRef {
					id: crate::drive::window_id(surface.key),
					key: surface.key,
					modal: self.modal.blocks(surface.key),
					focused: surface.focused,
					scale: surface.scale,
					width: frame_width,
					height: frame_height,
					host: surface.host.as_mut(),
				}
			})
			.collect();
		let mut target = crate::drive::HostTarget {
			windows,
			resizable: false,
			quit: false,
			clock: frame_time,
			actions: state.actions.as_deref(),
		};
		let result = state.driver.handle(&mut target, job.request);
		let quit = target.quit;
		drop(target);
		let _ = job.reply.send(result);
		for index in 0..self.surfaces.len() {
			let outcome = self.surfaces[index].host.outcome();
			self.surfaces[index].note(outcome);
			// The tree was read for the driver; a reader that is connected gets a fresh one.
			self.surfaces[index].access_dirty = true;
			self.finish(event_loop, index);
		}
		if quit {
			event_loop.exit();
		}
	}
}

/// A winit window as core's [`WindowControls`].
pub struct WinitControls<'a> {
	window: &'a Window,
	focused: bool,
	close_requested: bool,
	/// The transparent shadow margin round the frame, which core's window coordinates leave out.
	margin: f64,
}

impl WindowControls for WinitControls<'_> {
	fn minimise(&mut self) {
		self.window.set_minimized(true);
	}

	fn toggle_maximise(&mut self) {
		self.window.set_maximized(!self.window.is_maximized());
	}

	fn close(&mut self) {
		self.close_requested = true;
	}

	fn start_dragging(&mut self) {
		let _ = self.window.drag_window();
	}

	fn is_maximised(&self) -> bool {
		self.window.is_maximized()
	}

	fn set_always_on_top(&mut self, on_top: bool) {
		self.window.set_window_level(if on_top {
			WindowLevel::AlwaysOnTop
		} else {
			WindowLevel::Normal
		});
	}

	fn is_focused(&self) -> bool {
		self.focused
	}

	/// The compositor's own window menu at `at` (the window's coordinates, inside the shadow
	/// margin): winit's `show_window_menu`, which is `xdg_toplevel.show_window_menu` on Wayland and
	/// the `_GTK_SHOW_WINDOW_MENU` request on X11. It needs the pointer press that opened it, so it
	/// is the right-click or the button's click that asks for it; whether the compositor shows
	/// anything is its own affair (GNOME and KDE do).
	fn show_system_menu(&mut self, at: Point) {
		self.window
			.show_window_menu(LogicalPosition::new(at.x + self.margin, at.y + self.margin));
	}

	fn supports_system_menu(&self) -> bool {
		true
	}
}

/// Applies a [`WindowAction`] to a window outside the loop, for tools and tests.
pub fn apply_action(window: &Window, action: WindowAction) {
	let mut controls = WinitControls {
		window,
		focused: true,
		close_requested: false,
		margin: 0.0,
	};
	action.apply(&mut controls);
}

fn pointer_button(button: MouseButton) -> Option<PointerButton> {
	match button {
		MouseButton::Left => Some(PointerButton::Primary),
		MouseButton::Right => Some(PointerButton::Secondary),
		MouseButton::Middle => Some(PointerButton::Middle),
		_ => None,
	}
}

/// The event core is told when the modifiers held change, or `None` when only a part winit tracks
/// and core does not (a lock key) moved.
fn modifiers_event(before: ModifiersState, now: ModifiersState) -> Option<Event> {
	let (before, now) = (modifiers_of(before), modifiers_of(now));
	(before != now).then_some(Event::ModifiersChanged(now))
}

fn modifiers_of(state: ModifiersState) -> Modifiers {
	Modifiers {
		shift: state.shift_key(),
		ctrl: state.control_key(),
		alt: state.alt_key(),
		logo: state.super_key(),
	}
}

fn to_winit_edge(edge: Edge) -> ResizeDirection {
	match edge {
		Edge::North => ResizeDirection::North,
		Edge::South => ResizeDirection::South,
		Edge::East => ResizeDirection::East,
		Edge::West => ResizeDirection::West,
		Edge::NorthEast => ResizeDirection::NorthEast,
		Edge::NorthWest => ResizeDirection::NorthWest,
		Edge::SouthEast => ResizeDirection::SouthEast,
		Edge::SouthWest => ResizeDirection::SouthWest,
	}
}

/// The window cursor for a shape a widget asked for.
pub fn icon_for(shape: CursorShape) -> CursorIcon {
	match shape {
		CursorShape::Default => CursorIcon::Default,
		CursorShape::Pointer => CursorIcon::Pointer,
		CursorShape::Text => CursorIcon::Text,
		CursorShape::Crosshair => CursorIcon::Crosshair,
		CursorShape::Move => CursorIcon::Move,
		CursorShape::Grab => CursorIcon::Grab,
		CursorShape::Grabbing => CursorIcon::Grabbing,
		CursorShape::NotAllowed => CursorIcon::NotAllowed,
		CursorShape::ResizeEw => CursorIcon::EwResize,
		CursorShape::ResizeNs => CursorIcon::NsResize,
		CursorShape::ResizeNwse => CursorIcon::NwseResize,
		CursorShape::ResizeNesw => CursorIcon::NeswResize,
		CursorShape::ResizeColumn => CursorIcon::ColResize,
		CursorShape::ResizeRow => CursorIcon::RowResize,
	}
}

/// The resize cursor for an edge.
pub fn cursor_for(edge: Edge) -> CursorIcon {
	match edge {
		Edge::North | Edge::South => CursorIcon::NsResize,
		Edge::East | Edge::West => CursorIcon::EwResize,
		Edge::NorthEast | Edge::SouthWest => CursorIcon::NeswResize,
		Edge::NorthWest | Edge::SouthEast => CursorIcon::NwseResize,
	}
}

/// winit's key as core's, or `None` for a key core has no name for and that types nothing.
///
/// `text` is what the press types; it is dropped while Control, Alt or Super is held (a shortcut
/// types nothing) and when it is a control character.
pub fn translate_key(
	logical: &WinitKey,
	pressed: bool,
	repeat: bool,
	modifiers: Modifiers,
	text: Option<&str>,
) -> Option<KeyEvent> {
	let typed = text
		.filter(|text| !text.is_empty() && !text.chars().any(char::is_control))
		.filter(|_| pressed && !modifiers.ctrl && !modifiers.alt && !modifiers.logo)
		.map(str::to_string);
	let key = match logical {
		WinitKey::Named(named) => match named {
			NamedKey::Tab => Key::Tab,
			NamedKey::Enter => Key::Enter,
			NamedKey::Space => Key::Space,
			NamedKey::Escape => Key::Escape,
			NamedKey::Backspace => Key::Backspace,
			NamedKey::Delete => Key::Delete,
			NamedKey::ArrowUp => Key::ArrowUp,
			NamedKey::ArrowDown => Key::ArrowDown,
			NamedKey::ArrowLeft => Key::ArrowLeft,
			NamedKey::ArrowRight => Key::ArrowRight,
			NamedKey::Home => Key::Home,
			NamedKey::End => Key::End,
			NamedKey::PageUp => Key::PageUp,
			NamedKey::PageDown => Key::PageDown,
			NamedKey::Alt => Key::Alt,
			other => Key::Function(function_number(*other)?),
		},
		WinitKey::Character(text) => Key::Character(text.to_string()),
		WinitKey::Dead(_) | WinitKey::Unidentified(_) => Key::Character(typed.clone()?),
	};
	// The space bar types a space.
	let typed = match (&key, typed) {
		(Key::Space, None) if pressed && !modifiers.ctrl && !modifiers.alt && !modifiers.logo => {
			Some(" ".to_string())
		}
		(_, typed) => typed,
	};
	Some(KeyEvent {
		key,
		pressed,
		repeat,
		modifiers,
		text: typed,
	})
}

fn function_number(key: NamedKey) -> Option<u8> {
	Some(match key {
		NamedKey::F1 => 1,
		NamedKey::F2 => 2,
		NamedKey::F3 => 3,
		NamedKey::F4 => 4,
		NamedKey::F5 => 5,
		NamedKey::F6 => 6,
		NamedKey::F7 => 7,
		NamedKey::F8 => 8,
		NamedKey::F9 => 9,
		NamedKey::F10 => 10,
		NamedKey::F11 => 11,
		NamedKey::F12 => 12,
		_ => return None,
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	use winit::keyboard::SmolStr;

	fn press(key: WinitKey, text: Option<&str>, modifiers: Modifiers) -> Option<KeyEvent> {
		translate_key(&key, true, false, modifiers, text)
	}

	#[test]
	fn a_window_is_centred_in_the_area_and_never_starts_off_it() {
		let area = ScreenArea {
			x: 1920,
			y: 40,
			width: 1000,
			height: 600,
		};
		assert_eq!(area.centre((640, 420)), (2100, 130));
		assert_eq!(area.centre((1200, 700)), (1920, 40));
		assert!(area.contains(1920, 40) && !area.contains(2920, 40));
	}

	#[test]
	fn a_letter_types_its_text() {
		let event = press(
			WinitKey::Character(SmolStr::new("a")),
			Some("a"),
			Modifiers::NONE,
		)
		.expect("a key event");
		assert_eq!(event.key, Key::Character("a".to_string()));
		assert_eq!(event.text.as_deref(), Some("a"));
		assert!(event.pressed);
	}

	#[test]
	fn a_shortcut_types_nothing() {
		let event = press(
			WinitKey::Character(SmolStr::new("c")),
			Some("c"),
			Modifiers::CTRL,
		)
		.expect("a key event");
		assert_eq!(event.text, None);
		assert!(event.modifiers.ctrl);
	}

	#[test]
	fn named_keys_map_and_type_nothing() {
		for (named, expected) in [
			(NamedKey::Tab, Key::Tab),
			(NamedKey::Enter, Key::Enter),
			(NamedKey::Escape, Key::Escape),
			(NamedKey::Backspace, Key::Backspace),
			(NamedKey::ArrowLeft, Key::ArrowLeft),
			(NamedKey::PageDown, Key::PageDown),
			(NamedKey::F5, Key::Function(5)),
			(NamedKey::Alt, Key::Alt),
		] {
			// winit reports Enter and Tab with control characters as their text.
			let event =
				press(WinitKey::Named(named), Some("\r"), Modifiers::NONE).expect("a key event");
			assert_eq!(event.key, expected);
			assert_eq!(event.text, None, "{named:?} must type nothing");
		}
	}

	#[test]
	fn the_space_bar_types_a_space_without_control_modifiers() {
		let event = press(WinitKey::Named(NamedKey::Space), Some(" "), Modifiers::NONE)
			.expect("a key event");
		assert_eq!(event.key, Key::Space);
		assert_eq!(event.text.as_deref(), Some(" "));
		let shortcut = press(WinitKey::Named(NamedKey::Space), Some(" "), Modifiers::CTRL)
			.expect("a key event");
		assert_eq!(shortcut.text, None);
	}

	#[test]
	fn a_release_types_nothing_and_a_repeat_is_marked() {
		let release = translate_key(
			&WinitKey::Character(SmolStr::new("a")),
			false,
			false,
			Modifiers::NONE,
			Some("a"),
		)
		.expect("a key event");
		assert!(!release.pressed);
		assert_eq!(release.text, None);
		let repeat = translate_key(
			&WinitKey::Named(NamedKey::ArrowDown),
			true,
			true,
			Modifiers::SHIFT,
			None,
		)
		.expect("a key event");
		assert!(repeat.repeat);
		assert!(repeat.modifiers.shift);
	}

	#[test]
	fn a_key_with_no_name_and_no_text_is_dropped() {
		assert_eq!(
			press(WinitKey::Named(NamedKey::CapsLock), None, Modifiers::NONE),
			None
		);
		assert_eq!(
			press(
				WinitKey::Unidentified(winit::keyboard::NativeKey::Unidentified),
				None,
				Modifiers::NONE
			),
			None
		);
		// An unidentified key that types text still types it.
		let event = press(
			WinitKey::Unidentified(winit::keyboard::NativeKey::Unidentified),
			Some("é"),
			Modifiers::NONE,
		)
		.expect("a key event");
		assert_eq!(event.text.as_deref(), Some("é"));
	}

	#[test]
	fn a_modifier_change_is_sent_to_core_and_a_repeat_is_not() {
		let none = ModifiersState::empty();
		let shift = ModifiersState::SHIFT;
		assert_eq!(
			modifiers_event(none, shift),
			Some(Event::ModifiersChanged(Modifiers::SHIFT))
		);
		assert_eq!(
			modifiers_event(shift, shift | ModifiersState::CONTROL),
			Some(Event::ModifiersChanged(Modifiers {
				shift: true,
				ctrl: true,
				..Modifiers::NONE
			}))
		);
		assert_eq!(
			modifiers_event(shift, none),
			Some(Event::ModifiersChanged(Modifiers::NONE))
		);
		assert_eq!(modifiers_event(shift, shift), None);
	}

	#[test]
	fn widget_cursors_map_to_window_cursors() {
		assert_eq!(icon_for(CursorShape::Default), CursorIcon::Default);
		assert_eq!(icon_for(CursorShape::Text), CursorIcon::Text);
		assert_eq!(icon_for(CursorShape::ResizeColumn), CursorIcon::ColResize);
		assert_eq!(icon_for(CursorShape::ResizeRow), CursorIcon::RowResize);
		assert_eq!(icon_for(CursorShape::ResizeNesw), CursorIcon::NeswResize);
		assert_eq!(icon_for(CursorShape::Grabbing), CursorIcon::Grabbing);
	}

	#[test]
	fn the_resize_cursors_match_the_edges() {
		assert_eq!(cursor_for(Edge::North), CursorIcon::NsResize);
		assert_eq!(cursor_for(Edge::West), CursorIcon::EwResize);
		assert_eq!(cursor_for(Edge::NorthEast), CursorIcon::NeswResize);
		assert_eq!(cursor_for(Edge::SouthEast), CursorIcon::NwseResize);
	}
}
