// Launching, attaching to and stopping a driven app.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A [`Session`] is one driven app: either one this server launched (headless, or on a private
//! Xvfb display) and owns, or one the owner started and this server attached to through its
//! session file.
//!
//! **A launched app never reaches the owner's desktop.** The environment is built from scratch:
//! `DISPLAY`, `WAYLAND_DISPLAY`, `WAYLAND_SOCKET` and `DBUS_SESSION_BUS_ADDRESS` are dropped, the
//! session type is `x11`, and the runtime, config, data and state folders are private to the
//! session. Only `display: "xvfb"` brings a display back, and it is the one `xvfb-run` makes. The
//! drive variables are the server's: a caller's `env` cannot set them. The app is started in its own
//! process group and the group is killed on `stop` and when the server ends.

use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::client::{CallError, Client};
use crate::paths;

/// The most lines each output ring holds.
pub const RING_LINES: usize = 4000;

/// Environment a launched app never inherits.
const STRIPPED: &[&str] = &[
	"DISPLAY",
	"WAYLAND_DISPLAY",
	"WAYLAND_SOCKET",
	"DBUS_SESSION_BUS_ADDRESS",
	"XAUTHORITY",
	"XDG_RUNTIME_DIR",
	"XDG_SESSION_TYPE",
];

/// Variables the server sets itself; a caller's `env` cannot.
const RESERVED: &[&str] = &[
	"LINTEL_DRIVE",
	"LINTEL_HEADLESS",
	"LINTEL_HEADLESS_SCALE",
	"LINTEL_CLIPBOARD",
	"WINIT_X11_SCALE_FACTOR",
];

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// One stream of lines from the app, bounded.
#[derive(Default)]
pub struct Ring {
	lines: VecDeque<(u64, String)>,
	next: u64,
}

impl Ring {
	fn push(&mut self, line: String) {
		self.next += 1;
		if self.lines.len() >= RING_LINES {
			self.lines.pop_front();
		}
		self.lines.push_back((self.next, line));
	}

	/// The newest `limit` lines after number `since`, as `(number, line)`.
	pub fn read(&self, since: u64, contains: Option<&str>, limit: usize) -> Vec<(u64, String)> {
		let mut found: Vec<(u64, String)> = self
			.lines
			.iter()
			.filter(|(number, line)| {
				*number > since && contains.is_none_or(|part| line.contains(part))
			})
			.cloned()
			.collect();
		if found.len() > limit {
			found.drain(..found.len() - limit);
		}
		found
	}

	/// The number of the newest line.
	pub fn last(&self) -> u64 {
		self.next
	}
}

/// A ring shared with the reader thread.
pub type SharedRing = Arc<Mutex<Ring>>;

fn pump<R: Read + Send + 'static>(source: R, ring: SharedRing) {
	std::thread::spawn(move || {
		for line in BufReader::new(source).lines() {
			let Ok(line) = line else { break };
			if let Ok(mut ring) = ring.lock() {
				ring.push(line);
			}
		}
	});
}

/// What the caller asked for.
pub struct StartParams {
	/// The binary.
	pub command: String,
	/// Its arguments.
	pub args: Vec<String>,
	/// Extra environment.
	pub env: Vec<(String, String)>,
	/// The working folder.
	pub cwd: Option<String>,
	/// Run on a private Xvfb display with the real window shell, not headless.
	pub xvfb: bool,
	/// The window's size (headless) or the screen's (Xvfb).
	pub size: Option<(f64, f64)>,
	/// 1 or 2.
	pub scale: f64,
	/// How long to wait for the app to listen.
	pub ready: Duration,
}

/// An app this server started.
pub struct Owned {
	child: Child,
	#[cfg_attr(
		not(unix),
		allow(dead_code, reason = "only Unix has process groups to end")
	)]
	group: u32,
	folder: PathBuf,
	/// What the app wrote to standard output.
	pub stdout: SharedRing,
	/// What the app wrote to standard error.
	pub stderr: SharedRing,
	/// The display it runs on: `headless` or `xvfb`.
	pub display: &'static str,
	/// The command, for `status`.
	pub command: String,
}

/// A driven app and the connection to it.
pub struct Session {
	/// The connection.
	pub client: Client,
	/// The app, if this server launched it.
	pub owned: Option<Owned>,
	/// The endpoint, for `status`.
	pub endpoint: String,
}

/// A session file found on this machine.
pub struct Found {
	/// The app's pid.
	pub pid: u64,
	/// The endpoint.
	pub endpoint: String,
	/// The secret.
	pub token: String,
	/// What `list` shows (no token).
	pub info: Value,
}

fn stripped_env() -> BTreeMap<String, String> {
	std::env::vars()
		.filter(|(key, _)| !STRIPPED.contains(&key.as_str()) && !key.starts_with("LINTEL_"))
		.collect()
}

/// Starts an app and connects to it.
///
/// # Errors
///
/// A sentence for the agent: the command is outside the allowed roots, the app did not start, it
/// exited, or it did not listen in time (with the last lines of its standard error).
pub fn start(params: &StartParams) -> Result<Session, String> {
	let command = paths::resolve_existing(&params.command, &paths::launch_roots())?;
	let cwd = match &params.cwd {
		Some(cwd) => Some(paths::resolve_existing(cwd, &paths::launch_roots())?),
		None => None,
	};
	for (key, _) in &params.env {
		if key.starts_with("LINTEL_DRIVE")
			|| key.starts_with("LINTEL_HEADLESS")
			|| RESERVED.contains(&key.as_str())
			|| STRIPPED.contains(&key.as_str())
		{
			return Err(format!(
				"{key} is set by the server and cannot be overridden"
			));
		}
	}
	let folder = std::env::temp_dir().join(format!(
		"lintel-mcp-{}-{}",
		std::process::id(),
		COUNTER.fetch_add(1, Ordering::Relaxed)
	));
	let run = folder.join("run");
	for part in ["run", "config", "data", "state", "cache"] {
		std::fs::create_dir_all(folder.join(part)).map_err(|error| error.to_string())?;
	}
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		for dir in [&folder, &run] {
			std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
				.map_err(|error| error.to_string())?;
		}
	}
	let mut env = stripped_env();
	env.insert("XDG_RUNTIME_DIR".into(), run.display().to_string());
	env.insert(
		"XDG_CONFIG_HOME".into(),
		folder.join("config").display().to_string(),
	);
	env.insert(
		"XDG_DATA_HOME".into(),
		folder.join("data").display().to_string(),
	);
	env.insert(
		"XDG_STATE_HOME".into(),
		folder.join("state").display().to_string(),
	);
	env.insert(
		"XDG_CACHE_HOME".into(),
		folder.join("cache").display().to_string(),
	);
	env.insert("XDG_SESSION_TYPE".into(), "x11".into());
	env.insert("LINTEL_DRIVE".into(), "1".into());
	env.entry("LINTEL_RENDERER".into()).or_insert("auto".into());
	let display = if params.xvfb {
		env.insert("LINTEL_CLIPBOARD".into(), "x11".into());
		env.insert("WINIT_X11_SCALE_FACTOR".into(), format!("{}", params.scale));
		"xvfb"
	} else {
		env.insert("LINTEL_HEADLESS".into(), "1".into());
		env.insert("LINTEL_CLIPBOARD".into(), "memory".into());
		env.insert("LINTEL_HEADLESS_SCALE".into(), format!("{}", params.scale));
		"headless"
	};
	for (key, value) in &params.env {
		env.insert(key.clone(), value.clone());
	}
	let mut process = if params.xvfb {
		let (width, height) = params.size.unwrap_or((1600.0, 1000.0));
		let mut process = Command::new("xvfb-run");
		process.args([
			"--auto-servernum",
			"--server-args",
			&format!(
				"-screen 0 {}x{}x24 -nolisten tcp",
				width as u32, height as u32
			),
			"--",
		]);
		process.arg(&command);
		process
	} else {
		Command::new(&command)
	};
	process
		.args(&params.args)
		.env_clear()
		.envs(&env)
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	if let Some(cwd) = &cwd {
		process.current_dir(cwd);
	}
	#[cfg(unix)]
	{
		use std::os::unix::process::CommandExt;
		process.process_group(0);
	}
	let mut child = process
		.spawn()
		.map_err(|error| format!("could not start {}: {error}", command.display()))?;
	let stdout: SharedRing = Arc::default();
	let stderr: SharedRing = Arc::default();
	if let Some(out) = child.stdout.take() {
		pump(out, Arc::clone(&stdout));
	}
	if let Some(err) = child.stderr.take() {
		pump(err, Arc::clone(&stderr));
	}
	let group = child.id();
	let mut owned = Owned {
		child,
		group,
		folder,
		stdout,
		stderr,
		display,
		command: command.display().to_string(),
	};
	match connect_when_ready(&mut owned, &run, params.ready) {
		Ok((client, endpoint)) => Ok(Session {
			client,
			owned: Some(owned),
			endpoint,
		}),
		Err(message) => {
			owned.terminate();
			Err(message)
		}
	}
}

fn connect_when_ready(
	owned: &mut Owned,
	run: &Path,
	ready: Duration,
) -> Result<(Client, String), String> {
	let started = Instant::now();
	let folder = run.join("lintel-drive");
	loop {
		if let Ok(Some(status)) = owned.child.try_wait() {
			return Err(format!(
				"the app exited ({status}) before it listened. Standard error:\n{}",
				owned.tail()
			));
		}
		// A launched app is the only one in its own private folder.
		if let Some(found) = scan(std::slice::from_ref(&folder)).into_iter().next() {
			let client = Client::connect(&found.endpoint, &found.token)
				.map_err(|error| format!("{}: {}", error.code, error.message))?;
			return Ok((client, found.endpoint));
		}
		if started.elapsed() > ready {
			return Err(format!(
				"the app did not start listening within {} ms. If it is still running, it was probably not built with the drive feature (the interface is compiled in only with it), or LINTEL_DRIVE=1 did not reach it. Standard error:\n{}",
				ready.as_millis(),
				owned.tail()
			));
		}
		std::thread::sleep(Duration::from_millis(25));
	}
}

impl Owned {
	/// The last lines of standard error.
	pub fn tail(&self) -> String {
		self.stderr
			.lock()
			.map(|ring| {
				ring.read(0, None, 20)
					.into_iter()
					.map(|(_, line)| line)
					.collect::<Vec<_>>()
					.join("\n")
			})
			.unwrap_or_default()
	}

	/// Whether the app is still running.
	pub fn alive(&mut self) -> bool {
		matches!(self.child.try_wait(), Ok(None))
	}

	/// Ends the whole process group (the app, and Xvfb with it) and removes the private folder.
	pub fn terminate(&mut self) {
		for signal in ["TERM", "KILL"] {
			#[cfg(unix)]
			let _ = Command::new("kill")
				.args([&format!("-{signal}"), "--", &format!("-{}", self.group)])
				.stdout(Stdio::null())
				.stderr(Stdio::null())
				.status();
			#[cfg(not(unix))]
			{
				let _ = signal;
				let _ = self.child.kill();
			}
			let waited = Instant::now();
			while waited.elapsed() < Duration::from_millis(500) {
				if !matches!(self.child.try_wait(), Ok(None)) {
					break;
				}
				std::thread::sleep(Duration::from_millis(10));
			}
			if !matches!(self.child.try_wait(), Ok(None)) {
				break;
			}
		}
		let _ = self.child.wait();
		let _ = std::fs::remove_dir_all(&self.folder);
	}
}

impl Session {
	/// Ends the session. An owned app is asked to quit, then its process group is ended; an app
	/// that was attached to is left running.
	pub fn stop(mut self) -> String {
		match self.owned.take() {
			Some(mut owned) => {
				let _ = self
					.client
					.call("bye", json!({"quit": true}), Duration::from_secs(2));
				let waited = Instant::now();
				while owned.alive() && waited.elapsed() < Duration::from_secs(2) {
					std::thread::sleep(Duration::from_millis(20));
				}
				owned.terminate();
				"stopped the app and removed its private folders".into()
			}
			None => {
				let _ = self.client.call("bye", json!({}), Duration::from_secs(2));
				"detached; the app keeps running".into()
			}
		}
	}
}

/// The session files in `folders`, for apps that are still running.
pub fn scan(folders: &[PathBuf]) -> Vec<Found> {
	let mut found = Vec::new();
	for folder in folders {
		let Ok(entries) = std::fs::read_dir(folder) else {
			continue;
		};
		for entry in entries.flatten() {
			let path = entry.path();
			if path.extension().and_then(|part| part.to_str()) != Some("json") {
				continue;
			}
			let Ok(text) = std::fs::read_to_string(&path) else {
				continue;
			};
			let Ok(file) = serde_json::from_str::<Value>(&text) else {
				continue;
			};
			let (Some(pid), Some(endpoint), Some(token)) = (
				file["pid"].as_u64(),
				file["endpoint"].as_str(),
				file["token"].as_str(),
			) else {
				continue;
			};
			if cfg!(target_os = "linux") && !Path::new(&format!("/proc/{pid}")).exists() {
				continue;
			}
			found.push(Found {
				pid,
				endpoint: endpoint.to_string(),
				token: token.to_string(),
				info: json!({
					"pid": pid, "app_id": file["app_id"], "title": file["title"],
					"endpoint": endpoint, "headless": file["headless"], "started": file["started"],
				}),
			});
		}
	}
	found
}

/// The folders an app the owner started keeps its session file in.
pub fn owner_folders() -> Vec<PathBuf> {
	let mut folders = Vec::new();
	if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").filter(|value| !value.is_empty()) {
		folders.push(PathBuf::from(runtime).join("lintel-drive"));
	}
	let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
	folders.push(std::env::temp_dir().join(format!("lintel-drive-{user}")));
	folders
}

/// Connects to an app that is already running.
///
/// # Errors
///
/// A sentence for the agent: nothing to attach to, several candidates, or a refused token.
pub fn attach(
	pid: Option<u64>,
	endpoint: Option<&str>,
	token: Option<&str>,
) -> Result<Session, String> {
	let (endpoint, token) = match (endpoint, token) {
		(Some(endpoint), Some(token)) => (endpoint.to_string(), token.to_string()),
		(Some(_), None) | (None, Some(_)) => {
			return Err("attach with an endpoint needs its token too".into());
		}
		(None, None) => {
			let mut found = scan(&owner_folders());
			if let Some(pid) = pid {
				found.retain(|one| one.pid == pid);
			}
			match found.len() {
				0 => {
					return Err(
						"no running driven app found. Start the app with LINTEL_DRIVE=1 (a build with the drive feature), then try again"
							.into(),
					);
				}
				1 => {
					let one = found.remove(0);
					(one.endpoint, one.token)
				}
				_ => {
					let pids: Vec<String> = found.iter().map(|one| one.pid.to_string()).collect();
					return Err(format!(
						"several driven apps are running (pids {}); pass pid",
						pids.join(", ")
					));
				}
			}
		}
	};
	let client = Client::connect(&endpoint, &token)
		.map_err(|error: CallError| format!("{}: {}", error.code, error.message))?;
	Ok(Session {
		client,
		owned: None,
		endpoint,
	})
}
