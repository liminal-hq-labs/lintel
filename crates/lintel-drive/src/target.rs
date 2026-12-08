// The seam between the drive dispatcher and an app's windows.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! [`DriveTarget`]: what the dispatcher needs from the windows of an app.
//!
//! Three things implement it: `lintel-test`'s `Harness` (so every request and script runs in
//! nextest with a frozen clock and no thread), the shell's windows on the UI thread, and the
//! headless runner's virtual windows. The dispatcher only ever calls it on the thread that owns
//! the runtimes, between frames.

use accesskit::{Action, TreeUpdate};
use lintel_core::event::Event;
use lintel_core::runtime::Stats;
use lintel_scene::DisplayList;

use serde_json::Value;

use crate::actions::ActionInfo;
use crate::protocol::{DriveError, ErrorCode, SetParams, WindowInfo};

/// What a window draws, in logical pixels, before it becomes a picture.
#[derive(Clone, Debug)]
pub struct Drawing {
	/// Logical width.
	pub width: f64,
	/// Logical height.
	pub height: f64,
	/// The ground colour (RGBA) the shell paints under the window's content.
	pub ground: Option<[u8; 4]>,
	/// The window's display list.
	pub main: DisplayList,
	/// The popups' display lists, in window coordinates, to draw over `main`.
	pub popups: Vec<DisplayList>,
}

/// How much work a window's runtime has done, and whether it has work left.
#[derive(Copy, Clone, Debug, Default)]
pub struct Counters {
	/// The runtime's counters.
	pub stats: Stats,
	/// An animation wants another frame.
	pub wants_frame: bool,
	/// Messages queued and not yet run.
	pub pending: usize,
}

/// The windows of an app, as the dispatcher drives them. Window ids are the protocol's:
/// [`MAIN_WINDOW`](crate::protocol::MAIN_WINDOW) for the main window.
pub trait DriveTarget {
	/// The open windows, the main window first.
	fn windows(&mut self) -> Vec<WindowInfo>;

	/// The accessibility tree of `window` as it stands, with bounds in physical pixels at the
	/// window's scale. `None` when there is no such window.
	fn accessibility(&mut self, window: u64) -> Option<TreeUpdate>;

	/// Routes an input event, in logical pixels, to `window`. `false` when there is no such window.
	fn event(&mut self, window: u64, event: Event) -> bool;

	/// Delivers an assistive technology's request to widget `node` of `window`.
	fn access_action(
		&mut self,
		window: u64,
		node: u64,
		action: Action,
		value: Option<String>,
	) -> bool;

	/// What `window` draws at `scale`, with popups if `popups` is set. The window's own scale is
	/// restored afterwards.
	fn drawing(&mut self, window: u64, scale: f64, popups: bool) -> Option<Drawing>;

	/// The widget ids Tab visits in `window`, in order.
	fn focus_order(&mut self, _window: u64) -> Vec<u64> {
		Vec::new()
	}

	/// Runs queued messages and lets background work land, in every window.
	fn pump(&mut self);

	/// Lets `ms` milliseconds pass: a real target sleeps, a frozen one moves its clock. Then
	/// pumps.
	fn idle(&mut self, ms: u64);

	/// Nothing is queued and no animation wants a frame, in every window.
	fn is_settled(&mut self) -> bool;

	/// The number of frames drawn so far.
	fn frame(&mut self) -> u64;

	/// The counters of `window`'s runtime.
	fn counters(&mut self, window: u64) -> Option<Counters>;

	/// Applies a change of the window's environment.
	///
	/// # Errors
	///
	/// A `bad_request` for a value the target cannot apply.
	fn set(&mut self, params: &SetParams) -> Result<(), DriveError>;

	/// The actions the app registered, in order. None by default: an app exposes nothing it did
	/// not choose to.
	fn actions(&mut self) -> Vec<ActionInfo> {
		Vec::new()
	}

	/// Runs an app-registered action with `params`.
	///
	/// # Errors
	///
	/// `not_found` when there is no such action, `bad_request` for parameters outside its schema.
	fn call_action(&mut self, name: &str, _params: Value) -> Result<Value, DriveError> {
		Err(DriveError::new(
			ErrorCode::NotFound,
			format!("this app registers no action called {name:?}"),
		))
	}

	/// Asks the app to quit.
	fn quit(&mut self) {}
}
