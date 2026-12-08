// Tests of the drive interface over a harness: the dispatcher, queries, batches and screenshots.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A small app (an OK button that counts, a Cancel button that resets and is dimmed at zero, and a
//! name field) driven through [`Harness::drive`]: the same JSON an agent sends. Screenshots are
//! compared with the harness's own frame, pixel for pixel.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::layout::{Padding, Space, column, row};
use lintel_core::task::Task;
use lintel_drive::ErrorCode;
use lintel_drive::shot::decode;
use lintel_i18n::{UiText, msg, t};
use lintel_test::Harness;
use lintel_widgets::button::Button;
use lintel_widgets::label::Label;
use lintel_widgets::text_field::TextField;
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
	Add,
	Reset,
	Name(String),
}

struct Counter {
	count: u32,
	name: String,
}

impl App for Counter {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::Add => self.count += 1,
			Msg::Reset => self.count = 0,
			Msg::Name(name) => self.name = name,
		}
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([
			Label::new(UiText::data(format!("Count: {}", self.count))).into(),
			TextField::new(t(msg::FORMS_NAME), self.name.clone())
				.on_change(Msg::Name)
				.into(),
			row([
				Button::new(t(msg::COMMON_OK)).on_press(Msg::Add).into(),
				Element::from(Button::new(t(msg::COMMON_CANCEL)).on_press(Msg::Reset))
					.disabled(self.count == 0),
			])
			.gap(Space::S2),
		])
		.padding(Padding::all(Space::S4))
		.gap(Space::S3)
	}

	fn title(&self) -> UiText {
		t(msg::COMMON_CLOSE)
	}
}

fn lab() -> Harness<Counter> {
	Harness::builder().size(320.0, 200.0).build(Counter {
		count: 0,
		name: String::new(),
	})
}

fn call(ui: &mut Harness<Counter>, method: &str, params: Value) -> Value {
	ui.drive(json!({"method": method, "params": params}))
		.unwrap_or_else(|error| panic!("{method} failed: {error}"))
}

fn fail(ui: &mut Harness<Counter>, method: &str, params: Value) -> lintel_drive::DriveError {
	ui.drive(json!({"method": method, "params": params}))
		.expect_err("the request is refused")
}

#[test]
fn find_returns_a_node_with_its_box_and_actions() {
	let mut ui = lab();
	let found = call(
		&mut ui,
		"find",
		json!({"selector": {"role": "Button", "name": "OK"}}),
	);
	let node = &found[0];
	assert_eq!(node["role"], "Button");
	assert_eq!(node["disabled"], false);
	assert_eq!(node["visible"], true);
	assert!(
		node["actions"]
			.as_array()
			.expect("actions")
			.iter()
			.any(|a| a == "Click")
	);
	assert!(node["bounds"]["w"].as_f64().expect("width") > 20.0);
	assert!(
		node["path"]
			.as_str()
			.expect("path")
			.ends_with("Button \"OK\"")
	);
}

#[test]
fn a_selector_that_misses_lists_the_names_it_could_have_meant() {
	let mut ui = lab();
	let error = fail(
		&mut ui,
		"find",
		json!({"selector": {"role": "Button", "name": "Okay"}}),
	);
	assert_eq!(error.code, ErrorCode::NotFound);
	let candidates = error.data["candidates"].as_array().expect("candidates");
	assert!(
		candidates.iter().any(|c| c == "Button \"OK\""),
		"{candidates:?}"
	);
	let many = fail(
		&mut ui,
		"act",
		json!({"action": "click", "target": {"role": "Button"}}),
	);
	assert_eq!(many.code, ErrorCode::Ambiguous);
}

#[test]
fn a_click_by_selector_reaches_the_app_and_settles() {
	let mut ui = lab();
	let reply = call(
		&mut ui,
		"act",
		json!({"action": "click", "target": {"role": "Button", "name": "OK"}}),
	);
	assert_eq!(reply["settled"], true);
	assert_eq!(ui.app().count, 1);
	call(
		&mut ui,
		"act",
		json!({"action": "invoke", "target": {"role": "Button", "name": "OK"}}),
	);
	assert_eq!(
		ui.app().count,
		2,
		"invoke is AccessKit's Click, with no pointer path"
	);
	call(
		&mut ui,
		"act",
		json!({"action": "click", "target": {"role": "Button", "name": "Cancel"}}),
	);
	assert_eq!(ui.app().count, 0);
}

#[test]
fn a_disabled_node_refuses_a_click_unless_forced() {
	let mut ui = lab();
	let target = json!({"role": "Button", "name": "Cancel"});
	let error = fail(&mut ui, "act", json!({"action": "click", "target": target}));
	assert_eq!(error.code, ErrorCode::Disabled);
	let forced = call(
		&mut ui,
		"act",
		json!({"action": "click", "target": target, "force": true}),
	);
	assert_eq!(forced["settled"], true);
	assert_eq!(
		ui.app().count,
		0,
		"the click reached a dimmed button and did nothing"
	);
}

#[test]
fn keys_type_into_the_focused_field_and_press_activates() {
	let mut ui = lab();
	call(
		&mut ui,
		"act",
		json!({"action": "focus", "target": {"role": "TextInput"}}),
	);
	call(&mut ui, "keys", json!({"action": "type", "text": "Ada"}));
	assert_eq!(ui.app().name, "Ada");
	call(
		&mut ui,
		"keys",
		json!({"action": "press", "key": "Backspace"}),
	);
	assert_eq!(ui.app().name, "Ad");
	call(&mut ui, "keys", json!({"action": "press", "key": "Tab"}));
	let focused = call(&mut ui, "focus", json!({}));
	assert_eq!(focused["role"], "Button");
	call(&mut ui, "keys", json!({"action": "press", "key": "Enter"}));
	assert_eq!(ui.app().count, 1, "Enter pressed the focused OK button");
	let error = fail(&mut ui, "keys", json!({"action": "press", "key": "Hyper"}));
	assert_eq!(error.code, ErrorCode::BadRequest);
}

#[test]
fn set_value_goes_through_the_semantic_action() {
	let mut ui = lab();
	call(
		&mut ui,
		"act",
		json!({"action": "set_value", "target": {"role": "TextInput"}, "value": "Grace"}),
	);
	assert_eq!(ui.app().name, "Grace");
}

#[test]
fn a_screenshot_is_the_harness_frame_pixel_for_pixel_at_both_scales() {
	let mut ui = lab();
	for scale in [1.0, 2.0] {
		let reply = call(&mut ui, "screenshot", json!({"scale": scale}));
		let bytes = base64_decode(reply["png_base64"].as_str().expect("png"));
		let (width, height, pixels) = decode(&bytes).expect("a png");
		let frame = ui.frame(scale);
		assert_eq!((width, height), (frame.width, frame.height));
		assert_eq!(
			pixels,
			frame.to_straight(),
			"the drive screenshot at {scale}x is the golden frame"
		);
	}
}

#[test]
fn a_screenshot_of_a_node_is_cropped_to_its_box() {
	let mut ui = lab();
	let button = call(
		&mut ui,
		"find",
		json!({"selector": {"role": "Button", "name": "OK"}}),
	);
	let bounds = &button[0]["bounds"];
	let reply = call(
		&mut ui,
		"screenshot",
		json!({"region": {"role": "Button", "name": "OK"}}),
	);
	assert_eq!(
		reply["width"].as_f64().expect("w"),
		bounds["w"].as_f64().expect("w").ceil()
	);
}

#[test]
fn query_checks_the_tree_and_the_batch_reports_the_first_failure_with_a_picture_and_tree() {
	let mut ui = lab();
	let dir = std::env::temp_dir().join(format!("lintel-drive-batch-{}", std::process::id()));
	let reply = call(
		&mut ui,
		"batch",
		json!({"shots": "named", "shots_dir": dir.display().to_string(), "steps": [
			{"assert": {"query": {"select": {"role": "Button"}, "expect": [{"count": {"eq": 2}}, {"aligned": "top"}]}}},
			{"act": {"action": "click", "target": {"role": "Button", "name": "OK"}}},
			{"assert": {"query": {"select": {"role": "Label", "value": "Count: 1"}, "expect": [{"exists": true}]}}},
			{"screenshot": {"name": "after-add"}},
			{"assert": {"query": {"select": {"role": "Button", "name": "Cancel"}, "expect": [{"all": {"disabled": true}}]}}},
			{"act": {"action": "click", "target": {"role": "Button", "name": "Nope"}}},
			{"screenshot": {"name": "never"}}
		]}),
	);
	assert_eq!(reply["ok"], false, "{reply:#}");
	assert_eq!(
		reply["failed_at"], 4,
		"the Cancel button is enabled after one add: {reply:#}"
	);
	let results = reply["results"].as_array().expect("results");
	assert_eq!(results.len(), 5, "the batch stops at the first failure");
	assert!(results[..4].iter().all(|r| r["ok"] == true));
	assert!(
		results[4]["error"]["message"]
			.as_str()
			.expect("message")
			.contains("all"),
		"{:#}",
		results[4]
	);
	assert!(
		reply["failure"]["tree"]
			.as_str()
			.expect("tree")
			.contains("Button name=\"Cancel\"")
	);
	let shots = reply["shots"].as_array().expect("shots");
	let names: Vec<&str> = shots
		.iter()
		.map(|s| s["name"].as_str().expect("name"))
		.collect();
	assert_eq!(names, ["after-add", "failure-step-4"]);
	for shot in shots {
		let path = shot["path"]
			.as_str()
			.expect("a path, since shots_dir was given");
		assert!(
			path.ends_with(".png") && std::path::Path::new(path).exists(),
			"{path}"
		);
	}
	let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn for_each_walks_the_matches_with_a_loop_variable_and_names_pictures_by_item() {
	let mut ui = lab();
	let reply = call(
		&mut ui,
		"batch",
		json!({"steps": [
			{"for_each": {"query": {"select": {"role": "Button"}, "sort": "reading"}, "as": "b", "do": [
				{"act": {"action": "focus", "target": "$b"}},
				{"screenshot": {"name": "button-{index}-{name}", "target": {"role": "Button", "state": {"focused": true}}}}
			]}},
			{"repeat": {"times": 3, "do": [{"act": {"action": "click", "target": {"role": "Button", "name": "OK"}}}]}},
			{"assert": {"query": {"select": {"role": "Label"}, "expect": [{"text": {"field": "value", "equals": "Count: 3"}}]}}}
		]}),
	);
	assert_eq!(reply["ok"], true, "{reply:#}");
	let names: Vec<&str> = reply["shots"]
		.as_array()
		.expect("shots")
		.iter()
		.map(|s| s["name"].as_str().expect("name"))
		.collect();
	assert_eq!(names, ["button-0-OK", "button-1-Cancel"]);
	assert_eq!(
		reply["results"].as_array().expect("results").len(),
		2 * 2 + 3 + 1
	);
	assert_eq!(ui.app().count, 3);
}

#[test]
fn a_batch_obeys_its_limits() {
	let mut ui = lab();
	let click = json!({"act": {"action": "hover", "target": {"x": 1, "y": 1}}});
	let reply = call(
		&mut ui,
		"batch",
		json!({"steps": [{"repeat": {"times": 50, "do": [click, click.clone()]}},
			{"repeat": {"times": 50, "do": [click, click.clone()]}},
			{"repeat": {"times": 50, "do": [click, click.clone()]}},
			{"repeat": {"times": 50, "do": [click, click.clone()]}},
			{"repeat": {"times": 50, "do": [click, click.clone()]}},
			{"repeat": {"times": 50, "do": [click, click.clone()]}}], "shots": "none"}),
	);
	assert_eq!(reply["ok"], false);
	let results = reply["results"].as_array().expect("results");
	assert_eq!(
		results.len(),
		501,
		"500 steps run, then the limit is reported"
	);
	assert_eq!(results[500]["error"]["code"], "too_large");
	let wild = call(
		&mut ui,
		"batch",
		json!({"steps": [{"repeat": {"times": 51, "do": []}}]}),
	);
	assert_eq!(wild["ok"], false);
	assert_eq!(
		wild["results"][0]["error"]["code"], "too_large",
		"a repeat is at most 50 times"
	);
}

#[test]
fn wait_for_sees_a_node_appear_and_reports_a_miss() {
	let mut ui = lab();
	let met = call(
		&mut ui,
		"wait_for",
		json!({"condition": {"node": {"role": "Button", "name": "OK"}, "state": "present"}, "timeout_ms": 100}),
	);
	assert_eq!(met["met"], true);
	assert_eq!(met["node"]["role"], "Button");
	let miss = call(
		&mut ui,
		"wait_for",
		json!({"condition": {"text": "Count: 9"}, "timeout_ms": 64}),
	);
	assert_eq!(miss["met"], false);
	assert!(miss["elapsed_ms"].as_u64().expect("elapsed") >= 64);
	call(
		&mut ui,
		"act",
		json!({"action": "click", "target": {"role": "Button", "name": "OK"}}),
	);
	let text = call(
		&mut ui,
		"wait_for",
		json!({"condition": {"text": "Count: 1"}}),
	);
	assert_eq!(text["met"], true);
	let settled = call(
		&mut ui,
		"wait_for",
		json!({"condition": {"settled": true, "quiet_ms": 48}, "timeout_ms": 500}),
	);
	assert_eq!(settled["met"], true);
	let too_long = fail(
		&mut ui,
		"wait_for",
		json!({"condition": {"text": "x"}, "timeout_ms": 500000}),
	);
	assert_eq!(too_long.code, ErrorCode::BadRequest);
}

#[test]
fn tree_windows_stats_and_set_answer_from_the_harness() {
	let mut ui = lab();
	let windows = call(&mut ui, "windows", json!({}));
	assert_eq!(windows[0]["title"], "Close");
	assert_eq!(windows[0]["width"], 320.0);
	let text = call(&mut ui, "tree", json!({}));
	assert!(
		text["text"]
			.as_str()
			.expect("text")
			.starts_with("Window name=\"Close\"")
	);
	let json_tree = call(&mut ui, "tree", json!({"format": "json", "depth": 1}));
	assert!(json_tree["nodes"].as_array().expect("nodes").len() >= 3);
	let before = call(&mut ui, "stats", json!({}));
	call(
		&mut ui,
		"act",
		json!({"action": "click", "target": {"role": "Button", "name": "OK"}}),
	);
	let after = call(&mut ui, "stats", json!({}));
	assert_eq!(
		after["updates"].as_u64(),
		before["updates"].as_u64().map(|n| n + 1)
	);
	call(
		&mut ui,
		"set",
		json!({"size": [400, 240], "theme": "afterglow-light", "reduced_motion": true}),
	);
	assert_eq!(call(&mut ui, "windows", json!({}))[0]["width"], 400.0);
	let bad = fail(&mut ui, "set", json!({"theme": "plaid"}));
	assert_eq!(bad.code, ErrorCode::BadRequest);
	let node = call(&mut ui, "node_at", json!({"x": 20, "y": 20}));
	assert!(node["bounds"]["w"].as_f64().expect("w") > 0.0);
}

#[test]
fn right_to_left_reading_order_follows_the_locale() {
	let mut ui = Harness::builder()
		.size(320.0, 200.0)
		.locale("ar")
		.build(Counter {
			count: 0,
			name: String::new(),
		});
	assert_eq!(call(&mut ui, "windows", json!({}))[0]["rtl"], true);
	let buttons = call(
		&mut ui,
		"query",
		json!({"query": {"select": {"role": "Button"}, "fields": ["id", "bounds"], "sort": "reading"}}),
	);
	let nodes = buttons["nodes"].as_array().expect("nodes");
	assert_eq!(nodes.len(), 2);
	assert!(
		nodes[0]["bounds"]["x"].as_f64().expect("x") > nodes[1]["bounds"]["x"].as_f64().expect("x"),
		"the first button in reading order is on the right: {nodes:?}"
	);
}

#[test]
fn paths_are_the_same_after_a_rebuild_and_in_another_locale() {
	let paths = |ui: &mut Harness<Counter>| -> Vec<String> {
		let reply = call(
			ui,
			"query",
			json!({"query": {"select": {"role": "Button"}, "fields": ["path"]}}),
		);
		reply["nodes"]
			.as_array()
			.expect("nodes")
			.iter()
			.map(|n| n["path"].as_str().expect("path").to_string())
			.collect()
	};
	let mut ui = lab();
	let first = paths(&mut ui);
	ui.dispatch(Msg::Add).dispatch(Msg::Reset);
	assert_eq!(first, paths(&mut ui), "a rebuild keeps the paths");
	let mut ar = Harness::builder()
		.size(320.0, 200.0)
		.locale("ar")
		.build(Counter {
			count: 0,
			name: String::new(),
		});
	let in_arabic = paths(&mut ar);
	assert_eq!(first.len(), in_arabic.len());
	assert!(
		in_arabic
			.iter()
			.all(|path| path.starts_with("Group/") || !path.contains("OK")),
		"names change with the locale, structure does not: {in_arabic:?}"
	);
}

#[test]
fn logs_hold_what_the_app_pushed() {
	let mut ui = lab();
	lintel_drive::log::push(
		lintel_drive::protocol::LogLevel::Warn,
		"app",
		"build finished (drive test)",
	);
	let reply = call(
		&mut ui,
		"logs",
		json!({"contains": "build finished (drive test)"}),
	);
	assert_eq!(reply["lines"].as_array().expect("lines").len(), 1);
	let wait = call(
		&mut ui,
		"wait_for",
		json!({"condition": {"text": "build finished (drive test)", "in": "logs"}, "timeout_ms": 32}),
	);
	assert_eq!(
		wait["met"], false,
		"wait_for logs only sees lines after it started"
	);
}

/// Standard base64 decoding, for reading screenshots back.
fn base64_decode(text: &str) -> Vec<u8> {
	let value = |c: u8| -> u32 {
		match c {
			b'A'..=b'Z' => u32::from(c - b'A'),
			b'a'..=b'z' => u32::from(c - b'a') + 26,
			b'0'..=b'9' => u32::from(c - b'0') + 52,
			b'+' => 62,
			b'/' => 63,
			_ => 0,
		}
	};
	let bytes = text.as_bytes();
	let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
	for chunk in bytes.chunks(4) {
		let n = chunk.iter().fold(0u32, |n, c| (n << 6) | value(*c));
		let pad = chunk.iter().filter(|c| **c == b'=').count();
		out.push((n >> 16) as u8);
		if pad < 2 {
			out.push((n >> 8) as u8);
		}
		if pad < 1 {
			out.push(n as u8);
		}
	}
	out
}

fn counter_actions() -> lintel_drive::DriveActions<Counter> {
	use lintel_drive::schema::Schema;
	let mut actions = lintel_drive::DriveActions::new();
	actions
		.query(
			"counter.state",
			"The count and the name.",
			Schema::empty_object(),
			|app: &Counter, _: Value| Ok(json!({"count": app.count, "name": app.name})),
		)
		.command(
			"counter.name",
			"Set the name, as typing in the field does.",
			Schema::parse(
				r#"{"type":"object","required":["name"],"properties":{"name":{"type":"string","maxLength":8}}}"#,
			)
			.expect("a schema"),
			|params: Value| Ok(Msg::Name(params["name"].as_str().unwrap_or_default().into())),
		);
	actions
}

#[test]
fn an_app_with_no_actions_lists_none_and_refuses_a_call() {
	let mut ui = lab();
	assert_eq!(call(&mut ui, "actions", json!({})), json!([]));
	let error = fail(&mut ui, "call", json!({"name": "counter.state"}));
	assert_eq!(error.code, ErrorCode::NotFound);
}

#[test]
fn registered_actions_list_query_and_change_the_app_through_update() {
	let mut ui = lab().with_actions(counter_actions());
	let list = call(&mut ui, "actions", json!({}));
	let names: Vec<&str> = list
		.as_array()
		.expect("a list")
		.iter()
		.map(|action| action["name"].as_str().expect("a name"))
		.collect();
	assert_eq!(names, ["counter.state", "counter.name"]);
	assert_eq!(list[0]["kind"], "query");
	assert_eq!(list[1]["kind"], "command");

	let reply = call(
		&mut ui,
		"call",
		json!({"name": "counter.name", "params": {"name": "Ada"}}),
	);
	assert_eq!(reply["ok"], true);
	assert_eq!(reply["settled"], true);
	assert_eq!(ui.app().name, "Ada", "the message went through update");
	let state = call(&mut ui, "call", json!({"name": "counter.state"}));
	assert_eq!(
		state,
		json!({"count": 0, "name": "Ada", "settled": true, "frame": state["frame"]})
	);
}

#[test]
fn bad_parameters_are_refused_before_the_action_runs() {
	let mut ui = lab().with_actions(counter_actions());
	for (params, part) in [
		(json!({}), "\"name\" is required"),
		(json!({"name": 3}), "$.name: expected string"),
		(json!({"name": "far too long"}), "longer than 8"),
		(json!({"name": "a", "extra": 1}), "unknown property"),
	] {
		let error = fail(
			&mut ui,
			"call",
			json!({"name": "counter.name", "params": params}),
		);
		assert_eq!(error.code, ErrorCode::BadRequest);
		assert!(error.message.contains(part), "{}", error.message);
	}
	assert_eq!(ui.app().name, "", "nothing reached update");
	let error = fail(&mut ui, "call", json!({"name": "nope"}));
	assert_eq!(error.code, ErrorCode::NotFound);
	assert_eq!(
		error.data["candidates"],
		json!(["counter.state", "counter.name"])
	);
}

#[test]
fn a_batch_can_call_an_action_and_assert_on_the_result() {
	let mut ui = lab().with_actions(counter_actions());
	let reply = call(
		&mut ui,
		"batch",
		json!({"steps": [
			{"call": {"name": "counter.name", "params": {"name": "Bo"}, "as": "renamed"}},
			{"assert": {"query": {"select": {"role": "TextInput"}, "expect": [{"count": {"min": 1}}]}}}]}),
	);
	assert_eq!(reply["ok"], true, "{reply}");
	assert_eq!(ui.app().name, "Bo");
}
