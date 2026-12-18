// The drive interface over a harness: requests, queries and batches in plain tests.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The drive interface over a [`Harness`].
//!
//! `impl DriveTarget for Harness` means every drive request — `find`, `query`, `act`, `keys`,
//! `screenshot`, `batch` — runs in-process in a test, on the golden CPU backend and the frozen
//! clock, with no socket and no thread. The same JSON an agent sends over the wire is what a test
//! passes to [`Harness::drive`].
//!
//! ```ignore
//! let result = ui.drive(json!({"method": "query", "params": {"query": {
//!     "select": {"role": "Group"}, "expect": [{"equal": "height"}]}}}))?;
//! assert_eq!(result["ok"], true);
//! ```
//!
//! The harness reads its tree and takes input at scale 1, so `scale` is 1 for the window and a
//! `set` with another scale is refused; screenshots take their own scale.

use accesskit::{Action, NodeId, TreeUpdate};
use lintel_core::app::App;
use lintel_core::event::Event;
use lintel_drive::protocol::{DriveError, MAIN_WINDOW, Request, SetParams, WindowInfo, WindowKind};
use lintel_drive::{Counters, Drawing, DriveTarget, Driver, SessionInfo};
use lintel_tokens::ThemeId;
use serde_json::Value;

use crate::harness::Harness;

impl<A: App> DriveTarget for Harness<A> {
	fn windows(&mut self) -> Vec<WindowInfo> {
		let size = self.size();
		vec![WindowInfo {
			window: MAIN_WINDOW,
			kind: WindowKind::Main,
			title: self.app().window_title().resolve().to_string(),
			width: size.width,
			height: size.height,
			scale: 1.0,
			focused: true,
			modal: false,
			rtl: self.runtime().is_rtl(),
		}]
	}

	fn accessibility(&mut self, window: u64) -> Option<TreeUpdate> {
		(window == MAIN_WINDOW).then(|| Harness::accessibility(self))
	}

	fn event(&mut self, window: u64, event: Event) -> bool {
		if window != MAIN_WINDOW {
			return false;
		}
		self.frames += 1;
		Harness::event(self, event);
		true
	}

	fn access_action(
		&mut self,
		window: u64,
		node: u64,
		action: Action,
		value: Option<String>,
	) -> bool {
		if window != MAIN_WINDOW {
			return false;
		}
		self.frames += 1;
		// Reading the tree first applies the locale, as every harness call does.
		let _ = Harness::accessibility(self);
		self.runtime().access_action(NodeId(node), action, value);
		true
	}

	fn drawing(&mut self, window: u64, scale: f64, _popups: bool) -> Option<Drawing> {
		if window != MAIN_WINDOW {
			return None;
		}
		let (size, ground, main) = Harness::drawing(self, scale);
		// The harness draws menus and tooltips inside the window, so there are no popup lists.
		Some(Drawing {
			width: size.width,
			height: size.height,
			ground: Some(ground),
			main,
			popups: Vec::new(),
		})
	}

	fn focus_order(&mut self, window: u64) -> Vec<u64> {
		if window != MAIN_WINDOW {
			return Vec::new();
		}
		self.runtime()
			.focus_order()
			.into_iter()
			.map(|id| id.get())
			.collect()
	}

	fn pump(&mut self) {
		Harness::pump(self);
	}

	fn idle(&mut self, ms: u64) {
		self.frames += 1;
		self.advance(ms);
		Harness::pump(self);
		// Work on other threads has no clock to move; wait for it to say something (a message, a
		// job ending) instead of spinning through the virtual time, but never past `ms`.
		let seen = self.runtime().activity();
		if self.runtime().has_work() {
			self.runtime()
				.wait_for_activity(seen, std::time::Duration::from_millis(ms));
			Harness::pump(self);
		}
		// Paint, so an animation that is still running asks for its next frame, and record the
		// frame with the app's stamp.
		self.paint_idle_frame();
	}

	fn is_settled(&mut self) -> bool {
		self.runtime().is_settled()
	}

	fn frame(&mut self) -> u64 {
		self.frames
	}

	fn counters(&mut self, window: u64) -> Option<Counters> {
		(window == MAIN_WINDOW).then(|| {
			let runtime = self.runtime();
			Counters {
				stats: runtime.stats(),
				wants_frame: runtime.wants_frame(),
				pending: runtime.pending_len(),
			}
		})
	}

	fn set(&mut self, params: &SetParams) -> Result<(), DriveError> {
		if params.window.is_some_and(|window| window != MAIN_WINDOW) {
			return Err(DriveError::new(
				lintel_drive::ErrorCode::NoWindow,
				"the harness has one window",
			));
		}
		if params.scale.is_some_and(|scale| scale != 1.0) {
			return Err(DriveError::bad(
				"the harness reads its tree at scale 1; take a screenshot at scale 2 instead",
			));
		}
		self.frames += 1;
		if let Some([width, height]) = params.size {
			self.resize(width, height);
		}
		if let Some(theme) = &params.theme {
			let id = ThemeId::parse(theme).map_err(|_| {
				DriveError::bad(format!(
					"unknown theme {theme:?}; the themes are {:?}",
					ThemeId::ALL.map(ThemeId::as_str)
				))
			})?;
			self.set_theme(id);
		}
		if let Some(reduced) = params.reduced_motion {
			self.runtime().set_reduced_motion(reduced);
		}
		if let Some(focused) = params.window_focused {
			self.window_focus(focused);
		}
		Ok(())
	}

	fn actions(&mut self) -> Vec<lintel_drive::ActionInfo> {
		self.actions
			.as_ref()
			.map_or_else(Vec::new, |actions| actions.list())
	}

	fn call_action(&mut self, name: &str, params: Value) -> Result<Value, DriveError> {
		let Some(actions) = self.actions.take() else {
			return Err(DriveError::new(
				lintel_drive::ErrorCode::NotFound,
				format!("this app registers no action called {name:?}"),
			));
		};
		let result = actions.call(self.runtime(), name, params);
		self.actions = Some(actions);
		self.frames += 1;
		result
	}
}

impl<A: App> Harness<A> {
	/// Runs one drive request, given as `{"method": …, "params": …}`, and returns its result.
	///
	/// # Errors
	///
	/// A [`DriveError`] with the protocol's code: `bad_request` for a malformed request,
	/// `not_found` for a selector that matches nothing, and so on.
	pub fn drive(&mut self, request: Value) -> Result<Value, DriveError> {
		let request: Request =
			serde_json::from_value(request).map_err(|error| DriveError::bad(error.to_string()))?;
		let driver = Driver::new(SessionInfo {
			app_id: "hq.liminal.Harness".into(),
			title: "Harness".into(),
			headless: true,
			pid: std::process::id(),
		});
		driver.handle(self, request)
	}
}
