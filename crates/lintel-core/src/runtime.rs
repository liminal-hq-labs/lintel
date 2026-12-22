// The runtime: owns the app, the tree and the state, routes events and produces frames.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The runtime: owns the app, the retained tree and the state map, routes events, and produces
//! the display list and the accessibility tree.
//!
//! It is platform free. The shell translates winit events into [`Event`]s, calls
//! [`handle_event`](Runtime::handle_event), and draws [`frame`](Runtime::frame) when the
//! [`Outcome`] says to; a headless test does the same with scripted events.
//!
//! Work is done lazily and only when something changed: a message rebuilds the view, a resize
//! lays it out again, a scroll only places it again, a hover change only repaints, and an event
//! nothing reacted to changes nothing, so an idle window has no frames to draw.

use std::collections::VecDeque;

use accesskit::{Action, NodeId, TreeUpdate};
use lintel_i18n::Direction;
use lintel_scene::DisplayList;
use lintel_tokens::{OverrideError, Scheme, Theme, ThemeId, ThemeOverride};

use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::a11y;
use crate::anim::Clock;
use crate::app::App;
use crate::appearance::Appearance;
use crate::cursor::{CursorCx, CursorShape};
use crate::event::{ClickTracker, Event, Key, KeyEvent, PointerButton, WidgetEvent};
use crate::exec::{Exec, TaskFailure, TaskShared};
use crate::focus;
use crate::geometry::{Point, Rect, Size};
use crate::id::WidgetId;
use crate::proxy::{Delivery, Inbox, Proxy};
use crate::state::{Interaction, StateMap, UiState};
use crate::task::{Action as TaskAction, Command, Politeness, Task, ThemeRequest};
use crate::text_measure::TextMeasure;
use crate::tree::{Tree, World};
use crate::widget::{Effects, EventCx, FocusRequest, centre};

/// What an event or message changed.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
	/// The window needs a new frame: call [`Runtime::frame`].
	pub redraw: bool,
	/// The accessibility tree changed: call [`Runtime::accessibility`].
	pub access: bool,
}

/// How much work the runtime has done, for tests of idleness and speed.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
	/// Times the view was rebuilt.
	pub rebuilds: u64,
	/// Times layout ran.
	pub layouts: u64,
	/// Times the tree was painted.
	pub paints: u64,
	/// Times `update` ran.
	pub updates: u64,
	/// Microseconds spent in `view` and the tree rebuild.
	pub view_micros: u64,
	/// Microseconds spent in layout and placement.
	pub layout_micros: u64,
	/// Microseconds spent painting the tree into the display list.
	pub paint_micros: u64,
}

#[derive(Default)]
struct Dirty {
	view: bool,
	layout: bool,
	place: bool,
	paint: bool,
	access: bool,
}

/// What an overlay that took the keyboard focus remembers, to give it back.
#[derive(Copy, Clone, Debug)]
struct OverlayFocus {
	/// The overlay's root.
	overlay: WidgetId,
	/// What had the focus before it opened.
	restore: Option<WidgetId>,
	/// Whether the ring was showing.
	visible: bool,
}

/// The input core has delivered a press for and not yet a release.
#[derive(Default)]
struct Held {
	/// Keys pressed and not released, in the order they went down (a handful at most).
	keys: Vec<Key>,
	/// The button of the pointer press that `UiState::pressed` holds.
	button: Option<PointerButton>,
	/// The last place the pointer was, for the release a lost press gets.
	pos: Point,
}

impl Held {
	/// Notes a key event: a first press adds the key, a release removes it.
	fn track(&mut self, key: &KeyEvent) {
		if key.pressed {
			if !self.keys.contains(&key.key) {
				self.keys.push(key.key.clone());
			}
		} else {
			self.keys.retain(|held| *held != key.key);
		}
	}

	fn press(&mut self, button: PointerButton, pos: Point) {
		self.button = Some(button);
		self.pos = pos;
	}
}

/// How long one [`pump`](Runtime::pump) polls and updates before it hands the thread back: half the
/// 8 ms CPU frame budget.
pub const TIME_SLICE: Duration = Duration::from_millis(4);

/// How many announcements wait for the tree before the oldest is dropped.
const MOST_QUEUED_ANNOUNCEMENTS: usize = 16;

/// What waits to be run through `update` or `task_failed`.
enum Queued<Msg> {
	/// A message, and the task that produced it, if one did.
	Message(Option<Arc<TaskShared>>, Msg),
	/// A task that panicked.
	Failed(Arc<TaskShared>, TaskFailure),
}

impl<Msg> Queued<Msg> {
	/// A message nobody can take back.
	fn plain(message: Msg) -> Queued<Msg> {
		Queued::Message(None, message)
	}
}

/// The app loop.
pub struct Runtime<A: App> {
	app: A,
	theme: Theme,
	text: Box<dyn TextMeasure>,
	direction: Direction,
	viewport: Size,
	scale: f64,
	tree: Tree<A::Msg>,
	state: StateMap,
	ui: UiState,
	hover_chain: Vec<usize>,
	pointer: Option<Point>,
	/// Where the last wheel turned, for a wheel that arrives before any pointer move. It never
	/// drives hover or the cursor: only the pointer does.
	wheel_at: Option<Point>,
	/// What is held down: the keys pressed and not yet released, and the button and last position
	/// of the pointer press. The window losing the focus releases them all (see
	/// [`Event::InputInterrupted`]).
	held: Held,
	clicks: ClickTracker,
	cursor: CursorShape,
	list: DisplayList,
	dirty: Dirty,
	pending: VecDeque<Queued<A::Msg>>,
	commands: Vec<Command>,
	proxy: Proxy<A::Msg>,
	inbox: Inbox<A::Msg>,
	/// The futures, streams and jobs of the app's tasks.
	exec: Exec,
	/// Whether the app has been told it started (see [`App::started`]).
	started: bool,
	/// Whether the app has been told a width.
	width_told: bool,
	described: bool,
	announcement: Option<a11y::Announcement>,
	alert: Option<a11y::Announcement>,
	/// Announcements not yet given to the tree: it takes one per update, oldest first.
	announce_queue: VecDeque<(String, Politeness)>,
	now: Duration,
	reduced_motion: bool,
	appearance: Appearance,
	/// Whether the app has been told an appearance yet. It always is, once, on the first event or
	/// viewport, even when the system has nothing to report and the appearance is the default.
	appearance_told: bool,
	motion: lintel_tokens::Motion,
	follow_system_theme: bool,
	/// The app-level colour override laid over every theme (see [`Command::SetThemeOverride`]).
	theme_override: Option<ThemeOverride>,
	frame_wanted: Cell<bool>,
	overlay_focus: Vec<OverlayFocus>,
	/// The widget that last had the focus in each focus region, by the region's name.
	region_focus: std::collections::HashMap<String, WidgetId>,
	/// The widget that last had the focus inside each roving group (a toolbar), by the group's id.
	roving_focus: std::collections::HashMap<WidgetId, WidgetId>,
	/// The widget that had the focus when it entered each roving group from outside, by the group's
	/// id, so a group can hand the focus back (see [`EventCx::roving_origin`]).
	roving_origin: std::collections::HashMap<WidgetId, WidgetId>,
	/// A region the app asked to focus, done once the view is current.
	region_request: Option<String>,
	/// The view the focus was last started in (see [`Element::initial_focus`]).
	initial_focus: Option<u64>,
	/// The popups the last paint asked for (see [`crate::popup`]).
	popup_frames: std::cell::RefCell<Vec<crate::popup::PopupFrame>>,
	stats: Stats,
}

impl<A: App> Runtime<A> {
	/// A runtime for `app`, drawing with `theme` and measuring text with `text`. The reading
	/// direction starts as the active locale's.
	pub fn new(app: A, theme: Theme, text: impl TextMeasure + 'static) -> Runtime<A> {
		Runtime::with_waker(app, theme, text, || {})
	}

	/// As [`new`](Runtime::new), with a function that wakes the event loop whenever a [`Proxy`]
	/// posts a message.
	pub fn with_waker(
		app: A,
		theme: Theme,
		text: impl TextMeasure + 'static,
		wake: impl Fn() + Send + Sync + 'static,
	) -> Runtime<A> {
		let (proxy, inbox) = Proxy::channel(wake);
		let exec = Exec::new(Arc::clone(proxy.tracker()), proxy.wake_fn());
		Runtime {
			app,
			motion: theme.motion,
			theme,
			text: Box::new(text),
			direction: lintel_i18n::direction(),
			viewport: Size::new(800.0, 600.0),
			scale: 1.0,
			tree: Tree::new(),
			state: StateMap::new(),
			ui: UiState::default(),
			hover_chain: Vec::new(),
			pointer: None,
			wheel_at: None,
			held: Held::default(),
			clicks: ClickTracker::default(),
			cursor: CursorShape::Default,
			list: DisplayList::new(),
			dirty: Dirty {
				view: true,
				layout: true,
				place: true,
				paint: true,
				access: true,
			},
			pending: VecDeque::new(),
			commands: Vec::new(),
			proxy,
			inbox,
			exec,
			started: false,
			width_told: false,
			described: false,
			announcement: None,
			alert: None,
			announce_queue: VecDeque::new(),
			now: Duration::ZERO,
			reduced_motion: false,
			appearance: Appearance::default(),
			appearance_told: false,
			follow_system_theme: false,
			theme_override: None,
			frame_wanted: Cell::new(false),
			overlay_focus: Vec::new(),
			region_focus: std::collections::HashMap::new(),
			roving_focus: std::collections::HashMap::new(),
			roving_origin: std::collections::HashMap::new(),
			region_request: None,
			initial_focus: None,
			popup_frames: std::cell::RefCell::new(Vec::new()),
			stats: Stats::default(),
		}
	}

	/// Tells the runtime the time of the frame about to be drawn, on the shell's monotonic clock
	/// (an earlier time than the last is ignored). If something asked for a frame, the tree is
	/// painted again with the new time. Call it before [`frame`](Runtime::frame).
	pub fn advance(&mut self, now: Duration) -> Outcome {
		self.advance_clock(now);
		if self.frame_wanted.replace(false) {
			self.dirty.paint = true;
		}
		self.outcome()
	}

	/// Moves the runtime's clock to `now` (an earlier time is ignored) and wakes every timer that
	/// is due: [`sleep`](crate::exec::sleep), [`interval`](crate::exec::interval) and
	/// [`Task::after`]. The shell calls it before each [`pump`](Runtime::pump), so timers fire on
	/// the same clock as animations even when no frame is drawn; the test harness calls it from
	/// `advance`. Nothing is polled until the next pump.
	pub fn advance_clock(&mut self, now: Duration) {
		if now > self.now {
			self.now = now;
		}
		self.exec.timers().set_now(self.now);
	}

	/// When the earliest timer is due, on the runtime's clock (see
	/// [`frame_time`](Runtime::frame_time)), or `None` with no timer waiting. The shell sleeps until
	/// then; an idle window with no timer wakes for nothing. A timer is registered when its task is
	/// first polled, so ask after a pump.
	pub fn next_deadline(&self) -> Option<Duration> {
		self.exec.timers().next_deadline()
	}

	/// The time of the last frame, as the shell passed it to [`advance`](Runtime::advance).
	pub fn frame_time(&self) -> Duration {
		self.now
	}

	/// Whether an animation asked for another frame: the shell draws again at its next vsync, and
	/// calls [`advance`](Runtime::advance) first.
	pub fn wants_frame(&self) -> bool {
		self.frame_wanted.get()
	}

	/// How many messages are queued and not yet run: those from [`dispatch`](Runtime::dispatch)
	/// that are waiting and those posted through proxies since the last [`pump`](Runtime::pump).
	/// Taking the proxies' messages in does not run them.
	pub fn pending_len(&mut self) -> usize {
		self.take_inbox();
		self.pending.len()
	}

	/// Moves what threads posted into the queue, in the order it arrived. A message from a task
	/// that was aborted is dropped on the way in.
	fn take_inbox(&mut self) {
		for delivery in self.inbox.deliveries() {
			match delivery {
				Delivery::Message { origin, message } => {
					if !origin.as_ref().is_some_and(|origin| origin.is_cancelled()) {
						self.pending.push_back(Queued::Message(origin, message));
					}
				}
				Delivery::Failed { origin, failure } => {
					self.pending.push_back(Queued::Failed(origin, failure));
				}
			}
		}
	}

	/// Whether the runtime has nothing left to do by itself: no queued message, no animation that
	/// wants another frame and no tracked work (see [`has_work`](Runtime::has_work)). Exact: work
	/// on another thread counts while it runs, and a future parked on a waker does not.
	pub fn is_settled(&mut self) -> bool {
		!self.frame_wanted.get() && !self.has_work()
	}

	/// Whether tracked work is left: a queued message, a task woken and not yet polled, a queued or
	/// running blocking job, or a producer holding a [`Busy`](crate::exec::Busy) guard. Waiting is
	/// not work: a future parked on a waker, a stream whose producer is quiet, a pool job blocked in
	/// `recv_blocking`. Tasks marked [`untracked`](Task::untracked) do not count.
	pub fn has_work(&mut self) -> bool {
		self.pending_len() != 0 || self.exec.has_work()
	}

	/// A number that changes whenever work starts, ends or sends a message, for
	/// [`wait_for_activity`](Runtime::wait_for_activity).
	pub fn activity(&self) -> u64 {
		self.proxy.tracker().epoch()
	}

	/// Waits (on a condition variable, never a sleep) until [`activity`](Runtime::activity) is not
	/// `seen` or `timeout` has passed; whether it changed. Read `activity` before looking at the
	/// runtime, so a change in between is not missed.
	pub fn wait_for_activity(&self, seen: u64, timeout: Duration) -> bool {
		self.proxy.tracker().wait_after(seen, timeout)
	}

	/// The labels of the tracked tasks still going, for a message about what a wait is stuck on.
	pub fn running_tasks(&self) -> Vec<&'static str> {
		self.exec.running()
	}

	/// Makes blocking jobs wait on a queue that [`run_inline_job`](Runtime::run_inline_job) takes
	/// from, so they run on the caller's thread in queue order. For tests of exact message order:
	/// a job that waits for something only the UI can send deadlocks there.
	pub fn set_inline_blocking(&mut self, inline: bool) {
		self.exec.set_inline(inline);
	}

	/// Runs the next queued job of inline mode on this thread; whether there was one.
	pub fn run_inline_job(&mut self) -> bool {
		self.exec.run_inline_job()
	}

	/// Sets whether animations collapse to their end state.
	pub fn set_reduced_motion(&mut self, reduced: bool) -> Outcome {
		if self.reduced_motion != reduced {
			self.reduced_motion = reduced;
			self.apply_motion();
			self.dirty.paint = true;
		}
		self.outcome()
	}

	/// The theme's motion durations: the theme's own, or all zero under reduced motion, so widgets
	/// that read the tokens hold still too.
	fn apply_motion(&mut self) {
		self.theme.motion = if self.reduced_motion {
			self.motion.reduced()
		} else {
			self.motion
		};
	}

	/// Whether the theme follows the system's light or dark setting when an
	/// [`Event::Appearance`] names one. Off by default: an app that chose its theme keeps it.
	pub fn follow_system_theme(&mut self, follow: bool) {
		self.follow_system_theme = follow;
	}

	/// The system's appearance, as the shell last reported it.
	pub fn appearance(&self) -> &Appearance {
		&self.appearance
	}

	/// Takes the system's appearance: reduced motion collapses the clock and the theme's
	/// durations, the text scale changes every text style (so layout runs again), a new scheme
	/// switches the theme when the runtime follows the system, and the app is told.
	fn take_appearance(&mut self, appearance: Appearance) {
		if self.appearance_told && appearance == self.appearance {
			return;
		}
		self.appearance_told = true;
		let before = std::mem::replace(&mut self.appearance, appearance);
		let (reduced, scale, scheme) = (
			self.appearance.reduced_motion,
			self.appearance.clamped_text_scale(),
			self.appearance.scheme,
		);
		if reduced != before.reduced_motion {
			self.reduced_motion = reduced;
			self.apply_motion();
		}
		if scale != before.clamped_text_scale() {
			self.dirty.layout = true;
		}
		if self.follow_system_theme
			&& scheme != before.scheme
			&& let Some(scheme) = scheme
			&& let Some(theme) = self.theme_with_override(ThemeId::for_system(scheme))
		{
			self.motion = theme.motion;
			self.theme = theme;
			self.apply_motion();
			self.dirty.layout = true;
		}
		self.dirty.paint = true;
		self.dirty.access = true;
		let task = self.app.appearance_changed(&self.appearance);
		self.run(task);
		self.dirty.view = true;
	}

	/// Whether animations collapse to their end state.
	pub fn reduced_motion(&self) -> bool {
		self.reduced_motion
	}

	/// A sender any thread can post messages through.
	pub fn proxy(&self) -> Proxy<A::Msg> {
		self.proxy.clone()
	}

	/// The app.
	pub fn app(&self) -> &A {
		&self.app
	}

	/// The theme in use.
	pub fn theme(&self) -> &Theme {
		&self.theme
	}

	/// The widget state map.
	pub fn state(&self) -> &StateMap {
		&self.state
	}

	/// The work done so far.
	pub fn stats(&self) -> Stats {
		self.stats
	}

	/// Says whether the shell shows popup surfaces (see [`crate::popup`]). Off by default, so tests,
	/// goldens and any shell without popups draw menus inside the window.
	pub fn set_popups(&mut self, supported: bool) -> Outcome {
		if self.ui.window.popups != supported {
			self.ui.window.popups = supported;
			self.dirty.paint = true;
			self.dirty.access = true;
		}
		self.outcome()
	}

	/// The popups the current frame asks for, each with what to draw in it. Call after
	/// [`frame`](Runtime::frame). Empty when nothing floats, or when popups are off.
	pub fn popup_frames(&mut self) -> Vec<crate::popup::PopupFrame> {
		self.frame();
		self.popup_frames.borrow().clone()
	}

	/// Says whether the window can be resized (it can until told otherwise). A fixed-size window
	/// has no maximise button: elements marked
	/// [`needs_resizable`](crate::element::Element::needs_resizable) are left out, and a double
	/// click on the title bar does not maximise.
	pub fn set_resizable(&mut self, resizable: bool) -> Outcome {
		if self.ui.window.resizable != resizable {
			self.ui.window.resizable = resizable;
			self.tree.fixed_size = !resizable;
			self.dirty.view = true;
			self.dirty.paint = true;
			self.dirty.access = true;
		}
		self.outcome()
	}

	/// Sets the window's logical size and its scale factor (physical pixels per logical pixel).
	pub fn set_viewport(&mut self, size: Size, scale: f64) -> Outcome {
		self.tell_appearance();
		if size != self.viewport || (scale - self.scale).abs() > f64::EPSILON || !self.width_told {
			let wider = (size.width - self.viewport.width).abs() > f64::EPSILON || !self.width_told;
			self.width_told = true;
			let resized = size != self.viewport;
			self.viewport = size;
			self.scale = scale;
			self.dirty.layout = true;
			self.dirty.access = true;
			if wider && self.app.width_changed(size.width as f32) {
				self.dirty.view = true;
			}
			// A new scale on its own (the window moved to another monitor, or a harness rendering
			// at 2x) leaves the overlays open; a new size closes them.
			if resized && self.close_overlays_for_inactive_window() {
				self.flush();
			}
		}
		self.start();
		self.outcome()
	}

	/// Tells the app the first appearance, always, even when the system has nothing to report, so
	/// an app that starts its work in `appearance_changed` starts on a desktop with no settings
	/// portal.
	fn tell_appearance(&mut self) {
		if !self.appearance_told {
			self.take_appearance(self.appearance.clone());
		}
	}

	/// Calls [`App::started`] once, and runs the task it returns. Called after the first
	/// appearance and width, before the first frame and before any message from a task is handled.
	fn start(&mut self) {
		if self.started {
			return;
		}
		self.started = true;
		let task = self.app.started();
		self.run(task);
		self.dirty.view = true;
	}

	/// Switches theme: sizes may change, so layout runs again.
	pub fn set_theme(&mut self, theme: Theme) -> Outcome {
		self.motion = theme.motion;
		self.theme = theme;
		self.apply_motion();
		self.dirty.layout = true;
		self.dirty.access = true;
		self.outcome()
	}

	/// The reading direction.
	pub fn direction(&self) -> Direction {
		self.direction
	}

	/// Whether the content reads right to left.
	pub fn is_rtl(&self) -> bool {
		self.direction == Direction::RightToLeft
	}

	/// Sets the reading direction (it starts as the active locale's) and lays out again.
	pub fn set_direction(&mut self, direction: Direction) -> Outcome {
		if direction != self.direction {
			self.direction = direction;
			self.dirty.view = true;
			self.dirty.access = true;
		}
		self.outcome()
	}

	/// Discards the retained tree and builds it again from the app's view, then lays it out.
	/// What every message does; also what the speed budget measures.
	pub fn rebuild(&mut self) {
		self.dirty.view = true;
		self.ensure_current();
		self.refresh_cursor();
	}

	/// Runs `message` through `update`, as if a widget had sent it.
	pub fn dispatch(&mut self, message: A::Msg) -> Outcome {
		self.ensure_current();
		self.pending.push_back(Queued::plain(message));
		self.flush();
		self.refresh_cursor();
		self.outcome()
	}

	/// Queues `message` for the next [`pump`](Runtime::pump) without running it, as a thread's
	/// message waits in the inbox: nothing runs and no task starts until the pump, which then
	/// runs everything queued as one batch.
	pub fn queue_message(&mut self, message: A::Msg) {
		self.pending.push_back(Queued::plain(message));
	}

	/// The app, mutably, for a test that needs model state no message reaches. The view is rebuilt
	/// afterwards. **Tests only:** the change skips `update`, so no task starts and nothing is
	/// announced, which no running app can do; a shell never calls it.
	pub fn app_mut_for_tests(&mut self) -> &mut A {
		self.dirty.view = true;
		self.dirty.access = true;
		&mut self.app
	}

	/// Asks the app whether the window may close. `true` when it may; otherwise the message the app
	/// answered with has been run, and the window stays open.
	pub fn close_allowed(&mut self) -> bool {
		match self.app.close_requested() {
			Some(message) => {
				self.dispatch(message);
				false
			}
			None => true,
		}
	}

	/// What the shell does on a wake: polls the futures and streams that were woken, takes the
	/// messages threads posted, and runs `update` for everything queued, again while work is
	/// ready. A task's first poll comes after the `update` that returned it, never inside it. A
	/// pump gives up after [`TIME_SLICE`] and wakes the loop again, so input and painting are never
	/// starved.
	pub fn pump(&mut self) -> Outcome {
		self.ensure_current();
		let began = Instant::now();
		loop {
			let mut out: Vec<A::Msg> = Vec::new();
			let pending = std::cell::RefCell::new(&mut self.pending);
			self.exec.poll_round(
				&mut out,
				&mut |origin, out| {
					let out = out
						.downcast_mut::<Vec<A::Msg>>()
						.expect("the bodies of this runtime push this runtime's messages");
					pending.borrow_mut().extend(
						out.drain(..)
							.map(|message| Queued::Message(Some(Arc::clone(origin)), message)),
					);
				},
				&mut |origin, failure| {
					pending
						.borrow_mut()
						.push_back(Queued::Failed(Arc::clone(origin), failure));
				},
			);
			self.take_inbox();
			self.flush();
			if !self.exec.has_ready() && self.pending.is_empty() {
				break;
			}
			if began.elapsed() >= TIME_SLICE {
				self.proxy.wake_fn()();
				break;
			}
		}
		self.refresh_cursor();
		self.outcome()
	}

	/// Queues a command for the shell. An announcement is the tree's own business, so core takes it
	/// here: it becomes the text of a polite live region and the shell is told the tree changed.
	fn queue(&mut self, command: Command) {
		match command {
			Command::Announce(text) => {
				self.announce(&text.resolve());
			}
			Command::AnnounceWith(text, politeness) => {
				self.announce_with(&text.resolve(), politeness);
			}
			Command::RequestFrame => self.frame_wanted.set(true),
			Command::FocusRegion(name) => self.region_request = Some(name),
			Command::SetTheme(request) => self.take_theme_request(request),
			Command::SetThemeOverride(theme_override) => {
				// The failure is already reported; the previous override stays.
				let _ = self.set_theme_override(theme_override);
			}
			other => self.commands.push(other),
		}
	}

	/// Takes an app's [`Command::SetTheme`]: a named theme is kept; the system's follows the
	/// desktop's scheme, which is the default theme until the desktop has said.
	fn take_theme_request(&mut self, request: ThemeRequest) {
		let id = match request {
			ThemeRequest::Fixed(id) => {
				self.follow_system_theme = false;
				id
			}
			ThemeRequest::System => {
				self.follow_system_theme = true;
				self.appearance
					.scheme
					.map_or(ThemeId::for_system(Scheme::Dark), ThemeId::for_system)
			}
		};
		if let Some(theme) = self.theme_with_override(id) {
			self.set_theme(theme);
		}
	}

	/// The theme `id` with the app's override laid over it. An override that breaks this theme
	/// (see [`OverrideError::Contrast`]) is reported and the theme comes without it.
	fn theme_with_override(&mut self, id: ThemeId) -> Option<Theme> {
		match Theme::load_with(id, self.theme_override.as_ref()) {
			Ok(theme) => Some(theme),
			Err(error) => {
				self.report_override(&error);
				Theme::load(id).ok()
			}
		}
	}

	/// Writes a rejected override to standard error and tells the app.
	fn report_override(&mut self, error: &OverrideError) {
		eprintln!("lintel: theme override not applied: {error}");
		let task = self.app.theme_override_rejected(error);
		self.run(task);
		self.dirty.view = true;
	}

	/// Lays an app-level colour override over the theme in use, and over each theme after it, or
	/// takes it away with `None`. The resolved theme is checked: an override that takes text or the
	/// focus ring below its minimum contrast is not applied (the previous one stays) and comes back
	/// as the error, and is also written to standard error and given to the app. The override of a
	/// window the shell has not started yet is set the same way, through
	/// `ShellOptions::theme_override`.
	pub fn set_theme_override(
		&mut self,
		theme_override: Option<ThemeOverride>,
	) -> Result<Outcome, OverrideError> {
		let theme_override = theme_override.filter(|over| !over.is_empty());
		match Theme::load_with(self.theme.id, theme_override.as_ref()) {
			Ok(theme) => {
				self.theme_override = theme_override;
				Ok(self.set_theme(theme))
			}
			Err(error) => {
				self.report_override(&error);
				Err(error)
			}
		}
	}

	/// The app-level colour override in force, if any.
	pub fn theme_override(&self) -> Option<&ThemeOverride> {
		self.theme_override.as_ref()
	}

	/// Announces `text` to a screen reader without moving focus: it becomes the text of a polite
	/// live region in the next [`accessibility`](Runtime::accessibility) update.
	pub fn announce(&mut self, text: &str) -> Outcome {
		self.announce_with(text, Politeness::Polite)
	}

	/// Announces `text` at `politeness`: an assertive one becomes the text of an alert region a
	/// screen reader speaks at once, apart from the polite pair, so an error is not queued behind
	/// what is being read.
	pub fn announce_with(&mut self, text: &str, politeness: Politeness) -> Outcome {
		if self.announce_queue.len() >= MOST_QUEUED_ANNOUNCEMENTS {
			self.announce_queue.pop_front();
		}
		self.announce_queue
			.push_back((text.to_string(), politeness));
		self.dirty.access = true;
		self.outcome()
	}

	/// Puts the oldest queued announcement of each politeness into its live region: one polite and
	/// one assertive per update.
	fn take_announcement(&mut self) {
		for kind in [Politeness::Polite, Politeness::Assertive] {
			let Some(at) = self
				.announce_queue
				.iter()
				.position(|(_, politeness)| *politeness == kind)
			else {
				continue;
			};
			let Some((text, _)) = self.announce_queue.remove(at) else {
				continue;
			};
			let slot = match kind {
				Politeness::Polite => &mut self.announcement,
				Politeness::Assertive => &mut self.alert,
			};
			let count = slot.as_ref().map_or(1, |last| last.count + 1);
			*slot = Some(a11y::Announcement { text, count });
		}
	}

	/// Gives the tree every queued announcement at once, so the live regions hold the last of each
	/// kind: what a reader that was not listening hears, and what a test that reads the tree once
	/// wants.
	pub fn collapse_announcements(&mut self) {
		while !self.announce_queue.is_empty() {
			self.take_announcement();
		}
	}

	/// Takes every queued announcement, oldest first, and gives the tree all of them at once, so
	/// the live regions hold the newest of each kind: what the harness reads. A shell never calls
	/// it; it takes one announcement per update.
	pub fn drain_announcements(&mut self) -> Vec<(String, Politeness)> {
		let all: Vec<(String, Politeness)> = self.announce_queue.iter().cloned().collect();
		self.collapse_announcements();
		all
	}

	/// Forgets that the tree was described, so the next [`accessibility`](Runtime::accessibility)
	/// call carries the whole description again. A screen reader that connects after another one
	/// left needs it: its adapter starts with no tree and takes nothing but a described one.
	pub fn reset_accessibility(&mut self) {
		self.described = false;
		self.dirty.access = true;
	}

	/// Drops the pending accessibility change because no assistive technology is connected. The
	/// tree is described again when one connects, so nothing is lost, and the shell stops being told
	/// the tree changed.
	pub fn discard_accessibility(&mut self) {
		// Nobody is listening: the last announcement of each kind is what a reader that connects
		// later is told, as it always was.
		self.collapse_announcements();
		self.described = false;
		self.dirty.access = false;
	}

	/// The commands updates and widgets have asked the shell for, oldest first.
	pub fn take_commands(&mut self) -> Vec<Command> {
		std::mem::take(&mut self.commands)
	}

	/// What the last event or message changed, as the shell reads it.
	pub fn outcome(&self) -> Outcome {
		Outcome {
			redraw: self.dirty.view
				|| self.dirty.layout
				|| self.dirty.place
				|| self.dirty.paint
				|| self.frame_wanted.get(),
			access: self.dirty.access,
		}
	}

	/// The id of the widget with the keyboard focus.
	pub fn focused(&self) -> Option<WidgetId> {
		self.ui.focus
	}

	/// Whether the focus ring is showing.
	pub fn focus_visible(&self) -> bool {
		self.ui.focus_visible
	}

	/// The overlays now open, bottom of the stack first.
	pub fn overlays(&mut self) -> Vec<WidgetId> {
		self.ensure_current();
		self.tree
			.overlays
			.iter()
			.map(|index| self.tree.nodes[*index].id)
			.collect()
	}

	/// The widget's ids in Tab order.
	pub fn focus_order(&mut self) -> Vec<WidgetId> {
		self.ensure_current();
		self.tree
			.focus_order()
			.into_iter()
			.map(|index| self.tree.nodes[index].id)
			.collect()
	}

	/// Where the input method's candidate window goes: the focused widget's box, when it takes
	/// text.
	pub fn ime_area(&mut self) -> Option<Rect> {
		self.ensure_current();
		let index = self.tree.index_of(self.ui.focus?)?;
		let node = &self.tree.nodes[index];
		node.widget.wants_ime().then_some(node.rect)
	}

	/// The box of a widget in window coordinates.
	pub fn rect_of(&mut self, id: WidgetId) -> Option<Rect> {
		self.ensure_current();
		Some(self.tree.nodes[self.tree.index_of(id)?].rect)
	}

	/// The ids of the widgets at the top level and below, in tree order.
	pub fn ids(&mut self) -> Vec<WidgetId> {
		self.ensure_current();
		self.tree.nodes.iter().map(|node| node.id).collect()
	}

	/// The display list for the current state, built if anything changed.
	pub fn frame(&mut self) -> &DisplayList {
		// A runtime painted without a viewport still tells the app its first appearance and that
		// it started, before the first frame.
		self.tell_appearance();
		self.start();
		self.ensure_current();
		self.refresh_cursor();
		if self.dirty.paint {
			let started = std::time::Instant::now();
			let world = World {
				theme: &self.theme,
				text: &*self.text,
				direction: self.direction,
				appearance: &self.appearance,
			};
			self.popup_frames.borrow_mut().clear();
			self.tree.paint(
				&mut self.list,
				&world,
				&self.state,
				&self.ui,
				&self.hover_chain,
				Clock {
					now: self.now,
					reduced_motion: self.reduced_motion,
					wanted: &self.frame_wanted,
					popups: &self.popup_frames,
				},
			);
			self.dirty.paint = false;
			self.stats.paints += 1;
			self.stats.paint_micros += started.elapsed().as_micros() as u64;
		}
		&self.list
	}

	/// The accessibility tree for the current state, whole every time. The first call, and the first
	/// after [`reset_accessibility`](Runtime::reset_accessibility), carries the tree's description,
	/// as a platform adapter's first update must.
	pub fn accessibility(&mut self) -> TreeUpdate {
		self.ensure_current();
		// One announcement per update, oldest first, so two in the same pump both reach a screen
		// reader; the rest follow on the frames this asks for.
		self.take_announcement();
		let world = World {
			theme: &self.theme,
			text: &*self.text,
			direction: self.direction,
			appearance: &self.appearance,
		};
		let title = self.app.window_title();
		let update = a11y::build(&a11y::Inputs {
			tree: &self.tree,
			world: &world,
			state: &self.state,
			ui: &self.ui,
			scale: self.scale,
			viewport: self.viewport,
			title: &title,
			announcement: self.announcement.as_ref(),
			alert: self.alert.as_ref(),
			first: !self.described,
		});
		self.described = true;
		self.dirty.access = !self.announce_queue.is_empty();
		if self.dirty.access {
			self.frame_wanted.set(true);
		}
		update
	}

	/// An assistive technology asked for `action` on `node`. `value` is the text of a
	/// set-value request.
	pub fn access_action(
		&mut self,
		node: NodeId,
		action: Action,
		value: Option<String>,
	) -> Outcome {
		self.ensure_current();
		let target = self
			.tree
			.nodes
			.iter()
			.position(|candidate| a11y::node_id(candidate.id) == node);
		if let Some(index) = target {
			match action {
				Action::Focus => self.set_focus(Some(index), true),
				Action::Click => {
					let pos = centre(self.tree.nodes[index].rect);
					self.deliver(
						index,
						&WidgetEvent::Click {
							pos,
							button: PointerButton::Primary,
						},
					);
				}
				Action::SetValue => {
					if let Some(text) = value {
						self.deliver(index, &WidgetEvent::SetValue(text));
					}
				}
				_ => {}
			}
		}
		self.flush();
		self.outcome()
	}

	// --- Events ---------------------------------------------------------------------------

	/// Routes one event from the shell, then runs the messages it caused.
	pub fn handle_event(&mut self, event: Event) -> Outcome {
		self.ensure_current();
		match event {
			Event::PointerMoved { pos } => self.pointer_moved(pos),
			Event::PointerLeft => {
				self.pointer = None;
				self.wheel_at = None;
				self.set_hover(None);
			}
			Event::PointerPressed { pos, button } => self.pointer_pressed(pos, button),
			Event::PointerReleased { pos, button } => self.pointer_released(pos, button),
			Event::Wheel { pos, delta } => {
				self.wheel_at = Some(pos);
				if let Some(index) = self.tree.hit(pos) {
					self.bubble(index, &WidgetEvent::Wheel { delta });
				}
			}
			Event::Key(key) => {
				self.take_modifiers(key.modifiers);
				self.key(key);
			}
			Event::ModifiersChanged(modifiers) => self.take_modifiers(modifiers),
			Event::Ime(ime) => self.send_to_focused(&WidgetEvent::Ime(ime)),
			Event::Paste(text) => self.send_to_focused(&WidgetEvent::Paste(text)),
			Event::InputInterrupted => {
				self.release_held_input();
				self.take_modifiers(crate::event::Modifiers::NONE);
			}
			Event::WindowFocused(focused) => {
				if !focused {
					self.release_held_input();
					self.take_modifiers(crate::event::Modifiers::NONE);
				}
				if self.ui.window.focused != focused {
					self.ui.window.focused = focused;
					if !focused {
						self.ui.pressed = None;
						self.clicks.release();
						self.close_overlays_for_inactive_window();
					}
					self.dirty.paint = true;
					self.dirty.access = true;
				}
			}
			Event::Appearance(appearance) => self.take_appearance(appearance),
			Event::PopupPlaced { key, rect } => {
				let placements = self.state.get_mut::<crate::popup::Placements>(key.owner);
				if placements.get(key.slot) != Some(rect) {
					placements.set(key.slot, rect);
					self.dirty.paint = true;
					self.dirty.access = true;
				}
			}
			Event::PopupPointer { key, what, pos } => self.popup_pointer(key, what, pos),
			Event::PopupRetired { key } => {
				if self.state.contains(key.owner) {
					self.state
						.get_mut::<crate::popup::Placements>(key.owner)
						.clear(key.slot);
				}
			}
			Event::PopupClosed { key } => {
				if self.state.contains(key.owner) {
					self.state
						.get_mut::<crate::popup::Placements>(key.owner)
						.clear(key.slot);
				}
				if let Some(index) = self.tree.index_of(key.owner) {
					self.deliver(index, &WidgetEvent::PopupClosed);
				}
				self.dirty.paint = true;
				self.dirty.access = true;
			}
			Event::WindowDisturbed => {
				self.close_overlays_for_inactive_window();
				let mut owners: Vec<WidgetId> = self
					.popup_frames
					.borrow()
					.iter()
					.map(|frame| frame.spec.key.owner)
					.collect();
				owners.dedup();
				for owner in owners {
					if let Some(index) = self.tree.index_of(owner) {
						self.deliver(index, &WidgetEvent::PopupClosed);
					}
				}
				self.dirty.paint = true;
			}
			Event::WindowMaximised(maximised) => {
				if self.ui.window.maximised != maximised {
					self.ui.window.maximised = maximised;
					self.dirty.paint = true;
					self.dirty.access = true;
				}
			}
		}
		self.flush();
		self.refresh_cursor();
		self.outcome()
	}

	/// The cursor the window should show now: the shape the widgets last asked for with the
	/// pointer where it is. Core recomputes it after every event, every rebuild and every frame.
	pub fn cursor(&self) -> CursorShape {
		self.cursor
	}

	/// Asks the widgets for a cursor: the one holding a press first, else the innermost under
	/// the pointer, then up through the ancestors. The first answer wins.
	fn refresh_cursor(&mut self) {
		self.ensure_current();
		let shape = self.choose_cursor();
		if shape != self.cursor {
			self.cursor = shape;
		}
	}

	fn choose_cursor(&self) -> CursorShape {
		let Some(pos) = self.pointer else {
			return CursorShape::Default;
		};
		let start = match self.ui.pressed {
			Some(id) => self.tree.index_of(id),
			None => self.tree.hit(pos),
		};
		let mut at = start;
		while let Some(index) = at {
			let node = &self.tree.nodes[index];
			if !node.disabled {
				let focused = self.ui.focus == Some(node.id);
				let cx = CursorCx {
					id: node.id,
					rect: node.rect,
					interaction: Interaction {
						hovered: self.hover_chain.contains(&index),
						pressed: self.ui.pressed == Some(node.id),
						focused,
						focus_visible: focused && self.ui.focus_visible,
						disabled: false,
					},
					modifiers: self.ui.modifiers,
					direction: self.direction,
					theme: &self.theme,
					appearance: &self.appearance,
					state: &self.state,
				};
				if let Some(shape) = node.widget.cursor(&cx, pos) {
					return shape;
				}
			}
			at = (node.parent != crate::tree::NO_PARENT).then_some(node.parent);
		}
		CursorShape::Default
	}

	/// The pointer did something over a popup: the owner gets it at once, with no hit test,
	/// because the popup may lie outside the window.
	fn popup_pointer(
		&mut self,
		key: crate::popup::PopupKey,
		what: crate::popup::PopupPointer,
		pos: Point,
	) {
		use crate::popup::PopupPointer;
		let Some(index) = self.tree.index_of(key.owner) else {
			return;
		};
		match what {
			PopupPointer::Moved => {
				self.deliver(index, &WidgetEvent::PointerMove { pos });
			}
			PopupPointer::Left => {}
			PopupPointer::Pressed(button) => {
				self.ui.pressed = Some(key.owner);
				self.held.press(button, pos);
				self.clicks.press(key.owner, button, pos, self.now);
				self.deliver(index, &WidgetEvent::PointerDown { pos, button });
			}
			PopupPointer::Released(button) => {
				if self.ui.pressed.take() == Some(key.owner) {
					self.deliver(index, &WidgetEvent::PointerUp { pos, button });
					self.deliver(index, &WidgetEvent::Click { pos, button });
				}
				self.clicks.release();
			}
		}
		self.dirty.paint = true;
	}

	fn pointer_moved(&mut self, pos: Point) {
		self.pointer = Some(pos);
		self.held.pos = pos;
		let hit = self.tree.hit(pos);
		self.set_hover(hit);
		if let Some(index) = hit {
			self.bubble(index, &WidgetEvent::PointerMove { pos });
		}
		// A widget holding a press keeps hearing the pointer when it leaves the widget or the
		// window, so a scrollbar thumb drags to the end of its track from anywhere.
		if let Some(pressed) = self.ui.pressed.and_then(|id| self.tree.index_of(id))
			&& !hit.is_some_and(|hit| self.tree.chain(hit).contains(&pressed))
		{
			self.deliver(pressed, &WidgetEvent::PointerMove { pos });
		}
	}

	fn set_hover(&mut self, hit: Option<usize>) {
		let new_id = hit.map(|index| self.tree.nodes[index].id);
		if new_id == self.ui.hover {
			return;
		}
		let old_chain = std::mem::take(&mut self.hover_chain);
		let new_chain = hit.map_or_else(Vec::new, |index| self.tree.chain(index));
		self.ui.hover = new_id;
		// Leave from the deepest up, then enter from the shallowest down.
		for index in &old_chain {
			if !new_chain.contains(index) {
				self.deliver(*index, &WidgetEvent::PointerLeave);
			}
		}
		for index in new_chain.iter().rev() {
			if !old_chain.contains(index) {
				self.deliver(*index, &WidgetEvent::PointerEnter);
			}
		}
		self.hover_chain = new_chain;
		self.dirty.paint = true;
	}

	fn pointer_pressed(&mut self, pos: Point, button: PointerButton) {
		self.pointer = Some(pos);
		let hit = self.tree.hit(pos);
		self.set_hover(hit);
		if self.outside_press(hit) {
			self.dirty.paint = true;
			return;
		}
		let Some(index) = hit else {
			self.set_focus(None, false);
			return;
		};
		if button == PointerButton::Primary {
			let target = self.tree.focusable_from(index);
			// A press on a part of an overlay that cannot take the focus leaves it where it is: a
			// pop-up list does not take the keyboard from the field that opened it.
			if target.is_some() || !self.tree.is_in_overlay(index) {
				self.set_focus(target, false);
			}
		}
		let widget = self.tree.nodes[index].id;
		self.clicks.press(widget, button, pos, self.now);
		let consumer = self.bubble(index, &WidgetEvent::PointerDown { pos, button });
		self.ui.pressed = consumer.map(|consumer| self.tree.nodes[consumer].id);
		self.held.press(button, pos);
		self.dirty.paint = true;
	}

	/// A press landed at `hit`. If an overlay is open that asks to be closed by a press outside
	/// it, and this is outside, sends its dismiss message. Returns whether the press goes no
	/// further (the overlay is modal).
	fn outside_press(&mut self, hit: Option<usize>) -> bool {
		let Some(closer) = self.tree.topmost_closable() else {
			return false;
		};
		let (modal, toggles) = {
			let overlay = self.tree.nodes[closer]
				.overlay
				.as_ref()
				.expect("an overlay");
			(overlay.modal, overlay.opener_toggles)
		};
		let parent = self.tree.nodes[closer].parent;
		let inside = hit.is_some_and(|index| {
			self.tree.is_within(index, closer)
				|| (toggles
					&& parent != crate::tree::NO_PARENT
					&& self.tree.is_within(index, parent))
		});
		if inside {
			return false;
		}
		self.dismiss(closer);
		modal
	}

	/// The window lost the focus, was resized or was disturbed: asks every overlay that closes
	/// then (by default, one with a dismiss message that is not modal) to close. Returns whether
	/// any was asked.
	fn close_overlays_for_inactive_window(&mut self) -> bool {
		let closing: Vec<usize> = self
			.tree
			.overlays
			.iter()
			.copied()
			.filter(|root| {
				self.tree.nodes[*root]
					.overlay
					.as_ref()
					.is_some_and(|overlay| overlay.closes_when_window_inactive())
			})
			.collect();
		for root in &closing {
			self.dismiss(*root);
		}
		!closing.is_empty()
	}

	/// Sends the dismiss message of the overlay at `root`, if it has one.
	fn dismiss(&mut self, root: usize) {
		if let Some(dismiss) = self.tree.nodes[root]
			.overlay
			.as_ref()
			.and_then(|overlay| overlay.dismiss.as_ref())
		{
			self.pending.push_back(Queued::plain(dismiss()));
		}
	}

	/// The window lost the focus, or something took the input away from it (a modal dialog opened):
	/// every key core delivered a press for gets its release, bubbling from the focused widget as a
	/// real release does, and the widget holding the pressed pointer gets a [`WidgetEvent::PointerUp`]
	/// at the last position with the held button. No click follows, so nothing is activated. Does
	/// nothing when nothing is held.
	fn release_held_input(&mut self) {
		for key in std::mem::take(&mut self.held.keys) {
			self.key(KeyEvent {
				key,
				pressed: false,
				repeat: false,
				modifiers: crate::event::Modifiers::NONE,
				text: None,
			});
		}
		let button = self.held.button.take();
		if let Some(pressed) = self.ui.pressed.take() {
			self.dirty.paint = true;
			if let Some(index) = self.tree.index_of(pressed) {
				self.deliver(
					index,
					&WidgetEvent::PointerUp {
						pos: self.held.pos,
						button: button.unwrap_or(PointerButton::Primary),
					},
				);
			}
		}
		self.clicks.release();
	}

	fn pointer_released(&mut self, pos: Point, button: PointerButton) {
		self.pointer = Some(pos);
		self.held.button = None;
		let hit = self.tree.hit(pos);
		self.set_hover(hit);
		let Some(pressed) = self.ui.pressed.take() else {
			self.clicks.release();
			return;
		};
		self.dirty.paint = true;
		let Some(index) = self.tree.index_of(pressed) else {
			self.clicks.release();
			return;
		};
		self.deliver(index, &WidgetEvent::PointerUp { pos, button });
		let over = hit.is_some_and(|hit| self.tree.chain(hit).contains(&index));
		if over {
			self.deliver(index, &WidgetEvent::Click { pos, button });
		}
		self.clicks.release();
	}

	/// Keeps the modifiers held. Alt going down or up repaints, for the mnemonic underlines.
	fn take_modifiers(&mut self, modifiers: crate::event::Modifiers) {
		let shown = |held: crate::event::Modifiers| held.alt && !held.ctrl;
		if shown(modifiers) != shown(self.ui.modifiers) {
			self.dirty.paint = true;
		}
		self.ui.modifiers = modifiers;
	}

	/// Clicks node `index` as the keyboard does.
	fn activate(&mut self, index: usize) {
		let pos = centre(self.tree.nodes[index].rect);
		self.deliver(
			index,
			&WidgetEvent::Click {
				pos,
				button: PointerButton::Primary,
			},
		);
	}

	/// Enter on the default button: anywhere with Ctrl (`anywhere`), else only when what has the
	/// focus does not keep Enter for itself. Returns whether the button was pressed.
	fn press_default(&mut self, anywhere: bool) -> bool {
		let Some(button) = self.tree.default_button() else {
			return false;
		};
		if !anywhere && let Some(focus) = self.ui.focus.and_then(|id| self.tree.index_of(id)) {
			let chain = self.tree.chain(focus);
			// An open menu or list keeps the keyboard to itself.
			let elsewhere = chain.iter().any(|at| {
				self.tree.nodes[*at].overlay.is_some() && !self.tree.is_within(button, *at)
			});
			if elsewhere
				|| chain
					.iter()
					.any(|at| self.tree.nodes[*at].widget.keeps_enter())
			{
				return false;
			}
		}
		self.activate(button);
		true
	}

	/// Alt and a letter: presses the widget with that mnemonic.
	fn press_mnemonic(&mut self, typed: &str) {
		let mut letters = typed.chars();
		let (Some(letter), None) = (letters.next(), letters.next()) else {
			return;
		};
		let Some(index) = self.tree.find_enabled(|node| {
			node.widget
				.mnemonic()
				.is_some_and(|own| own.to_lowercase().eq(letter.to_lowercase()))
		}) else {
			return;
		};
		if self.tree.nodes[index].widget.mnemonic_focuses() {
			self.set_focus(Some(index), true);
		}
		self.activate(index);
	}

	/// Starts the focus where the view says, when the view it names is a new one.
	fn start_focus(&mut self, visible: bool) {
		let Some((marked, view)) = self
			.tree
			.nodes
			.iter()
			.enumerate()
			.find_map(|(index, node)| Some((index, node.initial_focus?)))
		else {
			self.initial_focus = None;
			return;
		};
		if self.initial_focus == Some(view) {
			return;
		}
		// Behind a modal dialog the page waits its turn.
		if self
			.tree
			.topmost_modal()
			.is_some_and(|root| !self.tree.is_within(marked, root))
		{
			return;
		}
		let target = if self.tree.is_tab_stop(marked) {
			Some(marked)
		} else {
			self.tree
				.first_focusable_within(marked)
				.or_else(|| self.tree.default_button())
		};
		// With nothing to focus yet (a page still busy), the next rebuild tries again.
		let Some(target) = target else {
			return;
		};
		self.initial_focus = Some(view);
		self.set_focus(Some(target), visible);
	}

	fn key(&mut self, key: KeyEvent) {
		self.held.track(&key);
		let start = self
			.ui
			.focus
			.and_then(|id| self.tree.index_of(id))
			.unwrap_or(0);
		if key.pressed && self.ui.focus.is_some() && !self.ui.focus_visible {
			self.ui.focus_visible = true;
			self.dirty.paint = true;
		}
		let plain_enter = key.key == Key::Enter && !key.modifiers.alt && !key.modifiers.shift;
		if plain_enter
			&& key.pressed
			&& !key.repeat
			&& key.modifiers.ctrl
			&& self.press_default(true)
		{
			return;
		}
		let consumed = self.bubble(start, &WidgetEvent::Key(key.clone())).is_some();
		if !consumed && key.pressed && !key.repeat {
			if plain_enter && !key.modifiers.ctrl && !key.modifiers.logo {
				self.press_default(false);
			}
			if key.modifiers.alt
				&& !key.modifiers.ctrl
				&& let Key::Character(typed) = &key.key
			{
				self.press_mnemonic(typed);
			}
		}
		// Escape that nothing took closes the topmost overlay that can be closed.
		if !consumed
			&& key.pressed
			&& key.key == Key::Escape
			&& key.modifiers == crate::event::Modifiers::NONE
			&& let Some(closer) = self.tree.topmost_closable()
			&& self.tree.nodes[closer]
				.overlay
				.as_ref()
				.is_some_and(|overlay| overlay.dismiss.is_some())
		{
			self.dismiss(closer);
			return;
		}
		// A scrolling key that nothing took scrolls the container under the pointer, else the first
		// one with something to scroll, so a page scrolls from the keyboard before anything in
		// it has the focus.
		let sideways = matches!(key.key, Key::ArrowLeft | Key::ArrowRight);
		if !consumed
			&& key.pressed
			&& !key.modifiers.ctrl
			&& !key.modifiers.alt
			&& (sideways
				|| matches!(
					key.key,
					Key::ArrowUp
						| Key::ArrowDown | Key::PageUp
						| Key::PageDown | Key::Home
						| Key::End
				)) {
			// Left and Right only look for a container with room to scroll sideways, and Up and
			// Down for room to scroll up and down, so a key with nothing to do goes on to whatever
			// comes next as it always did.
			let lines = matches!(key.key, Key::ArrowUp | Key::ArrowDown);
			let scrollable = |index: &usize| {
				self.tree.nodes[*index].scroll.is_some_and(|info| {
					if sideways {
						info.max_offset_x() > 0.0
					} else if lines {
						info.max_offset() > 0.0
					} else {
						info.max_offset() > 0.0 || info.max_offset_x() > 0.0
					}
				})
			};
			let target = self
				.hover_chain
				.iter()
				.rev()
				.copied()
				.find(scrollable)
				.or_else(|| (0..self.tree.nodes.len()).find(scrollable));
			if let Some(target) = target {
				self.deliver(target, &WidgetEvent::Key(key.clone()));
				return;
			}
			if !sideways {
				return;
			}
		}
		if !consumed
			&& key.pressed
			&& key.key == Key::Tab
			&& !key.modifiers.ctrl
			&& !key.modifiers.alt
		{
			self.move_focus(!key.modifiers.shift);
		}
		if !consumed
			&& key.pressed
			&& key.key == Key::Function(6)
			&& !key.modifiers.ctrl
			&& !key.modifiers.alt
		{
			self.move_region(!key.modifiers.shift);
		}
	}

	/// The focus regions F6 can visit, in tree order, each with the widget the focus would land on.
	/// Regions that are disabled or hold nothing focusable are left out, and so is everything
	/// outside the topmost modal overlay.
	fn regions(&self) -> Vec<(usize, usize)> {
		let modal = self.tree.topmost_modal();
		self.tree
			.nodes
			.iter()
			.enumerate()
			.filter(|(index, node)| {
				node.region.is_some()
					&& !node.disabled
					&& modal.is_none_or(|root| self.tree.is_within(*index, root))
			})
			.filter_map(|(index, node)| {
				let name = node.region.as_ref()?.name.as_str();
				let remembered = self
					.region_focus
					.get(name)
					.and_then(|id| self.tree.index_of(*id))
					.filter(|at| self.tree.is_within(*at, index) && self.tree.is_tab_stop(*at));
				let landing = remembered.or_else(|| self.tree.first_focusable_within(index))?;
				Some((index, landing))
			})
			.collect()
	}

	/// F6 (`forward`) or Shift+F6: moves the focus into the next or previous focus region.
	fn move_region(&mut self, forward: bool) {
		let regions = self.regions();
		let focus = self.ui.focus.and_then(|id| self.tree.index_of(id));
		// The region the focus is in: the innermost one around it.
		let current = focus.and_then(|at| {
			regions
				.iter()
				.rposition(|(region, _)| self.tree.is_within(at, *region))
		});
		let next = match (current, focus) {
			(Some(_), _) | (None, None) => crate::region::step(regions.len(), current, forward),
			// Focus outside every region: the nearest region after (or before) it, wrapping.
			(None, Some(at)) => if forward {
				regions
					.iter()
					.position(|(region, _)| *region > at)
					.or(Some(0))
			} else {
				regions
					.iter()
					.rposition(|(region, _)| *region < at)
					.or(regions.len().checked_sub(1))
			}
			.filter(|_| !regions.is_empty()),
		};
		if let Some(next) = next {
			self.set_focus(Some(regions[next].1), true);
		}
	}

	/// Moves the focus into the region the app called `name`, if it is on screen and can take it.
	fn focus_region_named(&mut self, name: &str) {
		let landing = self
			.regions()
			.into_iter()
			.find(|(region, _)| {
				self.tree.nodes[*region]
					.region
					.as_ref()
					.is_some_and(|found| found.name == name)
			})
			.map(|(_, landing)| landing);
		if let Some(landing) = landing {
			self.set_focus(Some(landing), true);
		}
	}

	/// Remembers `index` as the widget to return to in the focus region around it.
	fn remember_region_focus(&mut self, index: usize) {
		let mut at = index;
		while at != crate::tree::NO_PARENT {
			if let Some(region) = &self.tree.nodes[at].region {
				self.region_focus
					.insert(region.name.clone(), self.tree.nodes[index].id);
				return;
			}
			at = self.tree.nodes[at].parent;
		}
	}

	/// Remembers `index` as the stop of the roving group around it, if it has one.
	fn remember_roving_focus(&mut self, index: usize) {
		if let Some(root) = self.tree.roving_root(index) {
			self.roving_focus
				.insert(self.tree.nodes[root].id, self.tree.nodes[index].id);
		}
	}

	/// Remembers `old` as where the focus came from when it moves from outside a roving group to
	/// `new` inside it. A move within the group keeps what is remembered.
	fn remember_roving_origin(&mut self, old: Option<usize>, new: usize) {
		let Some(root) = self.tree.roving_root(new) else {
			return;
		};
		let Some(old) = old else {
			self.roving_origin.remove(&self.tree.nodes[root].id);
			return;
		};
		if self.tree.roving_root(old) == Some(root) {
			return;
		}
		self.roving_origin
			.insert(self.tree.nodes[root].id, self.tree.nodes[old].id);
	}

	/// The Tab order: the focusable widgets in tree order, with each roving group reduced to the
	/// one stop Tab visits (the one that last had the focus, else its first).
	fn tab_order(&self) -> Vec<usize> {
		let mut order = self.tree.focus_order();
		let mut chosen: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
		order.retain(|index| {
			let Some(root) = self.tree.roving_root(*index) else {
				return true;
			};
			let stop = *chosen.entry(root).or_insert_with(|| {
				let stops = self.tree.roving_stops(root);
				self.roving_focus
					.get(&self.tree.nodes[root].id)
					.and_then(|id| self.tree.index_of(*id))
					.filter(|at| stops.contains(at))
					.or_else(|| stops.first().copied())
					.unwrap_or(usize::MAX)
			});
			*index == stop
		});
		order
	}

	fn move_focus(&mut self, forward: bool) {
		let order = self.tab_order();
		let current = self.ui.focus.and_then(|id| self.tree.index_of(id));
		let next = focus::step(&order, current, forward);
		self.set_focus(next, true);
	}

	fn send_to_focused(&mut self, event: &WidgetEvent) {
		if let Some(index) = self.ui.focus.and_then(|id| self.tree.index_of(id)) {
			self.deliver(index, event);
		}
	}

	/// Moves the keyboard focus to node `target`, telling the widgets that lose and gain it.
	fn set_focus(&mut self, target: Option<usize>, visible: bool) {
		let new_id = target.map(|index| self.tree.nodes[index].id);
		if new_id == self.ui.focus {
			if new_id.is_some() && visible && !self.ui.focus_visible {
				self.ui.focus_visible = true;
				self.dirty.paint = true;
			}
			return;
		}
		let old = self.ui.focus.and_then(|id| self.tree.index_of(id));
		if let Some(new) = target {
			self.remember_region_focus(new);
			self.remember_roving_focus(new);
			self.remember_roving_origin(old, new);
		}
		self.ui.focus = new_id;
		self.ui.focus_visible = visible && new_id.is_some();
		if let Some(old) = old {
			self.deliver(old, &WidgetEvent::FocusLost);
		}
		if let Some(new) = target {
			self.deliver(new, &WidgetEvent::FocusGained { visible });
			if visible
				&& self
					.tree
					.scroll_into_view(new, &mut self.state, self.direction)
			{
				self.dirty.place = true;
			}
		}
		self.dirty.paint = true;
		self.dirty.access = true;
	}

	/// Delivers `event` to `start` and then up through its ancestors until one consumes it.
	/// Returns the node that consumed it.
	fn bubble(&mut self, start: usize, event: &WidgetEvent) -> Option<usize> {
		let mut at = start;
		// A wheel turn or a key that an overlay does not take stops at its root: it must not scroll
		// or act on the page beneath. Presses and clicks go on to the parent, which may own the
		// overlay (a dropdown's list).
		let stops = matches!(event, WidgetEvent::Wheel { .. } | WidgetEvent::Key(_));
		loop {
			if self.deliver(at, event) {
				return Some(at);
			}
			if stops && self.tree.nodes[at].overlay.is_some() {
				return None;
			}
			at = self.tree.nodes[at].parent;
			if at == crate::tree::NO_PARENT {
				return None;
			}
		}
	}

	/// Delivers `event` to one widget and applies what it asked for. Returns whether it
	/// consumed the event. A disabled widget gets nothing, and swallows presses so they do not
	/// reach what lies beneath it.
	fn deliver(&mut self, index: usize, event: &WidgetEvent) -> bool {
		let node = &self.tree.nodes[index];
		if node.disabled {
			return matches!(event, WidgetEvent::PointerDown { .. });
		}
		let children: Vec<WidgetId> = node
			.children
			.iter()
			.map(|child| self.tree.nodes[*child].id)
			.collect();
		let stops: Vec<WidgetId> = if node.widget.roving_focus() {
			self.tree
				.roving_stops(index)
				.into_iter()
				.map(|stop| self.tree.nodes[stop].id)
				.collect()
		} else {
			Vec::new()
		};
		let origin = if node.widget.roving_focus() {
			self.roving_origin.get(&node.id).copied()
		} else {
			None
		};
		let focused = self.ui.focus == Some(node.id);
		let interaction = Interaction {
			hovered: self.hover_chain.contains(&index),
			pressed: self.ui.pressed == Some(node.id),
			focused,
			focus_visible: focused && self.ui.focus_visible,
			disabled: false,
		};
		let mut effects = Effects::default();
		let tree = &self.tree;
		let rects = |id: WidgetId| tree.index_of(id).map(|at| tree.nodes[at].rect);
		{
			let mut cx = EventCx {
				id: node.id,
				rect: node.rect,
				theme: &self.theme,
				direction: self.direction,
				appearance: &self.appearance,
				interaction,
				window: self.ui.window,
				modifiers: self.ui.modifiers,
				state: &mut self.state,
				children: &children,
				stops: &stops,
				origin,
				scroll: node.scroll,
				text: &*self.text,
				focused: self.ui.focus,
				rects: &rects,
				now: self.now,
				reduced_motion: self.reduced_motion,
				click_count: match event {
					WidgetEvent::PointerDown { .. }
					| WidgetEvent::PointerUp { .. }
					| WidgetEvent::Click { .. } => self.clicks.active(),
					_ => 0,
				},
				pointer: self.pointer.or(self.wheel_at),
				out: &mut effects,
			};
			node.widget.event(&mut cx, event);
		}
		self.apply(effects)
	}

	fn apply(&mut self, effects: Effects<A::Msg>) -> bool {
		let Effects {
			messages,
			commands,
			consumed,
			focus,
			repaint,
			frame,
			relayout,
			replace,
		} = effects;
		self.pending.extend(messages.into_iter().map(Queued::plain));
		for command in commands {
			self.queue(command);
		}
		if consumed || repaint {
			self.dirty.paint = true;
		}
		if frame {
			self.frame_wanted.set(true);
		}
		if relayout {
			self.dirty.layout = true;
		}
		if replace {
			self.dirty.place = true;
		}
		match focus {
			Some(FocusRequest::Widget(id)) => {
				let target = self.tree.index_of(id);
				self.set_focus(target, true);
			}
			Some(FocusRequest::Next) => self.move_focus(true),
			Some(FocusRequest::Previous) => self.move_focus(false),
			Some(FocusRequest::Clear) => self.set_focus(None, false),
			Some(FocusRequest::Restore) => {
				if let Some(record) = self.overlay_focus.last_mut()
					&& let Some(id) = record.restore.take()
				{
					let visible = record.visible;
					let target = self.tree.index_of(id);
					self.set_focus(target, visible);
				}
			}
			None => {}
		}
		consumed
	}

	// --- Messages -------------------------------------------------------------------------

	fn flush(&mut self) {
		loop {
			while let Some(queued) = self.pending.pop_front() {
				let task = match queued {
					Queued::Message(origin, message) => {
						// An aborted or replaced task delivers nothing, even what it sent before.
						if origin.as_ref().is_some_and(|origin| origin.is_cancelled()) {
							continue;
						}
						let task = self.app.update(message);
						self.stats.updates += 1;
						task
					}
					Queued::Failed(origin, failure) => {
						if origin.is_cancelled() {
							continue;
						}
						self.app.task_failed(&failure)
					}
				};
				self.run(task);
				self.dirty.view = true;
				self.dirty.access = true;
			}
			// The view always matches the model once a message has been handled, so what a caller
			// reads next (focus, boxes, state) is current. Moving the focus for an overlay can
			// send messages of its own, which are run before this returns.
			self.ensure_current();
			if let Some(name) = self.region_request.take() {
				self.focus_region_named(&name);
			}
			if self.pending.is_empty() {
				break;
			}
		}
	}

	fn run(&mut self, task: Task<A::Msg>) {
		for action in task.actions {
			match action {
				TaskAction::Message(message) => self.pending.push_back(Queued::plain(message)),
				TaskAction::Command(command) => self.queue(command),
				TaskAction::Spawn(work) => {
					let proxy = self.proxy.clone();
					std::thread::spawn(move || work(proxy));
				}
				TaskAction::WithProxy(f) => {
					let message = f(self.proxy.clone());
					self.pending.push_back(Queued::plain(message));
				}
				TaskAction::Async(action) => self.exec.start(*action, &self.proxy),
				TaskAction::Cancel(key) => self.exec.cancel(key),
				TaskAction::Reprioritise(key, priority) => {
					self.exec.reprioritise(key, priority);
				}
			}
		}
	}

	// --- Passes ---------------------------------------------------------------------------

	/// Brings the tree up to date: rebuild, layout and placement, as far as they are dirty.
	fn ensure_current(&mut self) {
		let rebuilt = self.dirty.view;
		// Read before a focused widget that left the tree takes the ring with it.
		let ring = self.ui.focus_visible;
		if self.dirty.view {
			let started = std::time::Instant::now();
			let root = self.app.view();
			self.tree.rebuild(root, &mut self.state);
			self.stats.rebuilds += 1;
			self.stats.view_micros += started.elapsed().as_micros() as u64;
			self.dirty.view = false;
			self.dirty.layout = true;
			self.dirty.access = true;
			// State of widgets that left the tree is gone; so is a focus or press on them.
			if self
				.ui
				.focus
				.is_some_and(|id| self.tree.index_of(id).is_none())
			{
				self.ui.focus = None;
				self.ui.focus_visible = false;
			}
			if self
				.ui
				.pressed
				.is_some_and(|id| self.tree.index_of(id).is_none())
			{
				self.ui.pressed = None;
			}
		}
		let layout_started = std::time::Instant::now();
		let laid = self.dirty.layout || self.dirty.place;
		if self.dirty.layout {
			let world = World {
				theme: &self.theme,
				text: &*self.text,
				direction: self.direction,
				appearance: &self.appearance,
			};
			self.tree.layout(&world, self.viewport);
			self.stats.layouts += 1;
			self.dirty.layout = false;
			self.dirty.place = true;
		}
		if self.dirty.place {
			let world = World {
				theme: &self.theme,
				text: &*self.text,
				direction: self.direction,
				appearance: &self.appearance,
			};
			self.tree.place(&self.state, &world, self.viewport);
			self.dirty.place = false;
			// An overlay whose target scrolled away asks to be closed.
			for root in self.tree.take_dismissals() {
				self.dismiss(root);
			}
			self.dirty.paint = true;
			// What is under the pointer may have moved with the layout.
			let hit = self.pointer.and_then(|pos| self.tree.hit(pos));
			self.ui.hover = hit.map(|index| self.tree.nodes[index].id);
			self.hover_chain = hit.map_or_else(Vec::new, |index| self.tree.chain(index));
		}
		if laid {
			self.stats.layout_micros += layout_started.elapsed().as_micros() as u64;
		}
		if rebuilt {
			self.settle_overlay_focus();
		}
		if rebuilt {
			self.start_focus(ring);
		}
	}

	/// After a rebuild, gives the focus to an overlay that took it when it opened (remembering what
	/// had it) and gives it back when the overlay has gone.
	fn settle_overlay_focus(&mut self) {
		// Overlays that went: the focus was inside, so the rebuild cleared it; give it back.
		let mut position = self.overlay_focus.len();
		while position > 0 {
			position -= 1;
			let record = self.overlay_focus[position];
			if self.tree.index_of(record.overlay).is_some() {
				continue;
			}
			self.overlay_focus.remove(position);
			if self.ui.focus.is_none()
				&& let Some(id) = record.restore
				&& let Some(index) = self.tree.index_of(id)
				&& !self.tree.nodes[index].disabled
			{
				self.set_focus(Some(index), record.visible);
			}
		}
		// Overlays that came: take the focus.
		for root in self.tree.overlays.clone() {
			let node = &self.tree.nodes[root];
			let wants = node
				.overlay
				.as_ref()
				.is_some_and(|overlay| overlay.take_focus);
			let id = node.id;
			if !wants || self.overlay_focus.iter().any(|record| record.overlay == id) {
				continue;
			}
			let restore = self
				.ui
				.focus
				.filter(|focused| self.tree.index_of(*focused).is_some());
			self.overlay_focus.push(OverlayFocus {
				overlay: id,
				restore,
				visible: self.ui.focus_visible,
			});
			if let Some(target) = self.tree.first_focusable_within(root) {
				self.set_focus(Some(target), true);
			}
		}
	}
}
