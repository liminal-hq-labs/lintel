// Typed batches: a closed list of steps run in one call.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Typed batches.
//!
//! A batch answers "do something complex in one call" without a scripting language. Its steps are
//! a closed enum, run in order on the UI thread, each mutating step settling before the next.
//! `for_each` (over a query's matches) and `repeat` are the only control flow, bounded, with no
//! variables beyond the current item. The batch stops at the first failure, and then returns a
//! picture of the window and its tree as text, so the caller sees why.
//!
//! Limits: 500 steps after expansion, 50 screenshots, 60 s unless the call says otherwise (at
//! most 10 minutes), and 50 iterations of a `for_each` unless it says less.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::dispatch::Driver;
use crate::protocol::{
	Act, Bounds, Condition, DriveError, ErrorCode, Keys, NodeInfo, Region, Selector, SetParams,
	ShotParams, Target,
};
use crate::query::Query;
use crate::shot::{Shot, base64};
use crate::target::DriveTarget;

/// The most steps a batch runs, counted after loops are expanded.
pub const MAX_STEPS: usize = 500;

/// The most screenshots a batch returns.
pub const MAX_SHOTS: usize = 50;

/// The longest a batch may run.
pub const MAX_BATCH_MS: u64 = 600_000;

/// The default for a batch's time limit.
pub const DEFAULT_BATCH_MS: u64 = 60_000;

/// The most iterations of a `for_each`.
pub const MAX_FOR_EACH: usize = 50;

/// When screenshots are taken.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShotsMode {
	/// Only of the failing step.
	OnFailure,
	/// After every step.
	Each,
	/// The `screenshot` steps, and the failure.
	#[default]
	Named,
	/// Never.
	None,
}

fn yes() -> bool {
	true
}

/// The parameters of `batch`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchParams {
	/// The steps.
	pub steps: Vec<Step>,
	/// Stop at the first failure (the default). When off, later steps still run.
	#[serde(default = "yes")]
	pub stop_on_failure: bool,
	/// When screenshots are taken.
	#[serde(default)]
	pub shots: ShotsMode,
	/// Write the pictures here, under the temporary folder, and return paths instead of data.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub shots_dir: Option<String>,
	/// Give up after this long (60,000 if absent).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub timeout_ms: Option<u64>,
}

/// A `screenshot` step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShotStep {
	/// The picture's name; `{index}`, `{name}` and `{step}` are replaced.
	pub name: String,
	/// The window.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub window: Option<u64>,
	/// Crop to this node.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub target: Option<Selector>,
	/// Crop to this box, in logical pixels.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub region: Option<Bounds>,
	/// 1 or 2.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub scale: Option<f64>,
	/// Scale down to at most this wide.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub max_width: Option<u32>,
}

/// One step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
	/// A pointer or semantic action.
	Act(Box<Act>),
	/// A keyboard action.
	Keys(Box<Keys>),
	/// An app-registered action; the result is kept under `as` when given.
	Call {
		/// The action's name.
		name: String,
		/// Its parameters.
		#[serde(default)]
		params: Value,
		/// A name for the result in the batch's output.
		#[serde(rename = "as", default)]
		name_as: Option<String>,
	},
	/// Wait for a condition.
	WaitFor {
		/// What to wait for.
		condition: Condition,
		/// Give up after this long (5000 if absent).
		#[serde(default)]
		timeout_ms: Option<u64>,
	},
	/// Run a query and keep its result in the batch's results.
	Query {
		/// The query.
		query: Query,
		/// A name for the result.
		#[serde(rename = "as", default)]
		name: Option<String>,
	},
	/// Run a query and fail unless every check passes.
	Assert {
		/// The query.
		query: Query,
	},
	/// A picture.
	Screenshot(ShotStep),
	/// Change the window's environment.
	Set(SetParams),
	/// Run `do` once for each match of `query`, with the match bound to `$as`.
	ForEach {
		/// Which nodes.
		query: Query,
		/// The loop variable's name, used as `$name` in targets.
		#[serde(rename = "as")]
		var: String,
		/// The steps.
		#[serde(rename = "do")]
		steps: Vec<Step>,
		/// At most this many iterations (50 at most).
		#[serde(default)]
		max: Option<usize>,
	},
	/// Run `do` `times` times.
	Repeat {
		/// How many times (at most 50).
		times: u32,
		/// The steps.
		#[serde(rename = "do")]
		steps: Vec<Step>,
	},
}

impl Step {
	fn kind(&self) -> &'static str {
		match self {
			Step::Act(_) => "act",
			Step::Keys(_) => "keys",
			Step::WaitFor { .. } => "wait_for",
			Step::Query { .. } => "query",
			Step::Assert { .. } => "assert",
			Step::Screenshot(_) => "screenshot",
			Step::Set(_) => "set",
			Step::Call { .. } => "call",
			Step::ForEach { .. } => "for_each",
			Step::Repeat { .. } => "repeat",
		}
	}
}

/// The outcome of one step.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StepResult {
	/// The step's number after loops are expanded, from 0.
	pub step: usize,
	/// Where it came from: `2` for the third step, `0[3].1` for the second step in the fourth
	/// iteration of the first.
	pub at: String,
	/// `act`, `query` and so on.
	pub kind: &'static str,
	/// It worked.
	pub ok: bool,
	/// How long it took.
	pub elapsed_ms: u64,
	/// What it returned.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub result: Option<Value>,
	/// Why it failed.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub error: Option<DriveError>,
	/// The name given with `as`.
	#[serde(rename = "as", skip_serializing_if = "Option::is_none")]
	pub name: Option<String>,
}

struct ShotOut {
	step: usize,
	name: String,
	width: u32,
	height: u32,
	data: Option<String>,
	path: Option<String>,
}

#[derive(Clone)]
struct Frame {
	var: String,
	node: NodeInfo,
	index: usize,
}

struct Run<'a> {
	driver: &'a Driver,
	target: &'a mut dyn DriveTarget,
	params: &'a BatchParams,
	dir: Option<PathBuf>,
	started: Instant,
	deadline_ms: u64,
	count: usize,
	results: Vec<StepResult>,
	shots: Vec<ShotOut>,
	failed: Option<usize>,
	failure: Option<Value>,
	used_names: HashMap<String, usize>,
}

/// Runs a batch.
pub fn run(
	driver: &Driver,
	target: &mut dyn DriveTarget,
	params: &BatchParams,
) -> Result<Value, DriveError> {
	let dir = match &params.shots_dir {
		Some(dir) => Some(shots_dir(dir)?),
		None => None,
	};
	let mut run = Run {
		driver,
		target,
		params,
		dir,
		started: Instant::now(),
		deadline_ms: params
			.timeout_ms
			.unwrap_or(DEFAULT_BATCH_MS)
			.min(MAX_BATCH_MS),
		count: 0,
		results: Vec::new(),
		shots: Vec::new(),
		failed: None,
		failure: None,
		used_names: HashMap::new(),
	};
	run.steps(&params.steps, &[], "");
	let ok = run.failed.is_none() && run.results.iter().all(|r| r.ok);
	let shots: Vec<Value> = run
		.shots
		.iter()
		.map(|shot| {
			let mut value = json!({
				"step": shot.step, "name": shot.name, "width": shot.width, "height": shot.height,
			});
			if let Some(data) = &shot.data {
				value["png_base64"] = json!(data);
			}
			if let Some(path) = &shot.path {
				value["path"] = json!(path);
			}
			value
		})
		.collect();
	Ok(json!({
		"ok": ok,
		"failed_at": run.failed,
		"results": run.results,
		"shots": shots,
		"failure": run.failure,
	}))
}

/// A folder under the temporary folder (or `LINTEL_DRIVE_SHOTS_ROOT`) to write pictures in.
fn shots_dir(dir: &str) -> Result<PathBuf, DriveError> {
	let path = Path::new(dir);
	if !path.is_absolute() {
		return Err(DriveError::bad("shots_dir is an absolute path"));
	}
	std::fs::create_dir_all(path)
		.map_err(|error| DriveError::bad(format!("shots_dir {dir}: {error}")))?;
	let real = path
		.canonicalize()
		.map_err(|error| DriveError::bad(format!("shots_dir {dir}: {error}")))?;
	let mut roots: Vec<PathBuf> = vec![std::env::temp_dir()];
	if let Some(extra) = std::env::var_os("LINTEL_DRIVE_SHOTS_ROOT") {
		roots.push(PathBuf::from(extra));
	}
	let allowed = roots
		.iter()
		.filter_map(|root| root.canonicalize().ok())
		.any(|root| real.starts_with(root));
	if allowed {
		Ok(real)
	} else {
		Err(DriveError::bad(
			"shots_dir must be under the temporary folder or LINTEL_DRIVE_SHOTS_ROOT",
		))
	}
}

fn file_safe(text: &str) -> String {
	let mut out = String::new();
	for c in text.chars() {
		let c = if c.is_ascii_alphanumeric() || matches!(c, '.' | '_') {
			c
		} else {
			'-'
		};
		if c == '-' && out.ends_with('-') {
			continue;
		}
		out.push(c);
		if out.len() >= 60 {
			break;
		}
	}
	out.trim_matches(|c| c == '-' || c == '.').to_string()
}

impl Run<'_> {
	fn elapsed_ms(&self) -> u64 {
		u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
	}

	fn stop(&self) -> bool {
		self.failed.is_some() && self.params.stop_on_failure
	}

	fn steps(&mut self, steps: &[Step], frames: &[Frame], at: &str) {
		for (n, step) in steps.iter().enumerate() {
			if self.stop() {
				return;
			}
			let here = if at.is_empty() {
				n.to_string()
			} else {
				format!("{at}.{n}")
			};
			self.step(step, frames, &here);
		}
	}

	fn step(&mut self, step: &Step, frames: &[Frame], at: &str) {
		match step {
			Step::ForEach {
				query,
				var,
				steps,
				max,
			} => {
				self.for_each(query, var, steps, *max, frames, at);
				return;
			}
			Step::Repeat { times, steps } => {
				if *times as usize > MAX_FOR_EACH {
					self.fail_loop(step, at, ErrorCode::TooLarge, "repeat is at most 50 times");
					return;
				}
				for i in 0..*times as usize {
					let inner = Frame {
						var: String::new(),
						node: placeholder(),
						index: i,
					};
					let mut stack = frames.to_vec();
					stack.push(inner);
					self.steps(steps, &stack, &format!("{at}[{i}]"));
					if self.stop() {
						return;
					}
				}
				return;
			}
			_ => {}
		}
		if self.count >= MAX_STEPS {
			self.fail_loop(
				step,
				at,
				ErrorCode::TooLarge,
				"a batch runs at most 500 steps",
			);
			return;
		}
		if self.elapsed_ms() > self.deadline_ms {
			self.fail_loop(step, at, ErrorCode::Timeout, "the batch ran out of time");
			return;
		}
		let number = self.count;
		self.count += 1;
		let started = Instant::now();
		let mut name = None;
		let outcome = self.execute(step, frames, number, &mut name);
		let (ok, result, error) = match outcome {
			Ok(value) => (true, Some(value), None),
			Err((error, value)) => (false, value, Some(error)),
		};
		self.results.push(StepResult {
			step: number,
			at: at.to_string(),
			kind: step.kind(),
			ok,
			elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
			result,
			error,
			name,
		});
		if !ok {
			self.failed.get_or_insert(number);
			if self.failure.is_none() {
				self.capture_failure(number);
			}
		} else if self.params.shots == ShotsMode::Each && !matches!(step, Step::Screenshot(_)) {
			let label = format!("step-{number}");
			let _ = self.shoot(number, &label, &ShotParams::default());
		}
	}

	fn fail_loop(&mut self, step: &Step, at: &str, code: ErrorCode, message: &str) {
		let number = self.count;
		self.count += 1;
		self.results.push(StepResult {
			step: number,
			at: at.to_string(),
			kind: step.kind(),
			ok: false,
			elapsed_ms: 0,
			result: None,
			error: Some(DriveError::new(code, message)),
			name: None,
		});
		self.failed.get_or_insert(number);
		if self.failure.is_none() {
			self.capture_failure(number);
		}
	}

	fn for_each(
		&mut self,
		query: &Query,
		var: &str,
		steps: &[Step],
		max: Option<usize>,
		frames: &[Frame],
		at: &str,
	) {
		let snapshot = match self.driver.snapshot(self.target, None) {
			Ok(snapshot) => snapshot,
			Err(error) => {
				let number = self.count;
				self.count += 1;
				self.results.push(StepResult {
					step: number,
					at: at.to_string(),
					kind: "for_each",
					ok: false,
					elapsed_ms: 0,
					result: None,
					error: Some(error),
					name: None,
				});
				self.failed.get_or_insert(number);
				return;
			}
		};
		let mut matched = snapshot.select(&query.select);
		if query.sort == crate::query::Sort::Reading {
			matched = snapshot.reading_order(matched);
		}
		let limit = query
			.limit
			.unwrap_or(MAX_FOR_EACH)
			.min(max.unwrap_or(MAX_FOR_EACH))
			.min(MAX_FOR_EACH);
		let items: Vec<NodeInfo> = matched.into_iter().take(limit).cloned().collect();
		for (i, node) in items.into_iter().enumerate() {
			let mut stack = frames.to_vec();
			stack.push(Frame {
				var: var.to_string(),
				node,
				index: i,
			});
			self.steps(steps, &stack, &format!("{at}[{i}]"));
			if self.stop() {
				return;
			}
		}
	}

	#[allow(clippy::type_complexity)]
	fn execute(
		&mut self,
		step: &Step,
		frames: &[Frame],
		number: usize,
		name: &mut Option<String>,
	) -> Result<Value, (DriveError, Option<Value>)> {
		let bare = |error: DriveError| (error, None);
		match step {
			Step::Act(act) => {
				let act = bind_act(act, frames).map_err(bare)?;
				self.driver.act(self.target, &act).map_err(bare)
			}
			Step::Keys(keys) => {
				let mut keys = keys.clone();
				if let Some(target) = &keys.target {
					keys.target = Some(bind(target, frames).map_err(bare)?);
				}
				self.driver.keys(self.target, &keys).map_err(bare)
			}
			Step::WaitFor {
				condition,
				timeout_ms,
			} => {
				let value = self
					.driver
					.wait_for(self.target, condition, *timeout_ms)
					.map_err(bare)?;
				if value["met"] == json!(true) {
					Ok(value)
				} else {
					Err((
						DriveError::new(ErrorCode::Timeout, "the condition was not met in time"),
						Some(value),
					))
				}
			}
			Step::Query {
				query,
				name: as_name,
			} => {
				*name = as_name.clone();
				self.driver.query(self.target, query, None).map_err(bare)
			}
			Step::Assert { query } => {
				let value = self.driver.query(self.target, query, None).map_err(bare)?;
				if value["ok"] == json!(true) {
					// A passing assertion reports its checks, not every node it looked at.
					Ok(json!({"ok": true, "count": value["count"], "checks": value["checks"]}))
				} else {
					let failed: Vec<String> = value["checks"]
						.as_array()
						.map(|checks| {
							checks
								.iter()
								.filter(|c| c["ok"] == json!(false))
								.map(|c| {
									format!(
										"{}: {}",
										c["check"].as_str().unwrap_or("?"),
										c["detail"].as_str().unwrap_or("")
									)
								})
								.collect()
						})
						.unwrap_or_default();
					Err((
						DriveError::new(
							ErrorCode::BadRequest,
							format!("assertion failed: {}", failed.join("; ")),
						),
						Some(value),
					))
				}
			}
			Step::Screenshot(shot) => {
				if matches!(self.params.shots, ShotsMode::OnFailure | ShotsMode::None) {
					return Ok(json!({"skipped": true}));
				}
				if self.shots.len() >= MAX_SHOTS {
					return Err(bare(DriveError::new(
						ErrorCode::TooLarge,
						"a batch returns at most 50 screenshots",
					)));
				}
				let item = frames.iter().rev().find(|f| !f.var.is_empty());
				let index = frames.last().map_or(0, |f| f.index);
				let label = shot
					.name
					.replace("{index}", &index.to_string())
					.replace("{step}", &number.to_string())
					.replace(
						"{name}",
						&item.and_then(|f| f.node.name.clone()).unwrap_or_default(),
					);
				let region = match (&shot.target, shot.region) {
					(Some(selector), _) => Some(Region::Node(selector.clone())),
					(None, Some(bounds)) => Some(Region::Box(bounds)),
					(None, None) => None,
				};
				let params = ShotParams {
					window: shot.window,
					region,
					scale: shot.scale,
					max_width: shot.max_width,
					include_popups: None,
				};
				let (width, height, stored) = self.shoot(number, &label, &params).map_err(bare)?;
				Ok(json!({"name": stored, "width": width, "height": height}))
			}
			Step::Set(set) => self.driver.set(self.target, set).map_err(bare),
			Step::Call {
				name: action,
				params,
				name_as,
			} => {
				*name = name_as.clone();
				self.driver
					.call(self.target, action, params.clone())
					.map_err(bare)
			}
			Step::ForEach { .. } | Step::Repeat { .. } => Ok(Value::Null),
		}
	}

	/// Takes a picture and keeps it; returns its size and stored name.
	fn shoot(
		&mut self,
		step: usize,
		label: &str,
		params: &ShotParams,
	) -> Result<(u32, u32, String), DriveError> {
		if self.shots.len() >= MAX_SHOTS {
			return Err(DriveError::new(
				ErrorCode::TooLarge,
				"a batch returns at most 50 screenshots",
			));
		}
		let shot: Shot = self.driver.shot(self.target, params)?;
		let mut stored = file_safe(label);
		if stored.is_empty() {
			stored = format!("shot-{step}");
		}
		let seen = self.used_names.entry(stored.clone()).or_insert(0);
		if *seen > 0 {
			stored = format!("{stored}-{seen}");
		}
		*self.used_names.entry(file_safe(label)).or_insert(0) += 1;
		let (data, path) = match &self.dir {
			Some(dir) => {
				let file = dir.join(format!("{stored}.png"));
				std::fs::write(&file, &shot.png).map_err(|error| {
					DriveError::bad(format!("could not write {}: {error}", file.display()))
				})?;
				(None, Some(file.display().to_string()))
			}
			None => (Some(base64(&shot.png)), None),
		};
		self.shots.push(ShotOut {
			step,
			name: stored.clone(),
			width: shot.width,
			height: shot.height,
			data,
			path,
		});
		Ok((shot.width, shot.height, stored))
	}

	/// On the first failure: a picture (unless pictures are off) and the window's tree as text.
	fn capture_failure(&mut self, number: usize) {
		let tree = self
			.driver
			.snapshot(self.target, None)
			.map(|snapshot| snapshot.text(None, None))
			.unwrap_or_default();
		let mut shot_name = None;
		if self.params.shots != ShotsMode::None {
			shot_name = self
				.shoot(
					number,
					&format!("failure-step-{number}"),
					&ShotParams::default(),
				)
				.ok()
				.map(|(_, _, name)| name);
		}
		self.failure = Some(json!({"step": number, "tree": tree, "shot": shot_name}));
	}
}

fn placeholder() -> NodeInfo {
	NodeInfo {
		id: 0,
		window: 0,
		path: String::new(),
		role: String::new(),
		name: None,
		value: None,
		numeric: None,
		toggled: None,
		level: None,
		disabled: false,
		focused: false,
		visible: false,
		expanded: None,
		live: None,
		actions: Vec::new(),
		bounds: Bounds::default(),
		children: Vec::new(),
		parent: None,
		landmark: None,
	}
}

/// Replaces a `$name` target with the node the loop variable is bound to.
fn bind(target: &Target, frames: &[Frame]) -> Result<Target, DriveError> {
	let Target::Var(text) = target else {
		return Ok(target.clone());
	};
	let name = text.strip_prefix('$').unwrap_or(text);
	let frame = frames
		.iter()
		.rev()
		.find(|frame| frame.var == name)
		.ok_or_else(|| {
			DriveError::bad(format!(
				"no loop variable {text}; use `$name` inside a for_each that binds it"
			))
		})?;
	Ok(Target::Node(Selector {
		id: Some(frame.node.id),
		window: Some(frame.node.window),
		..Selector::default()
	}))
}

fn bind_act(act: &Act, frames: &[Frame]) -> Result<Act, DriveError> {
	let mut act = act.clone();
	if let Some(target) = &act.target {
		act.target = Some(bind(target, frames)?);
	}
	if let Some(to) = &act.to {
		act.to = Some(bind(to, frames)?);
	}
	Ok(act)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn steps_parse_from_the_documented_shapes() {
		let params: BatchParams = serde_json::from_value(json!({
			"shots": "named",
			"steps": [
				{"for_each": {"query": {"select": {"role": "Button"}, "limit": 9}, "as": "page", "do": [
					{"act": {"target": "$page", "action": "click"}},
					{"wait_for": {"condition": {"settled": true, "quiet_ms": 150}, "timeout_ms": 3000}},
					{"assert": {"query": {"select": {"role": "Heading", "level": 1}, "expect": [{"count": {"eq": 1}}]}}},
					{"screenshot": {"name": "page-{index}-{name}"}}
				]}},
				{"repeat": {"times": 2, "do": [{"keys": {"action": "press", "key": "Tab"}}]}},
				{"set": {"size": [800, 600]}},
				{"query": {"query": {"select": {}}, "as": "all"}}
			]
		}))
		.expect("a batch");
		assert_eq!(params.steps.len(), 4);
		assert_eq!(params.shots, ShotsMode::Named);
		assert!(params.stop_on_failure);
	}

	#[test]
	fn an_unknown_step_is_refused() {
		let error =
			serde_json::from_value::<BatchParams>(json!({"steps": [{"eval": {"code": "1"}}]}));
		assert!(error.is_err());
	}

	#[test]
	fn file_names_are_safe() {
		assert_eq!(file_safe("page-3-Use this/now"), "page-3-Use-this-now");
		assert_eq!(file_safe("../../etc/passwd"), "etc-passwd");
		assert_eq!(file_safe("   "), "");
	}

	#[test]
	fn variables_bind_to_the_innermost_frame_of_that_name() {
		let mut node = placeholder();
		node.id = 42;
		node.window = 1;
		let frames = vec![Frame {
			var: "page".into(),
			node,
			index: 3,
		}];
		let bound = bind(&Target::Var("$page".into()), &frames).expect("bound");
		assert!(matches!(bound, Target::Node(Selector { id: Some(42), .. })));
		assert!(bind(&Target::Var("$other".into()), &frames).is_err());
	}
}
