// The built-in checks of the query language.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The built-in checks: pure functions over a [`Snapshot`] and the set of nodes a query selected.
//!
//! A [`Check`] is one JSON object with exactly one check key (`count`, `exists`, `absent`,
//! `all`, `any`, `equal`, `aligned`, `spacing`, `no_overlap`, `inside`, `min_size`, `text`,
//! `named`, `focus_order`) and the options that belong to it (`tolerance`, `per_row`, `gap`).
//! Each check returns a [`CheckResult`]: whether it passed, a sentence saying why not, and the
//! paths of the nodes that broke it.

use serde::{Deserialize, Serialize};

use crate::protocol::{Bounds, MatchMode, NodeInfo, Selector};
use crate::tree::{Snapshot, text_matches};

/// The default tolerance for sizes, edges and gaps, in logical pixels.
pub const DEFAULT_TOLERANCE: f64 = 0.5;

/// How many offenders a result lists.
const MAX_OFFENDERS: usize = 20;

/// A count range.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountSpec {
	/// Exactly this many.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub eq: Option<usize>,
	/// At least this many.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub min: Option<usize>,
	/// At most this many.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub max: Option<usize>,
}

/// State flags for `all` and `any`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateCheck {
	/// Not disabled (true) or disabled (false).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub enabled: Option<bool>,
	/// Disabled (true) or not (false).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub disabled: Option<bool>,
	/// Visible in the window.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub visible: Option<bool>,
	/// Has the focus.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub focused: Option<bool>,
	/// Toggled on.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub toggled: Option<bool>,
}

impl StateCheck {
	fn holds(&self, node: &NodeInfo) -> bool {
		self.enabled.is_none_or(|want| !node.disabled == want)
			&& self.disabled.is_none_or(|want| node.disabled == want)
			&& self.visible.is_none_or(|want| node.visible == want)
			&& self.focused.is_none_or(|want| node.focused == want)
			&& self
				.toggled
				.is_none_or(|want| (node.toggled.as_deref() == Some("true")) == want)
	}

	fn describe(&self) -> String {
		serde_json::to_string(self).unwrap_or_default()
	}
}

/// Which dimension `equal` compares.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dimension {
	/// Widths.
	Width,
	/// Heights.
	Height,
	/// Both.
	Size,
}

/// Which edge or centre `aligned` compares.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
	/// Top edges.
	Top,
	/// Bottom edges.
	Bottom,
	/// Left edges.
	Left,
	/// Right edges.
	Right,
	/// Horizontal centres.
	#[serde(alias = "center_x")]
	CentreX,
	/// Vertical centres.
	#[serde(alias = "center_y")]
	CentreY,
}

/// The direction `spacing` measures.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
	/// Gaps between neighbours in a row.
	Horizontal,
	/// Gaps between neighbours in a column.
	Vertical,
}

/// What `spacing` requires of the gaps.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GapSpec {
	/// All gaps are equal, within the tolerance.
	#[serde(default)]
	pub equal: bool,
	/// No gap is smaller.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub min: Option<f64>,
	/// No gap is larger.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub max: Option<f64>,
}

/// A size.
#[derive(Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SizeSpec {
	/// Width.
	pub w: f64,
	/// Height.
	pub h: f64,
}

/// Which text `text` reads.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextField {
	/// The name.
	#[default]
	Name,
	/// The value.
	Value,
}

/// What `text` requires.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextSpec {
	/// Name or value.
	#[serde(default)]
	pub field: TextField,
	/// The whole text equals this.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub equals: Option<String>,
	/// The text contains this.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub contains: Option<String>,
	/// The text starts with this.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub prefix: Option<String>,
	/// The text matches this pattern in `match`.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub matches: Option<String>,
	/// How `matches` is read.
	#[serde(default, rename = "match")]
	pub mode: MatchMode,
}

/// One check. Exactly one of the check keys is set.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
	/// The number of matches is in range.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub count: Option<CountSpec>,
	/// At least one node matched.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub exists: Option<bool>,
	/// No node matched.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub absent: Option<bool>,
	/// Every match has this state.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub all: Option<StateCheck>,
	/// At least one match has this state.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub any: Option<StateCheck>,
	/// Every match has the first one's width, height or size.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub equal: Option<Dimension>,
	/// Every match lines up with the first on this edge.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub aligned: Option<Edge>,
	/// The gaps between neighbours (with `gap`).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub spacing: Option<Axis>,
	/// What `spacing` requires.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub gap: Option<GapSpec>,
	/// No two matches overlap.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub no_overlap: Option<bool>,
	/// Every match lies inside the first node this selector finds.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub inside: Option<Selector>,
	/// Every match is at least this big.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub min_size: Option<SizeSpec>,
	/// Every match's name or value satisfies this.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub text: Option<TextSpec>,
	/// No focusable match lacks a name.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub named: Option<bool>,
	/// Tab visits these paths in this order.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub focus_order: Option<Vec<String>>,
	/// Pixels of slack for `equal`, `aligned` and `spacing` (0.5 if absent).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub tolerance: Option<f64>,
	/// `aligned` and `equal` compare within each visual row of a wrapping grid.
	#[serde(default)]
	pub per_row: bool,
}

/// How a check came out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CheckResult {
	/// The check's key.
	pub check: String,
	/// Passed.
	pub ok: bool,
	/// A sentence: what held, or what did not.
	pub detail: String,
	/// The paths of the nodes that broke it (at most 20).
	pub offenders: Vec<String>,
}

/// What a check may read besides the nodes.
pub struct Env<'a> {
	/// The whole tree.
	pub snapshot: &'a Snapshot,
	/// The widget ids Tab visits, in order (empty when the target cannot say).
	pub focus_order: &'a [u64],
}

fn result(check: &str, offenders: &[&NodeInfo], passed: String, failed: String) -> CheckResult {
	let ok = offenders.is_empty();
	CheckResult {
		check: check.to_string(),
		ok,
		detail: if ok { passed } else { failed },
		offenders: offenders
			.iter()
			.take(MAX_OFFENDERS)
			.map(|node| node.path.clone())
			.collect(),
	}
}

fn plain(check: &str, ok: bool, detail: String) -> CheckResult {
	CheckResult {
		check: check.to_string(),
		ok,
		detail,
		offenders: Vec::new(),
	}
}

impl Check {
	/// The name of the check key that is set.
	///
	/// # Errors
	///
	/// When none or more than one is set, or an option has no check to belong to.
	pub fn kind(&self) -> Result<&'static str, String> {
		let set: Vec<&'static str> = [
			("count", self.count.is_some()),
			("exists", self.exists.is_some()),
			("absent", self.absent.is_some()),
			("all", self.all.is_some()),
			("any", self.any.is_some()),
			("equal", self.equal.is_some()),
			("aligned", self.aligned.is_some()),
			("spacing", self.spacing.is_some()),
			("no_overlap", self.no_overlap.is_some()),
			("inside", self.inside.is_some()),
			("min_size", self.min_size.is_some()),
			("text", self.text.is_some()),
			("named", self.named.is_some()),
			("focus_order", self.focus_order.is_some()),
		]
		.into_iter()
		.filter_map(|(name, on)| on.then_some(name))
		.collect();
		match set.as_slice() {
			[one] => Ok(one),
			[] => Err("a check needs one of count, exists, absent, all, any, equal, aligned, spacing, no_overlap, inside, min_size, text, named, focus_order".into()),
			many => Err(format!("a check holds one check, not {}", many.join(" and "))),
		}
	}

	/// Runs the check on `nodes`, the query's matches in the order it sorted them.
	pub fn run(&self, env: &Env<'_>, nodes: &[&NodeInfo]) -> CheckResult {
		let kind = match self.kind() {
			Ok(kind) => kind,
			Err(message) => return plain("invalid", false, message),
		};
		let tolerance = self.tolerance.unwrap_or(DEFAULT_TOLERANCE).abs();
		match kind {
			"count" => self.run_count(nodes),
			"exists" => {
				let want = self.exists.unwrap_or(true);
				plain(
					kind,
					nodes.is_empty() != want,
					format!("{} node(s) matched", nodes.len()),
				)
			}
			"absent" => {
				let want = self.absent.unwrap_or(true);
				plain(
					kind,
					nodes.is_empty() == want,
					format!("{} node(s) matched", nodes.len()),
				)
			}
			"all" => {
				let spec = self.all.clone().unwrap_or_default();
				let bad: Vec<&NodeInfo> = nodes
					.iter()
					.copied()
					.filter(|node| !spec.holds(node))
					.collect();
				result(
					kind,
					&bad,
					format!("all {} match {}", nodes.len(), spec.describe()),
					format!(
						"{} of {} do not match {}",
						bad.len(),
						nodes.len(),
						spec.describe()
					),
				)
			}
			"any" => {
				let spec = self.any.clone().unwrap_or_default();
				let ok = nodes.iter().any(|node| spec.holds(node));
				plain(
					kind,
					ok,
					if ok {
						format!("one matches {}", spec.describe())
					} else {
						format!("none of {} matches {}", nodes.len(), spec.describe())
					},
				)
			}
			"equal" => run_equal(
				self.equal.unwrap_or(Dimension::Size),
				tolerance,
				self.per_row,
				env,
				nodes,
			),
			"aligned" => run_aligned(
				self.aligned.unwrap_or(Edge::Top),
				tolerance,
				self.per_row,
				env,
				nodes,
			),
			"spacing" => run_spacing(
				self.spacing.unwrap_or(Axis::Horizontal),
				&self.gap.clone().unwrap_or_default(),
				tolerance,
				nodes,
			),
			"no_overlap" => run_no_overlap(nodes),
			"inside" => {
				let selector = self.inside.clone().unwrap_or_default();
				match env.snapshot.first(&selector) {
					Err(error) => plain(kind, false, error.message),
					Ok(outer) => {
						let bad: Vec<&NodeInfo> = nodes
							.iter()
							.copied()
							.filter(|node| node.id != outer.id && !outer.bounds.holds(&node.bounds))
							.collect();
						result(
							kind,
							&bad,
							format!("all {} lie inside {}", nodes.len(), outer.path),
							format!("{} lie outside {}", bad.len(), outer.path),
						)
					}
				}
			}
			"min_size" => {
				let spec = self.min_size.unwrap_or(SizeSpec { w: 0.0, h: 0.0 });
				let bad: Vec<&NodeInfo> = nodes
					.iter()
					.copied()
					.filter(|node| {
						node.bounds.w + tolerance < spec.w || node.bounds.h + tolerance < spec.h
					})
					.collect();
				result(
					kind,
					&bad,
					format!("all {} are at least {}x{}", nodes.len(), spec.w, spec.h),
					format!("{} are smaller than {}x{}", bad.len(), spec.w, spec.h),
				)
			}
			"text" => run_text(&self.text.clone().unwrap_or_default(), nodes),
			"named" => {
				let bad: Vec<&NodeInfo> = nodes
					.iter()
					.copied()
					.filter(|node| node.actions.iter().any(|a| a == "Focus"))
					.filter(|node| {
						node.name.as_deref().is_none_or(str::is_empty)
							&& node.value.as_deref().is_none_or(str::is_empty)
					})
					.collect();
				result(
					kind,
					&bad,
					"every focusable node has a name".into(),
					format!("{} focusable node(s) have no name", bad.len()),
				)
			}
			_ => self.run_focus_order(env),
		}
	}

	fn run_count(&self, nodes: &[&NodeInfo]) -> CheckResult {
		let spec = self.count.clone().unwrap_or_default();
		let n = nodes.len();
		let ok = spec.eq.is_none_or(|v| n == v)
			&& spec.min.is_none_or(|v| n >= v)
			&& spec.max.is_none_or(|v| n <= v);
		let want = serde_json::to_string(&spec).unwrap_or_default();
		plain(
			"count",
			ok,
			if ok {
				format!("{n} matched, within {want}")
			} else {
				format!("{n} matched, wanted {want}")
			},
		)
	}

	fn run_focus_order(&self, env: &Env<'_>) -> CheckResult {
		let wanted = self.focus_order.clone().unwrap_or_default();
		let mut ids = Vec::new();
		for path in &wanted {
			match env.snapshot.by_path(path) {
				Some(node) => ids.push((path, node.id)),
				None => return plain("focus_order", false, format!("no node at path {path:?}")),
			}
		}
		// The wanted nodes must appear in Tab order as a subsequence.
		let mut at = 0;
		for (path, id) in &ids {
			match env.focus_order[at..]
				.iter()
				.position(|visited| visited == id)
			{
				Some(found) => at += found + 1,
				None => {
					return plain(
						"focus_order",
						false,
						format!("Tab does not reach {path:?} after the nodes before it"),
					);
				}
			}
		}
		plain(
			"focus_order",
			true,
			format!("Tab visits all {} in order", wanted.len()),
		)
	}
}

fn run_equal(
	dimension: Dimension,
	tolerance: f64,
	per_row: bool,
	env: &Env<'_>,
	nodes: &[&NodeInfo],
) -> CheckResult {
	if nodes.is_empty() {
		return plain("equal", true, "nothing to compare".into());
	}
	let groups: Vec<Vec<&NodeInfo>> = if per_row {
		rows(env, nodes)
	} else {
		vec![nodes.to_vec()]
	};
	let mut bad: Vec<&NodeInfo> = Vec::new();
	let mut worst: Option<(&NodeInfo, Bounds)> = None;
	for group in &groups {
		let Some(first) = group.first() else {
			continue;
		};
		for node in group.iter().skip(1) {
			let wide = (node.bounds.w - first.bounds.w).abs() > tolerance;
			let tall = (node.bounds.h - first.bounds.h).abs() > tolerance;
			let differs = match dimension {
				Dimension::Width => wide,
				Dimension::Height => tall,
				Dimension::Size => wide || tall,
			};
			if differs {
				bad.push(node);
				worst.get_or_insert((first, first.bounds));
			}
		}
	}
	let name = format!("{dimension:?}").to_lowercase();
	let scope = if per_row { " in a row" } else { "" };
	let sizes: Vec<String> = nodes
		.iter()
		.map(|node| format!("{:.1}x{:.1}", node.bounds.w, node.bounds.h))
		.take(8)
		.collect();
	result(
		"equal",
		&bad,
		format!("all {} have the same {name}{scope}", nodes.len()),
		format!(
			"{} differ in {name}{scope} from the first of their row ({}); sizes: {}",
			bad.len(),
			worst.map_or_else(String::new, |(first, _)| first.path.clone()),
			sizes.join(", ")
		),
	)
}

fn edge_of(bounds: &Bounds, edge: Edge) -> f64 {
	match edge {
		Edge::Top => bounds.y,
		Edge::Bottom => bounds.bottom(),
		Edge::Left => bounds.x,
		Edge::Right => bounds.right(),
		Edge::CentreX => bounds.centre().0,
		Edge::CentreY => bounds.centre().1,
	}
}

/// Splits `nodes` into visual rows: a node joins the current row when its vertical centre is
/// inside the row's first node.
fn rows<'a>(env: &Env<'_>, nodes: &[&'a NodeInfo]) -> Vec<Vec<&'a NodeInfo>> {
	let ordered = env.snapshot.reading_order(nodes.to_vec());
	let mut rows: Vec<Vec<&NodeInfo>> = Vec::new();
	for node in ordered {
		let centre = node.bounds.centre().1;
		match rows.last_mut() {
			Some(row)
				if centre >= row[0].bounds.y - EDGE_SLACK
					&& centre <= row[0].bounds.bottom() + EDGE_SLACK =>
			{
				row.push(node);
			}
			_ => rows.push(vec![node]),
		}
	}
	rows
}

const EDGE_SLACK: f64 = 0.01;

fn run_aligned(
	edge: Edge,
	tolerance: f64,
	per_row: bool,
	env: &Env<'_>,
	nodes: &[&NodeInfo],
) -> CheckResult {
	let groups: Vec<Vec<&NodeInfo>> = if per_row {
		rows(env, nodes)
	} else {
		vec![nodes.to_vec()]
	};
	let mut bad: Vec<&NodeInfo> = Vec::new();
	for group in &groups {
		let Some(first) = group.first() else {
			continue;
		};
		let reference = edge_of(&first.bounds, edge);
		bad.extend(
			group
				.iter()
				.copied()
				.skip(1)
				.filter(|node| (edge_of(&node.bounds, edge) - reference).abs() > tolerance),
		);
	}
	let name = format!("{edge:?}").to_lowercase();
	result(
		"aligned",
		&bad,
		format!(
			"{} node(s) line up on {name}{}",
			nodes.len(),
			if per_row {
				format!(" in {} row(s)", groups.len())
			} else {
				String::new()
			}
		),
		format!("{} do not line up on {name}", bad.len()),
	)
}

fn run_spacing(axis: Axis, spec: &GapSpec, tolerance: f64, nodes: &[&NodeInfo]) -> CheckResult {
	let mut sorted: Vec<&NodeInfo> = nodes.to_vec();
	match axis {
		Axis::Horizontal => sorted.sort_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x)),
		Axis::Vertical => sorted.sort_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y)),
	}
	let mut gaps: Vec<(f64, &NodeInfo)> = Vec::new();
	for pair in sorted.windows(2) {
		let (a, b) = (pair[0], pair[1]);
		// Only neighbours that share the other axis are neighbours.
		let (gap, shares) = match axis {
			Axis::Horizontal => (
				b.bounds.x - a.bounds.right(),
				a.bounds.y < b.bounds.bottom() && b.bounds.y < a.bounds.bottom(),
			),
			Axis::Vertical => (
				b.bounds.y - a.bounds.bottom(),
				a.bounds.x < b.bounds.right() && b.bounds.x < a.bounds.right(),
			),
		};
		if shares {
			gaps.push((gap, b));
		}
	}
	let mut bad: Vec<&NodeInfo> = Vec::new();
	if let Some(&(first, _)) = gaps.first() {
		for &(gap, node) in &gaps {
			let off = (spec.equal && (gap - first).abs() > tolerance)
				|| spec.min.is_some_and(|min| gap < min - tolerance)
				|| spec.max.is_some_and(|max| gap > max + tolerance);
			if off {
				bad.push(node);
			}
		}
	}
	let listed: Vec<String> = gaps
		.iter()
		.map(|(gap, _)| format!("{gap:.1}"))
		.take(10)
		.collect();
	result(
		"spacing",
		&bad,
		format!("{} gap(s): {}", gaps.len(), listed.join(", ")),
		format!("{} gap(s) are off; gaps: {}", bad.len(), listed.join(", ")),
	)
}

fn run_no_overlap(nodes: &[&NodeInfo]) -> CheckResult {
	let mut bad: Vec<&NodeInfo> = Vec::new();
	for (i, a) in nodes.iter().enumerate() {
		for b in &nodes[i + 1..] {
			if a.bounds.overlaps(&b.bounds) {
				for node in [*a, *b] {
					if !bad.iter().any(|seen| seen.id == node.id) {
						bad.push(node);
					}
				}
			}
		}
	}
	result(
		"no_overlap",
		&bad,
		format!("none of {} overlap", nodes.len()),
		format!("{} overlap another match", bad.len()),
	)
}

fn run_text(spec: &TextSpec, nodes: &[&NodeInfo]) -> CheckResult {
	let bad: Vec<&NodeInfo> = nodes
		.iter()
		.copied()
		.filter(|node| {
			let text = match spec.field {
				TextField::Name => node.name.as_deref(),
				TextField::Value => node.value.as_deref(),
			};
			let Some(text) = text else {
				return true;
			};
			!(spec.equals.as_deref().is_none_or(|v| text == v)
				&& spec.contains.as_deref().is_none_or(|v| text.contains(v))
				&& spec.prefix.as_deref().is_none_or(|v| text.starts_with(v))
				&& spec
					.matches
					.as_deref()
					.is_none_or(|v| text_matches(spec.mode, text, v)))
		})
		.collect();
	let shown = serde_json::to_string(spec).unwrap_or_default();
	result(
		"text",
		&bad,
		format!("all {} satisfy {shown}", nodes.len()),
		format!("{} do not satisfy {shown}", bad.len()),
	)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::protocol::NodeInfo;

	fn node(id: u64, name: &str, x: f64, y: f64, w: f64, h: f64) -> NodeInfo {
		NodeInfo {
			id,
			window: 1,
			path: format!("n{id}"),
			role: "ListItem".into(),
			name: Some(name.into()),
			value: None,
			numeric: None,
			toggled: None,
			level: None,
			disabled: false,
			focused: false,
			visible: true,
			expanded: None,
			live: None,
			actions: vec![],
			bounds: Bounds { x, y, w, h },
			children: vec![],
			parent: None,
			landmark: None,
		}
	}

	fn run(check: serde_json::Value, nodes: &[NodeInfo]) -> CheckResult {
		let snapshot = Snapshot::from_nodes(1, 400.0, 300.0, false, nodes.to_vec());
		let refs: Vec<&NodeInfo> = snapshot.nodes.iter().collect();
		let check: Check = serde_json::from_value(check).expect("check");
		check.run(
			&Env {
				snapshot: &snapshot,
				focus_order: &[],
			},
			&refs,
		)
	}

	/// Two rows of two cards; the second row's cards are shorter.
	fn grid(second_height: f64) -> Vec<NodeInfo> {
		vec![
			node(1, "A", 0.0, 0.0, 100.0, 80.0),
			node(2, "B", 110.0, 0.0, 100.0, 80.0),
			node(3, "C", 0.0, 90.0, 100.0, second_height),
			node(4, "D", 110.0, 90.0, 100.0, second_height),
		]
	}

	#[test]
	fn count_passes_and_fails_with_the_range() {
		let nodes = grid(80.0);
		assert!(run(serde_json::json!({"count": {"min": 2, "max": 4}}), &nodes).ok);
		assert!(run(serde_json::json!({"count": {"eq": 4}}), &nodes).ok);
		let failed = run(serde_json::json!({"count": {"min": 5}}), &nodes);
		assert!(!failed.ok);
		assert!(failed.detail.contains("4 matched"), "{}", failed.detail);
	}

	#[test]
	fn exists_and_absent_read_the_match_set() {
		let nodes = grid(80.0);
		assert!(run(serde_json::json!({"exists": true}), &nodes).ok);
		assert!(!run(serde_json::json!({"absent": true}), &nodes).ok);
		assert!(run(serde_json::json!({"absent": true}), &[]).ok);
		assert!(!run(serde_json::json!({"exists": true}), &[]).ok);
	}

	#[test]
	fn all_and_any_check_state() {
		let mut nodes = grid(80.0);
		assert!(
			run(
				serde_json::json!({"all": {"enabled": true, "visible": true}}),
				&nodes
			)
			.ok
		);
		nodes[2].disabled = true;
		let failed = run(serde_json::json!({"all": {"enabled": true}}), &nodes);
		assert!(!failed.ok);
		assert_eq!(failed.offenders, ["n3"]);
		assert!(run(serde_json::json!({"any": {"disabled": true}}), &nodes).ok);
		assert!(!run(serde_json::json!({"any": {"focused": true}}), &nodes).ok);
	}

	#[test]
	fn equal_height_passes_within_the_tolerance_and_names_the_offenders() {
		assert!(run(serde_json::json!({"equal": "height"}), &grid(80.0)).ok);
		assert!(run(serde_json::json!({"equal": "height"}), &grid(80.4)).ok);
		let failed = run(
			serde_json::json!({"equal": "height", "tolerance": 0.5}),
			&grid(60.0),
		);
		assert!(!failed.ok);
		assert_eq!(failed.offenders, ["n3", "n4"]);
		assert!(failed.detail.contains("height"), "{}", failed.detail);
		assert!(run(serde_json::json!({"equal": "width"}), &grid(60.0)).ok);
		assert!(!run(serde_json::json!({"equal": "size"}), &grid(60.0)).ok);
	}

	#[test]
	fn equal_per_row_lets_rows_differ_but_not_cards_in_a_row() {
		// Rows of 80 and 60 are fine row by row, and not fine across the whole grid.
		let nodes = grid(60.0);
		assert!(
			run(
				serde_json::json!({"equal": "height", "per_row": true}),
				&nodes
			)
			.ok
		);
		assert!(!run(serde_json::json!({"equal": "height"}), &nodes).ok);
		let mut ragged = grid(60.0);
		ragged[3].bounds.h = 70.0;
		let failed = run(
			serde_json::json!({"equal": "height", "per_row": true}),
			&ragged,
		);
		assert!(!failed.ok);
		assert_eq!(failed.offenders, ["n4"]);
	}

	#[test]
	fn aligned_compares_all_or_each_row() {
		let nodes = grid(80.0);
		assert!(!run(serde_json::json!({"aligned": "top"}), &nodes).ok);
		assert!(
			run(
				serde_json::json!({"aligned": "top", "per_row": true}),
				&nodes
			)
			.ok
		);
		assert!(
			run(
				serde_json::json!({"aligned": "left"}),
				&[nodes[0].clone(), nodes[2].clone()]
			)
			.ok
		);
		let mut off = grid(80.0);
		off[3].bounds.y += 3.0;
		let failed = run(serde_json::json!({"aligned": "top", "per_row": true}), &off);
		assert!(!failed.ok);
		assert_eq!(failed.offenders, ["n4"]);
		assert!(
			run(
				serde_json::json!({"aligned": "centre_x"}),
				&[nodes[0].clone(), nodes[2].clone()]
			)
			.ok
		);
	}

	#[test]
	fn spacing_checks_equal_and_ranged_gaps_between_neighbours() {
		let nodes = grid(80.0);
		let row = &nodes[..2];
		assert!(
			run(
				serde_json::json!({"spacing": "horizontal", "gap": {"equal": true, "min": 8.0, "max": 12.0}}),
				row
			)
			.ok
		);
		assert!(
			!run(
				serde_json::json!({"spacing": "horizontal", "gap": {"min": 12.0}}),
				row
			)
			.ok
		);
		let uneven = vec![
			node(1, "A", 0.0, 0.0, 10.0, 10.0),
			node(2, "B", 20.0, 0.0, 10.0, 10.0),
			node(3, "C", 50.0, 0.0, 10.0, 10.0),
		];
		let failed = run(
			serde_json::json!({"spacing": "horizontal", "gap": {"equal": true}}),
			&uneven,
		);
		assert!(!failed.ok);
		assert_eq!(failed.offenders, ["n3"]);
		assert!(
			run(
				serde_json::json!({"spacing": "vertical", "gap": {"equal": true}}),
				&[nodes[0].clone(), nodes[2].clone()]
			)
			.ok
		);
	}

	#[test]
	fn no_overlap_lets_edges_touch_but_not_cross() {
		let mut nodes = vec![
			node(1, "A", 0.0, 0.0, 10.0, 10.0),
			node(2, "B", 10.0, 0.0, 10.0, 10.0),
		];
		assert!(run(serde_json::json!({"no_overlap": true}), &nodes).ok);
		nodes[1].bounds.x = 9.0;
		let failed = run(serde_json::json!({"no_overlap": true}), &nodes);
		assert!(!failed.ok);
		assert_eq!(failed.offenders, ["n1", "n2"]);
	}

	#[test]
	fn inside_and_min_size_use_the_boxes() {
		let mut nodes = vec![node(1, "Frame", 0.0, 0.0, 100.0, 100.0)];
		nodes.push(node(2, "In", 10.0, 10.0, 20.0, 20.0));
		nodes.push(node(3, "Out", 90.0, 90.0, 20.0, 20.0));
		let snapshot = Snapshot::from_nodes(1, 400.0, 300.0, false, nodes.clone());
		let members: Vec<&NodeInfo> = snapshot.nodes[1..].iter().collect();
		let env = Env {
			snapshot: &snapshot,
			focus_order: &[],
		};
		let check: Check = serde_json::from_value(serde_json::json!({"inside": {"name": "Frame"}}))
			.expect("check");
		let result = check.run(&env, &members);
		assert!(!result.ok);
		assert_eq!(result.offenders, ["n3"]);
		assert!(
			run(
				serde_json::json!({"min_size": {"w": 20.0, "h": 20.0}}),
				&nodes[1..]
			)
			.ok
		);
		assert!(
			!run(
				serde_json::json!({"min_size": {"w": 44.0, "h": 44.0}}),
				&nodes[1..]
			)
			.ok
		);
	}

	#[test]
	fn text_checks_names_and_values() {
		let nodes = vec![
			node(1, "Use Dusk", 0.0, 0.0, 1.0, 1.0),
			node(2, "Use Dawn", 0.0, 0.0, 1.0, 1.0),
		];
		assert!(
			run(
				serde_json::json!({"text": {"field": "name", "matches": "Use *", "match": "glob"}}),
				&nodes
			)
			.ok
		);
		assert!(run(serde_json::json!({"text": {"prefix": "Use"}}), &nodes).ok);
		let failed = run(serde_json::json!({"text": {"equals": "Use Dusk"}}), &nodes);
		assert_eq!(failed.offenders, ["n2"]);
		assert!(
			!run(
				serde_json::json!({"text": {"field": "value", "contains": "x"}}),
				&nodes
			)
			.ok
		);
	}

	#[test]
	fn named_flags_a_focusable_node_without_a_name() {
		let mut nodes = vec![
			node(1, "Save", 0.0, 0.0, 1.0, 1.0),
			node(2, "", 0.0, 0.0, 1.0, 1.0),
		];
		nodes[0].actions = vec!["Focus".into()];
		nodes[1].actions = vec!["Focus".into()];
		nodes[1].name = None;
		let failed = run(serde_json::json!({"named": true}), &nodes);
		assert!(!failed.ok);
		assert_eq!(failed.offenders, ["n2"]);
		assert!(run(serde_json::json!({"named": true}), &nodes[..1]).ok);
	}

	#[test]
	fn focus_order_needs_the_paths_in_tab_order() {
		let nodes = grid(80.0);
		let snapshot = Snapshot::from_nodes(1, 400.0, 300.0, false, nodes);
		let refs: Vec<&NodeInfo> = snapshot.nodes.iter().collect();
		let env = Env {
			snapshot: &snapshot,
			focus_order: &[1, 2, 3, 4],
		};
		let ok: Check =
			serde_json::from_value(serde_json::json!({"focus_order": ["n1", "n3", "n4"]}))
				.expect("check");
		assert!(ok.run(&env, &refs).ok);
		let wrong: Check = serde_json::from_value(serde_json::json!({"focus_order": ["n3", "n1"]}))
			.expect("check");
		assert!(!wrong.run(&env, &refs).ok);
		let missing: Check =
			serde_json::from_value(serde_json::json!({"focus_order": ["nope"]})).expect("check");
		assert!(!missing.run(&env, &refs).ok);
	}

	#[test]
	fn a_check_needs_exactly_one_check_key() {
		let none = run(serde_json::json!({"tolerance": 1.0}), &[]);
		assert!(!none.ok);
		assert_eq!(none.check, "invalid");
		let two = run(serde_json::json!({"exists": true, "absent": true}), &[]);
		assert!(!two.ok);
		assert!(two.detail.contains("exists and absent"), "{}", two.detail);
	}
}
