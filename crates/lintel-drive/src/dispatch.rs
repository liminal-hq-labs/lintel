// The dispatcher: runs one request against a drive target.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The dispatcher.
//!
//! [`Driver::handle`] runs one [`Request`] against a [`DriveTarget`] and returns the JSON result.
//! It runs on the thread that owns the windows, between frames, and settles after every
//! mutating call. There is nothing in it that runs arbitrary code: input becomes
//! [`Event`]s at Lintel's own boundary, or AccessKit actions, and everything else only reads.

use accesskit::Action;
use lintel_core::event::{Event, ImeEvent, Key, KeyEvent, Modifiers, PointerButton};
use lintel_core::geometry::{Point, Vec2};
use serde_json::{Value, json};

use crate::batch;
use crate::log;
use crate::protocol::{
	Act, ActKind, Bounds, Condition, DriveError, ErrorCode, Keys, KeysKind, LogsParams,
	MAIN_WINDOW, MAX_WAIT_MS, ModifierName, NodeInfo, NodeWait, PROTOCOL, Region, Request,
	Selector, SetParams, ShotParams, Target, TextPlace, TreeParams,
};
use crate::query::{self, Query};
use crate::shot::{self, Shot, ShotSpec, base64};
use crate::target::DriveTarget;
use crate::tree::Snapshot;

/// How long a mutating call waits for the app to settle, in milliseconds.
pub const SETTLE_MS: u64 = 250;

/// The step of a settle or wait loop, in milliseconds.
pub const POLL_MS: u64 = 16;

/// What the session file and `hello` say about the app.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionInfo {
	/// The app's id.
	pub app_id: String,
	/// The app's title.
	pub title: String,
	/// Running with no display.
	pub headless: bool,
	/// The process id.
	pub pid: u32,
}

/// Runs requests.
pub struct Driver {
	/// The app.
	pub info: SessionInfo,
}

impl Driver {
	/// A dispatcher for the app `info` describes.
	pub fn new(info: SessionInfo) -> Driver {
		Driver { info }
	}

	/// Runs one request. `hello` is answered here too, but the server checks the token before it
	/// gets this far.
	///
	/// # Errors
	///
	/// A [`DriveError`] with the protocol's code.
	pub fn handle(
		&self,
		target: &mut dyn DriveTarget,
		request: Request,
	) -> Result<Value, DriveError> {
		match request {
			Request::Hello { .. } => Ok(json!({
				"protocol": PROTOCOL,
				"app_id": self.info.app_id,
				"title": self.info.title,
				"pid": self.info.pid,
				"headless": self.info.headless,
				"windows": target.windows(),
			})),
			Request::Windows {} => Ok(json!(target.windows())),
			Request::Tree(params) => self.tree(target, &params),
			Request::Find { selector, all } => {
				let snapshot = self.snapshot(target, selector.window)?;
				let matched = snapshot.select(&selector);
				if matched.is_empty() {
					return Err(snapshot.not_found(&selector));
				}
				let count = if all { matched.len() } else { 1 };
				Ok(json!(matched.into_iter().take(count).collect::<Vec<_>>()))
			}
			Request::NodeAt { x, y, window } => {
				let snapshot = self.snapshot(target, window)?;
				snapshot
					.node_at(x, y)
					.map(|node| json!(node))
					.ok_or_else(|| {
						DriveError::new(ErrorCode::NotFound, format!("no node at ({x}, {y})"))
					})
			}
			Request::Focus { window } => {
				let snapshot = self.snapshot(target, window)?;
				snapshot
					.focused()
					.map(|node| json!(node))
					.ok_or_else(|| DriveError::new(ErrorCode::NotFound, "nothing has the focus"))
			}
			Request::Act(act) => self.act(target, &act),
			Request::Keys(keys) => self.keys(target, &keys),
			Request::Screenshot(params) => {
				let shot = self.shot(target, &params)?;
				Ok(
					json!({"width": shot.width, "height": shot.height, "png_base64": base64(&shot.png)}),
				)
			}
			Request::WaitFor {
				condition,
				timeout_ms,
			} => self.wait_for(target, &condition, timeout_ms),
			Request::Logs(params) => Ok(logs(&params)),
			Request::Stats { window, reset } => self.stats(target, window, reset),
			Request::Set(params) => self.set(target, &params),
			Request::Query { query, window } => self.query(target, &query, window),
			Request::Batch(params) => batch::run(self, target, &params),
			Request::Actions {} => Ok(json!(target.actions())),
			Request::Call { name, params } => self.call(target, &name, params),
			Request::Bye { quit } => {
				if quit {
					target.quit();
				}
				Ok(json!({}))
			}
		}
	}

	/// Runs an app-registered action and settles, because a command is a message through
	/// `update` like a click.
	///
	/// # Errors
	///
	/// See [`DriveTarget::call_action`].
	pub fn call(
		&self,
		target: &mut dyn DriveTarget,
		name: &str,
		params: Value,
	) -> Result<Value, DriveError> {
		let mut result = target.call_action(name, params)?;
		let settled = self.settle(target);
		if let Some(map) = result.as_object_mut() {
			map.insert("settled".into(), json!(settled));
			map.insert("frame".into(), json!(target.frame()));
		}
		Ok(result)
	}

	/// The tree of a window, converted for queries.
	///
	/// # Errors
	///
	/// `no_window` when there is no such window.
	pub fn snapshot(
		&self,
		target: &mut dyn DriveTarget,
		window: Option<u64>,
	) -> Result<Snapshot, DriveError> {
		let id = window.unwrap_or(MAIN_WINDOW);
		let info = target
			.windows()
			.into_iter()
			.find(|info| info.window == id)
			.ok_or_else(|| DriveError::new(ErrorCode::NoWindow, format!("no window {id}")))?;
		let update = target.accessibility(id).ok_or_else(|| {
			DriveError::new(ErrorCode::NoWindow, format!("window {id} has no tree"))
		})?;
		Ok(Snapshot::build(
			id,
			&update,
			info.scale,
			info.width,
			info.height,
			info.rtl,
		))
	}

	fn tree(&self, target: &mut dyn DriveTarget, params: &TreeParams) -> Result<Value, DriveError> {
		let snapshot = self.snapshot(target, params.window)?;
		let root = match &params.root {
			Some(selector) => Some(snapshot.one(selector)?.id),
			None => None,
		};
		if params.format.as_deref() == Some("json") {
			let start = root.or_else(|| snapshot.nodes.first().map(|n| n.id));
			let mut nodes: Vec<&NodeInfo> = Vec::new();
			if let Some(start) = start {
				collect(&snapshot, start, 0, params.depth, &mut nodes);
			}
			Ok(json!({"window": snapshot.window, "nodes": nodes}))
		} else {
			Ok(json!({"window": snapshot.window, "text": snapshot.text(root, params.depth)}))
		}
	}

	/// Runs a query.
	///
	/// # Errors
	///
	/// `no_window`.
	pub fn query(
		&self,
		target: &mut dyn DriveTarget,
		query: &Query,
		window: Option<u64>,
	) -> Result<Value, DriveError> {
		let window = query.select.window.or(window);
		let snapshot = self.snapshot(target, window)?;
		let order = if query.expect.iter().any(|check| check.focus_order.is_some()) {
			target.focus_order(snapshot.window)
		} else {
			Vec::new()
		};
		Ok(json!(query::run(query, &snapshot, &order)))
	}

	/// Applies a change of environment and settles.
	///
	/// # Errors
	///
	/// A `bad_request` the target gave.
	pub fn set(
		&self,
		target: &mut dyn DriveTarget,
		params: &SetParams,
	) -> Result<Value, DriveError> {
		target.set(params)?;
		let settled = self.settle(target);
		Ok(json!({"settled": settled, "frame": target.frame()}))
	}

	/// Pumps until the target settles, up to [`SETTLE_MS`]; whether it did.
	pub fn settle(&self, target: &mut dyn DriveTarget) -> bool {
		target.pump();
		let mut waited = 0;
		while !target.is_settled() {
			if waited >= SETTLE_MS {
				return false;
			}
			target.idle(POLL_MS);
			waited += POLL_MS;
		}
		true
	}

	/// A picture of a window.
	///
	/// # Errors
	///
	/// See [`shot::take`], and `not_found` for a region node that is missing.
	pub fn shot(
		&self,
		target: &mut dyn DriveTarget,
		params: &ShotParams,
	) -> Result<Shot, DriveError> {
		target.pump();
		let window = params.window.unwrap_or(MAIN_WINDOW);
		let scale = params.scale.unwrap_or(1.0);
		let region = match &params.region {
			None => None,
			Some(Region::Box(bounds)) => Some(*bounds),
			Some(Region::Node(selector)) => {
				let snapshot = self.snapshot(target, selector.window.or(Some(window)))?;
				Some(snapshot.first(selector)?.bounds)
			}
		};
		let popups = params.include_popups.unwrap_or(true);
		let drawing = target
			.drawing(window, scale, popups)
			.ok_or_else(|| DriveError::new(ErrorCode::NoWindow, format!("no window {window}")))?;
		shot::take(
			&drawing,
			&ShotSpec {
				scale,
				region,
				max_width: params.max_width,
				popups,
			},
		)
	}

	fn resolve(
		&self,
		target: &mut dyn DriveTarget,
		what: &Target,
		window: Option<u64>,
		force: bool,
		input: bool,
	) -> Result<Resolved, DriveError> {
		match what {
			Target::Point { x, y } => Ok(Resolved {
				window: window.unwrap_or(MAIN_WINDOW),
				x: *x,
				y: *y,
				node: None,
			}),
			Target::Var(name) => Err(DriveError::bad(format!(
				"{name} is a loop variable; it only means something inside a for_each"
			))),
			Target::Node(selector) => {
				let window = selector.window.or(window);
				let snapshot = self.snapshot(target, window)?;
				let node = snapshot.one(selector)?.clone();
				if input && node.disabled && !force {
					return Err(DriveError::with(
						ErrorCode::Disabled,
						format!("{} is disabled; pass force to try anyway", node.path),
						json!({"path": node.path}),
					));
				}
				if input && !node.visible {
					return Err(DriveError::bad(format!(
						"{} is not visible in the window; scroll it into view first",
						node.path
					)));
				}
				let (x, y) = node.bounds.centre();
				Ok(Resolved {
					window: snapshot.window,
					x,
					y,
					node: Some(node),
				})
			}
		}
	}

	/// Runs a pointer or semantic action.
	///
	/// # Errors
	///
	/// `not_found`, `ambiguous`, `disabled`, `no_window` or `bad_request`.
	pub fn act(&self, target: &mut dyn DriveTarget, act: &Act) -> Result<Value, DriveError> {
		let force = act.force;
		let mods = modifiers_of(&act.modifiers);
		let need_target = || {
			act.target
				.as_ref()
				.ok_or_else(|| DriveError::bad(format!("{:?} needs a target", act.action)))
		};
		let sent = |ok: bool, window: u64| {
			if ok {
				Ok(())
			} else {
				Err(DriveError::new(
					ErrorCode::NoWindow,
					format!("no window {window}"),
				))
			}
		};
		match act.action {
			ActKind::Leave => {
				let window = act.window.unwrap_or(MAIN_WINDOW);
				sent(target.event(window, Event::PointerLeft), window)?;
			}
			ActKind::Focus | ActKind::Invoke | ActKind::SetValue => {
				let input = act.action == ActKind::Invoke;
				let at = self.resolve(target, need_target()?, act.window, force, input)?;
				let node = at.node.as_ref().ok_or_else(|| {
					DriveError::bad("a semantic action needs a node, not a point")
				})?;
				let (action, value) = match act.action {
					ActKind::Focus => (Action::Focus, None),
					ActKind::Invoke => (Action::Click, None),
					_ => (
						Action::SetValue,
						Some(
							act.value
								.clone()
								.ok_or_else(|| DriveError::bad("set_value needs a value"))?,
						),
					),
				};
				sent(
					target.access_action(at.window, node.id, action, value),
					at.window,
				)?;
			}
			kind => {
				let pointer = !matches!(kind, ActKind::Hover | ActKind::Scroll);
				let at = self.resolve(target, need_target()?, act.window, force, pointer)?;
				let window = at.window;
				let pos = Point::new(at.x, at.y);
				if mods != Modifiers::NONE {
					sent(target.event(window, Event::ModifiersChanged(mods)), window)?;
				}
				let mut send = |event: Event| sent(target.event(window, event), window);
				match kind {
					ActKind::Hover => send(Event::PointerMoved { pos })?,
					ActKind::Press => {
						send(Event::PointerMoved { pos })?;
						send(Event::PointerPressed {
							pos,
							button: PointerButton::Primary,
						})?;
					}
					ActKind::Release => send(Event::PointerReleased {
						pos,
						button: PointerButton::Primary,
					})?,
					ActKind::Click
					| ActKind::DoubleClick
					| ActKind::RightClick
					| ActKind::MiddleClick => {
						let (button, times) = match kind {
							ActKind::RightClick => (PointerButton::Secondary, 1),
							ActKind::MiddleClick => (PointerButton::Middle, 1),
							ActKind::DoubleClick => (PointerButton::Primary, 2),
							_ => (PointerButton::Primary, 1),
						};
						send(Event::PointerMoved { pos })?;
						for _ in 0..times {
							send(Event::PointerPressed { pos, button })?;
							send(Event::PointerReleased { pos, button })?;
						}
					}
					ActKind::Scroll => {
						send(Event::PointerMoved { pos })?;
						send(Event::Wheel {
							pos,
							delta: Vec2::new(act.dx.unwrap_or(0.0), act.dy.unwrap_or(0.0)),
						})?;
					}
					_ => {
						// Drag: press, move in steps, release.
						let to = act
							.to
							.as_ref()
							.ok_or_else(|| DriveError::bad("a drag needs `to`"))?;
						let end = self.resolve(target, to, Some(window), true, false)?;
						let steps = act.steps.unwrap_or(8).clamp(1, 100);
						let end_pos = Point::new(end.x, end.y);
						let mut send = |event: Event| sent(target.event(window, event), window);
						send(Event::PointerMoved { pos })?;
						send(Event::PointerPressed {
							pos,
							button: PointerButton::Primary,
						})?;
						for step in 1..=steps {
							let t = f64::from(step) / f64::from(steps);
							send(Event::PointerMoved {
								pos: Point::new(
									pos.x + (end_pos.x - pos.x) * t,
									pos.y + (end_pos.y - pos.y) * t,
								),
							})?;
						}
						send(Event::PointerReleased {
							pos: end_pos,
							button: PointerButton::Primary,
						})?;
					}
				}
				if mods != Modifiers::NONE {
					sent(
						target.event(window, Event::ModifiersChanged(Modifiers::NONE)),
						window,
					)?;
				}
			}
		}
		let settled = self.settle(target);
		Ok(json!({"settled": settled, "frame": target.frame()}))
	}

	/// Runs a keyboard action.
	///
	/// # Errors
	///
	/// `bad_request` for an unknown key, and the errors of resolving the target.
	pub fn keys(&self, target: &mut dyn DriveTarget, keys: &Keys) -> Result<Value, DriveError> {
		let window = keys.window.unwrap_or(MAIN_WINDOW);
		if let Some(what) = &keys.target {
			let at = self.resolve(target, what, keys.window, false, false)?;
			if let Some(node) = &at.node {
				target.access_action(at.window, node.id, Action::Focus, None);
			}
		}
		let mods = modifiers_of(&keys.modifiers);
		let ok = |sent: bool| {
			if sent {
				Ok(())
			} else {
				Err(DriveError::new(
					ErrorCode::NoWindow,
					format!("no window {window}"),
				))
			}
		};
		let repeat = keys.repeat.unwrap_or(1).clamp(1, 200);
		let key = || -> Result<Key, DriveError> {
			parse_key(
				keys.key
					.as_deref()
					.ok_or_else(|| DriveError::bad("this needs a `key`"))?,
			)
		};
		if mods != Modifiers::NONE && keys.action != KeysKind::Type {
			ok(target.event(window, Event::ModifiersChanged(mods)))?;
		}
		for _ in 0..repeat {
			match keys.action {
				KeysKind::Type => {
					let text = keys
						.text
						.as_deref()
						.ok_or_else(|| DriveError::bad("type needs `text`"))?;
					for character in text.chars() {
						let character = character.to_string();
						let down = KeyEvent::typed(&character);
						let up = KeyEvent {
							pressed: false,
							text: None,
							..down.clone()
						};
						ok(target.event(window, Event::Key(down)))?;
						ok(target.event(window, Event::Key(up)))?;
					}
				}
				KeysKind::Press => {
					let down = KeyEvent::press(key()?).with(mods);
					let up = KeyEvent {
						pressed: false,
						..down.clone()
					};
					ok(target.event(window, Event::Key(down)))?;
					ok(target.event(window, Event::Key(up)))?;
				}
				KeysKind::Down => {
					ok(target.event(window, Event::Key(KeyEvent::press(key()?).with(mods))))?
				}
				KeysKind::Up => {
					let up = KeyEvent {
						pressed: false,
						..KeyEvent::press(key()?).with(mods)
					};
					ok(target.event(window, Event::Key(up)))?;
				}
				KeysKind::Commit => {
					let text = keys
						.text
						.clone()
						.ok_or_else(|| DriveError::bad("commit needs `text`"))?;
					ok(target.event(window, Event::Ime(ImeEvent::Commit(text))))?;
				}
			}
		}
		if mods != Modifiers::NONE && keys.action != KeysKind::Type {
			ok(target.event(window, Event::ModifiersChanged(Modifiers::NONE)))?;
		}
		let settled = self.settle(target);
		Ok(json!({"settled": settled, "frame": target.frame()}))
	}

	/// Waits for a condition, pumping the app meanwhile.
	///
	/// # Errors
	///
	/// `bad_request` for a wait over the limit; a miss is `Ok` with `met: false`.
	pub fn wait_for(
		&self,
		target: &mut dyn DriveTarget,
		condition: &Condition,
		timeout_ms: Option<u64>,
	) -> Result<Value, DriveError> {
		let timeout = timeout_ms.unwrap_or(5000);
		if timeout > MAX_WAIT_MS {
			return Err(DriveError::bad("a wait is at most 120,000 ms"));
		}
		let log_start = log::read(None, None, None, 0).1;
		let (mut elapsed, mut quiet) = (0u64, 0u64);
		loop {
			target.pump();
			let (met, node) = self.check(target, condition, log_start, &mut quiet)?;
			if met {
				let mut reply = json!({"met": true, "elapsed_ms": elapsed, "node": node});
				if let Condition::StampAtLeast { stamp_at_least } = condition {
					reply["frame_record"] = json!(log::first_stamped(*stamp_at_least));
				}
				return Ok(reply);
			}
			if elapsed >= timeout {
				return Ok(json!({"met": false, "elapsed_ms": elapsed}));
			}
			target.idle(POLL_MS);
			elapsed += POLL_MS;
		}
	}

	fn check(
		&self,
		target: &mut dyn DriveTarget,
		condition: &Condition,
		log_start: u64,
		quiet: &mut u64,
	) -> Result<(bool, Option<NodeInfo>), DriveError> {
		match condition {
			Condition::Node { node, state } => {
				let snapshot = self.snapshot(target, node.window)?;
				let found = snapshot.select(node);
				let first = found.first().map(|n| (*n).clone());
				let met = match state {
					NodeWait::Present => !found.is_empty(),
					NodeWait::Absent => found.is_empty(),
					NodeWait::Enabled => found.iter().any(|n| !n.disabled),
					NodeWait::Focused => found.iter().any(|n| n.focused),
				};
				Ok((met, first))
			}
			Condition::Text { text, place } => match place {
				TextPlace::Logs => Ok((
					!log::read(Some(log_start), None, Some(text), 1).0.is_empty(),
					None,
				)),
				TextPlace::Tree | TextPlace::Live => {
					let snapshot = self.snapshot(target, None)?;
					let live_only = *place == TextPlace::Live;
					let hit = snapshot
						.nodes
						.iter()
						.filter(|n| !live_only || n.live.is_some())
						.find(|n| {
							n.name.as_deref().is_some_and(|t| t.contains(text.as_str()))
								|| n.value
									.as_deref()
									.is_some_and(|t| t.contains(text.as_str()))
						})
						.cloned();
					Ok((hit.is_some(), hit))
				}
			},
			Condition::Settled { quiet_ms, .. } => {
				if target.is_settled() {
					*quiet += POLL_MS;
				} else {
					*quiet = 0;
				}
				Ok((target.is_settled() && *quiet >= *quiet_ms + POLL_MS, None))
			}
			Condition::FrameAfter { frame_after } => Ok((target.frame() > *frame_after, None)),
			Condition::StampAtLeast { stamp_at_least } => {
				Ok((log::first_stamped(*stamp_at_least).is_some(), None))
			}
			Condition::Log { log: filter } => Ok((
				!log::read(Some(log_start), filter.level, filter.contains.as_deref(), 1)
					.0
					.is_empty(),
				None,
			)),
		}
	}

	fn stats(
		&self,
		target: &mut dyn DriveTarget,
		window: Option<u64>,
		reset: bool,
	) -> Result<Value, DriveError> {
		let id = window.unwrap_or(MAIN_WINDOW);
		let counters = target
			.counters(id)
			.ok_or_else(|| DriveError::new(ErrorCode::NoWindow, format!("no window {id}")))?;
		let summary = log::frame_summary(reset);
		Ok(json!({
			"frames": summary.frames,
			"rebuilds": counters.stats.rebuilds,
			"layouts": counters.stats.layouts,
			"paints": counters.stats.paints,
			"updates": counters.stats.updates,
			"last": summary.last,
			"p50_ms": summary.p50_ms,
			"p95_ms": summary.p95_ms,
			"max_ms": summary.max_ms,
			"over_16ms": summary.over_16ms,
			"wants_frame": counters.wants_frame,
			"pending_messages": counters.pending,
		}))
	}
}

struct Resolved {
	window: u64,
	x: f64,
	y: f64,
	node: Option<NodeInfo>,
}

fn collect<'a>(
	snapshot: &'a Snapshot,
	id: u64,
	level: usize,
	depth: Option<usize>,
	out: &mut Vec<&'a NodeInfo>,
) {
	let Some(node) = snapshot.get(id) else {
		return;
	};
	out.push(node);
	if depth.is_none_or(|limit| level < limit) {
		for child in &node.children {
			collect(snapshot, *child, level + 1, depth, out);
		}
	}
}

fn logs(params: &LogsParams) -> Value {
	let (lines, next) = log::read(
		params.since,
		params.level,
		params.contains.as_deref(),
		params.limit.unwrap_or(200).min(2000),
	);
	json!({"lines": lines, "next": next})
}

fn modifiers_of(names: &[ModifierName]) -> Modifiers {
	let mut mods = Modifiers::NONE;
	for name in names {
		match name {
			ModifierName::Ctrl => mods.ctrl = true,
			ModifierName::Shift => mods.shift = true,
			ModifierName::Alt => mods.alt = true,
			ModifierName::Super => mods.logo = true,
		}
	}
	mods
}

/// A key by Lintel's name: `Enter`, `Tab`, `Escape`, `ArrowDown`, `F6` or a single character.
///
/// # Errors
///
/// `bad_request` for a name that is none of those.
pub fn parse_key(name: &str) -> Result<Key, DriveError> {
	Ok(match name {
		"Tab" => Key::Tab,
		"Enter" | "Return" => Key::Enter,
		"Space" => Key::Space,
		"Escape" | "Esc" => Key::Escape,
		"Backspace" => Key::Backspace,
		"Delete" => Key::Delete,
		"ArrowUp" => Key::ArrowUp,
		"ArrowDown" => Key::ArrowDown,
		"ArrowLeft" => Key::ArrowLeft,
		"ArrowRight" => Key::ArrowRight,
		"Home" => Key::Home,
		"End" => Key::End,
		"PageUp" => Key::PageUp,
		"PageDown" => Key::PageDown,
		"Alt" => Key::Alt,
		"Shift" => Key::Shift,
		"Control" | "Ctrl" => Key::Control,
		"Super" => Key::Logo,
		other => {
			if let Some(number) = other.strip_prefix('F').and_then(|n| n.parse::<u8>().ok())
				&& (1..=24).contains(&number)
			{
				return Ok(Key::Function(number));
			}
			if other.chars().count() == 1 {
				return Ok(Key::Character(other.to_string()));
			}
			return Err(DriveError::bad(format!(
				"unknown key {other:?}; use Enter, Tab, Escape, Space, Backspace, Delete, an arrow, Home, End, PageUp, PageDown, Alt, Shift, Control, Super, F1 to F24 or one character"
			)));
		}
	})
}

#[allow(dead_code)]
fn _unused(_: Selector, _: Bounds) {}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn keys_parse_by_name() {
		assert_eq!(parse_key("Enter").expect("key"), Key::Enter);
		assert_eq!(parse_key("F6").expect("key"), Key::Function(6));
		assert_eq!(parse_key("a").expect("key"), Key::Character("a".into()));
		assert!(parse_key("F99").is_err());
		assert!(parse_key("Hyper").is_err());
	}

	#[test]
	fn modifiers_map_to_core_modifiers() {
		let mods = modifiers_of(&[ModifierName::Ctrl, ModifierName::Super]);
		assert!(mods.ctrl && mods.logo && !mods.shift && !mods.alt);
	}
}
