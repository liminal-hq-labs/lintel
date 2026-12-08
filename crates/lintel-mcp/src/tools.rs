// The tools: each one maps onto a drive protocol method.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The seventeen tools and the state they share (the session, the recorder).
//!
//! A tool's arguments become one drive request; its reply becomes MCP content. Screenshots come
//! back as images, never as base64 text. A request that fails is an error result with the
//! protocol's code, and a broken connection ends the session so the next call says so plainly.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::b64;
use crate::client::CallError;
use crate::paths;
use crate::session::{self, Session, StartParams};

/// The tool list, with the shared definitions copied into each schema.
pub fn list() -> Value {
	let mut document: Value =
		serde_json::from_str(include_str!("tools.json")).expect("tools.json is valid");
	let defs = document["$defs"].clone();
	let mut tools = document["tools"].take();
	if let Some(tools) = tools.as_array_mut() {
		for tool in tools {
			tool["inputSchema"]["$defs"] = defs.clone();
			tool["inputSchema"]["additionalProperties"] = json!(false);
		}
	}
	tools
}

/// One piece of a tool's answer.
#[derive(Debug, PartialEq)]
pub enum Content {
	/// Text.
	Text(String),
	/// A PNG, base64.
	Image(String),
}

/// A tool's answer.
#[derive(Debug, PartialEq)]
pub struct Output {
	/// What to show.
	pub content: Vec<Content>,
	/// Whether the call failed.
	pub is_error: bool,
}

impl Output {
	fn text(text: impl Into<String>) -> Output {
		Output {
			content: vec![Content::Text(text.into())],
			is_error: false,
		}
	}

	fn error(text: impl Into<String>) -> Output {
		Output {
			content: vec![Content::Text(text.into())],
			is_error: true,
		}
	}

	/// JSON as text, with every `png_base64` pulled out into an image.
	fn json(mut value: Value) -> Output {
		let mut images = Vec::new();
		extract_images(&mut value, &mut images);
		let mut content = vec![Content::Text(
			serde_json::to_string_pretty(&value).unwrap_or_default(),
		)];
		content.extend(images.into_iter().map(Content::Image));
		Output {
			content,
			is_error: false,
		}
	}
}

fn extract_images(value: &mut Value, images: &mut Vec<String>) {
	match value {
		Value::Object(map) => {
			if let Some(Value::String(data)) = map.remove("png_base64") {
				images.push(data);
				map.insert(
					"image".into(),
					json!(format!("image {} of this reply", images.len())),
				);
			}
			for inner in map.values_mut() {
				extract_images(inner, images);
			}
		}
		Value::Array(list) => {
			for inner in list {
				extract_images(inner, images);
			}
		}
		_ => {}
	}
}

/// The server's state: the session and the recorder.
#[derive(Default)]
pub struct State {
	session: Option<Session>,
	recording: Option<Vec<Value>>,
}

impl State {
	/// Ends the session, if any (on exit).
	pub fn shutdown(&mut self) {
		if let Some(session) = self.session.take() {
			session.stop();
		}
	}

	/// Runs one tool.
	pub fn call(&mut self, name: &str, args: &Value) -> Output {
		let args = if args.is_null() {
			json!({})
		} else {
			args.clone()
		};
		if !args.is_object() {
			return Output::error("the arguments are an object");
		}
		match name {
			"lintel_session" => self.session_tool(&args),
			"lintel_record" => self.record(&args),
			"lintel_screenshot" => self.screenshot(&args),
			"lintel_tree" => self.tree(&args),
			"lintel_find" => self.forward("find", pick(&args, &["selector", "all"]), 30),
			"lintel_node_at" => self.forward("node_at", pick(&args, &["x", "y", "window"]), 30),
			"lintel_interact" => self.interact(&args),
			"lintel_keyboard" => self.forward(
				"keys",
				pick(
					&args,
					&[
						"action",
						"text",
						"key",
						"modifiers",
						"target",
						"repeat",
						"window",
					],
				),
				60,
			),
			"lintel_wait_for" => {
				let timeout = args["timeout_ms"].as_u64().unwrap_or(5000);
				self.forward(
					"wait_for",
					json!({"condition": args["condition"], "timeout_ms": timeout}),
					timeout / 1000 + 15,
				)
			}
			"lintel_read_logs" => self.read_logs(&args),
			"lintel_stats" => self.forward("stats", pick(&args, &["window", "reset"]), 30),
			"lintel_windows" => self.forward("windows", json!({}), 30),
			"lintel_set" => self.forward(
				"set",
				pick(
					&args,
					&[
						"window",
						"size",
						"scale",
						"theme",
						"reduced_motion",
						"window_focused",
					],
				),
				30,
			),
			"lintel_query" => self.query(&args),
			"lintel_batch" => self.batch(&args),
			"lintel_list_actions" => self.forward("actions", json!({}), 30),
			"lintel_call_action" => self.forward(
				"call",
				json!({"name": args["name"], "params": args.get("params").cloned().unwrap_or(json!({}))}),
				120,
			),
			other => Output::error(format!("there is no tool called {other:?}")),
		}
	}

	fn rpc(&mut self, method: &str, params: Value, seconds: u64) -> Result<Value, Output> {
		let Some(session) = self.session.as_mut() else {
			return Err(Output::error(
				"no app is being driven. Call lintel_session with action start (to launch one) or attach (to use one that is already running)",
			));
		};
		if let Some(owned) = session.owned.as_mut()
			&& !owned.alive()
		{
			let tail = owned.tail();
			self.end();
			return Err(Output::error(format!(
				"the app has exited; the session is over. Standard error:\n{tail}"
			)));
		}
		let result = session
			.client
			.call(method, params.clone(), Duration::from_secs(seconds));
		match result {
			Ok(value) => {
				if matches!(method, "act" | "keys" | "set" | "call" | "wait_for")
					&& let Some(recording) = self.recording.as_mut()
				{
					recording.push(json!({"method": method, "params": params}));
				}
				Ok(value)
			}
			Err(error) => {
				if error.code == "connection" {
					self.end();
				}
				Err(failure(&error))
			}
		}
	}

	/// Drops the session after a broken connection or an exit.
	fn end(&mut self) {
		if let Some(session) = self.session.take() {
			session.stop();
		}
	}

	fn forward(&mut self, method: &str, params: Value, seconds: u64) -> Output {
		match self.rpc(method, params, seconds) {
			Ok(value) => Output::json(value),
			Err(output) => output,
		}
	}

	fn session_tool(&mut self, args: &Value) -> Output {
		match args["action"].as_str().unwrap_or_default() {
			"start" => self.start(args),
			"attach" => {
				if self.session.is_some() {
					return Output::error("a session is open; stop it first");
				}
				match session::attach(
					args["pid"].as_u64(),
					args["endpoint"].as_str(),
					args["token"].as_str(),
				) {
					Ok(session) => {
						let hello = session.client.hello.clone();
						self.session = Some(session);
						Output::json(json!({"attached": true, "hello": hello}))
					}
					Err(message) => Output::error(message),
				}
			}
			"list" => {
				let found: Vec<Value> = session::scan(&session::owner_folders())
					.into_iter()
					.map(|one| one.info)
					.collect();
				let current = self
					.session
					.as_ref()
					.map(|session| session.endpoint.clone());
				Output::json(json!({"running": found, "current": current}))
			}
			"status" => self.status(),
			"stop" => match self.session.take() {
				Some(session) => Output::text(session.stop()),
				None => Output::text("no session was open"),
			},
			other => Output::error(format!(
				"action {other:?}: use start, attach, list, status or stop"
			)),
		}
	}

	fn start(&mut self, args: &Value) -> Output {
		if self.session.is_some() {
			return Output::error("a session is already open; stop it first");
		}
		let Some(command) = args["command"].as_str() else {
			return Output::error("start needs a command: the binary to launch");
		};
		let xvfb = args["display"].as_str() == Some("xvfb") || args["headless"] == json!(false);
		let size = args["size"]
			.as_array()
			.and_then(|size| Some((size.first()?.as_f64()?, size.get(1)?.as_f64()?)));
		let scale = args["scale"].as_f64().unwrap_or(1.0);
		if scale != 1.0 && scale != 2.0 {
			return Output::error("scale is 1 or 2");
		}
		let env = args["env"]
			.as_object()
			.map(|map| {
				map.iter()
					.filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_string())))
					.collect()
			})
			.unwrap_or_default();
		let params = StartParams {
			command: command.to_string(),
			args: args["args"]
				.as_array()
				.map(|list| {
					list.iter()
						.filter_map(|arg| arg.as_str().map(str::to_string))
						.collect()
				})
				.unwrap_or_default(),
			env,
			cwd: args["cwd"].as_str().map(str::to_string),
			xvfb,
			size,
			scale,
			ready: Duration::from_millis(args["ready_timeout_ms"].as_u64().unwrap_or(20_000)),
		};
		match session::start(&params) {
			Ok(session) => {
				let hello = session.client.hello.clone();
				let display = session.owned.as_ref().map(|owned| owned.display);
				self.session = Some(session);
				if let (false, Some((width, height))) = (xvfb, size)
					&& let Err(error) = self.rpc("set", json!({"size": [width, height]}), 30)
				{
					return error;
				}
				Output::json(json!({"started": true, "display": display, "hello": hello}))
			}
			Err(message) => Output::error(message),
		}
	}

	fn status(&mut self) -> Output {
		let Some(session) = self.session.as_mut() else {
			return Output::json(json!({"open": false}));
		};
		let owned = session.owned.as_mut().map(|owned| {
			json!({
				"command": owned.command, "display": owned.display, "alive": owned.alive(),
				"stdout_lines": owned.stdout.lock().map(|ring| ring.last()).unwrap_or(0),
				"stderr_lines": owned.stderr.lock().map(|ring| ring.last()).unwrap_or(0),
			})
		});
		let endpoint = session.endpoint.clone();
		let hello = session.client.hello.clone();
		let windows = self.rpc("windows", json!({}), 10).ok();
		Output::json(json!({
			"open": true, "endpoint": endpoint, "launched_here": owned.is_some(),
			"owned": owned, "app": hello, "windows": windows,
			"recording": self.recording.is_some(),
		}))
	}

	fn record(&mut self, args: &Value) -> Output {
		match args["action"].as_str().unwrap_or_default() {
			"start" => {
				self.recording = Some(Vec::new());
				Output::text("recording")
			}
			"stop" => {
				let Some(recording) = self.recording.take() else {
					return Output::error("not recording");
				};
				let count = recording.len();
				let text = serde_json::to_string_pretty(&recording).unwrap_or_default();
				match args["file_path"].as_str() {
					Some(path) => match write(path, text.as_bytes()) {
						Ok(path) => {
							Output::text(format!("wrote {count} steps to {}", path.display()))
						}
						Err(message) => Output::error(message),
					},
					None => Output::text(text),
				}
			}
			other => Output::error(format!("action {other:?}: use start or stop")),
		}
	}

	fn screenshot(&mut self, args: &Value) -> Output {
		let mut params = pick(args, &["window", "scale", "include_popups"]);
		params["max_width"] = args.get("max_width").cloned().unwrap_or(json!(1600));
		if let Some(target) = args.get("target") {
			params["region"] = target.clone();
		} else if let Some(region) = args.get("region") {
			params["region"] = region.clone();
		}
		let reply = match self.rpc("screenshot", params, 60) {
			Ok(reply) => reply,
			Err(output) => return output,
		};
		let (width, height) = (
			reply["width"].as_u64().unwrap_or(0),
			reply["height"].as_u64().unwrap_or(0),
		);
		let data = reply["png_base64"].as_str().unwrap_or_default().to_string();
		match args["file_path"].as_str() {
			Some(path) => {
				let Some(bytes) = b64::decode(&data) else {
					return Output::error("the app sent a picture that is not base64");
				};
				match write(path, &bytes) {
					Ok(path) => {
						Output::text(format!("saved {width}x{height} to {}", path.display()))
					}
					Err(message) => Output::error(message),
				}
			}
			None => Output {
				content: vec![
					Content::Text(format!("{width}x{height} px")),
					Content::Image(data),
				],
				is_error: false,
			},
		}
	}

	fn tree(&mut self, args: &Value) -> Output {
		let json_format = args["format"].as_str() == Some("json");
		let mut params = pick(args, &["window", "root", "depth", "format"]);
		if params["format"].is_null() {
			params["format"] = json!("text");
		}
		match self.rpc("tree", params, 30) {
			Ok(mut reply) => {
				if json_format {
					if args["include_bounds"] == json!(false)
						&& let Some(nodes) = reply["nodes"].as_array_mut()
					{
						for node in nodes {
							if let Some(map) = node.as_object_mut() {
								map.remove("bounds");
							}
						}
					}
					Output::json(reply)
				} else {
					Output::text(reply["text"].as_str().unwrap_or_default())
				}
			}
			Err(output) => output,
		}
	}

	fn interact(&mut self, args: &Value) -> Output {
		let mut params = pick(
			args,
			&[
				"action",
				"target",
				"steps",
				"dx",
				"dy",
				"value",
				"modifiers",
				"force",
				"window",
			],
		);
		if params["target"].is_null()
			&& let (Some(x), Some(y)) = (args.get("x"), args.get("y"))
		{
			params["target"] = json!({"x": x, "y": y});
		}
		if let Some(to) = args.get("to") {
			params["to"] = to.clone();
		} else if let (Some(x), Some(y)) = (args.get("to_x"), args.get("to_y")) {
			params["to"] = json!({"x": x, "y": y});
		}
		self.forward("act", params, 60)
	}

	fn read_logs(&mut self, args: &Value) -> Output {
		let source = args["source"].as_str().unwrap_or("all");
		let limit = args["lines"].as_u64().unwrap_or(200) as usize;
		let contains = args["contains"].as_str();
		let since = args["since"].as_u64().unwrap_or(0);
		let mut out = Map::new();
		if matches!(source, "app" | "all") {
			let params = json!({
				"since": args.get("since"), "level": args.get("level"),
				"contains": args.get("contains"), "limit": limit,
			});
			match self.rpc("logs", strip_nulls(params), 30) {
				Ok(reply) => {
					out.insert("app".into(), reply);
				}
				Err(output) => return output,
			}
		}
		let Some(session) = self.session.as_ref() else {
			return Output::json(Value::Object(out));
		};
		if let Some(owned) = &session.owned {
			for (name, ring) in [("stdout", &owned.stdout), ("stderr", &owned.stderr)] {
				if source == name || source == "all" {
					let lines = ring
						.lock()
						.map(|ring| ring.read(since, contains, limit))
						.unwrap_or_default();
					let next = lines.last().map_or(since, |(number, _)| *number);
					out.insert(
						name.into(),
						json!({
							"lines": lines.into_iter().map(|(n, l)| json!({"n": n, "text": l})).collect::<Vec<_>>(),
							"next": next,
						}),
					);
				}
			}
		} else if matches!(source, "stdout" | "stderr") {
			return Output::error("this app was not launched here, so its output is not captured");
		}
		Output::json(Value::Object(out))
	}

	fn query(&mut self, args: &Value) -> Output {
		let mut query = pick(args, &["select", "fields", "sort", "limit", "expect"]);
		if query["select"].is_null() {
			return Output::error("query needs select");
		}
		query = strip_nulls(query);
		let mut params = json!({"query": query});
		if let Some(window) = args.get("window") {
			params["window"] = window.clone();
		}
		self.forward("query", params, 30)
	}

	fn batch(&mut self, args: &Value) -> Output {
		let mut params = pick(args, &["steps", "stop_on_failure", "shots", "timeout_ms"]);
		let dir = match args["shots_dir"].as_str() {
			Some(dir) => match paths::resolve_for_write(dir, &paths::write_roots()) {
				Ok(dir) => Some(dir),
				Err(message) => return Output::error(message),
			},
			None => None,
		};
		let seconds = args["timeout_ms"].as_u64().unwrap_or(60_000) / 1000 + 20;
		let mut reply = match self.rpc("batch", params.take(), seconds) {
			Ok(reply) => reply,
			Err(output) => return output,
		};
		// The server writes pictures itself, so the app never needs to know where they go.
		if let Some(dir) = dir {
			if let Err(error) = std::fs::create_dir_all(&dir) {
				return Output::error(format!("{}: {error}", dir.display()));
			}
			if let Some(shots) = reply["shots"].as_array_mut() {
				for shot in shots {
					let Some(data) = shot["png_base64"].as_str() else {
						continue;
					};
					let name = shot["name"].as_str().unwrap_or("shot").to_string();
					let Some(bytes) = b64::decode(data) else {
						continue;
					};
					let file = dir.join(format!("{name}.png"));
					if std::fs::write(&file, bytes).is_ok()
						&& let Some(map) = shot.as_object_mut()
					{
						map.remove("png_base64");
						map.insert("path".into(), json!(file.display().to_string()));
					}
				}
			}
		}
		Output::json(reply)
	}
}

fn write(path: &str, bytes: &[u8]) -> Result<PathBuf, String> {
	let real = paths::resolve_for_write(path, &paths::write_roots())?;
	if let Some(parent) = real.parent() {
		std::fs::create_dir_all(parent)
			.map_err(|error| format!("{}: {error}", parent.display()))?;
	}
	std::fs::write(&real, bytes).map_err(|error| format!("{}: {error}", real.display()))?;
	Ok(real)
}

/// The listed keys of `args` that are present.
fn pick(args: &Value, keys: &[&str]) -> Value {
	let mut out = Map::new();
	for key in keys {
		if let Some(value) = args.get(*key).filter(|value| !value.is_null()) {
			out.insert((*key).to_string(), value.clone());
		}
	}
	Value::Object(out)
}

fn strip_nulls(value: Value) -> Value {
	match value {
		Value::Object(map) => Value::Object(
			map.into_iter()
				.filter(|(_, value)| !value.is_null())
				.collect(),
		),
		other => other,
	}
}

fn failure(error: &CallError) -> Output {
	let mut text = format!("{}: {}", error.code, error.message);
	if !error.data.is_null() {
		text.push('\n');
		text.push_str(&serde_json::to_string_pretty(&error.data).unwrap_or_default());
	}
	Output::error(text)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn there_are_seventeen_tools_each_with_the_shared_definitions() {
		let tools = list();
		let tools = tools.as_array().expect("a list");
		assert_eq!(tools.len(), 17);
		for tool in tools {
			assert!(
				tool["name"]
					.as_str()
					.expect("a name")
					.starts_with("lintel_")
			);
			assert!(tool["inputSchema"]["$defs"]["Selector"].is_object());
		}
	}

	#[test]
	fn images_are_pulled_out_of_a_reply() {
		let output = Output::json(json!({"shots": [{"name": "a", "png_base64": "AAAA"}]}));
		assert_eq!(output.content.len(), 2);
		assert_eq!(output.content[1], Content::Image("AAAA".into()));
		let Content::Text(text) = &output.content[0] else {
			panic!("text first");
		};
		assert!(!text.contains("AAAA"));
	}

	#[test]
	fn a_call_with_no_session_says_how_to_start_one() {
		let mut state = State::default();
		let output = state.call("lintel_tree", &json!({}));
		assert!(output.is_error);
		let Content::Text(text) = &output.content[0] else {
			panic!("text");
		};
		assert!(text.contains("lintel_session"));
	}
}
