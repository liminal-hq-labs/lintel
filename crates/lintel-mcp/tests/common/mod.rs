// A small MCP client for the tests: spawns lintel-mcp and speaks the protocol over its pipes.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{Value, json};

/// The lintel-mcp binary of this build.
pub fn mcp_binary() -> PathBuf {
	PathBuf::from(env!("CARGO_BIN_EXE_lintel-mcp"))
}

/// The folder the binaries are built into.
pub fn bin_dir() -> PathBuf {
	mcp_binary().parent().expect("a folder").to_path_buf()
}

/// The gallery, built with the drive feature, once per test run.
pub fn gallery() -> PathBuf {
	static BUILT: OnceLock<Mutex<()>> = OnceLock::new();
	let _guard = BUILT.get_or_init(|| Mutex::new(())).lock().expect("lock");
	let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
	let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
		.args([
			"build",
			"-p",
			"lintel-gallery",
			"--features",
			"drive",
			"--locked",
		])
		.current_dir(root)
		.status()
		.expect("cargo runs");
	assert!(
		status.success(),
		"the gallery builds with the drive feature"
	);
	bin_dir().join("lintel-gallery")
}

/// A running lintel-mcp.
pub struct Mcp {
	child: Child,
	stdin: Option<ChildStdin>,
	lines: Receiver<String>,
	next: u64,
	/// The pid of lintel-mcp.
	pub pid: u32,
}

impl Mcp {
	/// Starts the server with the roots it may launch from.
	pub fn start(roots: &[&Path], extra: &[(&str, &str)]) -> Mcp {
		let joined = std::env::join_paths(roots).expect("paths");
		let mut command = Command::new(mcp_binary());
		command
			.env("LINTEL_MCP_ROOTS", joined)
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::inherit());
		for (key, value) in extra {
			command.env(key, value);
		}
		let mut child = command.spawn().expect("lintel-mcp starts");
		let stdout = child.stdout.take().expect("stdout");
		let (sender, lines) = mpsc::channel();
		std::thread::spawn(move || {
			for line in BufReader::new(stdout).lines() {
				let Ok(line) = line else { break };
				if sender.send(line).is_err() {
					break;
				}
			}
		});
		let pid = child.id();
		let stdin = child.stdin.take();
		Mcp {
			child,
			stdin,
			lines,
			next: 0,
			pid,
		}
	}

	fn send(&mut self, message: &Value) {
		let stdin = self.stdin.as_mut().expect("stdin open");
		writeln!(stdin, "{message}").expect("writes");
		stdin.flush().expect("flush");
	}

	/// Sends a request and returns the whole reply.
	pub fn request(&mut self, method: &str, params: Value) -> Value {
		self.next += 1;
		let id = self.next;
		self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
		let line = self
			.lines
			.recv_timeout(Duration::from_secs(120))
			.expect("a reply in time");
		let reply: Value = serde_json::from_str(&line).expect("json");
		assert_eq!(reply["id"], json!(id), "{line}");
		reply
	}

	/// Sends a notification.
	pub fn notify(&mut self, method: &str) {
		self.send(&json!({"jsonrpc": "2.0", "method": method}));
	}

	/// The handshake.
	pub fn initialize(&mut self) -> Value {
		let reply = self.request(
			"initialize",
			json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}),
		);
		self.notify("notifications/initialized");
		reply
	}

	/// Calls a tool; returns the result object (`content`, `isError`).
	pub fn tool(&mut self, name: &str, arguments: Value) -> Value {
		let reply = self.request("tools/call", json!({"name": name, "arguments": arguments}));
		assert!(reply["error"].is_null(), "{reply}");
		reply["result"].clone()
	}

	/// Calls a tool that must succeed; returns its text parsed as JSON where it is JSON.
	pub fn ok(&mut self, name: &str, arguments: Value) -> Value {
		let result = self.tool(name, arguments);
		assert_eq!(result["isError"], false, "{name}: {}", result["content"]);
		first_text(&result)
	}

	/// Closes standard input and waits for the server to end.
	pub fn close(mut self) {
		drop(self.stdin.take());
		let _ = self.child.wait();
	}
}

impl Drop for Mcp {
	fn drop(&mut self) {
		// Closing the input lets the server end the app it launched; killing it would leak the app.
		drop(self.stdin.take());
		let started = std::time::Instant::now();
		while started.elapsed() < Duration::from_secs(10) {
			if matches!(self.child.try_wait(), Ok(Some(_))) {
				return;
			}
			std::thread::sleep(Duration::from_millis(20));
		}
		let _ = self.child.kill();
		let _ = self.child.wait();
	}
}

/// The first text block of a result, parsed as JSON if it is.
pub fn first_text(result: &Value) -> Value {
	let text = result["content"][0]["text"].as_str().unwrap_or_default();
	serde_json::from_str(text).unwrap_or_else(|_| json!(text))
}

/// The images in a result.
pub fn images(result: &Value) -> Vec<&str> {
	result["content"]
		.as_array()
		.into_iter()
		.flatten()
		.filter(|block| block["type"] == "image")
		.filter_map(|block| block["data"].as_str())
		.collect()
}

/// Whether `pid` is gone.
pub fn gone(pid: u64) -> bool {
	!Path::new(&format!("/proc/{pid}")).exists()
}
