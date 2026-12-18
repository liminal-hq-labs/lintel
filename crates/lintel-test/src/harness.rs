// The headless harness: build an app, script input and read back the frame.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The headless harness: build an app, script input and read back the frame.
//!
//! ```ignore
//! let mut ui = Harness::builder().size(320.0, 200.0).build(MyApp::new());
//! ui.click_named("Save").tab().type_text("hello");
//! ui.assert_png("save-dialog/typed", 1.0);
//! ui.assert_png("save-dialog/typed", 2.0);
//! ui.assert_a11y("save-dialog/typed");
//! ```
//!
//! The harness owns a `lintel-core` runtime with the bundled fonts, a theme and a window size,
//! and draws on the CPU backend in its golden mode, so frames are byte-identical across runs and
//! machines. Input is in logical pixels. The window's scale is 1 while input runs and while the
//! accessibility tree is read, and only changes for the moment a frame is drawn.
//!
//! The active locale is process-wide state, so threads take turns: a harness holds a lock on it
//! for its lifetime, and sets its locale again before every call that reads it. Harnesses on
//! one thread share the lock (it is reentrant), so a test may hold two. Under `cargo nextest`
//! each test is its own process anyway.

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use lintel_core::a11y;
use lintel_core::app::App;
use lintel_core::cursor::CursorShape;
use lintel_core::event::{Event, ImeEvent, Key, KeyEvent, Modifiers, PointerButton};
use lintel_core::geometry::{Point, Rect, Size, Vec2};
use lintel_core::runtime::{Outcome, Runtime};
use lintel_core::task::{Command, Politeness};
use lintel_render::{Backend, CpuBackend, Frame, Target};
use lintel_scene::{Brush, Colour, DisplayList};
use lintel_tokens::{Theme, ThemeId};

use crate::text::SharedText;
use crate::{golden, parity};

static LOCALE: Mutex<()> = Mutex::new(());

thread_local! {
	/// How many harnesses this thread holds, so the second one does not wait for the first.
	static HELD: Cell<usize> = const { Cell::new(0) };
}

/// The right to change the process's locale: taken by the first harness a thread builds.
struct LocaleGuard {
	_lock: Option<MutexGuard<'static, ()>>,
}

impl LocaleGuard {
	fn acquire() -> LocaleGuard {
		let first = HELD.with(|held| {
			held.set(held.get() + 1);
			held.get() == 1
		});
		LocaleGuard {
			_lock: first.then(|| LOCALE.lock().unwrap_or_else(PoisonError::into_inner)),
		}
	}
}

impl Drop for LocaleGuard {
	fn drop(&mut self) {
		HELD.with(|held| held.set(held.get() - 1));
	}
}

/// The locale goldens use unless a test asks for another.
pub const DEFAULT_LOCALE: &str = "en-CA";

/// The window size goldens use unless a test asks for another, in logical pixels.
pub const DEFAULT_SIZE: (f64, f64) = (400.0, 300.0);

/// An announcement a screen reader was owed, from [`Harness::drain_announcements`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Announced {
	/// What was said.
	pub text: String,
	/// How urgently.
	pub politeness: Politeness,
}

/// Settings for a [`Harness`].
#[derive(Clone)]
pub struct HarnessBuilder {
	theme: ThemeId,
	size: Size,
	locale: String,
	text: SharedText,
	render_frames: bool,
	inline: bool,
}

impl Default for HarnessBuilder {
	fn default() -> Self {
		HarnessBuilder {
			theme: ThemeId::Afterglow,
			size: Size::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1),
			locale: DEFAULT_LOCALE.to_string(),
			text: SharedText::new(),
			render_frames: false,
			inline: false,
		}
	}
}

impl HarnessBuilder {
	/// The theme. Afterglow unless set.
	pub fn theme(mut self, theme: ThemeId) -> Self {
		self.theme = theme;
		self
	}

	/// The window's logical size.
	pub fn size(mut self, width: f64, height: f64) -> Self {
		self.size = Size::new(width, height);
		self
	}

	/// The locale tag, such as `ar` for a right-to-left run or `en-XA` for a pseudo-locale.
	pub fn locale(mut self, tag: &str) -> Self {
		self.locale = tag.to_string();
		self
	}

	/// Shares an existing shaping system (and its cache) between harnesses.
	pub fn text(mut self, text: SharedText) -> Self {
		self.text = text;
		self
	}

	/// Whether each idle paint of the drive interface also renders the frame with the CPU backend
	/// in its fast (screen) mode before it is recorded, so the time a test reads from a frame
	/// record includes rasterising, as a window's does. Off by default, so no test slows down.
	pub fn render_frames(mut self, render: bool) -> Self {
		self.render_frames = render;
		self
	}

	/// Runs blocking jobs on the test thread (see [`Harness::inline_blocking`]), from the start, so
	/// the jobs of the app's first tasks are inline too.
	pub fn inline_blocking(mut self) -> Self {
		self.inline = true;
		self
	}

	/// Builds the app into a runtime and lays it out. The app is told it started (see
	/// [`App::started`]) before this returns, as it is in a window; the tasks it returns are polled
	/// by the first [`step`](Harness::step) or [`run_until_idle`](Harness::run_until_idle).
	///
	/// # Panics
	///
	/// If the theme does not load or the locale tag is malformed.
	pub fn build<A: App>(self, app: A) -> Harness<A> {
		let lock = LocaleGuard::acquire();
		apply_locale(&self.locale);
		let theme = Theme::load(self.theme).expect("a shipped theme loads");
		let mut runtime = Runtime::new(app, theme, self.text);
		runtime.set_inline_blocking(self.inline);
		runtime.set_viewport(self.size, 1.0);
		Harness {
			runtime,
			backend: CpuBackend::golden(),
			size: self.size,
			pointer: Point::new(-1.0, -1.0),
			locale: self.locale,
			frames: 0,
			actions: None,
			render_frames: self.render_frames,
			idle_timeout: Duration::from_secs(10),
			fast: None,
			_locale: lock,
		}
	}
}

/// An app running without a window.
pub struct Harness<A: App> {
	runtime: Runtime<A>,
	backend: CpuBackend,
	size: Size,
	pointer: Point,
	locale: String,
	/// State changes made through the drive interface, for its frame counter.
	pub(crate) frames: u64,
	/// The actions the app registers for the drive interface, if any.
	pub(crate) actions: Option<Box<dyn lintel_drive::ActionRegistry>>,
	/// Render each idle paint with the fast CPU backend first (`HarnessBuilder::render_frames`).
	render_frames: bool,
	/// How long `run_until_idle` waits.
	idle_timeout: Duration,
	/// The fast backend, made on first use.
	fast: Option<CpuBackend>,
	_locale: LocaleGuard,
}

fn apply_locale(tag: &str) {
	lintel_i18n::set_locale(tag).unwrap_or_else(|error| panic!("locale {tag:?}: {error:?}"));
}

impl Harness<NoApp> {
	/// Settings for a harness: theme, size and locale.
	pub fn builder() -> HarnessBuilder {
		HarnessBuilder::default()
	}
}

/// A placeholder so [`Harness::builder`] can be called without naming an app type.
pub enum NoApp {}

impl App for NoApp {
	type Msg = std::convert::Infallible;

	fn update(&mut self, message: Self::Msg) -> lintel_core::task::Task<Self::Msg> {
		match message {}
	}

	fn view(&self) -> lintel_core::element::Element<Self::Msg> {
		match *self {}
	}

	fn title(&self) -> lintel_i18n::UiText {
		match *self {}
	}
}

impl<A: App> Harness<A> {
	/// A harness for `app` with the default theme, size and locale.
	pub fn new(app: A) -> Harness<A> {
		HarnessBuilder::default().build(app)
	}

	/// The runtime, for queries the harness does not wrap.
	pub fn runtime(&mut self) -> &mut Runtime<A> {
		&mut self.runtime
	}

	/// Registers the actions the app lets a driver call, so `actions` and `call` work in this
	/// harness as they do in the running app.
	pub fn with_actions(mut self, actions: impl lintel_drive::ActionRegistry + 'static) -> Self {
		self.actions = Some(Box::new(actions));
		self
	}

	/// The app, to check what its updates did.
	pub fn app(&self) -> &A {
		self.runtime.app()
	}

	/// Changes the app's model directly, for state no message reaches. **Tests only, and a last
	/// resort:** `f` runs outside `update`, so no task starts, nothing is announced and no message
	/// is seen, which no running app can do; prefer [`dispatch`](Harness::dispatch). The view is
	/// rebuilt after it.
	pub fn with_app<R>(&mut self, f: impl FnOnce(&mut A) -> R) -> R {
		let out = f(self.runtime.app_mut_for_tests());
		self.runtime.rebuild();
		out
	}

	/// The window's logical size.
	pub fn size(&self) -> Size {
		self.size
	}

	/// Resizes the window.
	pub fn resize(&mut self, width: f64, height: f64) -> &mut Self {
		self.size = Size::new(width, height);
		self.runtime.set_viewport(self.size, 1.0);
		self
	}

	/// Switches the theme.
	pub fn set_theme(&mut self, theme: ThemeId) -> &mut Self {
		self.runtime
			.set_theme(Theme::load(theme).expect("a shipped theme loads"));
		self
	}

	// --- Input ----------------------------------------------------------------------------

	/// Sends any event.
	pub fn event(&mut self, event: Event) -> Outcome {
		apply_locale(&self.locale);
		self.runtime.handle_event(event)
	}

	/// Sends a message to the app, as if a widget had.
	pub fn dispatch(&mut self, message: A::Msg) -> &mut Self {
		apply_locale(&self.locale);
		self.runtime.dispatch(message);
		self
	}

	/// Queues `message` without running it, as a message that came from a thread waits for the
	/// next pump. Nothing runs and no task starts until [`deliver_queued`](Harness::deliver_queued)
	/// (or any call that pumps: [`step`](Harness::step), [`run_until_idle`](Harness::run_until_idle),
	/// [`advance`](Harness::advance), an input event), which runs everything queued as one batch.
	/// [`dispatch`](Harness::dispatch) runs its message and starts its tasks at once, so it cannot
	/// show what a burst does to `.keyed` tasks and stale results; this can.
	pub fn queue(&mut self, message: A::Msg) -> &mut Self {
		self.runtime.queue_message(message);
		self
	}

	/// Queues every message of `burst` and delivers them as one batch (see
	/// [`queue`](Harness::queue)): the same as the runtime taking them in one pump.
	pub fn dispatch_burst(&mut self, burst: impl IntoIterator<Item = A::Msg>) -> &mut Self {
		for message in burst {
			self.runtime.queue_message(message);
		}
		self.deliver_queued()
	}

	/// Runs the messages queued with [`queue`](Harness::queue) as one batch, then stops: tasks the
	/// batch started have not been polled yet. Follow with
	/// [`run_until_idle`](Harness::run_until_idle) to see their results.
	pub fn deliver_queued(&mut self) -> &mut Self {
		self.step()
	}

	/// Takes the announcements queued since the last read, oldest first, and leaves the tree
	/// holding the newest of each politeness. A tree read ([`accessibility`](Harness::accessibility),
	/// [`a11y_text`](Harness::a11y_text), [`assert_a11y`](Harness::assert_a11y)) already shows the
	/// newest, so a golden does; this is for a test that asserts the whole sequence. A real shell
	/// gives the tree one announcement per update and is not changed.
	pub fn drain_announcements(&mut self) -> Vec<Announced> {
		self.runtime
			.drain_announcements()
			.into_iter()
			.map(|(text, politeness)| Announced { text, politeness })
			.collect()
	}

	/// The newest announcement of `politeness` queued since the last read, which is also what the
	/// tree shows after it. Reading it takes the whole queue (see
	/// [`drain_announcements`](Harness::drain_announcements)).
	pub fn newest_announcement(&mut self, politeness: Politeness) -> Option<String> {
		self.drain_announcements()
			.into_iter()
			.rev()
			.find(|announced| announced.politeness == politeness)
			.map(|announced| announced.text)
	}

	/// Runs the messages posted through proxies.
	pub fn pump(&mut self) -> &mut Self {
		self.runtime.pump();
		self
	}

	/// The tree as a reader would have it once every owed announcement has been given: the live
	/// regions hold the last announcement of each kind, as they always did here. A test of the
	/// announcement queue itself reads `runtime().accessibility()` one update at a time.
	fn read_tree(&mut self) -> accesskit::TreeUpdate {
		self.runtime.collapse_announcements();
		self.runtime.accessibility()
	}

	/// One pump: what the shell does on a wake. Polls the futures that were woken, takes what
	/// threads posted and runs `update` for it.
	pub fn step(&mut self) -> &mut Self {
		apply_locale(&self.locale);
		self.runtime.pump();
		self
	}

	/// Delivers queued messages, polls ready futures and waits (on a condition variable, never a
	/// sleep) for tracked blocking jobs, until nothing tracked is left. Take a golden or read the
	/// model after it. In [inline mode](Harness::inline_blocking) the queued jobs run on this thread.
	///
	/// # Panics
	///
	/// After the idle timeout (10 s of wall time unless [`idle_timeout`](Harness::idle_timeout)
	/// says otherwise), listing the tasks still running by label.
	pub fn run_until_idle(&mut self) -> &mut Self {
		apply_locale(&self.locale);
		let deadline = Instant::now() + self.idle_timeout;
		loop {
			let seen = self.runtime.activity();
			self.runtime.pump();
			if self.runtime.run_inline_job() {
				continue;
			}
			if !self.runtime.has_work() {
				return self;
			}
			let now = Instant::now();
			assert!(
				now < deadline,
				"the app is not idle after {:?}; still running: {:?}",
				self.idle_timeout,
				self.runtime.running_tasks()
			);
			self.runtime.wait_for_activity(seen, deadline - now);
		}
	}

	/// How long [`run_until_idle`](Harness::run_until_idle) waits before it panics. 10 s by default.
	pub fn idle_timeout(mut self, timeout: Duration) -> Self {
		self.idle_timeout = timeout;
		self
	}

	/// Pool jobs wait in a queue and run on the test thread, in queue order (lower priority number
	/// first, then first in first out), inside [`run_until_idle`](Harness::run_until_idle). For
	/// tests of exact message order. A job that waits for something only the UI thread can send
	/// deadlocks here, so the app's integration tests use real threads.
	pub fn inline_blocking(mut self) -> Self {
		self.runtime.set_inline_blocking(true);
		self
	}

	/// The commands the app asked the shell for since the last call.
	pub fn take_commands(&mut self) -> Vec<Command> {
		self.runtime.take_commands()
	}

	/// Moves the pointer.
	pub fn hover(&mut self, x: f64, y: f64) -> &mut Self {
		self.pointer = Point::new(x, y);
		self.event(Event::PointerMoved { pos: self.pointer });
		self
	}

	/// Moves the pointer out of the window.
	pub fn leave(&mut self) -> &mut Self {
		self.pointer = Point::new(-1.0, -1.0);
		self.event(Event::PointerLeft);
		self
	}

	/// Presses and releases the primary button at (`x`, `y`).
	pub fn click(&mut self, x: f64, y: f64) -> &mut Self {
		self.press_pointer(x, y);
		self.release_pointer(x, y);
		self
	}

	/// Presses and releases the primary button at (`x`, `y`) with `modifiers` held, as a Shift-click
	/// or a Ctrl-click.
	pub fn click_with(&mut self, x: f64, y: f64, modifiers: Modifiers) -> &mut Self {
		self.event(Event::ModifiersChanged(modifiers));
		self.click(x, y);
		self.event(Event::ModifiersChanged(Modifiers::NONE));
		self
	}

	/// Clicks twice at (`x`, `y`) with no time between, so the second press has a click count of 2.
	pub fn double_click(&mut self, x: f64, y: f64) -> &mut Self {
		self.click(x, y);
		self.click(x, y)
	}

	/// Presses `button` at (`x`, `y`) and releases it there.
	pub fn press_button(&mut self, x: f64, y: f64, button: PointerButton) -> &mut Self {
		let pos = Point::new(x, y);
		self.hover(x, y);
		self.event(Event::PointerPressed { pos, button });
		self.event(Event::PointerReleased { pos, button });
		self
	}

	/// Drags the primary button from `from` to `to` in `steps` equal moves (at least one), and
	/// releases it at `to`.
	pub fn drag(&mut self, from: Point, to: Point, steps: u32) -> &mut Self {
		let steps = steps.max(1);
		self.press_pointer(from.x, from.y);
		for step in 1..=steps {
			let t = f64::from(step) / f64::from(steps);
			self.hover(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
		}
		self.release_pointer(to.x, to.y);
		self
	}

	/// The cursor shape the window would show now.
	pub fn cursor(&self) -> CursorShape {
		self.runtime.cursor()
	}

	/// Presses the primary button at (`x`, `y`) and keeps it down.
	pub fn press_pointer(&mut self, x: f64, y: f64) -> &mut Self {
		let pos = Point::new(x, y);
		self.hover(x, y);
		self.event(Event::PointerPressed {
			pos,
			button: PointerButton::Primary,
		});
		self
	}

	/// Releases the primary button at (`x`, `y`).
	pub fn release_pointer(&mut self, x: f64, y: f64) -> &mut Self {
		let pos = Point::new(x, y);
		self.event(Event::PointerReleased {
			pos,
			button: PointerButton::Primary,
		});
		self
	}

	/// Scrolls the wheel at (`x`, `y`); positive `dy` reveals what is below.
	pub fn wheel(&mut self, x: f64, y: f64, dx: f64, dy: f64) -> &mut Self {
		self.event(Event::Wheel {
			pos: Point::new(x, y),
			delta: Vec2::new(dx, dy),
		});
		self
	}

	/// Presses and releases a key.
	pub fn press(&mut self, key: Key) -> &mut Self {
		self.press_with(key, Modifiers::NONE)
	}

	/// Presses and releases a key with modifiers held.
	pub fn press_with(&mut self, key: Key, modifiers: Modifiers) -> &mut Self {
		let down = KeyEvent::press(key).with(modifiers);
		let up = KeyEvent {
			pressed: false,
			..down.clone()
		};
		self.event(Event::Key(down));
		self.event(Event::Key(up));
		if modifiers != Modifiers::NONE {
			self.event(Event::ModifiersChanged(Modifiers::NONE));
		}
		self
	}

	/// Types `text`, one character at a time, as key presses that carry text.
	pub fn type_text(&mut self, text: &str) -> &mut Self {
		for character in text.chars() {
			let character = character.to_string();
			let down = KeyEvent::typed(&character);
			let up = KeyEvent {
				pressed: false,
				text: None,
				..down.clone()
			};
			self.event(Event::Key(down));
			self.event(Event::Key(up));
		}
		self
	}

	/// Commits text from an input method.
	pub fn commit(&mut self, text: &str) -> &mut Self {
		self.event(Event::Ime(ImeEvent::Commit(text.to_string())));
		self
	}

	/// Presses Tab.
	pub fn tab(&mut self) -> &mut Self {
		self.press(Key::Tab)
	}

	/// Presses Shift+Tab.
	pub fn shift_tab(&mut self) -> &mut Self {
		self.press_with(Key::Tab, Modifiers::SHIFT)
	}

	/// Tells the app whether its window has the keyboard focus.
	pub fn window_focus(&mut self, focused: bool) -> &mut Self {
		self.event(Event::WindowFocused(focused));
		self
	}

	/// Tells the app its window was maximised or restored.
	pub fn window_maximised(&mut self, maximised: bool) -> &mut Self {
		self.event(Event::WindowMaximised(maximised));
		self
	}

	/// Passes the clock `ms` milliseconds on from where it was, as the shell does before it draws,
	/// and returns what changed. Time is virtual here: it moves only through this method, and
	/// `sleep`, `interval` and `Task::after` read it, so a 150 ms timer is `advance(149)` (nothing
	/// yet) and `advance(1)` (it fires). Tasks started since the last pump are polled first, so a
	/// timer counts from the moment it was asked for; the timers that fall due are then polled and
	/// their messages run, as by [`run_until_idle`](Harness::run_until_idle).
	pub fn advance(&mut self, ms: u64) -> Outcome {
		self.advance_clock(ms);
		self.run_until_idle();
		self.runtime.outcome()
	}

	/// Moves the clock `ms` on and polls what that woke once, without waiting for work on other
	/// threads: what the drive interface's idle wait does between its own waits.
	pub(crate) fn advance_clock(&mut self, ms: u64) {
		self.step();
		let now = self.runtime.frame_time() + std::time::Duration::from_millis(ms);
		self.runtime.advance(now);
		self.step();
	}

	/// When the earliest timer is due, on the harness's clock (`None` with no timer waiting).
	pub fn next_deadline(&self) -> Option<std::time::Duration> {
		self.runtime.next_deadline()
	}

	// --- Finding widgets by the name a screen reader reads --------------------------------

	/// The names the accessibility tree gives its nodes, in tree order, for a failure message.
	pub fn names(&mut self) -> Vec<String> {
		apply_locale(&self.locale);
		self.runtime
			.accessibility()
			.nodes
			.iter()
			.filter_map(|(_, node)| node.label().map(str::to_string))
			.collect()
	}

	/// The box of the node named `name`, in logical pixels.
	///
	/// # Panics
	///
	/// If no node has that name, listing the names there are.
	pub fn rect_named(&mut self, name: &str) -> Rect {
		apply_locale(&self.locale);
		let update = self.read_tree();
		for (_, node) in &update.nodes {
			if node.label() == Some(name)
				&& let Some(bounds) = node.bounds()
			{
				return Rect::new(bounds.x0, bounds.y0, bounds.x1, bounds.y1);
			}
		}
		panic!(
			"no node is named {name:?}; the names are {:?}",
			self.names()
		);
	}

	/// Clicks the middle of the node named `name`.
	pub fn click_named(&mut self, name: &str) -> &mut Self {
		let rect = self.rect_named(name);
		self.click((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0)
	}

	/// Moves the pointer to the middle of the node named `name`.
	pub fn hover_named(&mut self, name: &str) -> &mut Self {
		let rect = self.rect_named(name);
		self.hover((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0)
	}

	// --- Output ---------------------------------------------------------------------------

	/// The display list for the current state, as text (see `DisplayList::describe`).
	pub fn describe(&mut self) -> String {
		apply_locale(&self.locale);
		self.runtime.frame().describe()
	}

	/// The display list for the current state.
	pub fn display_list(&mut self) -> DisplayList {
		apply_locale(&self.locale);
		self.runtime.frame().clone()
	}

	/// The accessibility tree for the current state, with bounds in physical pixels at scale 1.
	pub fn accessibility(&mut self) -> accesskit::TreeUpdate {
		apply_locale(&self.locale);
		self.read_tree()
	}

	/// What the window draws at `scale`: its logical size, the theme's ground colour (RGBA) and the
	/// display list without the ground. The window goes back to scale 1 afterwards.
	pub fn drawing(&mut self, scale: f64) -> (Size, [u8; 4], DisplayList) {
		apply_locale(&self.locale);
		self.runtime.set_viewport(self.size, scale);
		let ground = self.runtime.theme().ground();
		let list = self.runtime.frame().clone();
		self.runtime.set_viewport(self.size, 1.0);
		(self.size, [ground.r, ground.g, ground.b, ground.a], list)
	}

	/// Paints the window as an idle frame and records it in the drive interface's frame log with
	/// the app's frame stamp, as the windowed shell records a presented frame. With
	/// `HarnessBuilder::render_frames(true)` the frame is first rendered on the CPU backend in its
	/// fast mode, and the time that took is the record's `present_us`.
	pub(crate) fn paint_idle_frame(&mut self) {
		let started = std::time::Instant::now();
		let list = self.display_list();
		let paint_us = micros(started);
		let mut present_us = 0;
		if self.render_frames {
			let presented = std::time::Instant::now();
			let (width, height) = (self.size.width, self.size.height);
			let ground = self.runtime.theme().ground();
			let mut full = DisplayList::new();
			full.fill(
				Rect::new(0.0, 0.0, width, height),
				Brush::Solid(Colour::from_rgba8(ground.r, ground.g, ground.b, ground.a)),
			);
			for item in list.items() {
				full.push(item.clone());
			}
			let backend = self.fast.get_or_insert_with(CpuBackend::fast);
			backend
				.render(&full, Target::from_logical(width, height, 1.0))
				.expect("the CPU backend draws the frame");
			present_us = micros(presented);
		}
		lintel_drive::log::record_frame(
			lintel_drive::protocol::MAIN_WINDOW,
			lintel_drive::log::FrameRecord {
				total_us: micros(started),
				paint_us,
				present_us,
				stamp: self.runtime.app().frame_stamp(),
				t_us: lintel_drive::log::now_us(),
				..Default::default()
			},
		);
	}

	/// Sets the locale tag for later calls, such as `ar` for a right-to-left run.
	pub fn set_locale(&mut self, tag: &str) -> &mut Self {
		self.locale = tag.to_string();
		apply_locale(&self.locale);
		self
	}

	/// The accessibility tree as text, the same format the goldens use.
	pub fn a11y_text(&mut self) -> String {
		apply_locale(&self.locale);
		a11y::dump(&self.read_tree())
	}

	/// Draws the window at `scale` and returns the pixels, over the theme's app ground.
	pub fn frame(&mut self, scale: f64) -> Frame {
		self.frame_and_list(scale).0
	}

	/// The window's display list at `scale`, over the theme's app ground, and its CPU frame.
	fn frame_and_list(&mut self, scale: f64) -> (Frame, DisplayList) {
		apply_locale(&self.locale);
		self.runtime.set_viewport(self.size, scale);
		// The window's ground is the shell's to paint, as it is here.
		let ground = self.runtime.theme().ground();
		let mut list = DisplayList::new();
		list.fill(
			Rect::new(0.0, 0.0, self.size.width, self.size.height),
			Brush::Solid(Colour::from_rgba8(ground.r, ground.g, ground.b, ground.a)),
		);
		for item in self.runtime.frame().items() {
			list.push(item.clone());
		}
		let target = Target::from_logical(self.size.width, self.size.height, scale);
		self.backend
			.render(&list, target)
			.expect("the CPU backend draws the frame");
		let frame = self.backend.read_frame().expect("a frame was drawn");
		self.runtime.set_viewport(self.size, 1.0);
		(frame, list)
	}

	/// Checks the window drawn at `scale` against `tests/golden/<name>.<scale>x.png`. With
	/// `LINTEL_GPU_PARITY=1` it also checks the GPU backend's frame against that golden, within the
	/// parity tolerance.
	pub fn assert_png(&mut self, name: &str, scale: f32) -> &mut Self {
		let (frame, list) = self.frame_and_list(f64::from(scale));
		golden::assert_frame(name, scale, &frame);
		parity::assert_gpu_parity_if_enabled(name, &list, self.size.width, self.size.height, scale);
		self
	}

	/// Checks the accessibility tree against `tests/golden/<name>.a11y.txt`, and that nothing a
	/// keyboard can reach is unnamed.
	pub fn assert_a11y(&mut self, name: &str) -> &mut Self {
		apply_locale(&self.locale);
		let update = self.read_tree();
		let unnamed = a11y::unnamed_focusable(&update);
		assert!(
			unnamed.is_empty(),
			"focusable nodes with no name: {unnamed:?}"
		);
		golden::assert_text(name, &a11y::dump(&update));
		self
	}
}

/// Draws a display list into a frame of the golden mode, at `scale`, for a window of `width` by
/// `height` logical pixels. For goldens of the renderer itself, which need no app.
pub fn render_list(list: &DisplayList, width: f64, height: f64, scale: f64) -> Frame {
	let mut backend = CpuBackend::golden();
	backend
		.render(list, Target::from_logical(width, height, scale))
		.expect("the CPU backend draws the list");
	backend.read_frame().expect("a frame was drawn")
}

/// Checks a display list drawn at `scale` against `tests/golden/<name>.<scale>x.png`.
///
/// With `LINTEL_GPU_PARITY=1` it also checks the GPU backend's frame against that golden.
pub fn assert_list_png(name: &str, list: &DisplayList, width: f64, height: f64, scale: f32) {
	golden::assert_frame(
		name,
		scale,
		&render_list(list, width, height, f64::from(scale)),
	);
	parity::assert_gpu_parity_if_enabled(name, list, width, height, scale);
}

/// Microseconds since `started`.
fn micros(started: std::time::Instant) -> u64 {
	u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX)
}
