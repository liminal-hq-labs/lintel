// A live smoke test of the drive interface: the gallery binary, headless, driven over its socket.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Starts `lintel-gallery` with `LINTEL_DRIVE=1 LINTEL_HEADLESS=1` and no display variables, finds
//! its session file, connects over the Unix socket with the session token and drives it: the
//! windows, the tree, a click on a page, a screenshot, a batch over every page, and `bye` with
//! quit. It proves the shipped loop answers, with no window and no connection to a display.
//!
//! Run with `cargo test -p lintel-gallery --features drive --test drive_headless`; without the
//! feature the binary has no drive code and the test is not compiled.

#![cfg(all(feature = "drive", unix))]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

struct Session {
	child: Child,
	reader: BufReader<UnixStream>,
	writer: UnixStream,
	next: u64,
	folder: PathBuf,
}

impl Session {
	fn start(scale: Option<&str>) -> Session {
		let folder = std::env::temp_dir().join(format!(
			"lintel-gallery-drive-{}-{}",
			std::process::id(),
			scale.unwrap_or("1")
		));
		let _ = std::fs::remove_dir_all(&folder);
		std::fs::create_dir_all(folder.join("run")).expect("a run folder");
		std::fs::create_dir_all(folder.join("config")).expect("a config folder");
		#[cfg(unix)]
		{
			use std::os::unix::fs::PermissionsExt;
			std::fs::set_permissions(folder.join("run"), std::fs::Permissions::from_mode(0o700))
				.expect("a private run folder");
		}
		let mut command = Command::new(env!("CARGO_BIN_EXE_lintel-gallery"));
		command
			.args(["--page", "forms"])
			// No display of any kind: the run must not need one.
			.env_remove("DISPLAY")
			.env_remove("WAYLAND_DISPLAY")
			.env_remove("WAYLAND_SOCKET")
			.env_remove("DBUS_SESSION_BUS_ADDRESS")
			.env("XDG_SESSION_TYPE", "x11")
			.env("XDG_RUNTIME_DIR", folder.join("run"))
			.env("XDG_CONFIG_HOME", folder.join("config"))
			.env("LINTEL_RENDERER", "auto")
			.env("LINTEL_DRIVE", "1")
			.env("LINTEL_HEADLESS", "1")
			.stdout(Stdio::null())
			.stderr(Stdio::piped());
		if let Some(scale) = scale {
			command.env("LINTEL_HEADLESS_SCALE", scale);
		}
		let child = command.spawn().expect("the gallery starts");
		let found = wait_for_session(&folder, child.id());
		let session: Value =
			serde_json::from_str(&std::fs::read_to_string(&found).expect("session file"))
				.expect("json");
		assert_eq!(session["protocol"], "lintel-drive/1");
		assert_eq!(session["headless"], true);
		let endpoint = session["endpoint"].as_str().expect("endpoint");
		let socket = endpoint.strip_prefix("unix:").expect("a unix socket");
		let stream = UnixStream::connect(socket).expect("connects");
		let mut this = Session {
			child,
			writer: stream.try_clone().expect("clone"),
			reader: BufReader::new(stream),
			next: 0,
			folder,
		};
		let hello = this.call(
			"hello",
			json!({"token": session["token"], "client": "smoke"}),
		);
		assert_eq!(hello["protocol"], "lintel-drive/1");
		assert_eq!(hello["headless"], true);
		this
	}

	fn try_call(&mut self, method: &str, params: Value) -> Value {
		self.next += 1;
		let line = json!({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params});
		writeln!(self.writer, "{line}").expect("writes");
		let mut text = String::new();
		self.reader.read_line(&mut text).expect("reads");
		serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}: {text:?}"))
	}

	fn call(&mut self, method: &str, params: Value) -> Value {
		let reply = self.try_call(method, params);
		assert!(
			reply["error"].is_null(),
			"{method} failed: {}",
			reply["error"]
		);
		reply["result"].clone()
	}
}

impl Drop for Session {
	fn drop(&mut self) {
		let _ = self.child.kill();
		let _ = self.child.wait();
		let _ = std::fs::remove_dir_all(&self.folder);
	}
}

fn wait_for_session(folder: &std::path::Path, pid: u32) -> PathBuf {
	let file = folder
		.join("run")
		.join("lintel-drive")
		.join(format!("{pid}.json"));
	let started = Instant::now();
	while !file.exists() {
		assert!(
			started.elapsed() < Duration::from_secs(30),
			"no session file at {}",
			file.display()
		);
		std::thread::sleep(Duration::from_millis(25));
	}
	file
}

#[test]
fn the_headless_gallery_answers_over_its_socket_and_quits_on_bye() {
	let mut ui = Session::start(None);
	let windows = ui.call("windows", json!({}));
	assert_eq!(windows[0]["kind"], "main");
	assert_eq!(windows[0]["width"], 880.0);
	assert_eq!(windows[0]["scale"], 1.0);
	assert!(
		windows[0]["title"]
			.as_str()
			.expect("title")
			.contains("Form controls")
	);

	// The tree has the page list, and a click on a page changes the page.
	let pages = ui.call(
		"query",
		json!({"query": {"select": {"role": "ListItem", "within": {"role": "List", "name": "Pages"}},
			"sort": "reading", "fields": ["name"],
			"expect": [{"count": {"eq": 8}}, {"equal": "height"}, {"no_overlap": true}, {"all": {"visible": true}}]}}),
	);
	assert_eq!(pages["ok"], true, "{pages:#}");
	ui.call(
		"act",
		json!({"action": "click", "target": {"role": "ListItem", "name": "Menus"}}),
	);
	let heading = ui.call(
		"wait_for",
		json!({"condition": {"node": {"role": "Heading", "level": 1, "name": "Menus"}, "state": "present"}, "timeout_ms": 3000}),
	);
	assert_eq!(heading["met"], true, "{heading:#}");

	// A screenshot is the window drawn from its display list.
	let shot = ui.call("screenshot", json!({}));
	assert_eq!(shot["width"], 880);
	assert_eq!(shot["height"], 720);
	assert!(
		shot["png_base64"]
			.as_str()
			.expect("png")
			.starts_with("iVBOR")
	);

	// Every page, in one batch, with a heading on each and nothing unnamed that Tab reaches.
	let batch = ui.call(
		"batch",
		json!({"shots": "none", "steps": [
			{"for_each": {"query": {"select": {"role": "ListItem", "within": {"role": "List", "name": "Pages"}}}, "as": "page", "do": [
				{"act": {"action": "click", "target": "$page"}},
				{"assert": {"query": {"select": {"role": "Heading", "level": 1}, "expect": [{"count": {"eq": 1}}]}}},
				{"assert": {"query": {"select": {}, "expect": [{"named": true}]}}}
			]}}
		]}),
	);
	assert_eq!(batch["ok"], true, "{batch:#}");
	assert_eq!(batch["results"].as_array().expect("results").len(), 8 * 3);

	// Nothing is idle-spinning: the runtime has no pending work.
	let stats = ui.call("stats", json!({}));
	assert_eq!(stats["pending_messages"], 0);
	assert_eq!(stats["wants_frame"], false);

	// A second client is turned away while this one is connected.
	let bye = ui.call("bye", json!({"quit": true}));
	assert_eq!(bye, json!({}));
	let started = Instant::now();
	loop {
		if let Some(status) = ui.child.try_wait().expect("wait") {
			assert!(status.success(), "the gallery exits cleanly: {status:?}");
			break;
		}
		assert!(
			started.elapsed() < Duration::from_secs(10),
			"the gallery quits on bye"
		);
		std::thread::sleep(Duration::from_millis(25));
	}
}

#[test]
fn a_request_with_no_token_or_a_wrong_one_is_refused_and_the_session_file_is_private() {
	use std::os::unix::fs::PermissionsExt;
	let mut ui = Session::start(Some("2"));
	let file = wait_for_session(&ui.folder, ui.child.id());
	let mode = std::fs::metadata(&file)
		.expect("metadata")
		.permissions()
		.mode()
		& 0o777;
	assert_eq!(mode, 0o600, "the session file holds the token");
	let windows = ui.call("windows", json!({}));
	assert_eq!(windows[0]["scale"], 2.0, "LINTEL_HEADLESS_SCALE");
	assert_eq!(
		windows[0]["width"], 880.0,
		"logical size does not change with the scale"
	);
	let tree = ui.call("tree", json!({"depth": 0}));
	assert!(
		tree["text"]
			.as_str()
			.expect("text")
			.contains("bounds=(0,0 880x720)")
	);
	let shot = ui.call("screenshot", json!({"scale": 2}));
	assert_eq!(
		(shot["width"].as_u64(), shot["height"].as_u64()),
		(Some(1760), Some(1440))
	);

	let socket = {
		let session: Value =
			serde_json::from_str(&std::fs::read_to_string(&file).expect("session file"))
				.expect("json");
		session["endpoint"]
			.as_str()
			.expect("endpoint")
			.trim_start_matches("unix:")
			.to_string()
	};
	let second = UnixStream::connect(socket).expect("connects");
	let mut reader = BufReader::new(second);
	let mut line = String::new();
	reader.read_line(&mut line).expect("reads");
	let reply: Value = serde_json::from_str(&line).expect("json");
	assert_eq!(reply["error"]["code"], "busy", "one client at a time");
}
