// MCP protocol tests: the handshake, the tool list, and what a launch refuses.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! These need no app: the handshake, a golden of the tool names, the allowed roots, the
//! environment a launched app gets (read back from a stand-in that prints it), and a refusal to
//! override the drive variables.

#![cfg(unix)]

mod common;

use common::{Mcp, first_text};
use serde_json::json;

#[test]
fn the_handshake_lists_seventeen_tools_with_schemas() {
	let mut mcp = Mcp::start(&[std::env::temp_dir().as_path()], &[]);
	let hello = mcp.initialize();
	assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
	assert_eq!(hello["result"]["serverInfo"]["name"], "lintel-mcp");
	assert!(hello["result"]["capabilities"]["tools"].is_object());
	let list = mcp.request("tools/list", json!({}));
	let tools = list["result"]["tools"].as_array().expect("tools");
	let names: Vec<&str> = tools
		.iter()
		.map(|t| t["name"].as_str().expect("name"))
		.collect();
	assert_eq!(
		names,
		[
			"lintel_session",
			"lintel_screenshot",
			"lintel_tree",
			"lintel_find",
			"lintel_node_at",
			"lintel_interact",
			"lintel_keyboard",
			"lintel_wait_for",
			"lintel_read_logs",
			"lintel_stats",
			"lintel_windows",
			"lintel_set",
			"lintel_record",
			"lintel_query",
			"lintel_batch",
			"lintel_list_actions",
			"lintel_call_action",
		]
	);
	for tool in tools {
		assert_eq!(tool["inputSchema"]["type"], "object");
		assert!(
			tool["description"].as_str().is_some_and(|d| !d.is_empty())
				|| tool["name"] == "lintel_node_at"
		);
	}
	assert_eq!(mcp.request("ping", json!({}))["result"], json!({}));
	let unknown = mcp.request("nope", json!({}));
	assert_eq!(unknown["error"]["code"], -32601);
}

#[test]
fn a_tool_without_a_session_says_how_to_start_one() {
	let mut mcp = Mcp::start(&[std::env::temp_dir().as_path()], &[]);
	mcp.initialize();
	let result = mcp.tool("lintel_tree", json!({}));
	assert_eq!(result["isError"], true);
	assert!(
		first_text(&result)
			.as_str()
			.expect("text")
			.contains("lintel_session")
	);
}

#[test]
fn a_launch_outside_the_allowed_roots_is_refused() {
	let root = std::env::temp_dir().join(format!("lintel-mcp-roots-{}", std::process::id()));
	std::fs::create_dir_all(&root).expect("folder");
	let mut mcp = Mcp::start(&[root.as_path()], &[]);
	mcp.initialize();
	let result = mcp.tool(
		"lintel_session",
		json!({"action": "start", "command": "/bin/sh"}),
	);
	assert_eq!(result["isError"], true);
	let text = first_text(&result);
	assert!(
		text.as_str()
			.expect("text")
			.contains("outside the allowed roots"),
		"{text}"
	);
	let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_drive_variables_cannot_be_overridden() {
	let root = std::env::temp_dir().join(format!("lintel-mcp-env-{}", std::process::id()));
	std::fs::create_dir_all(&root).expect("folder");
	let script = root.join("app.sh");
	std::fs::write(&script, "#!/bin/sh\nexit 0\n").expect("script");
	let mut mcp = Mcp::start(&[root.as_path()], &[]);
	mcp.initialize();
	for key in [
		"LINTEL_HEADLESS",
		"LINTEL_DRIVE",
		"DISPLAY",
		"WAYLAND_DISPLAY",
	] {
		let result = mcp.tool(
			"lintel_session",
			json!({"action": "start", "command": script, "env": {key: "x"}}),
		);
		assert_eq!(result["isError"], true, "{key}");
		assert!(
			first_text(&result)
				.as_str()
				.expect("text")
				.contains("cannot be overridden"),
			"{key}"
		);
	}
	let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_launched_app_gets_no_display_and_private_folders() {
	let root = std::env::temp_dir().join(format!("lintel-mcp-launch-{}", std::process::id()));
	std::fs::create_dir_all(&root).expect("folder");
	// A stand-in that prints its environment to standard error and exits, so the launch fails
	// with the tail of that output.
	let script = root.join("app.sh");
	std::fs::write(
		&script,
		"#!/bin/sh\nenv | grep -E '^(DISPLAY|WAYLAND|DBUS|XDG_|LINTEL_)' >&2\nexit 3\n",
	)
	.expect("script");
	{
		use std::os::unix::fs::PermissionsExt;
		std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("chmod");
	}
	// The server itself is given a display, as a desktop session would have.
	let mut mcp = Mcp::start(
		&[root.as_path()],
		&[
			("DISPLAY", ":0"),
			("WAYLAND_DISPLAY", "wayland-0"),
			("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/user/1000/bus"),
			("XDG_RUNTIME_DIR", "/run/user/1000"),
		],
	);
	mcp.initialize();
	let result = mcp.tool(
		"lintel_session",
		json!({"action": "start", "command": script, "ready_timeout_ms": 10000}),
	);
	assert_eq!(result["isError"], true);
	let text = first_text(&result);
	let text = text.as_str().expect("text");
	assert!(text.contains("exited"), "{text}");
	assert!(
		!text.contains("DISPLAY="),
		"no DISPLAY or WAYLAND_DISPLAY: {text}"
	);
	assert!(!text.contains("DBUS_SESSION_BUS_ADDRESS="), "{text}");
	assert!(text.contains("XDG_SESSION_TYPE=x11"), "{text}");
	assert!(text.contains("LINTEL_DRIVE=1"), "{text}");
	assert!(text.contains("LINTEL_HEADLESS=1"), "{text}");
	assert!(text.contains("LINTEL_CLIPBOARD=memory"), "{text}");
	assert!(
		text.contains("lintel-mcp-"),
		"private runtime folder: {text}"
	);
	assert!(!text.contains("XDG_RUNTIME_DIR=/run/user/1000"), "{text}");
	let _ = std::fs::remove_dir_all(root);
}
