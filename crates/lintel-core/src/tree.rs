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
use crate::layout::{Engine, LayoutNode, LayoutStyle, mirror};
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
	locals: Vec<Rect>,
	by_id: IdMap<usize>,
	engine: Engine,
}

impl<Msg: 'static> Tree<Msg> {
	pub fn new() -> Tree<Msg> {
		Tree {
			nodes: Vec::new(),
			locals: Vec::new(),
			by_id: IdMap::default(),
			engine: Engine::default(),
		}
	}

	/// Replaces the tree with `root`, flattened. Every widget in it is touched in `state`.
	pub fn rebuild(&mut self, root: Element<Msg>, state: &mut StateMap) {
		self.nodes.clear();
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
			children,
			..
		} = element;
		let index = self.nodes.len();
		let disabled = disabled || parent_disabled;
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
		});
		for (position, child) in children.into_iter().enumerate() {
			let child_id = match child.key {
				Some(key) => id.keyed(key),
				None => id.child(position),
			};
			let child_index = self.push(child, index, child_id, disabled, state);
			self.nodes[index].children.push(child_index);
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
		engine.compute(
			nodes.len(),
			|index| LayoutNode {
				style: &nodes[index].style,
				children: &nodes[index].children,
				parent: Some(nodes[index].parent)
					.filter(|parent| *parent != NO_PARENT)
					.map(|parent| nodes[parent].style.kind),
			},
			world.theme,
			viewport,
			|index, known, space| {
				let max_width = known.width.or(match space.width {
					taffy::AvailableSpace::Definite(width) => Some(width),
					_ => None,
				});
				let size = nodes[index].widget.measure(
					&cx,
					Bounds {
						known_width: known.width,
						known_height: known.height,
						max_width,
					},
				);
				taffy::Size {
					width: known.width.unwrap_or(size.width as f32),
					height: known.height.unwrap_or(size.height as f32),
				}
			},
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
			let (rect, clip) = (self.nodes[index].rect, self.nodes[index].clip);
			let mut offset = 0.0_f64;
			let mut child_clip = clip;
			if self.nodes[index].widget.scrolls() {
				let content = self.nodes[index]
					.children
					.iter()
					.map(|child| self.locals[*child].y1)
					.fold(0.0_f64, f64::max)
					+ f64::from(self.nodes[index].style.padding.bottom.px(world.theme));
				let info = ScrollInfo {
					viewport: rect.height() as f32,
					content: content as f32,
				};
				let wanted = state
					.get::<ScrollState>(self.nodes[index].id)
					.map_or(0.0, |scroll| scroll.offset);
				offset = f64::from(wanted.clamp(0.0, info.max_offset()));
				self.nodes[index].scroll = Some(info);
				child_clip = clip.intersect(rect);
			} else {
				self.nodes[index].scroll = None;
			}
			for position in 0..self.nodes[index].children.len() {
				let child = self.nodes[index].children[position];
				let local = mirror(self.locals[child], rect.width(), world.direction);
				self.nodes[child].rect = Rect::new(
					rect.x0 + local.x0,
					rect.y0 + local.y0 - offset,
					rect.x0 + local.x1,
					rect.y0 + local.y1 - offset,
				);
				self.nodes[child].clip = child_clip;
			}
		}
	}

	/// The deepest hittable node at `pos`.
	pub fn hit(&self, pos: Point) -> Option<usize> {
		if self.nodes.is_empty() {
			return None;
		}
		self.hit_node(0, pos)
	}

	fn hit_node(&self, index: usize, pos: Point) -> Option<usize> {
		let node = &self.nodes[index];
		if !node.clip.contains(pos) {
			return None;
		}
		for child in node.children.iter().rev() {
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
		self.nodes
			.iter()
			.enumerate()
			.filter(|(_, node)| node.widget.focusable() && !node.disabled)
			.map(|(index, _)| index)
			.collect()
	}

	/// The nearest enabled, focusable node from `index` up through its ancestors.
	pub fn focusable_from(&self, index: usize) -> Option<usize> {
		self.chain(index).into_iter().find(|candidate| {
			let node = &self.nodes[*candidate];
			node.widget.focusable() && !node.disabled
		})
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
			clock,
		});
		let scrolls = node.scroll.is_some();
		if scrolls {
			list.push_clip(Shape::Rect(node.rect));
		}
		for child in &node.children {
			self.paint_node(*child, list, world, state, ui, hover_chain, clock);
		}
		if scrolls {
			list.pop_clip();
		}
		if interaction.focus_visible {
			focus::paint_ring(
				list,
				node.rect,
				f64::from(node.widget.focus_radius(world.theme)),
				world.theme,
			);
		}
	}

	/// Scrolls every scroll container above `index` so that the node is in view.
	pub fn scroll_into_view(&self, index: usize, state: &mut StateMap) -> bool {
		let target = self.nodes[index].rect;
		let mut changed = false;
		let mut at = self.nodes[index].parent;
		while at != NO_PARENT {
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
			}
			at = node.parent;
		}
		changed
	}
}
