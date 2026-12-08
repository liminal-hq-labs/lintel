// App-registered actions: the named, typed things an app lets a driver do beyond its widgets.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! App-registered actions, the equivalent of Tauri commands.
//!
//! The app opts in, per action, and an app that registers none exposes none. There are two kinds:
//!
//! - a **query** gets `&A` and returns JSON: read-only, because `&A` is all it is given;
//! - a **command** only turns typed parameters into one of the app's own messages, which then
//!   goes through `update` like a click. It cannot reach past the app's message set, so the app's
//!   own rules still hold.
//!
//! Parameters are described by a hand-written schema ([`Schema`]) and checked before the
//! function runs, so a bad call fails with the path of the mismatch and never reaches the app.

use std::any::Any;

use lintel_core::app::App;
use lintel_core::runtime::Runtime;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::protocol::{DriveError, ErrorCode};
use crate::schema::Schema;

/// What a client learns about one action.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ActionInfo {
	/// The name, such as `screen.go`.
	pub name: String,
	/// `query` (reads) or `command` (becomes one of the app's messages).
	pub kind: &'static str,
	/// A sentence about what it does.
	pub about: String,
	/// The parameters' schema.
	pub schema: Value,
}

/// A registry with the app's type erased, so the shell can hold one without being generic.
pub trait ActionRegistry {
	/// The actions, in the order they were registered.
	fn list(&self) -> Vec<ActionInfo>;

	/// Runs the action `name` against `host`, which must be the app's own runtime.
	///
	/// # Errors
	///
	/// `not_found` for an unknown name (with the names as candidates), `bad_request` for
	/// parameters outside the schema or a failure the action reports.
	fn call(&self, host: &mut dyn Any, name: &str, params: Value) -> Result<Value, DriveError>;
}

type QueryFn<A> = Box<dyn Fn(&A, Value) -> Result<Value, String>>;
type CommandFn<A> = Box<dyn Fn(Value) -> Result<<A as App>::Msg, String>>;

enum Run<A: App> {
	Query(QueryFn<A>),
	Command(CommandFn<A>),
}

struct Entry<A: App> {
	name: String,
	about: String,
	schema: Schema,
	run: Run<A>,
}

/// The actions of an app `A`.
pub struct DriveActions<A: App> {
	entries: Vec<Entry<A>>,
}

impl<A: App> Default for DriveActions<A> {
	fn default() -> Self {
		DriveActions {
			entries: Vec::new(),
		}
	}
}

impl<A: App> DriveActions<A> {
	/// An empty registry.
	pub fn new() -> DriveActions<A> {
		DriveActions::default()
	}

	/// Registers a read-only action: it sees `&A` and nothing else.
	///
	/// # Panics
	///
	/// When `name` is already registered (a programming error, found the first time the app runs).
	pub fn query<P: DeserializeOwned + 'static, R: Serialize + 'static>(
		&mut self,
		name: &str,
		about: &str,
		schema: Schema,
		run: fn(&A, P) -> Result<R, String>,
	) -> &mut Self {
		let call: QueryFn<A> = Box::new(move |app, params| {
			let params: P = serde_json::from_value(params).map_err(|error| error.to_string())?;
			let result = run(app, params)?;
			serde_json::to_value(result).map_err(|error| error.to_string())
		});
		self.add(name, about, schema, Run::Query(call))
	}

	/// Registers an action that becomes one of the app's own messages.
	///
	/// # Panics
	///
	/// When `name` is already registered.
	pub fn command<P: DeserializeOwned + 'static>(
		&mut self,
		name: &str,
		about: &str,
		schema: Schema,
		to_msg: fn(P) -> Result<A::Msg, String>,
	) -> &mut Self {
		let call: CommandFn<A> = Box::new(move |params| {
			let params: P = serde_json::from_value(params).map_err(|error| error.to_string())?;
			to_msg(params)
		});
		self.add(name, about, schema, Run::Command(call))
	}

	fn add(&mut self, name: &str, about: &str, schema: Schema, run: Run<A>) -> &mut Self {
		assert!(
			!self.entries.iter().any(|entry| entry.name == name),
			"the drive action {name:?} is registered twice"
		);
		self.entries.push(Entry {
			name: name.to_string(),
			about: about.to_string(),
			schema,
			run,
		});
		self
	}

	/// How many actions there are.
	pub fn len(&self) -> usize {
		self.entries.len()
	}

	/// Whether none are registered.
	pub fn is_empty(&self) -> bool {
		self.entries.is_empty()
	}

	/// Runs an action against the app's runtime. Queries read `runtime.app()`; a command is
	/// dispatched through `update`.
	///
	/// # Errors
	///
	/// See [`ActionRegistry::call`].
	pub fn run(
		&self,
		runtime: &mut Runtime<A>,
		name: &str,
		params: Value,
	) -> Result<Value, DriveError> {
		let entry = self
			.entries
			.iter()
			.find(|entry| entry.name == name)
			.ok_or_else(|| {
				DriveError::with(
					ErrorCode::NotFound,
					format!("no action called {name:?}"),
					json!({"candidates": self.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>()}),
				)
			})?;
		let params = if params.is_null() { json!({}) } else { params };
		entry
			.schema
			.validate(&params)
			.map_err(|error| DriveError::bad(format!("{name}: {error}")))?;
		match &entry.run {
			Run::Query(run) => run(runtime.app(), params)
				.map_err(|error| DriveError::bad(format!("{name}: {error}"))),
			Run::Command(to_msg) => {
				let message =
					to_msg(params).map_err(|error| DriveError::bad(format!("{name}: {error}")))?;
				runtime.dispatch(message);
				Ok(json!({"ok": true}))
			}
		}
	}
}

impl<A: App> ActionRegistry for DriveActions<A> {
	fn list(&self) -> Vec<ActionInfo> {
		self.entries
			.iter()
			.map(|entry| ActionInfo {
				name: entry.name.clone(),
				kind: match entry.run {
					Run::Query(_) => "query",
					Run::Command(_) => "command",
				},
				about: entry.about.clone(),
				schema: entry.schema.as_value().clone(),
			})
			.collect()
	}

	fn call(&self, host: &mut dyn Any, name: &str, params: Value) -> Result<Value, DriveError> {
		let runtime = host.downcast_mut::<Runtime<A>>().ok_or_else(|| {
			DriveError::bad("the actions belong to another app than the window they were sent to")
		})?;
		self.run(runtime, name, params)
	}
}
