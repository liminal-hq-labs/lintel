// The query language: select nodes, project fields, check the set.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The query language.
//!
//! A [`Query`] is JSON, so it needs no parser. It selects nodes with a [`Selector`], orders and
//! limits them, projects some fields and runs [`Check`]s on the whole selection. It cannot change
//! anything: it is a pure function of a [`Snapshot`].
//!
//! ```json
//! {"select": {"role": "ListItem", "within": {"role": "List"}},
//!  "fields": ["path", "bounds"], "sort": "reading", "limit": 100,
//!  "expect": [{"count": {"min": 2}}, {"equal": "height"}, {"no_overlap": true}]}
//! ```

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::assert::{Check, CheckResult, Env};
use crate::protocol::{NodeInfo, Selector};
use crate::tree::Snapshot;

/// The most nodes a query returns or checks.
pub const MAX_NODES: usize = 2000;

/// The default number of nodes a query returns.
pub const DEFAULT_LIMIT: usize = 100;

/// A field a query can return.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
	/// The id.
	Id,
	/// The path.
	Path,
	/// The role.
	Role,
	/// The name.
	Name,
	/// The value and numeric value.
	Value,
	/// The box.
	Bounds,
	/// The state flags.
	State,
	/// The actions.
	Actions,
	/// The children's ids.
	Children,
}

/// How the matches are ordered.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
	/// Tree order.
	#[default]
	Tree,
	/// Top to bottom, then start to end.
	Reading,
}

/// A query.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
	/// Which nodes.
	pub select: Selector,
	/// What to return of each; everything if absent.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub fields: Option<Vec<Field>>,
	/// The order.
	#[serde(default)]
	pub sort: Sort,
	/// How many nodes to return (100 if absent, at most 2,000). Checks see every match.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub limit: Option<usize>,
	/// Checks on the whole selection.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub expect: Vec<Check>,
}

/// What a query found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QueryResult {
	/// The nodes, as far as `limit` allows, projected to `fields`.
	pub nodes: Vec<Value>,
	/// How many nodes matched.
	pub count: usize,
	/// One result per `expect` entry.
	pub checks: Vec<CheckResult>,
	/// Every check passed.
	pub ok: bool,
}

/// Projects `node` to `fields`, or the whole node.
pub fn project(node: &NodeInfo, fields: Option<&[Field]>) -> Value {
	let Some(fields) = fields else {
		return serde_json::to_value(node).unwrap_or(Value::Null);
	};
	let mut out = serde_json::Map::new();
	for field in fields {
		match field {
			Field::Id => {
				out.insert("id".into(), json!(node.id));
			}
			Field::Path => {
				out.insert("path".into(), json!(node.path));
			}
			Field::Role => {
				out.insert("role".into(), json!(node.role));
			}
			Field::Name => {
				out.insert("name".into(), json!(node.name));
			}
			Field::Value => {
				out.insert("value".into(), json!(node.value));
				out.insert("numeric".into(), json!(node.numeric));
			}
			Field::Bounds => {
				out.insert("bounds".into(), json!(node.bounds));
			}
			Field::State => {
				out.insert(
					"state".into(),
					json!({
						"disabled": node.disabled,
						"focused": node.focused,
						"visible": node.visible,
						"toggled": node.toggled,
						"expanded": node.expanded,
					}),
				);
			}
			Field::Actions => {
				out.insert("actions".into(), json!(node.actions));
			}
			Field::Children => {
				out.insert("children".into(), json!(node.children));
			}
		}
	}
	Value::Object(out)
}

/// Runs `query` on `snapshot`. `focus_order` is the widget ids Tab visits, for `focus_order`
/// checks.
pub fn run(query: &Query, snapshot: &Snapshot, focus_order: &[u64]) -> QueryResult {
	let mut matched = snapshot.select(&query.select);
	if query.sort == Sort::Reading {
		matched = snapshot.reading_order(matched);
	}
	matched.truncate(MAX_NODES);
	let count = matched.len();
	let limit = query.limit.unwrap_or(DEFAULT_LIMIT).min(MAX_NODES);
	let nodes = matched
		.iter()
		.take(limit)
		.map(|node| project(node, query.fields.as_deref()))
		.collect();
	let env = Env {
		snapshot,
		focus_order,
	};
	let checks: Vec<CheckResult> = query
		.expect
		.iter()
		.map(|check| check.run(&env, &matched))
		.collect();
	let ok = checks.iter().all(|check| check.ok);
	QueryResult {
		nodes,
		count,
		checks,
		ok,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::tree::fixtures::{ROOT, update};
	use accesskit::Role;

	fn snapshot(last_height: f64) -> Snapshot {
		let update = update(
			vec![
				(
					ROOT,
					Role::Window,
					Some("W"),
					[0.0, 0.0, 400.0, 300.0],
					vec![2, 3, 4],
				),
				(
					2,
					Role::ListItem,
					Some("A"),
					[0.0, 0.0, 100.0, 40.0],
					vec![],
				),
				(
					3,
					Role::ListItem,
					Some("B"),
					[110.0, 0.0, 100.0, 40.0],
					vec![],
				),
				(
					4,
					Role::ListItem,
					Some("C"),
					[0.0, 50.0, 100.0, last_height],
					vec![],
				),
			],
			2,
		);
		Snapshot::build(1, &update, 1.0, 400.0, 300.0, false)
	}

	fn query(json: serde_json::Value) -> Query {
		serde_json::from_value(json).expect("query")
	}

	#[test]
	fn a_query_selects_sorts_limits_and_projects() {
		let snapshot = snapshot(40.0);
		let result = run(
			&query(
				json!({"select": {"role": "ListItem"}, "fields": ["name", "bounds"], "sort": "reading", "limit": 2}),
			),
			&snapshot,
			&[],
		);
		assert_eq!(result.count, 3);
		assert_eq!(result.nodes.len(), 2);
		assert_eq!(result.nodes[0]["name"], "A");
		assert_eq!(result.nodes[1]["name"], "B");
		assert!(
			result.nodes[0].get("path").is_none(),
			"only the asked fields"
		);
		assert!(result.ok);
	}

	#[test]
	fn checks_see_every_match_even_past_the_limit() {
		let snapshot = snapshot(30.0);
		let result = run(
			&query(
				json!({"select": {"role": "ListItem"}, "limit": 1, "expect": [{"count": {"eq": 3}}, {"equal": "height"}]}),
			),
			&snapshot,
			&[],
		);
		assert_eq!(result.nodes.len(), 1);
		assert!(result.checks[0].ok);
		assert!(!result.checks[1].ok, "the third item is shorter");
		assert_eq!(result.checks[1].offenders, ["ListItem \"C\""]);
		assert!(!result.ok);
	}

	#[test]
	fn an_unknown_query_field_is_rejected() {
		let error = serde_json::from_value::<Query>(json!({"select": {}, "mutate": true}));
		assert!(error.is_err());
	}
}
