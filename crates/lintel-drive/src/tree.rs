// The tree snapshot: AccessKit nodes as drive nodes, with paths, visibility and selector matching.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The tree snapshot.
//!
//! A [`Snapshot`] is one window's AccessKit tree converted for clients: bounds in logical pixels,
//! a readable [`path`](NodeInfo::path) for every node, a `visible` flag and the state flags.
//! Queries, assertions and selectors are pure functions over it, so they never touch the app.
//!
//! **Paths.** A path is the chain of segments from the window down, joined with `/`. A segment is
//! the landmark name (`content`, `sidebar`) for a landmark, otherwise the role and the quoted
//! name, `Button "Use"`, or the bare role for an unnamed node. A node whose segment equals a
//! sibling's gets an index among those siblings: `ListItem "Dusk"[1]`. Names are cut at 48
//! characters, `"` becomes `'` and `/` becomes `∕`, so a path splits cleanly. The same screen
//! gives the same paths on every run and every OS; widget ids are good for one session.

use std::collections::HashMap;

use accesskit::{Action, Live, NodeId, Role, TreeUpdate};
use lintel_core::a11y::WINDOW_NODE;

use crate::protocol::{
	Bounds, DriveError, ErrorCode, MatchMode, NodeInfo, Numeric, Selector, StateSelector,
};

/// The longest name a path segment holds.
const SEGMENT_NAME: usize = 48;

/// One window's tree, ready to query.
#[derive(Clone, Debug)]
pub struct Snapshot {
	/// The window.
	pub window: u64,
	/// The window's logical width.
	pub width: f64,
	/// The window's logical height.
	pub height: f64,
	/// The reading direction is right to left.
	pub rtl: bool,
	/// Every node, parents before children, children in tree order.
	pub nodes: Vec<NodeInfo>,
	index: HashMap<u64, usize>,
}

/// The landmark a role is, by its canonical name.
fn landmark_of(role: Role) -> Option<&'static str> {
	Some(match role {
		Role::Main => "content",
		Role::Navigation => "sidebar",
		Role::Banner => "banner",
		Role::ContentInfo => "status",
		Role::Complementary => "aside",
		Role::Search => "search",
		Role::Region => "region",
		_ => return None,
	})
}

/// The names that select a landmark.
fn landmark_matches(canonical: &str, wanted: &str) -> bool {
	canonical == wanted
		|| matches!(
			(canonical, wanted),
			("content", "main")
				| ("sidebar", "navigation")
				| ("status", "contentinfo")
				| ("aside", "complementary")
				| ("banner", "header")
		)
}

fn segment(node: &NodeInfo) -> String {
	if let Some(landmark) = &node.landmark {
		return match (&node.name, landmark.as_str()) {
			(Some(name), "region") => format!("region \"{}\"", clean(name)),
			_ => landmark.clone(),
		};
	}
	match &node.name {
		Some(name) if !name.is_empty() => format!("{} \"{}\"", node.role, clean(name)),
		_ => node.role.clone(),
	}
}

fn clean(name: &str) -> String {
	let mut out: String = name
		.chars()
		.take(SEGMENT_NAME)
		.map(|c| match c {
			'"' => '\'',
			'/' => '∕',
			'\n' | '\r' | '\t' => ' ',
			c => c,
		})
		.collect();
	if name.chars().count() > SEGMENT_NAME {
		out.push('…');
	}
	out
}

impl Snapshot {
	/// Converts `update`, whose bounds are physical pixels at `scale`, for a window of
	/// `width` by `height` logical pixels.
	pub fn build(
		window: u64,
		update: &TreeUpdate,
		scale: f64,
		width: f64,
		height: f64,
		rtl: bool,
	) -> Snapshot {
		let by_id: HashMap<NodeId, &accesskit::Node> =
			update.nodes.iter().map(|(id, node)| (*id, node)).collect();
		let root = update.tree.as_ref().map_or(WINDOW_NODE, |tree| tree.root);
		let mut snapshot = Snapshot {
			window,
			width,
			height,
			rtl,
			nodes: Vec::with_capacity(update.nodes.len()),
			index: HashMap::new(),
		};
		let window_box = Bounds {
			x: 0.0,
			y: 0.0,
			w: width,
			h: height,
		};
		let mut ctx = Walk {
			by_id: &by_id,
			focus: update.focus,
			scale,
			window,
		};
		ctx.visit(&mut snapshot, root, None, "", Some(window_box));
		snapshot
	}

	/// An empty snapshot, for a window with no tree.
	pub fn empty(window: u64) -> Snapshot {
		Snapshot {
			window,
			width: 0.0,
			height: 0.0,
			rtl: false,
			nodes: Vec::new(),
			index: HashMap::new(),
		}
	}

	/// Builds a snapshot from finished nodes, for tests and adapters.
	pub fn from_nodes(
		window: u64,
		width: f64,
		height: f64,
		rtl: bool,
		nodes: Vec<NodeInfo>,
	) -> Snapshot {
		let index = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
		Snapshot {
			window,
			width,
			height,
			rtl,
			nodes,
			index,
		}
	}

	/// The node with `id`.
	pub fn get(&self, id: u64) -> Option<&NodeInfo> {
		self.index.get(&id).map(|&i| &self.nodes[i])
	}

	/// The node at `path`.
	pub fn by_path(&self, path: &str) -> Option<&NodeInfo> {
		self.nodes.iter().find(|node| node.path == path)
	}

	/// The focused node, if a node other than the window has the focus.
	pub fn focused(&self) -> Option<&NodeInfo> {
		self.nodes
			.iter()
			.find(|node| node.focused && node.role != "Window")
			.or_else(|| self.nodes.iter().find(|node| node.focused))
	}

	/// The topmost node whose box holds the point: the last in tree order, since later siblings
	/// paint over earlier ones.
	pub fn node_at(&self, x: f64, y: f64) -> Option<&NodeInfo> {
		self.nodes
			.iter()
			.rev()
			.find(|node| node.bounds.w > 0.0 && node.bounds.h > 0.0 && node.bounds.contains(x, y))
	}

	/// Whether `node` has an ancestor matching `selector`.
	fn within(&self, node: &NodeInfo, selector: &Selector) -> bool {
		let mut current = node.parent;
		while let Some(id) = current {
			let Some(parent) = self.get(id) else {
				return false;
			};
			if self.matches_one(parent, selector) {
				return true;
			}
			current = parent.parent;
		}
		false
	}

	/// Whether `node` matches every field of `selector` except `nth`.
	pub fn matches_one(&self, node: &NodeInfo, selector: &Selector) -> bool {
		if selector.id.is_some_and(|id| id != node.id) {
			return false;
		}
		if let Some(path) = &selector.path
			&& !text_matches(selector.mode, &node.path, path)
		{
			return false;
		}
		if let Some(role) = &selector.role
			&& *role != node.role
		{
			return false;
		}
		if let Some(name) = &selector.name
			&& !node
				.name
				.as_deref()
				.is_some_and(|text| text_matches(selector.mode, text, name))
		{
			return false;
		}
		if let Some(value) = &selector.value
			&& !node
				.value
				.as_deref()
				.is_some_and(|text| text_matches(selector.mode, text, value))
		{
			return false;
		}
		if selector
			.level
			.is_some_and(|level| node.level != Some(level))
		{
			return false;
		}
		if let Some(wanted) = &selector.landmark
			&& !node
				.landmark
				.as_deref()
				.is_some_and(|canonical| landmark_matches(canonical, wanted))
		{
			return false;
		}
		if let Some(state) = &selector.state
			&& !state_matches(node, state)
		{
			return false;
		}
		if let Some(within) = &selector.within
			&& !self.within(node, within)
		{
			return false;
		}
		true
	}

	/// The nodes matching `selector`, in tree order, with `nth` applied.
	pub fn select(&self, selector: &Selector) -> Vec<&NodeInfo> {
		let matched: Vec<&NodeInfo> = self
			.nodes
			.iter()
			.filter(|node| self.matches_one(node, selector))
			.collect();
		match selector.nth {
			Some(n) => matched.into_iter().nth(n).into_iter().collect(),
			None => matched,
		}
	}

	/// The one node matching `selector`.
	///
	/// # Errors
	///
	/// `not_found` with the closest names, or `ambiguous` with the matches' paths.
	pub fn one(&self, selector: &Selector) -> Result<&NodeInfo, DriveError> {
		let mut matched = self.select(selector);
		match matched.len() {
			1 => Ok(matched.remove(0)),
			0 => Err(self.not_found(selector)),
			count => {
				let paths: Vec<&str> = matched.iter().take(10).map(|n| n.path.as_str()).collect();
				Err(DriveError::with(
					ErrorCode::Ambiguous,
					format!("{count} nodes match; add `nth`, `within` or a longer name"),
					serde_json::json!({"matches": paths}),
				))
			}
		}
	}

	/// The first node matching `selector`, in tree order.
	///
	/// # Errors
	///
	/// `not_found`.
	pub fn first(&self, selector: &Selector) -> Result<&NodeInfo, DriveError> {
		self.select(selector)
			.into_iter()
			.next()
			.ok_or_else(|| self.not_found(selector))
	}

	/// The `not_found` error for `selector`, listing names that share its role or look like its
	/// name.
	pub fn not_found(&self, selector: &Selector) -> DriveError {
		let wanted = selector.name.as_deref().unwrap_or("").to_lowercase();
		let mut candidates: Vec<String> = Vec::new();
		for node in &self.nodes {
			let Some(name) = node.name.as_deref().filter(|name| !name.is_empty()) else {
				continue;
			};
			let same_role = selector.role.as_ref().is_none_or(|role| *role == node.role);
			let lower = name.to_lowercase();
			let close = !wanted.is_empty() && (lower.contains(&wanted) || wanted.contains(&lower));
			if (same_role && (wanted.is_empty() || close)) || (close && selector.role.is_some()) {
				let entry = format!("{} \"{}\"", node.role, name);
				if !candidates.contains(&entry) {
					candidates.push(entry);
				}
			}
			if candidates.len() >= 12 {
				break;
			}
		}
		DriveError::with(
			ErrorCode::NotFound,
			format!(
				"no node matches {}",
				serde_json::to_string(selector).unwrap_or_default()
			),
			serde_json::json!({"candidates": candidates}),
		)
	}

	/// The nodes in reading order: top to bottom, and within a row start to end (right to left in
	/// a right-to-left window). Tops within half a pixel share a row.
	pub fn reading_order<'a>(&self, mut nodes: Vec<&'a NodeInfo>) -> Vec<&'a NodeInfo> {
		nodes.sort_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y));
		let mut out: Vec<&NodeInfo> = Vec::with_capacity(nodes.len());
		let mut row: Vec<&NodeInfo> = Vec::new();
		let mut row_top = f64::NEG_INFINITY;
		let flush = |row: &mut Vec<&'a NodeInfo>, out: &mut Vec<&'a NodeInfo>| {
			row.sort_by(|a, b| {
				if self.rtl {
					b.bounds.right().total_cmp(&a.bounds.right())
				} else {
					a.bounds.x.total_cmp(&b.bounds.x)
				}
			});
			out.append(row);
		};
		for node in nodes {
			if node.bounds.y - row_top > 0.5 {
				flush(&mut row, &mut out);
				row_top = node.bounds.y;
			}
			row.push(node);
		}
		flush(&mut row, &mut out);
		out
	}

	/// The golden-style text of the tree under `root` (the window if `None`), `depth` levels deep.
	pub fn text(&self, root: Option<u64>, depth: Option<usize>) -> String {
		let mut out = String::new();
		let start = root.or_else(|| self.nodes.first().map(|n| n.id));
		if let Some(start) = start {
			self.text_node(start, 0, depth, &mut out);
		}
		out
	}

	fn text_node(&self, id: u64, level: usize, depth: Option<usize>, out: &mut String) {
		use std::fmt::Write as _;
		let Some(node) = self.get(id) else {
			return;
		};
		for _ in 0..level {
			out.push_str("  ");
		}
		let _ = write!(out, "{}", node.role);
		if let Some(name) = &node.name {
			let _ = write!(out, " name={name:?}");
		}
		if let Some(value) = &node.value {
			let _ = write!(out, " value={value:?}");
		}
		if let Some(toggled) = &node.toggled {
			let _ = write!(out, " toggled={toggled}");
		}
		if node.disabled {
			out.push_str(" disabled");
		}
		if node.focused {
			out.push_str(" focused");
		}
		if !node.visible {
			out.push_str(" hidden");
		}
		let _ = writeln!(
			out,
			" bounds=({:.0},{:.0} {:.0}x{:.0}) id={}",
			node.bounds.x, node.bounds.y, node.bounds.w, node.bounds.h, node.id
		);
		if depth.is_none_or(|limit| level < limit) {
			for child in &node.children {
				self.text_node(*child, level + 1, depth, out);
			}
		}
	}
}

fn state_matches(node: &NodeInfo, state: &StateSelector) -> bool {
	state.disabled.is_none_or(|want| node.disabled == want)
		&& state.focused.is_none_or(|want| node.focused == want)
		&& state.visible.is_none_or(|want| node.visible == want)
		&& state
			.toggled
			.is_none_or(|want| (node.toggled.as_deref() == Some("true")) == want)
		&& state
			.expanded
			.is_none_or(|want| node.expanded.unwrap_or(false) == want)
}

/// Whether `text` matches `pattern` in `mode`. Case-sensitive.
pub fn text_matches(mode: MatchMode, text: &str, pattern: &str) -> bool {
	match mode {
		MatchMode::Exact => text == pattern,
		MatchMode::Contains => text.contains(pattern),
		MatchMode::Prefix => text.starts_with(pattern),
		MatchMode::Suffix => text.ends_with(pattern),
		MatchMode::Glob => glob(pattern, text),
	}
}

/// `*` matches any run (also empty) and `?` one character; everything else is literal.
pub fn glob(pattern: &str, text: &str) -> bool {
	let pattern: Vec<char> = pattern.chars().collect();
	let text: Vec<char> = text.chars().collect();
	let (mut p, mut t) = (0, 0);
	let (mut star, mut mark) = (None, 0);
	while t < text.len() {
		if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) && pattern[p] != '*' {
			p += 1;
			t += 1;
		} else if p < pattern.len() && pattern[p] == '*' {
			star = Some(p);
			mark = t;
			p += 1;
		} else if let Some(s) = star {
			p = s + 1;
			mark += 1;
			t = mark;
		} else {
			return false;
		}
	}
	while p < pattern.len() && pattern[p] == '*' {
		p += 1;
	}
	p == pattern.len()
}

struct Walk<'a> {
	by_id: &'a HashMap<NodeId, &'a accesskit::Node>,
	focus: NodeId,
	scale: f64,
	window: u64,
}

impl Walk<'_> {
	/// Adds `id` and its subtree. `clip` is the box visible content must lie in (the window, cut
	/// by every clipping ancestor), or `None` once nothing can be visible.
	fn visit(
		&mut self,
		out: &mut Snapshot,
		id: NodeId,
		parent: Option<u64>,
		parent_path: &str,
		clip: Option<Bounds>,
	) -> Option<()> {
		let node = *self.by_id.get(&id)?;
		let bounds = node.bounds().map_or_else(Bounds::default, |rect| Bounds {
			x: rect.x0 / self.scale,
			y: rect.y0 / self.scale,
			w: (rect.x1 - rect.x0) / self.scale,
			h: (rect.y1 - rect.y0) / self.scale,
		});
		let visible = !node.is_hidden()
			&& bounds.w > 0.0
			&& bounds.h > 0.0
			&& clip.is_some_and(|clip| clip.intersect(&bounds).is_some());
		let child_clip = if node.clips_children() {
			clip.and_then(|clip| clip.intersect(&bounds))
		} else {
			clip
		};
		let toggled = node.toggled().map(|toggled| {
			match toggled {
				accesskit::Toggled::False => "false",
				accesskit::Toggled::True => "true",
				accesskit::Toggled::Mixed => "mixed",
			}
			.to_string()
		});
		let numeric = node.numeric_value().map(|now| Numeric {
			now,
			min: node.min_numeric_value(),
			max: node.max_numeric_value(),
		});
		let actions: Vec<String> = [Action::Click, Action::Focus, Action::SetValue]
			.into_iter()
			.filter(|action| node.supports_action(*action))
			.map(|action| format!("{action:?}"))
			.collect();
		let live = node.live().and_then(|live| match live {
			Live::Polite => Some("polite".to_string()),
			Live::Assertive => Some("assertive".to_string()),
			Live::Off => None,
		});
		let info = NodeInfo {
			id: id.0,
			window: self.window,
			path: String::new(),
			role: format!("{:?}", node.role()),
			name: node.label().map(str::to_string),
			value: node.value().map(str::to_string),
			numeric,
			toggled,
			level: node.level(),
			disabled: node.is_disabled(),
			focused: self.focus == id,
			visible,
			expanded: node.is_expanded(),
			live,
			actions,
			bounds,
			children: Vec::new(),
			parent,
			landmark: landmark_of(node.role()).map(str::to_string),
		};
		let slot = out.nodes.len();
		out.index.insert(id.0, slot);
		out.nodes.push(info);

		// Paths: a segment repeated among siblings gets an index.
		let children: Vec<NodeId> = node
			.children()
			.iter()
			.copied()
			.filter(|child| self.by_id.contains_key(child))
			.collect();
		let mut segments: Vec<String> = Vec::with_capacity(children.len());
		for child in &children {
			let child_node = self.by_id[child];
			let probe = NodeInfo {
				name: child_node.label().map(str::to_string),
				role: format!("{:?}", child_node.role()),
				landmark: landmark_of(child_node.role()).map(str::to_string),
				..out.nodes[slot].clone()
			};
			segments.push(segment(&probe));
		}
		let mut seen: HashMap<&str, usize> = HashMap::new();
		let mut totals: HashMap<&str, usize> = HashMap::new();
		for segment in &segments {
			*totals.entry(segment.as_str()).or_insert(0) += 1;
		}
		let mut child_ids = Vec::with_capacity(children.len());
		for (child, segment) in children.iter().zip(&segments) {
			let n = seen.entry(segment.as_str()).or_insert(0);
			let own = if totals[segment.as_str()] > 1 {
				format!("{segment}[{n}]")
			} else {
				segment.clone()
			};
			*n += 1;
			let path = if parent_path.is_empty() {
				own
			} else {
				format!("{parent_path}/{own}")
			};
			child_ids.push(child.0);
			self.visit(out, *child, Some(id.0), &path, child_clip);
			let child_slot = out.index[&child.0];
			out.nodes[child_slot].path = path;
		}
		out.nodes[slot].children = child_ids;
		Some(())
	}
}

#[cfg(test)]
pub(crate) mod fixtures {
	use accesskit::{Action, Node, Rect, Role, TreeId, TreeUpdate};
	use lintel_core::a11y::WINDOW_NODE;

	/// A node under construction: `(id, role, name, bounds, children)`.
	pub type Spec = (u64, Role, Option<&'static str>, [f64; 4], Vec<u64>);

	/// A tree update from specs; the first is the window. Buttons are focusable.
	pub fn update(specs: Vec<Spec>, focus: u64) -> TreeUpdate {
		let nodes = specs
			.into_iter()
			.map(|(id, role, name, [x, y, w, h], children)| {
				let mut node = Node::new(role);
				if let Some(name) = name {
					node.set_label(name);
				}
				node.set_bounds(Rect {
					x0: x,
					y0: y,
					x1: x + w,
					y1: y + h,
				});
				if role == Role::Button {
					node.add_action(Action::Focus);
					node.add_action(Action::Click);
				}
				if !children.is_empty() {
					node.set_children(
						children
							.into_iter()
							.map(accesskit::NodeId)
							.collect::<Vec<_>>(),
					);
				}
				(accesskit::NodeId(id), node)
			})
			.collect();
		TreeUpdate {
			nodes,
			tree: None,
			tree_id: TreeId::ROOT,
			focus: accesskit::NodeId(focus),
		}
	}

	/// The window node's id.
	pub const ROOT: u64 = WINDOW_NODE.0;
}

#[cfg(test)]
mod tests {
	use super::fixtures::*;
	use super::*;

	/// A window with a banner, a sidebar of two pages and content with a list of three items
	/// that each hold a "Use" button; the last item is partly outside the window.
	fn sample(scale: f64) -> Snapshot {
		let s = scale;
		let update = update(
			vec![
				(
					1,
					Role::Window,
					Some("Demo"),
					[0.0, 0.0, 400.0 * s, 300.0 * s],
					vec![2, 3, 4],
				),
				(
					2,
					Role::Banner,
					Some("Top"),
					[0.0, 0.0, 400.0 * s, 30.0 * s],
					vec![],
				),
				(
					3,
					Role::Navigation,
					Some("Pages"),
					[0.0, 30.0 * s, 100.0 * s, 270.0 * s],
					vec![5, 6],
				),
				(
					4,
					Role::Main,
					Some("Main"),
					[100.0 * s, 30.0 * s, 300.0 * s, 270.0 * s],
					vec![7],
				),
				(
					5,
					Role::Button,
					Some("Home"),
					[0.0, 40.0 * s, 100.0 * s, 20.0 * s],
					vec![],
				),
				(
					6,
					Role::Button,
					Some("Wallpapers"),
					[0.0, 60.0 * s, 100.0 * s, 20.0 * s],
					vec![],
				),
				(
					7,
					Role::List,
					Some("Wallpapers"),
					[100.0 * s, 40.0 * s, 300.0 * s, 300.0 * s],
					vec![8, 10, 12],
				),
				(
					8,
					Role::ListItem,
					Some("Dusk"),
					[100.0 * s, 40.0 * s, 300.0 * s, 50.0 * s],
					vec![9],
				),
				(
					9,
					Role::Button,
					Some("Use"),
					[300.0 * s, 50.0 * s, 50.0 * s, 20.0 * s],
					vec![],
				),
				(
					10,
					Role::ListItem,
					Some("Dawn"),
					[100.0 * s, 90.0 * s, 300.0 * s, 50.0 * s],
					vec![11],
				),
				(
					11,
					Role::Button,
					Some("Use"),
					[300.0 * s, 100.0 * s, 50.0 * s, 20.0 * s],
					vec![],
				),
				(
					12,
					Role::ListItem,
					Some("Dawn"),
					[100.0 * s, 290.0 * s, 300.0 * s, 50.0 * s],
					vec![13],
				),
				(
					13,
					Role::Button,
					Some("Use"),
					[300.0 * s, 300.0 * s, 50.0 * s, 20.0 * s],
					vec![],
				),
			],
			5,
		);
		Snapshot::build(1, &update, scale, 400.0, 300.0, false)
	}

	#[test]
	fn bounds_are_converted_from_physical_to_logical_pixels() {
		for scale in [1.0, 2.0, 1.5] {
			let snapshot = sample(scale);
			let home = snapshot.by_path("sidebar/Button \"Home\"").expect("home");
			assert_eq!(
				home.bounds,
				Bounds {
					x: 0.0,
					y: 40.0,
					w: 100.0,
					h: 20.0
				},
				"at {scale}x"
			);
		}
	}

	#[test]
	fn paths_use_landmarks_roles_names_and_sibling_indexes() {
		let snapshot = sample(1.0);
		let paths: Vec<&str> = snapshot.nodes.iter().map(|n| n.path.as_str()).collect();
		assert!(paths.contains(&"banner"));
		assert!(paths.contains(&"sidebar/Button \"Wallpapers\""));
		assert!(paths.contains(&"content/List \"Wallpapers\"/ListItem \"Dusk\"/Button \"Use\""));
		// Two items are called "Dawn": they are told apart by index.
		assert!(paths.contains(&"content/List \"Wallpapers\"/ListItem \"Dawn\"[0]"));
		assert!(paths.contains(&"content/List \"Wallpapers\"/ListItem \"Dawn\"[1]/Button \"Use\""));
	}

	#[test]
	fn paths_do_not_depend_on_the_scale_or_a_rebuild() {
		let first: Vec<String> = sample(1.0).nodes.into_iter().map(|n| n.path).collect();
		let again: Vec<String> = sample(1.0).nodes.into_iter().map(|n| n.path).collect();
		let retina: Vec<String> = sample(2.0).nodes.into_iter().map(|n| n.path).collect();
		assert_eq!(first, again);
		assert_eq!(first, retina);
	}

	#[test]
	fn a_node_outside_the_window_is_not_visible() {
		let snapshot = sample(1.0);
		let last = snapshot.get(13).expect("last button");
		assert!(!last.visible, "{last:?}");
		assert!(snapshot.get(9).expect("first button").visible);
		// A zero-sized node (a live region) is never visible.
		assert!(snapshot.get(2).expect("banner").visible);
	}

	#[test]
	fn selectors_match_role_name_mode_state_and_ancestry() {
		let snapshot = sample(1.0);
		let by = |json: serde_json::Value| {
			let selector: Selector = serde_json::from_value(json).expect("selector");
			snapshot.select(&selector).len()
		};
		assert_eq!(by(serde_json::json!({"role": "Button"})), 5);
		assert_eq!(by(serde_json::json!({"role": "Button", "name": "Use"})), 3);
		assert_eq!(
			by(serde_json::json!({"role": "Button", "name": "U", "match": "prefix"})),
			3
		);
		assert_eq!(
			by(serde_json::json!({"name": "perz", "match": "contains"})),
			0
		);
		assert_eq!(
			by(serde_json::json!({"name": "*paper*", "match": "glob"})),
			2
		);
		assert_eq!(
			by(serde_json::json!({"role": "Button", "within": {"landmark": "sidebar"}})),
			2
		);
		assert_eq!(
			by(serde_json::json!({"role": "Button", "within": {"landmark": "main"}})),
			3,
			"main is an alias of content"
		);
		assert_eq!(
			by(serde_json::json!({"role": "Button", "state": {"focused": true}})),
			1
		);
		assert_eq!(
			by(serde_json::json!({"role": "Button", "state": {"visible": false}})),
			1
		);
		assert_eq!(
			by(serde_json::json!({"role": "Button", "name": "Use", "nth": 1})),
			1
		);
		assert_eq!(
			by(serde_json::json!({"name": "dusk"})),
			0,
			"matching is case-sensitive"
		);
	}

	#[test]
	fn not_found_lists_close_names_and_ambiguous_lists_matches() {
		let snapshot = sample(1.0);
		let miss: Selector =
			serde_json::from_value(serde_json::json!({"role": "Button", "name": "Wallpaper"}))
				.expect("selector");
		let error = snapshot.one(&miss).expect_err("no exact match");
		assert_eq!(error.code, ErrorCode::NotFound);
		assert!(
			error.data["candidates"]
				.as_array()
				.expect("candidates")
				.iter()
				.any(|c| c == "Button \"Wallpapers\"")
		);
		let many: Selector =
			serde_json::from_value(serde_json::json!({"role": "Button", "name": "Use"}))
				.expect("selector");
		let error = snapshot.one(&many).expect_err("three match");
		assert_eq!(error.code, ErrorCode::Ambiguous);
		assert_eq!(error.data["matches"].as_array().expect("matches").len(), 3);
	}

	#[test]
	fn node_at_picks_the_topmost_node_under_the_point() {
		let snapshot = sample(1.0);
		assert_eq!(snapshot.node_at(310.0, 55.0).map(|n| n.id), Some(9));
		assert_eq!(snapshot.node_at(150.0, 45.0).map(|n| n.id), Some(8));
		assert_eq!(snapshot.node_at(10.0, 10.0).map(|n| n.id), Some(2));
	}

	#[test]
	fn reading_order_is_top_then_start_and_flips_for_rtl() {
		let snapshot = sample(1.0);
		let buttons = snapshot.select(&Selector {
			role: Some("Button".into()),
			..Selector::default()
		});
		let order: Vec<u64> = snapshot
			.reading_order(buttons.clone())
			.iter()
			.map(|n| n.id)
			.collect();
		assert_eq!(order, [5, 9, 6, 11, 13], "by top, then start");
		// Two nodes in one row, laid out in an RTL window.
		let row = |id, x| {
			NodeInfo {
				bounds: Bounds {
					x,
					y: 5.0,
					w: 10.0,
					h: 10.0,
				},
				..snapshot.get(5).expect("button").clone()
			}
			.with_id(id)
		};
		let rtl = Snapshot::from_nodes(1, 100.0, 100.0, true, vec![row(1, 0.0), row(2, 50.0)]);
		let ids: Vec<u64> = rtl
			.reading_order(rtl.nodes.iter().collect())
			.iter()
			.map(|n| n.id)
			.collect();
		assert_eq!(ids, [2, 1]);
	}

	#[test]
	fn glob_handles_stars_questions_and_literals() {
		assert!(glob("Use *", "Use this"));
		assert!(glob("*", ""));
		assert!(glob("a?c", "abc"));
		assert!(!glob("a?c", "ac"));
		assert!(glob("*b*d", "abcd"));
		assert!(!glob("*b*d", "abce"));
		assert!(!glob("Use", "Use this"));
		assert!(glob("[x]", "[x]"), "brackets are literal");
	}

	impl NodeInfo {
		fn with_id(mut self, id: u64) -> NodeInfo {
			self.id = id;
			self
		}
	}
}
