// The wire types of the drive protocol.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The wire types of the drive protocol (`lintel-drive/1`).
//!
//! One JSON object per line, in JSON-RPC 2.0 shapes: `{"id", "method", "params"}` in, `{"id",
//! "result"}` or `{"id", "error"}` out. [`Request`] is the typed form of `method` plus `params`,
//! so every method round-trips through serde. Everything here is data; nothing runs.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The protocol's name and version, in the session file and the `hello` reply.
pub const PROTOCOL: &str = "lintel-drive/1";

/// The most bytes a request line may hold.
pub const MAX_REQUEST_BYTES: usize = 1 << 20;

/// The most bytes a response line may hold (screenshots are the large ones).
pub const MAX_RESPONSE_BYTES: usize = 64 << 20;

/// The largest side of a screenshot, in pixels.
pub const MAX_SHOT_SIDE: u32 = 8192;

/// The longest a `wait_for` may wait.
pub const MAX_WAIT_MS: u64 = 120_000;

/// The window id of the main window.
pub const MAIN_WINDOW: u64 = 1;

/// Why a request failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
	/// The token was missing or wrong.
	Unauthorised,
	/// Another client is connected.
	Busy,
	/// The request could not be understood.
	BadRequest,
	/// No node matched; `data.candidates` lists close names.
	NotFound,
	/// More than one node matched where one was needed; `data.matches` lists them.
	Ambiguous,
	/// The node is disabled.
	Disabled,
	/// A wait or the UI thread did not finish in time.
	Timeout,
	/// No such window.
	NoWindow,
	/// A request or response is over its limit.
	TooLarge,
	/// The app is shutting down.
	Quitting,
}

/// An error answer: a code, a sentence and optional detail.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DriveError {
	/// The kind of failure.
	pub code: ErrorCode,
	/// What happened, for a person or an agent.
	pub message: String,
	/// Extra detail, such as the candidate names of a `not_found`.
	#[serde(default, skip_serializing_if = "Value::is_null")]
	pub data: Value,
}

impl DriveError {
	/// An error with no detail.
	pub fn new(code: ErrorCode, message: impl Into<String>) -> DriveError {
		DriveError {
			code,
			message: message.into(),
			data: Value::Null,
		}
	}

	/// An error with detail.
	pub fn with(code: ErrorCode, message: impl Into<String>, data: Value) -> DriveError {
		DriveError {
			code,
			message: message.into(),
			data,
		}
	}

	/// A `bad_request`.
	pub fn bad(message: impl Into<String>) -> DriveError {
		DriveError::new(ErrorCode::BadRequest, message)
	}
}

impl std::fmt::Display for DriveError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "{:?}: {}", self.code, self.message)
	}
}

impl std::error::Error for DriveError {}

/// A line from the client: the JSON-RPC envelope, before `method` and `params` are typed.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Envelope {
	/// The client's id for the call, echoed in the reply.
	#[serde(default)]
	pub id: Value,
	/// The method name.
	pub method: String,
	/// The parameters, an object (or absent).
	#[serde(default)]
	pub params: Value,
}

impl Envelope {
	/// Types the call.
	///
	/// # Errors
	///
	/// A `bad_request` when the method is unknown or the parameters do not fit it.
	pub fn request(&self) -> Result<Request, DriveError> {
		let params = if self.params.is_null() {
			json!({})
		} else {
			self.params.clone()
		};
		serde_json::from_value(json!({"method": self.method, "params": params}))
			.map_err(|error| DriveError::bad(format!("{}: {error}", self.method)))
	}
}

/// The reply line for `id`.
pub fn reply_line(id: &Value, result: Result<Value, DriveError>) -> String {
	let body = match result {
		Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
		Err(error) => json!({"jsonrpc": "2.0", "id": id, "error": error}),
	};
	body.to_string()
}

/// A rectangle in logical pixels.
#[derive(Copy, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
	/// Left edge.
	pub x: f64,
	/// Top edge.
	pub y: f64,
	/// Width.
	pub w: f64,
	/// Height.
	pub h: f64,
}

impl Bounds {
	/// The right edge.
	pub fn right(&self) -> f64 {
		self.x + self.w
	}

	/// The bottom edge.
	pub fn bottom(&self) -> f64 {
		self.y + self.h
	}

	/// The centre.
	pub fn centre(&self) -> (f64, f64) {
		(self.x + self.w / 2.0, self.y + self.h / 2.0)
	}

	/// Whether the point is inside (edges count).
	pub fn contains(&self, x: f64, y: f64) -> bool {
		x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
	}

	/// Whether two boxes share area. Touching edges do not count.
	pub fn overlaps(&self, other: &Bounds) -> bool {
		self.x < other.right() - EDGE
			&& other.x < self.right() - EDGE
			&& self.y < other.bottom() - EDGE
			&& other.y < self.bottom() - EDGE
	}

	/// Whether `other` lies inside this box, within [`EDGE`].
	pub fn holds(&self, other: &Bounds) -> bool {
		other.x >= self.x - EDGE
			&& other.y >= self.y - EDGE
			&& other.right() <= self.right() + EDGE
			&& other.bottom() <= self.bottom() + EDGE
	}

	/// The shared area, if any.
	pub fn intersect(&self, other: &Bounds) -> Option<Bounds> {
		let x = self.x.max(other.x);
		let y = self.y.max(other.y);
		let right = self.right().min(other.right());
		let bottom = self.bottom().min(other.bottom());
		(right > x && bottom > y).then_some(Bounds {
			x,
			y,
			w: right - x,
			h: bottom - y,
		})
	}
}

/// How much two edges may differ and still count as touching, in logical pixels.
pub const EDGE: f64 = 0.01;

/// How a text is matched.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchMode {
	/// The whole text.
	#[default]
	Exact,
	/// A part of it.
	Contains,
	/// The start.
	Prefix,
	/// The end.
	Suffix,
	/// `*` (any run) and `?` (one character); nothing else is special.
	Glob,
}

/// State flags a selector can require.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateSelector {
	/// Disabled or not.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub disabled: Option<bool>,
	/// Toggled on (a checked box, a pressed button) or not.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub toggled: Option<bool>,
	/// Has the keyboard focus or not.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub focused: Option<bool>,
	/// Expanded or not.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub expanded: Option<bool>,
	/// Visible in the window or not.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub visible: Option<bool>,
}

/// Which nodes to pick. Every field that is set must match; matching is case-sensitive.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selector {
	/// The node's id in this session.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub id: Option<u64>,
	/// The node's path (see [`crate::tree`]).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub path: Option<String>,
	/// An AccessKit role name, such as `Button`.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub role: Option<String>,
	/// The accessible name.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub name: Option<String>,
	/// How `name`, `path` and `value` are matched.
	#[serde(default, rename = "match")]
	pub mode: MatchMode,
	/// The node's value text.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub value: Option<String>,
	/// A heading level.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub level: Option<usize>,
	/// State the node must be in.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub state: Option<StateSelector>,
	/// An ancestor that must match.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub within: Option<Box<Selector>>,
	/// The node is this landmark (`content`, `sidebar`, `banner`, `status`, `aside`, `region`,
	/// `search`).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub landmark: Option<String>,
	/// Take only the n-th match (from 0), in tree order.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub nth: Option<usize>,
	/// The window to look in; the main window if absent.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub window: Option<u64>,
}

impl Selector {
	/// A selector for one node by id.
	pub fn by_id(id: u64) -> Selector {
		Selector {
			id: Some(id),
			..Selector::default()
		}
	}
}

/// A point or a node, as the target of an action.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Target {
	/// A loop variable of `for_each`, written `$name`.
	Var(String),
	/// A point in logical window coordinates.
	Point {
		/// Horizontal.
		x: f64,
		/// Vertical.
		y: f64,
	},
	/// A node.
	Node(Selector),
}

/// A numeric node value.
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Numeric {
	/// The current value.
	pub now: f64,
	/// The least.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub min: Option<f64>,
	/// The most.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub max: Option<f64>,
}

/// What a client learns about one node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NodeInfo {
	/// The node's id: `WidgetId::get()` for widgets. Stable while the widget keeps its place.
	pub id: u64,
	/// The window the node is in.
	pub window: u64,
	/// A readable address that is the same on every run of the same screen.
	pub path: String,
	/// The AccessKit role name.
	pub role: String,
	/// The accessible name.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub name: Option<String>,
	/// The value text.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub value: Option<String>,
	/// A numeric value with its range.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub numeric: Option<Numeric>,
	/// `true`, `false` or `mixed` for a toggle.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub toggled: Option<String>,
	/// A heading or tree level.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub level: Option<usize>,
	/// Disabled.
	pub disabled: bool,
	/// Has the keyboard focus.
	pub focused: bool,
	/// Inside the window and every clipping ancestor.
	pub visible: bool,
	/// Expanded, for a node that can be.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub expanded: Option<bool>,
	/// `polite` or `assertive` for a live region.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub live: Option<String>,
	/// The actions the node accepts (`Click`, `Focus`, `SetValue`).
	pub actions: Vec<String>,
	/// The box, in logical pixels.
	pub bounds: Bounds,
	/// The ids of the children, in tree order.
	pub children: Vec<u64>,
	/// The parent's id.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub parent: Option<u64>,
	/// The landmark this node is, if it is one.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub landmark: Option<String>,
}

/// What kind of window.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
	/// The app's main window.
	Main,
	/// A child window (a dialog).
	Child,
}

/// One window of the app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowInfo {
	/// The window's id in this session; the main window is [`MAIN_WINDOW`].
	pub window: u64,
	/// Main or child.
	pub kind: WindowKind,
	/// The title.
	pub title: String,
	/// Logical width.
	pub width: f64,
	/// Logical height.
	pub height: f64,
	/// Device pixels per logical pixel.
	pub scale: f64,
	/// Has the keyboard focus.
	pub focused: bool,
	/// Takes no input because a modal child is open.
	pub modal: bool,
	/// The reading direction is right to left.
	pub rtl: bool,
}

/// The pointer and semantic actions of `act`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActKind {
	/// Press and release the primary button.
	Click,
	/// Two primary clicks.
	DoubleClick,
	/// Press and release the secondary button.
	RightClick,
	/// Press and release the middle button.
	MiddleClick,
	/// Move the pointer over the target.
	Hover,
	/// Move the pointer out of the window.
	Leave,
	/// Press the primary button and keep it down.
	Press,
	/// Release the primary button.
	Release,
	/// Scroll the wheel at the target by `dx`, `dy`.
	Scroll,
	/// Press at the target, move to `to` in steps, release.
	Drag,
	/// AccessKit `Focus`.
	Focus,
	/// AccessKit `Click`, with no pointer path.
	Invoke,
	/// AccessKit `SetValue`.
	SetValue,
}

/// Modifier names.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModifierName {
	/// Control.
	Ctrl,
	/// Shift.
	Shift,
	/// Alt.
	Alt,
	/// The logo key.
	Super,
}

/// A pointer or semantic action.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Act {
	/// What to do.
	pub action: ActKind,
	/// On what; the middle of a node's box, or a point. `leave` needs none.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub target: Option<Target>,
	/// Where a drag ends.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub to: Option<Target>,
	/// Intermediate moves of a drag.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub steps: Option<u32>,
	/// Horizontal scroll, in logical pixels.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub dx: Option<f64>,
	/// Vertical scroll, in logical pixels; positive reveals what is below.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub dy: Option<f64>,
	/// The value for `set_value`.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub value: Option<String>,
	/// Modifiers held during the action.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub modifiers: Vec<ModifierName>,
	/// Click a disabled node anyway.
	#[serde(default)]
	pub force: bool,
	/// The window; the target node's window, or the main window.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub window: Option<u64>,
}

/// The keyboard actions of `keys`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeysKind {
	/// One typed key press per character.
	Type,
	/// Press and release a key.
	Press,
	/// Press a key and keep it down.
	Down,
	/// Release a key.
	Up,
	/// Commit text as an input method does.
	Commit,
}

/// A keyboard action.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keys {
	/// What to do.
	pub action: KeysKind,
	/// The text to type or commit.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub text: Option<String>,
	/// The key, by Lintel's name: `Enter`, `Tab`, `Escape`, `ArrowDown`, `F6`, or a single
	/// character.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub key: Option<String>,
	/// Modifiers held.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub modifiers: Vec<ModifierName>,
	/// A node to focus first.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub target: Option<Target>,
	/// How many times to press.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub repeat: Option<u32>,
	/// The window; the main window if absent.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub window: Option<u64>,
}

/// A region of a screenshot, in logical pixels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Region {
	/// A box.
	Box(Bounds),
	/// A node's box.
	Node(Selector),
}

/// A screenshot request.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShotParams {
	/// The window; the main window if absent.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub window: Option<u64>,
	/// Crop to a box or a node.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub region: Option<Region>,
	/// Device pixels per logical pixel, 1 or 2; 1 if absent.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub scale: Option<f64>,
	/// Scale the picture down to at most this many pixels wide.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub max_width: Option<u32>,
	/// Draw popups over the window; true if absent.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub include_popups: Option<bool>,
}

/// What `wait_for` waits for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Condition {
	/// A node is present, absent, enabled or focused.
	Node {
		/// Which node.
		node: Selector,
		/// The state to wait for.
		state: NodeWait,
	},
	/// Text is in the tree's names and values, or the live regions, or the logs.
	Text {
		/// The text (a substring).
		text: String,
		/// Where to look.
		#[serde(rename = "in", default)]
		place: TextPlace,
	},
	/// Nothing has changed for `quiet_ms`.
	Settled {
		/// Must be `true`.
		settled: bool,
		/// How long it must stay settled.
		#[serde(default)]
		quiet_ms: u64,
	},
	/// The frame counter passed `n`.
	FrameAfter {
		/// The counter.
		frame_after: u64,
	},
	/// A frame was recorded whose stamp (the app's `frame_stamp`) is at least `stamp_at_least`.
	/// The reply carries that frame's record as `frame_record`: the first one, oldest first, so its
	/// `t_us` is when the state reached the screen. Frames from every window count.
	StampAtLeast {
		/// The stamp.
		stamp_at_least: u64,
	},
	/// A log line appeared.
	Log {
		/// What it must contain.
		log: LogFilter,
	},
}

/// The states `wait_for` knows for a node.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeWait {
	/// At least one match exists.
	Present,
	/// None matches.
	Absent,
	/// A match exists and is enabled.
	Enabled,
	/// A match exists and has the focus.
	Focused,
}

/// Where `wait_for` text is looked for.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextPlace {
	/// Any node name or value.
	#[default]
	Tree,
	/// A live region.
	Live,
	/// The log ring.
	Logs,
}

/// A filter on log lines.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogFilter {
	/// A substring.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub contains: Option<String>,
	/// At least this level.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub level: Option<LogLevel>,
}

/// A log level.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
	/// Detail.
	Debug,
	/// Normal.
	Info,
	/// Something is off.
	Warn,
	/// Something failed.
	Error,
}

/// The `tree` method's parameters.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeParams {
	/// The window; the main window if absent.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub window: Option<u64>,
	/// Start at this node.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub root: Option<Selector>,
	/// How many levels below the root.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub depth: Option<usize>,
	/// `json` for nodes, `text` (the default) for the golden text.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub format: Option<String>,
}

/// The `set` method's parameters: the window's environment.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetParams {
	/// The window; the main window if absent.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub window: Option<u64>,
	/// Logical size.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub size: Option<[f64; 2]>,
	/// Scale factor.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub scale: Option<f64>,
	/// A theme name (`afterglow`, `afterglow-dark`).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub theme: Option<String>,
	/// Collapse animations.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub reduced_motion: Option<bool>,
	/// Tell the window whether it has the keyboard focus.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub window_focused: Option<bool>,
}

/// The `logs` method's parameters.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogsParams {
	/// Only lines after this sequence number.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub since: Option<u64>,
	/// At least this level.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub level: Option<LogLevel>,
	/// A substring.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub contains: Option<String>,
	/// At most this many lines (200 if absent).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub limit: Option<usize>,
}

/// A request, typed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum Request {
	/// The first message: the token.
	Hello {
		/// The session token.
		token: String,
		/// Who is calling.
		#[serde(default)]
		client: String,
	},
	/// The app's windows.
	Windows {},
	/// The accessibility tree.
	Tree(TreeParams),
	/// Nodes by selector.
	Find {
		/// What to find.
		selector: Selector,
		/// Every match, not just the first.
		#[serde(default)]
		all: bool,
	},
	/// The deepest node at a point.
	NodeAt {
		/// Horizontal, logical.
		x: f64,
		/// Vertical, logical.
		y: f64,
		/// The window.
		#[serde(default)]
		window: Option<u64>,
	},
	/// The focused node.
	Focus {
		/// The window.
		#[serde(default)]
		window: Option<u64>,
	},
	/// A pointer or semantic action.
	Act(Box<Act>),
	/// A keyboard action.
	Keys(Box<Keys>),
	/// A picture of a window, drawn from its display list.
	Screenshot(ShotParams),
	/// Wait for a condition.
	WaitFor {
		/// What to wait for.
		condition: Condition,
		/// Give up after this long (5000 if absent).
		#[serde(default)]
		timeout_ms: Option<u64>,
	},
	/// Read the log ring.
	Logs(LogsParams),
	/// Counters and frame timings.
	Stats {
		/// The window.
		#[serde(default)]
		window: Option<u64>,
		/// Zero the timing ring afterwards.
		#[serde(default)]
		reset: bool,
	},
	/// Change the window's environment.
	Set(SetParams),
	/// Select nodes and check them.
	Query {
		/// The query.
		query: crate::query::Query,
		/// The window.
		#[serde(default)]
		window: Option<u64>,
	},
	/// A list of typed steps.
	Batch(crate::batch::BatchParams),
	/// The actions the app registered.
	Actions {},
	/// Runs one app-registered action.
	Call {
		/// The action's name.
		name: String,
		/// Its parameters, checked against its schema.
		#[serde(default)]
		params: Value,
	},
	/// End the session.
	Bye {
		/// Quit the app too.
		#[serde(default)]
		quit: bool,
	},
}

#[cfg(test)]
mod tests {
	use super::*;

	fn roundtrip(request: &Request) {
		let text = serde_json::to_string(request).expect("serialises");
		let back: Request = serde_json::from_str(&text).expect("parses");
		assert_eq!(&back, request, "{text}");
	}

	#[test]
	fn every_method_round_trips_through_serde() {
		let button = Selector {
			role: Some("Button".into()),
			name: Some("Use".into()),
			mode: MatchMode::Prefix,
			..Selector::default()
		};
		for request in [
			Request::Hello {
				token: "abc".into(),
				client: "test".into(),
			},
			Request::Windows {},
			Request::Tree(TreeParams {
				depth: Some(2),
				format: Some("json".into()),
				..TreeParams::default()
			}),
			Request::Find {
				selector: button.clone(),
				all: true,
			},
			Request::NodeAt {
				x: 1.5,
				y: 2.0,
				window: Some(1),
			},
			Request::Focus { window: None },
			Request::Act(Box::new(Act {
				action: ActKind::Click,
				target: Some(Target::Node(button.clone())),
				to: None,
				steps: None,
				dx: None,
				dy: None,
				value: None,
				modifiers: vec![ModifierName::Shift],
				force: false,
				window: None,
			})),
			Request::Keys(Box::new(Keys {
				action: KeysKind::Press,
				text: None,
				key: Some("Enter".into()),
				modifiers: vec![],
				target: None,
				repeat: Some(2),
				window: None,
			})),
			Request::Screenshot(ShotParams {
				scale: Some(2.0),
				region: Some(Region::Box(Bounds {
					x: 0.0,
					y: 0.0,
					w: 10.0,
					h: 10.0,
				})),
				..ShotParams::default()
			}),
			Request::WaitFor {
				condition: Condition::Settled {
					settled: true,
					quiet_ms: 100,
				},
				timeout_ms: Some(1000),
			},
			Request::Logs(LogsParams {
				since: Some(3),
				level: Some(LogLevel::Warn),
				contains: Some("x".into()),
				limit: Some(5),
			}),
			Request::Stats {
				window: None,
				reset: true,
			},
			Request::Set(SetParams {
				size: Some([800.0, 600.0]),
				theme: Some("afterglow-dark".into()),
				..SetParams::default()
			}),
			Request::Actions {},
			Request::Call {
				name: "screen.go".into(),
				params: json!({"screen": "build"}),
			},
			Request::Bye { quit: true },
		] {
			roundtrip(&request);
		}
	}

	#[test]
	fn an_envelope_types_its_request() {
		let line =
			r#"{"jsonrpc":"2.0","id":7,"method":"find","params":{"selector":{"role":"Button"}}}"#;
		let envelope: Envelope = serde_json::from_str(line).expect("parses");
		assert_eq!(envelope.id, json!(7));
		assert!(matches!(
			envelope.request(),
			Ok(Request::Find { all: false, .. })
		));
	}

	#[test]
	fn an_unknown_method_or_field_is_a_bad_request() {
		for line in [
			r#"{"id":1,"method":"eval","params":{"code":"1"}}"#,
			r#"{"id":1,"method":"find","params":{"selector":{"colour":"red"}}}"#,
			r#"{"id":1,"method":"find","params":{}}"#,
		] {
			let envelope: Envelope = serde_json::from_str(line).expect("parses");
			let error = envelope.request().expect_err("rejected");
			assert_eq!(error.code, ErrorCode::BadRequest, "{line}");
		}
	}

	#[test]
	fn every_error_code_has_a_stable_name() {
		let names = [
			(ErrorCode::Unauthorised, "unauthorised"),
			(ErrorCode::Busy, "busy"),
			(ErrorCode::BadRequest, "bad_request"),
			(ErrorCode::NotFound, "not_found"),
			(ErrorCode::Ambiguous, "ambiguous"),
			(ErrorCode::Disabled, "disabled"),
			(ErrorCode::Timeout, "timeout"),
			(ErrorCode::NoWindow, "no_window"),
			(ErrorCode::TooLarge, "too_large"),
			(ErrorCode::Quitting, "quitting"),
		];
		for (code, name) in names {
			let line = reply_line(&json!(1), Err(DriveError::new(code, "x")));
			let value: Value = serde_json::from_str(&line).expect("json");
			assert_eq!(value["error"]["code"], name);
		}
	}

	#[test]
	fn targets_tell_a_point_a_variable_and_a_node_apart() {
		let point: Target = serde_json::from_value(json!({"x": 1, "y": 2})).expect("point");
		let var: Target = serde_json::from_value(json!("$page")).expect("var");
		let node: Target = serde_json::from_value(json!({"role": "Button"})).expect("node");
		assert!(matches!(point, Target::Point { .. }));
		assert!(matches!(var, Target::Var(_)));
		assert!(matches!(node, Target::Node(_)));
	}
}
