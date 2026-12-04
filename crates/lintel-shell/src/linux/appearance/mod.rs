// Linux system appearance: portal, gsettings, kwinrc and xfconf.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Linux system appearance: colour scheme, accent, contrast, reduced motion, text scale and the
//! desktop's button layout and title bar actions, with change notification (UIK-176).
//!
//! The sources are tried in an order, and the first that answers for a setting wins:
//!
//! 1. The XDG desktop portal's `Settings.ReadAll`: `org.freedesktop.appearance` (`color-scheme`,
//!    `accent-color`, `contrast`, `reduced-motion`) and the GNOME namespaces it passes through
//!    (`org.gnome.desktop.interface` for the text scale and animations, `org.gnome.desktop.wm.preferences`
//!    for the button layout and title bar actions, `org.gnome.desktop.a11y.interface`).
//! 2. gsettings, on every desktop but KDE, for what the portal did not carry (Cinnamon's and MATE's
//!    own schemas hold their button layouts).
//! 3. KDE's own files: `kwinrc` (button layout and title bar actions), `kdeglobals` (scheme, accent,
//!    animations) and `kcmfonts` (font DPI as a text scale). Xfce's layout comes from `xfconf-query`.
//! 4. Defaults: no scheme, no accent, motion on, scale 1, and no layout, so the title bar keeps its
//!    own.
//!
//! The tools are the desktop's own command-line ones (`gdbus`, `gsettings`, `xfconf-query`), so
//! the shell links no D-Bus library; a machine without one simply falls through to the next source.
//! Reading is split from running: [`Env`] is what the readers ask, [`SystemEnv`] answers from the
//! machine, and the tests answer from fixtures. Changes arrive from `dbus-monitor` on the portal's
//! `SettingChanged` signal (or `gdbus monitor` without it), `gsettings monitor`, `xfconf-query -m`
//! and a poll of KDE's files, and [`watch`] re-reads when one fires and reports only a real change.

pub mod layout;
pub mod parse;

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use lintel_core::appearance::{
	Appearance as CoreAppearance, ButtonLayoutSetting, TitlebarActionSetting,
};
use lintel_tokens::Scheme;

use self::parse::{Namespaces, Variant};
use crate::platform::Appearance;

/// The portal's appearance namespace.
const APPEARANCE: &str = "org.freedesktop.appearance";
/// GNOME's interface namespace, which the portal passes through.
const INTERFACE: &str = "org.gnome.desktop.interface";
/// GNOME's window manager namespace: the button layout and title bar actions.
const WM: &str = "org.gnome.desktop.wm.preferences";
/// GNOME's accessibility namespace.
const A11Y: &str = "org.gnome.desktop.a11y.interface";

/// How long after the last signal a re-read waits, so a burst of changes is one read.
const SETTLE: Duration = Duration::from_millis(120);
/// How often KDE's files are looked at for a change.
const POLL: Duration = Duration::from_millis(750);

/// What the readers ask of the machine.
pub trait Env: Send + Sync + 'static {
	/// An environment variable.
	fn var(&self, name: &str) -> Option<String>;
	/// Runs a tool and returns its trimmed standard output, or why it failed.
	fn run(&self, program: &str, args: &[&str]) -> Result<String, String>;
	/// The text of a file in the user's config folder (`kwinrc`), if it can be read.
	fn config_file(&self, name: &str) -> Option<String>;
}

/// The real machine: the process environment, the tools on the path and the user's config folder.
#[derive(Clone, Debug, Default)]
pub struct SystemEnv {
	/// Looks for the tools here before the path. For tests that stand a fake tool in.
	pub bin_dir: Option<PathBuf>,
	/// The config folder, instead of `XDG_CONFIG_HOME` or `~/.config`.
	pub config_home: Option<PathBuf>,
	/// Variables that stand in for the process's own, such as `XDG_CURRENT_DESKTOP`.
	pub vars: Vec<(String, String)>,
}

impl SystemEnv {
	fn tool(&self, program: &str) -> PathBuf {
		match &self.bin_dir {
			Some(dir) => dir.join(program),
			None => PathBuf::from(program),
		}
	}

	fn config_dir(&self) -> Option<PathBuf> {
		if let Some(dir) = &self.config_home {
			return Some(dir.clone());
		}
		let absolute = |value: String| {
			let path = PathBuf::from(value);
			path.is_absolute().then_some(path)
		};
		std::env::var("XDG_CONFIG_HOME")
			.ok()
			.and_then(absolute)
			.or_else(|| {
				std::env::var("HOME")
					.ok()
					.and_then(absolute)
					.map(|home| home.join(".config"))
			})
	}
}

impl Env for SystemEnv {
	fn var(&self, name: &str) -> Option<String> {
		if let Some((_, value)) = self.vars.iter().find(|(key, _)| key == name) {
			return Some(value.clone()).filter(|value| !value.is_empty());
		}
		std::env::var(name).ok().filter(|value| !value.is_empty())
	}

	fn run(&self, program: &str, args: &[&str]) -> Result<String, String> {
		let output = Command::new(self.tool(program))
			.args(args)
			.stdin(Stdio::null())
			.output()
			.map_err(|error| format!("{program}: {error}"))?;
		if output.status.success() {
			Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
		} else {
			let stderr = String::from_utf8_lossy(&output.stderr);
			Err(format!("{program} failed: {}", stderr.trim()))
		}
	}

	fn config_file(&self, name: &str) -> Option<String> {
		std::fs::read_to_string(self.config_dir()?.join(name)).ok()
	}
}

/// The desktop environment, from `XDG_CURRENT_DESKTOP`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
	/// GNOME and its relatives (Budgie, Pantheon, Unity), which share its settings.
	Gnome,
	/// KDE Plasma.
	Kde,
	/// Xfce.
	Xfce,
	/// Cinnamon.
	Cinnamon,
	/// MATE.
	Mate,
	/// Anything else.
	Unknown,
}

impl Desktop {
	/// The first token of the colon-separated `XDG_CURRENT_DESKTOP` that names a desktop we know.
	pub fn from_name(xdg_current_desktop: &str) -> Desktop {
		for token in xdg_current_desktop.split(':') {
			let token = token.trim().to_ascii_uppercase();
			return match token.as_str() {
				"KDE" => Desktop::Kde,
				"X-CINNAMON" | "CINNAMON" => Desktop::Cinnamon,
				"MATE" => Desktop::Mate,
				"XFCE" => Desktop::Xfce,
				"BUDGIE" | "PANTHEON" | "UNITY" | "UNITY7" => Desktop::Gnome,
				token if token.starts_with("GNOME") => Desktop::Gnome,
				_ => continue,
			};
		}
		Desktop::Unknown
	}

	/// The gsettings schema that holds the window manager's button layout and actions, if the
	/// desktop keeps them in one.
	fn wm_schema(self) -> Option<&'static str> {
		match self {
			Desktop::Gnome | Desktop::Unknown => Some("org.gnome.desktop.wm.preferences"),
			Desktop::Cinnamon => Some("org.cinnamon.desktop.wm.preferences"),
			Desktop::Mate => Some("org.mate.Marco.general"),
			Desktop::Kde | Desktop::Xfce => None,
		}
	}

	/// The schemas that hold the interface settings (scheme, accent, animations, text scale).
	fn interface_schemas(self) -> &'static [&'static str] {
		match self {
			Desktop::Cinnamon => &["org.cinnamon.desktop.interface", INTERFACE],
			Desktop::Mate | Desktop::Gnome | Desktop::Unknown => &[INTERFACE],
			Desktop::Kde | Desktop::Xfce => &[],
		}
	}
}

/// The arguments of the `gdbus call` that asks the portal for every namespace read here.
const PORTAL_READ: [&str; 11] = [
	"call",
	"--session",
	"--timeout",
	"2",
	"--dest",
	"org.freedesktop.portal.Desktop",
	"--object-path",
	"/org/freedesktop/portal/desktop",
	"--method",
	"org.freedesktop.portal.Settings.ReadAll",
	"['org.freedesktop.appearance', 'org.gnome.desktop.interface', 'org.gnome.desktop.wm.preferences', 'org.gnome.desktop.a11y.interface']",
];

/// Everything one read needs: the machine, the desktop, and the answers already fetched.
struct Reader<'a> {
	env: &'a dyn Env,
	desktop: Desktop,
	portal: Namespaces,
	gsettings: RefCell<HashMap<(String, String), Option<String>>>,
	files: RefCell<HashMap<&'static str, Option<String>>>,
}

impl<'a> Reader<'a> {
	fn new(env: &'a dyn Env) -> Reader<'a> {
		let desktop = env
			.var("XDG_CURRENT_DESKTOP")
			.map_or(Desktop::Unknown, |name| Desktop::from_name(&name));
		let portal = env
			.run("gdbus", &PORTAL_READ)
			.ok()
			.and_then(|text| parse::portal_reply(&text))
			.unwrap_or_default();
		Reader {
			env,
			desktop,
			portal,
			gsettings: RefCell::new(HashMap::new()),
			files: RefCell::new(HashMap::new()),
		}
	}

	fn portal_value(&self, namespace: &str, key: &str) -> Option<&Variant> {
		self.portal.get(namespace)?.get(key)
	}

	/// A gsettings value, asked once. Skipped on KDE, whose settings do not live there.
	fn gsettings(&self, schema: &str, key: &str) -> Option<String> {
		if self.desktop == Desktop::Kde {
			return None;
		}
		let id = (schema.to_string(), key.to_string());
		if let Some(known) = self.gsettings.borrow().get(&id) {
			return known.clone();
		}
		let value = self.env.run("gsettings", &["get", schema, key]).ok();
		self.gsettings.borrow_mut().insert(id, value.clone());
		value
	}

	/// A KDE config file's text, read once. Only KDE reads them.
	fn kde_file(&self, name: &'static str) -> Option<String> {
		if self.desktop != Desktop::Kde {
			return None;
		}
		self.files
			.borrow_mut()
			.entry(name)
			.or_insert_with(|| self.env.config_file(name))
			.clone()
	}

	/// The interface setting `key` from the first gsettings schema of this desktop that has it.
	fn interface_gsettings(&self, key: &str) -> Option<String> {
		self.desktop
			.interface_schemas()
			.iter()
			.find_map(|schema| self.gsettings(schema, key))
	}

	fn scheme(&self) -> Option<Scheme> {
		if let Some(value) = self
			.portal_value(APPEARANCE, "color-scheme")
			.and_then(Variant::as_u32)
		{
			return parse::portal_scheme(value);
		}
		if let Some(name) = self
			.portal_value(INTERFACE, "color-scheme")
			.and_then(Variant::as_str)
		{
			return parse::named_scheme(name);
		}
		if let Some(text) = self.interface_gsettings("color-scheme") {
			return parse::named_scheme(&text);
		}
		parse::kde_globals(&self.kde_file("kdeglobals")?).scheme
	}

	fn accent(&self) -> Option<[u8; 3]> {
		if let Some(triple) = self
			.portal_value(APPEARANCE, "accent-color")
			.and_then(Variant::as_triple)
		{
			return parse::portal_accent(triple);
		}
		if let Some(name) = self
			.portal_value(INTERFACE, "accent-color")
			.and_then(Variant::as_str)
		{
			return parse::gnome_accent(name);
		}
		if let Some(text) = self.interface_gsettings("accent-color") {
			return parse::gnome_accent(&text);
		}
		parse::kde_globals(&self.kde_file("kdeglobals")?).accent
	}

	fn high_contrast(&self) -> bool {
		if let Some(value) = self
			.portal_value(APPEARANCE, "contrast")
			.and_then(Variant::as_u32)
		{
			return value == 1;
		}
		if let Some(high) = self
			.portal_value(A11Y, "high-contrast")
			.and_then(Variant::as_bool)
		{
			return high;
		}
		self.gsettings(A11Y, "high-contrast")
			.and_then(|text| parse::gsettings_bool(&text))
			.unwrap_or(false)
	}

	fn reduced_motion(&self) -> bool {
		if let Some(value) = self
			.portal_value(APPEARANCE, "reduced-motion")
			.and_then(Variant::as_u32)
		{
			return value == 1;
		}
		if let Some(enabled) = self
			.portal_value(INTERFACE, "enable-animations")
			.and_then(Variant::as_bool)
		{
			return !enabled;
		}
		if let Some(enabled) = self
			.interface_gsettings("enable-animations")
			.and_then(|text| parse::gsettings_bool(&text))
		{
			return !enabled;
		}
		self.kde_file("kdeglobals")
			.and_then(|text| parse::kde_globals(&text).reduced_motion)
			.unwrap_or(false)
	}

	fn text_scale(&self) -> f32 {
		if let Some(scale) = self
			.portal_value(INTERFACE, "text-scaling-factor")
			.and_then(Variant::as_f64)
			.and_then(parse::text_scale)
		{
			return scale;
		}
		if let Some(scale) = self
			.interface_gsettings("text-scaling-factor")
			.and_then(|text| parse::gsettings_f64(&text))
			.and_then(parse::text_scale)
		{
			return scale;
		}
		self.kde_file("kcmfonts")
			.and_then(|text| parse::kde_text_scale(&text))
			.unwrap_or(1.0)
	}

	/// The button layout and actions, from the portal, then the desktop's own store.
	fn window_buttons(&self) -> Option<(ButtonLayoutSetting, TitlebarActionSetting)> {
		if let Some(text) = self
			.portal_value(WM, "button-layout")
			.and_then(Variant::as_str)
		{
			let action = |key| self.portal_value(WM, key).and_then(Variant::as_str);
			return Some((
				layout::gnome_layout(text),
				layout::gnome_actions(
					action("action-double-click-titlebar"),
					action("action-middle-click-titlebar"),
					action("action-right-click-titlebar"),
				),
			));
		}
		match self.desktop {
			Desktop::Kde => {
				let kwinrc = self.kde_file("kwinrc").unwrap_or_default();
				Some((layout::kde_layout(&kwinrc), layout::kde_actions(&kwinrc)))
			}
			Desktop::Xfce => {
				let xfwm = |property: &str| {
					self.env
						.run("xfconf-query", &["-c", "xfwm4", "-p", property])
						.ok()
				};
				let layout_text = xfwm("/general/button_layout")?;
				Some((
					layout::xfce_layout(&layout_text),
					layout::xfce_actions(xfwm("/general/double_click_action").as_deref()),
				))
			}
			_ => {
				let schema = self.desktop.wm_schema()?;
				let text = self.gsettings(schema, "button-layout")?;
				let action = |key: &str| {
					self.gsettings(schema, key)
						.map(|text| parse::unquote(&text).to_string())
				};
				Some((
					layout::gnome_layout(parse::unquote(&text)),
					layout::gnome_actions(
						action("action-double-click-titlebar").as_deref(),
						action("action-middle-click-titlebar").as_deref(),
						action("action-right-click-titlebar").as_deref(),
					),
				))
			}
		}
	}
}

/// Reads the desktop's appearance through `env`. It never fails: what no source answers keeps its
/// default.
pub fn read_with(env: &dyn Env) -> CoreAppearance {
	let reader = Reader::new(env);
	let buttons = reader.window_buttons();
	CoreAppearance {
		scheme: reader.scheme(),
		accent: reader.accent(),
		reduced_motion: reader.reduced_motion(),
		text_scale: reader.text_scale(),
		high_contrast: reader.high_contrast(),
		button_layout: buttons.as_ref().map(|(layout, _)| layout.clone()),
		titlebar_actions: buttons.map(|(_, actions)| actions),
	}
}

/// Reads the appearance from this machine, for the shell's windows.
pub fn read_full() -> CoreAppearance {
	read_with(&SystemEnv::default())
}

/// Reads the appearance as the platform trait spells it.
pub fn read() -> Appearance {
	let full = read_full();
	Appearance {
		scheme: full.scheme,
		reduced_motion: full.reduced_motion,
		text_scale: full.text_scale,
		accent: full.accent,
	}
}

// --- Change notification ----------------------------------------------------------------------

enum Signal {
	Changed,
	Stop,
}

/// A tool that prints a line when something changes, killed when this is dropped.
pub struct ProcessMonitor {
	child: Child,
}

impl ProcessMonitor {
	/// Starts `program` and sends a change signal for each output line containing `needle` (an
	/// empty needle matches every line).
	fn spawn(
		env: &SystemEnv,
		program: &str,
		args: &[&str],
		needle: &'static str,
		changed: Sender<Signal>,
	) -> std::io::Result<ProcessMonitor> {
		let mut child = Command::new(env.tool(program))
			.args(args)
			.stdin(Stdio::null())
			.stdout(Stdio::piped())
			.stderr(Stdio::null())
			.spawn()?;
		if let Some(stdout) = child.stdout.take() {
			std::thread::spawn(move || {
				for line in BufReader::new(stdout).lines().map_while(Result::ok) {
					if line.contains(needle) && changed.send(Signal::Changed).is_err() {
						break;
					}
				}
			});
		}
		Ok(ProcessMonitor { child })
	}
}

impl Drop for ProcessMonitor {
	fn drop(&mut self) {
		let _ = self.child.kill();
		let _ = self.child.wait();
	}
}

/// What keeps appearance changes coming: monitors, a poller and the worker that re-reads. Dropping
/// it stops them all.
pub struct Watcher {
	signals: Sender<Signal>,
	_monitors: Vec<ProcessMonitor>,
	worker: Option<JoinHandle<()>>,
}

impl Drop for Watcher {
	fn drop(&mut self) {
		let _ = self.signals.send(Signal::Stop);
		if let Some(worker) = self.worker.take() {
			let _ = worker.join();
		}
	}
}

/// The function that is told of a changed appearance, from the watcher's own thread.
pub type Notify = Box<dyn Fn(CoreAppearance) + Send + 'static>;

/// Starts watching the desktop. `initial` is what the app was last told; `notify` is called on a
/// thread of the watcher's own with each later reading that differs from the one before it.
pub fn watch(env: SystemEnv, initial: CoreAppearance, notify: Notify) -> Watcher {
	let (signals, inbox) = mpsc::channel();
	let mut monitors = Vec::new();
	let desktop = env
		.var("XDG_CURRENT_DESKTOP")
		.map_or(Desktop::Unknown, |name| Desktop::from_name(&name));

	// The portal's signal: dbus-monitor does not need the portal to be running yet, gdbus does.
	let portal_filter =
		"type='signal',interface='org.freedesktop.portal.Settings',member='SettingChanged'";
	let portal = ProcessMonitor::spawn(
		&env,
		"dbus-monitor",
		&["--session", portal_filter],
		"member=SettingChanged",
		signals.clone(),
	)
	.or_else(|_| {
		ProcessMonitor::spawn(
			&env,
			"gdbus",
			&[
				"monitor",
				"--session",
				"--dest",
				"org.freedesktop.portal.Desktop",
			],
			"SettingChanged",
			signals.clone(),
		)
	});
	monitors.extend(portal.ok());
	// The schemas that hold the settings a portal may not carry. The monitors are cheap, and a
	// change the portal also reports is read once, since the worker settles and compares.
	let mut schemas: Vec<&str> = desktop.interface_schemas().to_vec();
	schemas.extend(desktop.wm_schema());
	if desktop != Desktop::Kde && desktop != Desktop::Xfce {
		schemas.push(A11Y);
	}
	for schema in schemas {
		monitors.extend(
			ProcessMonitor::spawn(&env, "gsettings", &["monitor", schema], "", signals.clone())
				.ok(),
		);
	}
	if desktop == Desktop::Xfce {
		monitors.extend(
			ProcessMonitor::spawn(
				&env,
				"xfconf-query",
				&["-c", "xfwm4", "-m"],
				"",
				signals.clone(),
			)
			.ok(),
		);
	}

	let worker_env: Arc<dyn Env> = Arc::new(env);
	let stop_poll = Arc::new(AtomicBool::new(false));
	if desktop == Desktop::Kde {
		// Not joined: it ends at its next look, and its signals go nowhere once the worker has.
		let poll_env = Arc::clone(&worker_env);
		let poll_signals = signals.clone();
		let stop = Arc::clone(&stop_poll);
		std::thread::spawn(move || poll_kde_files(&*poll_env, &poll_signals, &stop));
	}
	let _ = signals.send(Signal::Changed);
	let worker = std::thread::spawn(move || {
		work(&*worker_env, &inbox, initial, &notify);
		stop_poll.store(true, Ordering::Relaxed);
	});
	Watcher {
		signals,
		_monitors: monitors,
		worker: Some(worker),
	}
}

/// Re-reads when a signal arrives and tells `notify` when the answer changed.
fn work(env: &dyn Env, inbox: &Receiver<Signal>, mut last: CoreAppearance, notify: &Notify) {
	loop {
		match inbox.recv() {
			Ok(Signal::Changed) => {}
			Ok(Signal::Stop) | Err(_) => return,
		}
		// A change comes as a burst of signals: wait for it to settle, then read once.
		loop {
			match inbox.recv_timeout(SETTLE) {
				Ok(Signal::Changed) => continue,
				Ok(Signal::Stop) | Err(RecvTimeoutError::Disconnected) => return,
				Err(RecvTimeoutError::Timeout) => break,
			}
		}
		let now = read_with(env);
		if now != last {
			last = now.clone();
			notify(now);
		}
	}
}

/// Signals when one of KDE's files changes (KDE offers no signal for its config files that needs
/// no library, and the files are small).
fn poll_kde_files(env: &dyn Env, signals: &Sender<Signal>, stop: &AtomicBool) {
	let names = ["kwinrc", "kdeglobals", "kcmfonts"];
	let snapshot = || names.map(|name| env.config_file(name));
	let mut before = snapshot();
	loop {
		std::thread::sleep(POLL);
		if stop.load(Ordering::Relaxed) {
			return;
		}
		let after = snapshot();
		if after != before {
			before = after;
			if signals.send(Signal::Changed).is_err() {
				return;
			}
		}
	}
}

#[cfg(test)]
mod tests;
