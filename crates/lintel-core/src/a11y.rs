// The AccessKit tree builder.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The AccessKit tree builder.
//!
//! Every widget that returns a node from [`Widget::access`](crate::widget::Widget::access) becomes
//! a node under a synthetic window root. A widget that returns none is left out and its children
//! move up to the nearest ancestor that has a node. Core fills in the bounds (physical pixels),
//! the children, the disabled flag and the focus action; the widget supplies role, name, value
//! and state. [`dump`] writes the tree as indented text, which is the format of the
//! accessibility goldens, and [`unnamed_focusable`] is the "no focusable node lacks a name" check.

use std::collections::HashMap;
use std::fmt::Write as _;

use accesskit::{Action, Live, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use lintel_i18n::UiText;

use crate::geometry::Size;
use crate::id::WidgetId;
use crate::state::{StateMap, UiState};
use crate::tree::{NO_PARENT, Tree, World};
use crate::widget::{Access, AccessCx, Widget};

/// The id of the window node, which is the root of every tree.
pub const WINDOW_NODE: NodeId = NodeId(1);

/// The accessibility id of a widget.
pub fn node_id(id: WidgetId) -> NodeId {
	NodeId(id.get())
}

/// The ids of the two polite live-region nodes that carry announcements. An announcement is written
/// to one and the other is emptied, then they swap, so announcing the same text twice still changes
/// a live node's text and a screen reader speaks it again.
pub const LIVE_NODES: [NodeId; 2] = [NodeId(2), NodeId(3)];

/// The ids of the two assertive live-region nodes (alerts), used like [`LIVE_NODES`].
pub const ALERT_NODES: [NodeId; 2] = [NodeId(4), NodeId(5)];

/// What the app last announced.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Announcement {
	/// The text.
	pub text: String,
	/// How many announcements there have been; its parity picks the node that carries the text.
	pub count: u64,
}

pub(crate) struct Inputs<'a, Msg> {
	pub tree: &'a Tree<Msg>,
	pub world: &'a World<'a>,
	pub state: &'a StateMap,
	pub ui: &'a UiState,
	pub scale: f64,
	pub viewport: Size,
	pub title: &'a UiText,
	/// The last announcement, if there has been one.
	pub announcement: Option<&'a Announcement>,
	/// The last assertive announcement, if there has been one.
	pub alert: Option<&'a Announcement>,
	/// Include the tree's description: the first update sent to a platform adapter.
	pub first: bool,
}

/// Builds the whole tree for the current state.
pub(crate) fn build<Msg: 'static>(inputs: &Inputs<'_, Msg>) -> TreeUpdate {
	let mut nodes: Vec<(NodeId, Node)> = Vec::new();
	let top = if inputs.tree.nodes.is_empty() {
		Vec::new()
	} else {
		collect(inputs, 0, &mut nodes)
	};

	let mut top = top;
	for (announcement, ids, role, live) in [
		(inputs.announcement, LIVE_NODES, Role::Status, Live::Polite),
		(inputs.alert, ALERT_NODES, Role::Alert, Live::Assertive),
	] {
		let Some(announcement) = announcement else {
			continue;
		};
		// Both live nodes are present from the first announcement on; only one holds the text.
		let carrier = (announcement.count % 2) as usize;
		for (slot, id) in ids.into_iter().enumerate() {
			let mut region = Node::new(role);
			region.set_live(live);
			if slot == carrier {
				region.set_label(announcement.text.clone());
			}
			region.set_bounds(Rect::default());
			nodes.push((id, region));
			top.push(id);
		}
	}

	let mut window = Node::new(Role::Window);
	window.set_label(inputs.title.resolve());
	window.set_bounds(Rect {
		x0: 0.0,
		y0: 0.0,
		x1: inputs.viewport.width * inputs.scale,
		y1: inputs.viewport.height * inputs.scale,
	});
	if !top.is_empty() {
		window.set_children(top);
	}
	nodes.push((WINDOW_NODE, window));

	let focus = inputs
		.ui
		.focus
		.filter(|id| nodes.iter().any(|(node, _)| *node == node_id(*id)))
		.map_or(WINDOW_NODE, node_id);

	TreeUpdate {
		nodes,
		tree: inputs.first.then(|| {
			let mut info = TreeInfo::new(WINDOW_NODE);
			info.toolkit_name = Some("Lintel".to_string());
			info.toolkit_version = Some(env!("CARGO_PKG_VERSION").to_string());
			info
		}),
		tree_id: TreeId::ROOT,
		focus,
	}
}

fn collect<Msg: 'static>(
	inputs: &Inputs<'_, Msg>,
	index: usize,
	nodes: &mut Vec<(NodeId, Node)>,
) -> Vec<NodeId> {
	let node = &inputs.tree.nodes[index];
	let mut children: Vec<NodeId> = Vec::new();
	for child in &node.children {
		children.extend(collect(inputs, *child, nodes));
	}
	let focused = inputs.ui.focus == Some(node.id);
	let cx = AccessCx {
		id: node.id,
		rect: node.rect,
		interaction: crate::state::Interaction {
			hovered: false,
			pressed: false,
			focused,
			focus_visible: focused && inputs.ui.focus_visible,
			disabled: node.disabled,
		},
		theme: inputs.world.theme,
		direction: inputs.world.direction,
		appearance: inputs.world.appearance,
		state: inputs.state,
		scale: inputs.scale,
		window: inputs.ui.window,
		scroll: node.scroll,
	};
	// A focus region is a landmark: its widget's node is named by the region when it has no name of
	// its own, and a widget with no node gets one that holds its children.
	let access = match (node.widget.access(&cx), &node.region) {
		(Some(mut access), Some(region)) => {
			if access.node.label().is_none_or(str::is_empty) {
				access.node.set_label(region.label.resolve());
			}
			Some(access)
		}
		(None, Some(region)) => {
			let mut landmark = Node::new(region.landmark.role());
			landmark.set_label(region.label.resolve());
			Some(Access::new(landmark))
		}
		(access, None) => access,
	};
	let Some(Access {
		node: mut out,
		parts,
	}) = access
	else {
		return children;
	};
	let bounds = cx.physical_rect();
	if let Some(id) = &node.automation_id {
		out.set_author_id(id.clone());
	}
	out.set_bounds(Rect {
		x0: bounds.x0,
		y0: bounds.y0,
		x1: bounds.x1,
		y1: bounds.y1,
	});
	if node.disabled {
		out.set_disabled();
	} else if node.widget.focusable() {
		out.add_action(Action::Focus);
	}
	for (part, part_node) in parts {
		children.push(node_id(part));
		nodes.push((node_id(part), part_node));
	}
	if !children.is_empty() {
		out.set_children(children);
	}
	let id = node_id(node.id);
	nodes.push((id, out));
	let _ = NO_PARENT;
	vec![id]
}

/// The tree as indented text: role, name, value, state, actions and bounds. This is the golden
/// format.
pub fn dump(update: &TreeUpdate) -> String {
	let by_id: HashMap<NodeId, &Node> = update.nodes.iter().map(|(id, node)| (*id, node)).collect();
	let root = update.tree.as_ref().map_or(WINDOW_NODE, |tree| tree.root);
	let mut out = String::new();
	dump_node(update, &by_id, root, 0, &mut out);
	out
}

fn dump_node(
	update: &TreeUpdate,
	by_id: &HashMap<NodeId, &Node>,
	id: NodeId,
	depth: usize,
	out: &mut String,
) {
	let Some(node) = by_id.get(&id) else {
		return;
	};
	for _ in 0..depth {
		out.push_str("  ");
	}
	let _ = write!(out, "{:?}", node.role());
	if let Some(label) = node.label() {
		let _ = write!(out, " name={label:?}");
	}
	if let Some(value) = node.value() {
		let _ = write!(out, " value={value:?}");
	}
	if let Some(author) = node.author_id() {
		let _ = write!(out, " id={author:?}");
	}
	if let Some(key) = node.access_key() {
		let _ = write!(out, " access_key={key:?}");
	}
	if let Some(now) = node.numeric_value() {
		let _ = write!(out, " now={now}");
	}
	if let Some(min) = node.min_numeric_value() {
		let _ = write!(out, " min={min}");
	}
	if let Some(max) = node.max_numeric_value() {
		let _ = write!(out, " max={max}");
	}
	if let Some(toggled) = node.toggled() {
		let _ = write!(out, " toggled={toggled:?}");
	}
	if let Some(level) = node.level() {
		let _ = write!(out, " level={level}");
	}
	if node.is_disabled() {
		out.push_str(" disabled");
	}
	if let Some(live) = node.live() {
		let _ = write!(out, " live={live:?}");
	}
	if update.focus == id {
		out.push_str(" focused");
	}
	let actions: Vec<String> = [Action::Click, Action::Focus, Action::SetValue]
		.into_iter()
		.filter(|action| node.supports_action(*action))
		.map(|action| format!("{action:?}"))
		.collect();
	if !actions.is_empty() {
		let _ = write!(out, " actions=[{}]", actions.join(","));
	}
	if let Some(bounds) = node.bounds() {
		let _ = write!(
			out,
			" bounds=({:.0},{:.0} {:.0}x{:.0})",
			bounds.x0,
			bounds.y0,
			bounds.x1 - bounds.x0,
			bounds.y1 - bounds.y0
		);
	}
	out.push('\n');
	for child in node.children() {
		dump_node(update, by_id, *child, depth + 1, out);
	}
}

/// What a screen reader would speak from the polite live regions of `update`: the text of every
/// live node that has some. Empty when nothing has been announced.
pub fn live_text(update: &TreeUpdate) -> Vec<String> {
	update
		.nodes
		.iter()
		.filter(|(_, node)| node.live() == Some(Live::Polite))
		.filter_map(|(_, node)| node.label().filter(|text| !text.is_empty()))
		.map(str::to_string)
		.collect()
}

/// What a screen reader would speak at once from the assertive live regions of `update`.
pub fn assertive_text(update: &TreeUpdate) -> Vec<String> {
	update
		.nodes
		.iter()
		.filter(|(_, node)| node.live() == Some(Live::Assertive))
		.filter_map(|(_, node)| node.label().filter(|text| !text.is_empty()))
		.map(str::to_string)
		.collect()
}

/// The nodes a keyboard user can reach but a screen reader cannot name: any node that supports
/// focus and has neither a name nor a value. Empty means the check passes.
pub fn unnamed_focusable(update: &TreeUpdate) -> Vec<String> {
	update
		.nodes
		.iter()
		.filter(|(_, node)| node.supports_action(Action::Focus))
		.filter(|(_, node)| {
			node.label().is_none_or(str::is_empty) && node.value().is_none_or(str::is_empty)
		})
		.map(|(id, node)| format!("{:?} (node {})", node.role(), id.0))
		.collect()
}

#[allow(dead_code)]
fn _widget_is_object_safe<Msg: 'static>(_: &dyn Widget<Msg>) {}
