// lintel-mcp: a stdio MCP server that launches or attaches to a Lintel app and drives it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `lintel-mcp` speaks the Model Context Protocol (version 2025-06-18, tools only) over standard
//! input and output, one JSON message per line, and maps each tool onto the drive protocol of
//! `lintel-drive`. It has no Lintel dependency and no async runtime: a blocking read loop and a
//! socket. When its input closes, the app it launched is ended with it. See `docs/drive-mcp.md`.

mod b64;
mod client;
mod paths;
mod session;
mod tools;

use std::io::{BufRead, Write};

use serde_json::{Value, json};

use tools::{Content, State};

const PROTOCOL: &str = "2025-06-18";

fn respond(out: &mut impl Write, id: &Value, result: Value) {
	let line = json!({"jsonrpc": "2.0", "id": id, "result": result});
	let _ = writeln!(out, "{line}");
	let _ = out.flush();
}

fn fail(out: &mut impl Write, id: &Value, code: i64, message: &str) {
	let line = json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}});
	let _ = writeln!(out, "{line}");
	let _ = out.flush();
}

fn content(output: tools::Output) -> Value {
	let blocks: Vec<Value> = output
		.content
		.into_iter()
		.map(|block| match block {
			Content::Text(text) => json!({"type": "text", "text": text}),
			Content::Image(data) => json!({"type": "image", "data": data, "mimeType": "image/png"}),
		})
		.collect();
	json!({"content": blocks, "isError": output.is_error})
}

/// Handles one message. `None` for a notification.
fn handle(state: &mut State, message: &Value) -> Option<Result<Value, (i64, String)>> {
	let method = message["method"].as_str().unwrap_or_default();
	message.get("id")?;
	Some(match method {
		"initialize" => {
			let asked = message["params"]["protocolVersion"]
				.as_str()
				.unwrap_or(PROTOCOL);
			let version = if ["2025-06-18", "2025-03-26", "2024-11-05"].contains(&asked) {
				asked
			} else {
				PROTOCOL
			};
			Ok(json!({
				"protocolVersion": version,
				"capabilities": {"tools": {"listChanged": false}},
				"serverInfo": {"name": "lintel-mcp", "version": env!("CARGO_PKG_VERSION")},
				"instructions": "Drive a Lintel app: start or attach with lintel_session, then look (lintel_tree, lintel_screenshot), act (lintel_interact, lintel_keyboard, lintel_call_action) and check (lintel_query, lintel_batch). Input goes in at Lintel's event boundary, never to the OS, and a launched app never opens a window on the user's desktop.",
			}))
		}
		"ping" => Ok(json!({})),
		"tools/list" => Ok(json!({"tools": tools::list()})),
		"tools/call" => {
			let params = &message["params"];
			match params["name"].as_str() {
				Some(name) => Ok(content(state.call(name, &params["arguments"]))),
				None => Err((-32602, "tools/call needs a name".to_string())),
			}
		}
		other => Err((-32601, format!("method not found: {other}"))),
	})
}

fn main() {
	let stdin = std::io::stdin();
	let mut out = std::io::stdout().lock();
	let mut state = State::default();
	for line in stdin.lock().lines() {
		let Ok(line) = line else { break };
		if line.trim().is_empty() {
			continue;
		}
		let message: Value = match serde_json::from_str(&line) {
			Ok(message) => message,
			Err(error) => {
				fail(
					&mut out,
					&Value::Null,
					-32700,
					&format!("parse error: {error}"),
				);
				continue;
			}
		};
		let id = message.get("id").cloned().unwrap_or(Value::Null);
		match handle(&mut state, &message) {
			Some(Ok(result)) => respond(&mut out, &id, result),
			Some(Err((code, text))) => fail(&mut out, &id, code, &text),
			None => {}
		}
	}
	// Input closed: the app this server launched must not outlive it.
	state.shutdown();
}
