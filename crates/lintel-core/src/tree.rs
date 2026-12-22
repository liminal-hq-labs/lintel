// The retained tree: elements flattened into an arena, laid out, placed, painted and hit-tested.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The retained tree: elements flattened into an arena, laid out, placed, painted and hit-tested.
//!
//! Nodes are stored in tree order (a parent before its children), so every index is greater than
//! its parent's and a pass can run top down or bottom up with a plain loop.

use lintel_i18n::Direction;
use lintel_scene::{DisplayList, Shape};
use lintel_tokens::Theme;

use crate::anim::Clock;
use crate::appearance::Appearance;
use crate::element::Element;
use crate::focus;
use crate::geometry::{Point, Rect, Size};
use crate::id::{IdMap, WidgetId};
use crate::layout::{Dim, Engine, LayoutNode, LayoutStyle, MeasureLeaf, OverlayLayout, mirror};
use crate::overlay::{self, Anchor, Overlay};
use crate::region::Region;
use crate::state::{Interaction, ScrollState, StateMap, UiState};
use crate::text_measure::TextMeasure;
use crate::widget::{Bounds, MeasureCx, PaintCx, ScrollInfo, Widget};

pub(crate) const NO_PARENT: usize = usize::MAX;

pub(crate) struct Node<Msg> {
	pub id: WidgetId,
	pub widget: Box<dyn Widget<Msg>>,
	pub style: LayoutStyle,
	pub parent: usize,
	pub children: Vec<usize>,
	/// This element or an ancestor is disabled.
	pub disabled: bool,
	/// The box in window coordinates, mirrored for right to left and scrolled.
	pub rect: Rect,
	/// The part of the window this node may be seen and hit in.
	pub clip: Rect,
	pub scroll: Option<ScrollInfo>,
	/// How far a scroll container has scrolled its content, in logical pixels; zero otherwise.
	pub scroll_offset: f64,
	/// How far a container that scrolls sideways has scrolled its content along the reading
	/// direction, in logical pixels; zero otherwise.
	pub scroll_offset_x: f64,
	/// Set when the node floats above the content.
	pub overlay: Option<Box<Overlay<Msg>>>,
	/// Set when the node is a focus region.
	pub region: Option<Region>,
	/// The children that take part in layout and placement (not the overlays among them), when
	/// that is not all of them.
	pub flow: Option<Box<[usize]>>,
	/// The view key of [`Element::initial_focus`](crate::element::Element::initial_focus).
	pub initial_focus: Option<u64>,
	/// This node or an ancestor is visited last by Tab.
	pub tab_last: bool,
	/// The element's automation id.
	pub automation_id: Option<String>,
}

impl<Msg> Node<Msg> {
	/// The children laid out and placed with this node.
	pub fn flow_children(&self) -> &[usize] {
		self.flow.as_deref().unwrap_or(&self.children)
	}
}

/// What a pass needs to know about the world outside the tree.
pub(crate) struct World<'a> {
	pub theme: &'a Theme,
	pub text: &'a dyn TextMeasure,
	pub direction: Direction,
	pub appearance: &'a Appearance,
}

pub(crate) struct Tree<Msg> {
	pub nodes: Vec<Node<Msg>>,
	/// The overlays' root nodes, in tree order: the stack, bottom first.
	pub overlays: Vec<usize>,
	locals: Vec<Rect>,
	by_id: IdMap<usize>,
	engine: Engine,
	/// For each overlay that closes when its target scrolls away, how far the containers above the
	/// target had scrolled when it was last placed.
	scroll_marks: IdMap<f64>,
	/// Overlays (their roots) that asked to be closed by the last placement.
	dismissals: Vec<usize>,
	/// The window cannot be resized, so elements that need it to be are left out.
	pub fixed_size: bool,
}

impl<Msg: 'static> Tree<Msg> {
	pub fn new() -> Tree<Msg> {
		Tree {
			nodes: Vec::new(),
			overlays: Vec::new(),
			locals: Vec::new(),
			by_id: IdMap::default(),
			engine: Engine::default(),
			scroll_marks: IdMap::default(),
			fixed_size: false,
			dismissals: Vec::new(),
		}
	}

	/// The overlays the last placement asked to close, and forgets them.
	pub fn take_dismissals(&mut self) -> Vec<usize> {
		std::mem::take(&mut self.dismissals)
	}

	/// Replaces the tree with `root`, flattened. Every widget in it is touched in `state`.
	pub fn rebuild(&mut self, root: Element<Msg>, state: &mut StateMap) {
		self.nodes.clear();
		self.overlays.clear();
		self.by_id.clear();
		state.begin_rebuild();
		self.push(root, NO_PARENT, WidgetId::ROOT, false, state);
		state.finish_rebuild();
	}

	fn push(
		&mut self,
		element: Element<Msg>,
		parent: usize,
		id: WidgetId,
		parent_disabled: bool,
		state: &mut StateMap,
	) -> usize {
		let Element {
			widget,
			style,
			disabled,
			overlay,
			region,
			marks,
			children,
			..
		} = element;
		let index = self.nodes.len();
		let disabled = disabled || parent_disabled;
		let tab_last = marks.tab_last || (parent != NO_PARENT && self.nodes[parent].tab_last);
		state.touch(id);
		self.by_id.insert(id, index);
		self.nodes.push(Node {
			id,
			widget,
			style,
			parent,
			children: Vec::with_capacity(children.len()),
			disabled,
			rect: Rect::ZERO,
			clip: Rect::ZERO,
			scroll: None,
			scroll_offset: 0.0,
			scroll_offset_x: 0.0,
			overlay,
			region,
			flow: None,
			initial_focus: marks.initial_focus,
			tab_last,
			automation_id: marks.automation_id,
		});
		if self.nodes[index].overlay.is_some() {
			self.overlays.push(index);
		}
		let fixed = self.fixed_size;
		let children = children
			.into_iter()
			.filter(|child| !(fixed && child.marks.needs_resizable));
		for (position, child) in children.enumerate() {
			let child_id = match child.key {
				Some(key) => id.keyed(key),
				None => id.child(position),
			};
			let child_index = self.push(child, index, child_id, disabled, state);
			self.nodes[index].children.push(child_index);
		}
		let node = &self.nodes[index];
		if node
			.children
			.iter()
			.any(|child| self.nodes[*child].overlay.is_some())
		{
			let flow = node
				.children
				.iter()
				.copied()
				.filter(|child| self.nodes[*child].overlay.is_none())
				.collect();
			self.nodes[index].flow = Some(flow);
		}
		index
	}

	pub fn index_of(&self, id: WidgetId) -> Option<usize> {
		self.by_id.get(&id).copied()
	}

	/// Runs layout for `viewport`: each node's box inside its parent, before mirroring.
	pub fn layout(&mut self, world: &World<'_>, viewport: Size) {
		let Tree {
			nodes,
			locals,
			engine,
			overlays,
			by_id,
			..
		} = self;
		if nodes.is_empty() {
			return;
		}
		let cx = MeasureCx {
			text: world.text,
			theme: world.theme,
			direction: world.direction,
			appearance: world.appearance,
		};
		let specs: Vec<OverlayLayout> = overlays
			.iter()
			.map(|root| {
				let node = &nodes[*root];
				let overlay = node.overlay.as_ref().expect("an overlay root");
				let target = match overlay.anchor {
					Anchor::Parent { .. } => Some(node.parent).filter(|at| *at != NO_PARENT),
					Anchor::Widget { id, .. } => by_id.get(&id).copied(),
					_ => None,
				};
				let own = match node.style.max_height {
					Dim::Px(px) => Some(px),
					_ => None,
				};
				let asked = match overlay.max_height {
					Dim::Auto => None,
					Dim::Px(px) => Some(px),
					Dim::Percent(share) => Some(viewport.height as f32 * share / 100.0),
				};
				OverlayLayout {
					index: *root,
					target,
					match_width: overlay.match_target_width,
					max_height: match (own, asked) {
						(Some(own), Some(asked)) => Some(own.min(asked)),
						(own, asked) => own.or(asked),
					},
				}
			})
			.collect();
		engine.compute(
			nodes.len(),
			|index| LayoutNode {
				style: &nodes[index].style,
				children: nodes[index].flow_children(),
				parent: Some(nodes[index].parent)
					.filter(|parent| *parent != NO_PARENT && nodes[index].overlay.is_none())
					.map(|parent| nodes[parent].style.kind),
				fill: nodes[index]
					.overlay
					.as_ref()
					.is_some_and(|overlay| overlay.anchor == Anchor::Fill),
			},
			world.theme,
			viewport,
			&specs,
			measure_leaves(nodes, &cx),
			locals,
		);
	}

	/// Turns the local boxes into window coordinates: mirrored for right to left, moved by each
	/// scroll container's offset, and clipped by the scroll containers above.
	pub fn place(&mut self, state: &StateMap, world: &World<'_>, viewport: Size) {
		if self.nodes.is_empty() {
			return;
		}
		let window = Rect::from_origin_size(Point::ZERO, viewport);
		self.nodes[0].rect = window;
		self.nodes[0].clip = window;
		for index in 0..self.nodes.len() {
			self.place_children(index, state, world);
		}
		// The overlays go on top, bottom of the stack first, each placed by its anchor against
		// boxes that are final by now, and then its own subtree inside it.
		self.dismissals.clear();
		let mut marked = IdMap::default();
		for position in 0..self.overlays.len() {
			let root = self.overlays[position];
			let (anchor, gap, fit, hides) = {
				let overlay = self.nodes[root].overlay.as_ref().expect("an overlay root");
				(
					overlay.anchor,
					overlay.gap,
					overlay.fit_to_room,
					overlay.close_on_target_hidden,
				)
			};
			let target_index = match anchor {
				Anchor::Parent { .. } => Some(self.nodes[root].parent),
				Anchor::Widget { id, .. } => self.index_of(id),
				_ => None,
			};
			let target = target_index.map(|at| self.nodes[at].rect);
			let mut end = root + 1;
			while end < self.nodes.len() && self.nodes[end].parent >= root {
				end += 1;
			}
			if fit {
				let room = overlay::room_height(&anchor, gap, window, target);
				let cx = MeasureCx {
					text: world.text,
					theme: world.theme,
					direction: world.direction,
					appearance: world.appearance,
				};
				self.engine.fit_overlay(
					root,
					end,
					room as f32,
					viewport,
					measure_leaves(&self.nodes, &cx),
					&mut self.locals,
				);
			}
			let local = self.locals[root];
			let size = Size::new(local.width(), local.height());
			self.nodes[root].rect =
				overlay::place(&anchor, gap, size, window, target, world.direction);
			self.nodes[root].clip = window;
			if hides && let Some(at) = target_index {
				let scrolled = self.scrolled_above(at);
				let id = self.nodes[root].id;
				let moved = self
					.scroll_marks
					.get(&id)
					.is_some_and(|before| (before - scrolled).abs() > f64::EPSILON);
				let node = &self.nodes[at];
				let visible = node.rect.intersect(node.clip);
				if moved || visible.width() <= 0.0 || visible.height() <= 0.0 {
					self.dismissals.push(root);
				}
				marked.insert(id, scrolled);
			}
			for index in root..end {
				self.place_children(index, state, world);
			}
		}
		self.scroll_marks = marked;
	}

	/// How far the scroll containers above `index` have scrolled their content, added up.
	fn scrolled_above(&self, index: usize) -> f64 {
		let mut total = 0.0;
		let mut at = self.nodes[index].parent;
		while at != NO_PARENT {
			total += self.nodes[at].scroll_offset + self.nodes[at].scroll_offset_x;
			at = self.nodes[at].parent;
		}
		total
	}

	/// Places the children of `index` that take part in its layout, inside its box.
	fn place_children(&mut self, index: usize, state: &StateMap, world: &World<'_>) {
		let (rect, clip) = (self.nodes[index].rect, self.nodes[index].clip);
		let mut offset = 0.0_f64;
		let mut offset_x = 0.0_f64;
		let mut child_clip = clip;
		if self.nodes[index].widget.scrolls() {
			let axis = self.nodes[index].widget.scroll_axis();
			let flow = self.nodes[index].flow_children();
			let content = flow
				.iter()
				.map(|child| self.locals[*child].y1)
				.fold(0.0_f64, f64::max)
				+ f64::from(self.nodes[index].style.padding.bottom.px(world.theme));
			let content_width = flow
				.iter()
				.map(|child| self.locals[*child].x1)
				.fold(0.0_f64, f64::max)
				+ f64::from(self.nodes[index].style.padding.end.px(world.theme));
			// An axis the container does not scroll along has no room to scroll in.
			let info = ScrollInfo {
				viewport: rect.height() as f32,
				content: if axis.has_vertical() {
					content as f32
				} else {
					rect.height() as f32
				},
				viewport_width: rect.width() as f32,
				content_width: if axis.has_horizontal() {
					content_width as f32
				} else {
					rect.width() as f32
				},
			};
			let wanted = state.get::<ScrollState>(self.nodes[index].id);
			offset = f64::from(
				wanted
					.map_or(0.0, |scroll| scroll.offset)
					.clamp(0.0, info.max_offset()),
			);
			offset_x = f64::from(
				wanted
					.map_or(0.0, |scroll| scroll.offset_x)
					.clamp(0.0, info.max_offset_x()),
			);
			self.nodes[index].scroll = Some(info);
			self.nodes[index].scroll_offset = offset;
			self.nodes[index].scroll_offset_x = offset_x;
			child_clip = clip.intersect(rect);
		} else {
			self.nodes[index].scroll = None;
			self.nodes[index].scroll_offset = 0.0;
			self.nodes[index].scroll_offset_x = 0.0;
		}
		// The offset moves the content toward the start: left in left to right, right in right
		// to left.
		let shift_x = if world.direction == Direction::RightToLeft {
			offset_x
		} else {
			-offset_x
		};
		for position in 0..self.nodes[index].flow_children().len() {
			let child = self.nodes[index].flow_children()[position];
			let local = mirror(self.locals[child], rect.width(), world.direction);
			self.nodes[child].rect = Rect::new(
				rect.x0 + local.x0 + shift_x,
				rect.y0 + local.y0 - offset,
				rect.x0 + local.x1 + shift_x,
				rect.y0 + local.y1 - offset,
			);
			self.nodes[child].clip = child_clip;
		}
	}

	/// The deepest hittable node at `pos`.
	pub fn hit(&self, pos: Point) -> Option<usize> {
		if self.nodes.is_empty() {
			return None;
		}
		// The overlays are above everything, the last one on top.
		for root in self.overlays.iter().rev() {
			if let Some(found) = self.hit_node(*root, pos) {
				return Some(found);
			}
		}
		// A modal overlay shuts the content out, whether or not the pointer is over it.
		if self.topmost_modal().is_some() {
			return None;
		}
		self.hit_node(0, pos)
	}

	/// The topmost overlay that is modal.
	pub fn topmost_modal(&self) -> Option<usize> {
		self.overlays.iter().rev().copied().find(|root| {
			self.nodes[*root]
				.overlay
				.as_ref()
				.is_some_and(|overlay| overlay.modal)
		})
	}

	/// The topmost overlay that asks to be closed by an outside press or Escape (one with a dismiss
	/// message), or that is modal.
	pub fn topmost_closable(&self) -> Option<usize> {
		self.overlays.iter().rev().copied().find(|root| {
			self.nodes[*root]
				.overlay
				.as_ref()
				.is_some_and(|overlay| overlay.modal || overlay.dismiss.is_some())
		})
	}

	/// Whether `index` is `root` or inside it, following parents (so a nested overlay counts).
	pub fn is_within(&self, index: usize, root: usize) -> bool {
		let mut at = index;
		while at != NO_PARENT {
			if at == root {
				return true;
			}
			at = self.nodes[at].parent;
		}
		false
	}

	/// Whether `index` is an overlay's root or inside one.
	pub fn is_in_overlay(&self, index: usize) -> bool {
		let mut at = index;
		while at != NO_PARENT {
			if self.nodes[at].overlay.is_some() {
				return true;
			}
			at = self.nodes[at].parent;
		}
		false
	}

	/// The first enabled, focusable node of the subtree at `root`, root included.
	pub fn first_focusable_within(&self, root: usize) -> Option<usize> {
		(root..self.nodes.len())
			.take_while(|index| *index == root || self.nodes[*index].parent >= root)
			.find(|index| self.is_tab_stop(*index))
	}

	/// The nearest ancestor of `index`, not `index` itself, whose widget shares one Tab stop among its
	/// focusable descendants ([`Widget::roving_focus`]).
	pub fn roving_root(&self, index: usize) -> Option<usize> {
		let mut at = self.nodes[index].parent;
		while at != NO_PARENT {
			if self.nodes[at].widget.roving_focus() {
				return Some(at);
			}
			at = self.nodes[at].parent;
		}
		None
	}

	/// The enabled Tab stops inside `root`, in tree order, that belong to its roving group: the
	/// ones in an overlay of their own (an open dropdown's list) do not.
	pub fn roving_stops(&self, root: usize) -> Vec<usize> {
		((root + 1)..self.nodes.len())
			.take_while(|index| self.nodes[*index].parent >= root)
			.filter(|index| self.is_tab_stop(*index) && self.roving_root(*index) == Some(root))
			.filter(|index| {
				let mut at = *index;
				while at != root {
					if self.nodes[at].overlay.is_some() {
						return false;
					}
					at = self.nodes[at].parent;
				}
				true
			})
			.collect()
	}

	/// Whether Tab can reach the node: it is focusable and enabled, and a fallback stop (a scroll
	/// view) only counts when nothing focusable is inside it.
	pub fn is_tab_stop(&self, index: usize) -> bool {
		let node = &self.nodes[index];
		if !node.widget.focusable() || node.disabled {
			return false;
		}
		if !node.widget.focus_fallback() {
			return true;
		}
		let inner = ((index + 1)..self.nodes.len())
			.take_while(|at| self.nodes[*at].parent >= index)
			.any(|at| {
				let child = &self.nodes[at];
				child.widget.focusable() && !child.disabled && !child.widget.focus_fallback()
			});
		!inner
	}

	fn hit_node(&self, index: usize, pos: Point) -> Option<usize> {
		let node = &self.nodes[index];
		if !node.clip.contains(pos) {
			return None;
		}
		for child in node.children.iter().rev() {
			// An overlay is hit as a root of its own, not through its parent.
			if self.nodes[*child].overlay.is_some() {
				continue;
			}
			if let Some(found) = self.hit_node(*child, pos) {
				return Some(found);
			}
		}
		(node.rect.contains(pos) && node.widget.hit_testable()).then_some(index)
	}

	/// The indices from `index` up to the root, `index` first.
	pub fn chain(&self, index: usize) -> Vec<usize> {
		let mut chain = Vec::new();
		let mut at = index;
		while at != NO_PARENT {
			chain.push(at);
			at = self.nodes[at].parent;
		}
		chain
	}

	/// The focusable, enabled nodes in tree order: the Tab order.
	pub fn focus_order(&self) -> Vec<usize> {
		// A modal overlay keeps Tab inside it.
		let modal = self.topmost_modal();
		let mut order: Vec<usize> = (0..self.nodes.len())
			.filter(|index| modal.is_none_or(|root| self.is_within(*index, root)))
			.filter(|index| self.is_tab_stop(*index))
			.collect();
		// A stable sort: tree order within the content and within what comes last.
		order.sort_by_key(|index| self.nodes[*index].tab_last);
		order
	}

	/// The default button the keyboard can press now: the first enabled one, inside the topmost
	/// modal overlay when there is one.
	pub fn default_button(&self) -> Option<usize> {
		self.find_enabled(|node| node.widget.is_default_button())
	}

	/// The first enabled node `wanted` accepts, inside the topmost modal overlay when there is
	/// one.
	pub fn find_enabled(&self, wanted: impl Fn(&Node<Msg>) -> bool) -> Option<usize> {
		let modal = self.topmost_modal();
		(0..self.nodes.len()).find(|index| {
			let node = &self.nodes[*index];
			!node.disabled && modal.is_none_or(|root| self.is_within(*index, root)) && wanted(node)
		})
	}

	/// The nearest enabled, focusable node from `index` up through its ancestors.
	pub fn focusable_from(&self, index: usize) -> Option<usize> {
		let mut at = index;
		while at != NO_PARENT {
			let node = &self.nodes[at];
			if self.is_tab_stop(at) {
				return Some(at);
			}
			// An overlay's own widgets are its own: do not reach for its parent's focus.
			if node.overlay.is_some() {
				return None;
			}
			at = node.parent;
		}
		None
	}

	/// Paints the whole tree into `list`.
	pub fn paint(
		&self,
		list: &mut DisplayList,
		world: &World<'_>,
		state: &StateMap,
		ui: &UiState,
		hover_chain: &[usize],
		clock: Clock<'_>,
	) {
		list.clear();
		if !self.nodes.is_empty() {
			self.paint_node(0, list, world, state, ui, hover_chain, clock);
			// The overlays, bottom of the stack first, over everything.
			for root in &self.overlays {
				self.paint_node(*root, list, world, state, ui, hover_chain, clock);
			}
		}
	}

	#[allow(clippy::too_many_arguments)]
	fn paint_node(
		&self,
		index: usize,
		list: &mut DisplayList,
		world: &World<'_>,
		state: &StateMap,
		ui: &UiState,
		hover_chain: &[usize],
		clock: Clock<'_>,
	) {
		let node = &self.nodes[index];
		let visible = node.rect.intersect(node.clip);
		if visible.width() <= 0.0 || visible.height() <= 0.0 {
			return;
		}
		let focused = ui.focus == Some(node.id);
		let interaction = Interaction {
			hovered: hover_chain.contains(&index),
			pressed: ui.pressed == Some(node.id),
			focused,
			focus_visible: focused && ui.focus_visible,
			disabled: node.disabled,
		};
		node.widget.paint(&mut PaintCx {
			list,
			rect: node.rect,
			theme: world.theme,
			text: world.text,
			direction: world.direction,
			appearance: world.appearance,
			interaction,
			window: ui.window,
			state,
			id: node.id,
			scroll: node.scroll,
			clock,
			mnemonics: ui.modifiers.alt && !ui.modifiers.ctrl,
		});
		let scrolls = node.scroll.is_some();
		if scrolls {
			list.push_clip(Shape::Rect(node.rect));
		}
		for child in &node.children {
			if self.nodes[*child].overlay.is_some() {
				continue;
			}
			self.paint_node(*child, list, world, state, ui, hover_chain, clock);
		}
		if scrolls {
			list.pop_clip();
		}
		if interaction.focus_visible
			&& !node.widget.focus_fallback()
			&& !node.widget.draws_own_focus()
		{
			focus::paint_ring(
				list,
				node.rect,
				f64::from(node.widget.focus_radius(world.theme)),
				world.theme,
			);
		}
	}

	/// Scrolls every scroll container above `index` so that the node is in view, along each axis
	/// the container scrolls in. A node larger than the view shows its start edge: the top, and
	/// the start side along the reading direction.
	pub fn scroll_into_view(
		&self,
		index: usize,
		state: &mut StateMap,
		direction: Direction,
	) -> bool {
		let target = self.nodes[index].rect;
		let mut changed = false;
		let mut child = index;
		let mut at = self.nodes[index].parent;
		while at != NO_PARENT {
			// An overlay floats outside the scroll containers around its parent.
			if self.nodes[child].overlay.is_some() {
				break;
			}
			let node = &self.nodes[at];
			if let Some(info) = node.scroll {
				let view = node.rect;
				let delta = if target.y0 < view.y0 {
					target.y0 - view.y0
				} else if target.y1 > view.y1 {
					(target.y1 - view.y1).min(target.y0 - view.y0)
				} else {
					0.0
				};
				if delta != 0.0 {
					let scroll = state.get_mut::<ScrollState>(node.id);
					let next = (scroll.offset + delta as f32).clamp(0.0, info.max_offset());
					if (next - scroll.offset).abs() > f32::EPSILON {
						scroll.offset = next;
						changed = true;
					}
				}
				// The move that brings the target's edges inside, on screen (negative moves the
				// content right), then turned into an offset along the reading direction.
				let right_to_left = direction == Direction::RightToLeft;
				let screen = if right_to_left {
					if target.x1 > view.x1 {
						target.x1 - view.x1
					} else if target.x0 < view.x0 {
						(target.x0 - view.x0).max(target.x1 - view.x1)
					} else {
						0.0
					}
				} else if target.x0 < view.x0 {
					target.x0 - view.x0
				} else if target.x1 > view.x1 {
					(target.x1 - view.x1).min(target.x0 - view.x0)
				} else {
					0.0
				};
				if screen != 0.0 {
					let delta = if right_to_left { -screen } else { screen };
					let scroll = state.get_mut::<ScrollState>(node.id);
					let next = (scroll.offset_x + delta as f32).clamp(0.0, info.max_offset_x());
					if (next - scroll.offset_x).abs() > f32::EPSILON {
						scroll.offset_x = next;
						changed = true;
					}
				}
			}
			child = at;
			at = node.parent;
		}
		changed
	}
}

/// The measure function layout gives its leaves: the widget at each index sizes itself.
fn measure_leaves<'a, Msg: 'static>(
	nodes: &'a [Node<Msg>],
	cx: &'a MeasureCx<'a>,
) -> impl MeasureLeaf + 'a {
	move |index: usize,
	      known: taffy::Size<Option<f32>>,
	      space: taffy::Size<taffy::AvailableSpace>| {
		let max_width = known.width.or(match space.width {
			taffy::AvailableSpace::Definite(width) => Some(width),
			_ => None,
		});
		let size = nodes[index].widget.measure(
			cx,
			Bounds {
				known_width: known.width,
				known_height: known.height,
				max_width,
				min_content: matches!(space.width, taffy::AvailableSpace::MinContent),
			},
		);
		taffy::Size {
			width: known.width.unwrap_or(size.width as f32),
			height: known.height.unwrap_or(size.height as f32),
		}
	}
}
