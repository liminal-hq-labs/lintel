// End to end: the gallery driven through the MCP protocol, headless and on a real window.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Builds the gallery with the drive feature, starts lintel-mcp, and drives the gallery through
//! `tools/call` exactly as an agent would: start, look, click, query, batch, actions, logs, stop.
//! The second test starts the same gallery on a private Xvfb display, so the winit shell and its
//! `ShellEvent::Drive` path are exercised (the first test never creates a window). Neither opens
//! anything on the desktop: the launcher removes the display variables, and the Xvfb display is
//! the one `xvfb-run` makes.

#![cfg(unix)]

mod common;

use common::{Mcp, bin_dir, first_text, gallery, gone, images};
use serde_json::{Value, json};

fn start(mcp: &mut Mcp, extra: Value) -> Value {
	let mut args = json!({
		"action": "start",
		"command": gallery(),
		"args": ["--page", "forms"],
	});
	for (key, value) in extra.as_object().expect("an object") {
		args[key] = value.clone();
	}
	mcp.ok("lintel_session", args)
}

fn png_signature(data: &str) -> bool {
	let mut head = Vec::new();
	let mut bits: u32 = 0;
	let mut count = 0;
	for byte in data.bytes().take(16) {
		let value = match byte {
			b'A'..=b'Z' => byte - b'A',
			b'a'..=b'z' => byte - b'a' + 26,
			b'0'..=b'9' => byte - b'0' + 52,
			b'+' => 62,
			b'/' => 63,
			_ => break,
		};
		bits = (bits << 6) | u32::from(value);
		count += 6;
		if count >= 8 {
			count -= 8;
			head.push((bits >> count) as u8);
			bits &= (1 << count) - 1;
		}
	}
	head.starts_with(&[0x89, b'P', b'N', b'G'])
}

/// Looks, acts and checks, the same on either display.
fn drive_the_gallery(mcp: &mut Mcp, folder: &std::path::Path) {
	// Look: the windows, the tree, a picture.
	let windows = mcp.ok("lintel_windows", json!({}));
	assert_eq!(windows[0]["kind"], "main");
	let tree = mcp.ok("lintel_tree", json!({"depth": 2}));
	let tree = tree.as_str().expect("text");
	assert!(tree.contains("Pages"), "{tree}");
	let shot = mcp.tool("lintel_screenshot", json!({}));
	assert_eq!(shot["isError"], false);
	let pictures = images(&shot);
	assert_eq!(pictures.len(), 1);
	assert!(png_signature(pictures[0]), "a PNG");

	// A picture saved to a file, and one refused outside the roots.
	let file = folder.join("shot.png");
	mcp.ok("lintel_screenshot", json!({"file_path": file}));
	let bytes = std::fs::read(&file).expect("the file");
	assert_eq!(&bytes[..4], &[0x89, b'P', b'N', b'G']);
	let refused = mcp.tool("lintel_screenshot", json!({"file_path": "/etc/shot.png"}));
	assert_eq!(refused["isError"], true);

	// Act: click a page in the list, and see the page change through an action that reads the app.
	let page = mcp.ok("lintel_call_action", json!({"name": "gallery.page"}));
	assert_eq!(page["page"], "forms");
	let click = mcp.ok(
		"lintel_interact",
		json!({"action": "click", "target": {"role": "ListItem", "name": "Menus", "within": {"role": "List", "name": "Pages"}}}),
	);
	assert_eq!(click["settled"], true, "{click}");
	let page = mcp.ok("lintel_call_action", json!({"name": "gallery.page"}));
	assert_eq!(page["page"], "menus", "the click changed the page");

	// A command action goes through update; a bad call is refused with the schema path.
	let shown = mcp.ok(
		"lintel_call_action",
		json!({"name": "gallery.show", "params": {"page": "lists"}}),
	);
	assert_eq!(shown["ok"], true);
	assert_eq!(
		mcp.ok("lintel_call_action", json!({"name": "gallery.page"}))["page"],
		"lists"
	);
	let bad = mcp.tool(
		"lintel_call_action",
		json!({"name": "gallery.show", "params": {"page": "nope"}}),
	);
	assert_eq!(bad["isError"], true);
	assert!(
		first_text(&bad).as_str().expect("text").contains("$.page"),
		"{}",
		first_text(&bad)
	);
	let actions = mcp.ok("lintel_list_actions", json!({}));
	assert_eq!(actions.as_array().expect("list").len(), 2);

	// Find, node_at, a query with checks, keyboard.
	let found = mcp.ok(
		"lintel_find",
		json!({"selector": {"role": "Button", "name": "Main menu"}}),
	);
	let bounds = &found[0]["bounds"];
	let at = mcp.ok(
		"lintel_node_at",
		json!({"x": bounds["x"].as_f64().unwrap() + 2.0, "y": bounds["y"].as_f64().unwrap() + 2.0}),
	);
	assert_eq!(at["name"], "Main menu");
	let rows = mcp.ok(
		"lintel_query",
		json!({"select": {"role": "ListItem", "within": {"role": "List", "name": "Pages"}}, "sort": "reading",
			"fields": ["name"], "expect": [{"count": {"eq": 11}}, {"equal": "height"}, {"no_overlap": true}, {"all": {"visible": true}}]}),
	);
	assert_eq!(rows["ok"], true, "{rows}");
	let failing = mcp.ok(
		"lintel_query",
		json!({"select": {"role": "ListItem", "within": {"role": "List", "name": "Pages"}}, "expect": [{"count": {"eq": 99}}]}),
	);
	assert_eq!(failing["ok"], false, "a failed check is data, not an error");
	mcp.ok("lintel_keyboard", json!({"action": "press", "key": "Tab"}));

	// A batch over every page with a picture each, written under the folder.
	let shots = folder.join("pages");
	let batch = mcp.ok(
		"lintel_batch",
		json!({"shots": "named", "shots_dir": shots, "steps": [
			{"for_each": {"query": {"select": {"role": "ListItem", "within": {"role": "List", "name": "Pages"}}, "sort": "tree", "limit": 8}, "as": "page", "do": [
				{"act": {"action": "click", "target": "$page"}},
				{"assert": {"query": {"select": {"role": "Heading", "level": 1}, "expect": [{"count": {"min": 0}}]}}},
				{"screenshot": {"name": "page-{index}-{name}"}}]}}]}),
	);
	assert_eq!(batch["ok"], true, "{batch}");
	let written: Vec<_> = std::fs::read_dir(&shots)
		.expect("the shots folder")
		.flatten()
		.collect();
	assert_eq!(written.len(), 8, "one picture per page");
	assert!(
		batch["shots"][0]["path"].as_str().is_some(),
		"paths, not images: {batch}"
	);

	// The same batch with a failing step stops there and says where.
	let failed = mcp.ok(
		"lintel_batch",
		json!({"shots": "on_failure", "steps": [
			{"assert": {"query": {"select": {"role": "Button", "name": "No such button"}, "expect": [{"exists": true}]}}}]}),
	);
	assert_eq!(failed["ok"], false);
	assert!(failed["failure"]["tree"].is_string());

	// Waits, logs, stats, set, record.
	let waited = mcp.ok("lintel_wait_for", json!({"condition": {"node": {"role": "List", "name": "Pages"}, "state": "present"}, "timeout_ms": 2000}));
	assert_eq!(waited["met"], true);
	let logs = mcp.ok("lintel_read_logs", json!({"source": "all", "lines": 20}));
	assert!(logs["app"]["lines"].is_array(), "{logs}");
	assert!(
		logs["stderr"]["lines"]
			.as_array()
			.expect("lines")
			.iter()
			.any(|l| l["text"]
				.as_str()
				.unwrap_or("")
				.contains("lintel-drive: listening")),
		"{logs}"
	);
	let stats = mcp.ok("lintel_stats", json!({}));
	assert!(stats["rebuilds"].as_u64().unwrap_or(0) > 0, "{stats}");
	mcp.ok("lintel_record", json!({"action": "start"}));
	mcp.ok(
		"lintel_call_action",
		json!({"name": "gallery.show", "params": {"page": "forms"}}),
	);
	let script = folder.join("script.json");
	mcp.ok(
		"lintel_record",
		json!({"action": "stop", "file_path": script}),
	);
	let script: Value =
		serde_json::from_str(&std::fs::read_to_string(script).expect("script")).expect("json");
	assert_eq!(script[0]["method"], "call");
}

#[test]
fn the_gallery_is_driven_headless_through_the_mcp_protocol() {
	let folder = std::env::temp_dir().join(format!("lintel-mcp-e2e-{}", std::process::id()));
	std::fs::create_dir_all(&folder).expect("folder");
	let mut mcp = Mcp::start(
		&[bin_dir().as_path()],
		&[("DISPLAY", ":0"), ("WAYLAND_DISPLAY", "wayland-0")],
	);
	mcp.initialize();
	let started = start(&mut mcp, json!({}));
	assert_eq!(started["display"], "headless");
	assert_eq!(started["hello"]["headless"], true);
	let pid = started["hello"]["pid"].as_u64().expect("pid");
	let status = mcp.ok("lintel_session", json!({"action": "status"}));
	assert_eq!(status["owned"]["alive"], true);
	drive_the_gallery(&mut mcp, &folder);
	// A headless run can be resized.
	mcp.ok("lintel_set", json!({"size": [640.0, 480.0]}));
	assert_eq!(mcp.ok("lintel_windows", json!({}))[0]["width"], 640.0);
	mcp.ok("lintel_session", json!({"action": "stop"}));
	assert!(gone(pid), "the app is gone after stop");
	assert!(mcp.tool("lintel_windows", json!({}))["isError"] == true);
	let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn closing_the_servers_input_ends_the_app_it_launched() {
	let mut mcp = Mcp::start(&[bin_dir().as_path()], &[]);
	mcp.initialize();
	let pid = start(&mut mcp, json!({}))["hello"]["pid"]
		.as_u64()
		.expect("pid");
	assert!(!gone(pid));
	mcp.close();
	let started = std::time::Instant::now();
	while !gone(pid) && started.elapsed().as_secs() < 10 {
		std::thread::sleep(std::time::Duration::from_millis(50));
	}
	assert!(gone(pid), "the app outlived the server");
}

#[test]
fn an_app_the_owner_started_can_be_attached_to_and_is_left_running() {
	let folder = std::env::temp_dir().join(format!("lintel-mcp-attach-{}", std::process::id()));
	let run = folder.join("run");
	std::fs::create_dir_all(&run).expect("run folder");
	{
		use std::os::unix::fs::PermissionsExt;
		std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o700)).expect("private");
	}
	// The owner's own app: started by hand with LINTEL_DRIVE=1 (headless here, so nothing opens).
	let mut app = std::process::Command::new(gallery())
		.args(["--page", "forms"])
		.env_remove("DISPLAY")
		.env_remove("WAYLAND_DISPLAY")
		.env("XDG_SESSION_TYPE", "x11")
		.env("XDG_RUNTIME_DIR", &run)
		.env("XDG_CONFIG_HOME", folder.join("config"))
		.env("LINTEL_RENDERER", "auto")
		.env("LINTEL_DRIVE", "1")
		.env("LINTEL_HEADLESS", "1")
		.stderr(std::process::Stdio::null())
		.spawn()
		.expect("the gallery starts");
	let mut mcp = Mcp::start(
		&[bin_dir().as_path()],
		&[("XDG_RUNTIME_DIR", run.to_str().expect("utf8"))],
	);
	mcp.initialize();
	let mut listed = Value::Null;
	for _ in 0..200 {
		listed = mcp.ok("lintel_session", json!({"action": "list"}));
		if listed["running"]
			.as_array()
			.is_some_and(|list| !list.is_empty())
		{
			break;
		}
		std::thread::sleep(std::time::Duration::from_millis(50));
	}
	assert_eq!(listed["running"][0]["app_id"], "lintel-gallery", "{listed}");
	assert!(
		listed["running"][0]["token"].is_null(),
		"the token is never listed"
	);
	let attached = mcp.ok("lintel_session", json!({"action": "attach"}));
	assert_eq!(attached["attached"], true);
	assert_eq!(
		mcp.ok("lintel_call_action", json!({"name": "gallery.page"}))["page"],
		"forms"
	);
	mcp.ok("lintel_session", json!({"action": "stop"}));
	std::thread::sleep(std::time::Duration::from_millis(200));
	assert!(
		app.try_wait().expect("wait").is_none(),
		"an attached app is left running"
	);
	let _ = app.kill();
	let _ = app.wait();
	let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn the_gallery_is_driven_on_a_real_window_under_xvfb() {
	if std::process::Command::new("xvfb-run")
		.arg("--help")
		.stdout(std::process::Stdio::null())
		.stderr(std::process::Stdio::null())
		.status()
		.is_err()
	{
		eprintln!("xvfb-run is not installed; the real-window path is not exercised");
		return;
	}
	let folder = std::env::temp_dir().join(format!("lintel-mcp-xvfb-{}", std::process::id()));
	std::fs::create_dir_all(&folder).expect("folder");
	// The server is given the owner's display variables on purpose: the launch must not use them.
	let mut mcp = Mcp::start(
		&[bin_dir().as_path()],
		&[("DISPLAY", ":0"), ("WAYLAND_DISPLAY", "wayland-0")],
	);
	mcp.initialize();
	let started = start(&mut mcp, json!({"display": "xvfb", "size": [1400, 900]}));
	assert_eq!(started["display"], "xvfb");
	assert_eq!(
		started["hello"]["headless"], false,
		"the winit shell, not the headless runner"
	);
	let pid = started["hello"]["pid"].as_u64().expect("pid");
	// The app's own environment: the private display, never the owner's.
	let environment = std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
	let environment = String::from_utf8_lossy(&environment);
	assert!(
		!environment.contains("DISPLAY=:0\0"),
		"not the owner's display"
	);
	assert!(
		!environment.contains("WAYLAND_DISPLAY="),
		"no Wayland display"
	);
	assert!(environment.contains("XDG_SESSION_TYPE=x11"));
	// A real window's size is the window manager's.
	let refused = mcp.tool("lintel_set", json!({"size": [640.0, 480.0]}));
	assert_eq!(refused["isError"], true);
	drive_the_gallery(&mut mcp, &folder);
	// A real window draws frames of its own (the headless runner draws none unless asked).
	let stats = mcp.ok("lintel_stats", json!({}));
	assert!(
		stats["frames"].as_u64().unwrap_or(0) > 0,
		"the real window drew frames: {stats}"
	);
	mcp.ok("lintel_session", json!({"action": "stop"}));
	assert!(gone(pid), "the app is gone after stop");
	let _ = std::fs::remove_dir_all(folder);
}
