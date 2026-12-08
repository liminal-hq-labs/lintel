// Layout through taffy: `Row`, `Column`, `Stack`, `Grid`, `Scroll` and `Spacer`, with RTL mirroring.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Layout through taffy: `Row`, `Column`, `Stack`, `Grid`, `Scroll` and `Spacer`, with RTL mirroring.
//!
//! Padding and gap take token names ([`Space`]), never pixels, so a theme change is data only.
//!
//! **Right to left.** Layout runs as if the language read left to right, with "start" and "end"
//! standing for the leading and trailing edge. When the locale reads right to left, the resolved
//! boxes are then mirrored inside their parents, which reverses every `Row`, swaps start and end
//! padding and alignment, and reverses the columns of a `Grid`, in one place and for every
//! container. Tab order is unaffected: it follows the tree, which is reading order.

use lintel_i18n::Direction;
use lintel_tokens::Theme;
use taffy::style_helpers::{auto, fr, length, line, minmax};
use taffy::{
	AlignContent, AlignItems, AvailableSpace, Dimension, Display, FlexDirection,
	GridTemplateComponent, GridTemplateRepetition, LengthPercentage, LengthPercentageAuto, NodeId,
	Overflow, TaffyTree,
};

use crate::element::Element;
use crate::geometry::{Rect, Size};
use crate::widget::Widget;

/// A spacing token: the 4 px grid of the design system. Padding and gap use these, never pixels.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Space {
	/// Nothing.
	#[default]
	None,
	/// `space-1`, 4 px.
	S1,
	/// `space-2`, 8 px.
	S2,
	/// `space-3`, 12 px.
	S3,
	/// `space-4`, 16 px.
	S4,
	/// `space-5`, 20 px.
	S5,
	/// `space-6`, 24 px.
	S6,
	/// `space-8`, 32 px.
	S8,
	/// `space-10`, 40 px.
	S10,
	/// `space-12`, 48 px.
	S12,
	/// `space-14`, 56 px.
	S14,
	/// `space-section`, the gap between page sections.
	Section,
}

impl Space {
	/// The size in logical pixels under `theme`.
	pub fn px(self, theme: &Theme) -> f32 {
		let spacing = &theme.spacing;
		match self {
			Space::None => 0.0,
			Space::S1 => spacing.s1,
			Space::S2 => spacing.s2,
			Space::S3 => spacing.s3,
			Space::S4 => spacing.s4,
			Space::S5 => spacing.s5,
			Space::S6 => spacing.s6,
			Space::S8 => spacing.s8,
			Space::S10 => spacing.s10,
			Space::S12 => spacing.s12,
			Space::S14 => spacing.s14,
			Space::Section => spacing.section,
		}
	}
}

/// Padding by logical edge: `start` is the left edge in a left-to-right locale and the right edge
/// in a right-to-left one.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Padding {
	/// The leading edge.
	pub start: Space,
	/// The trailing edge.
	pub end: Space,
	/// The top edge.
	pub top: Space,
	/// The bottom edge.
	pub bottom: Space,
}

impl Padding {
	/// The same on every edge.
	pub const fn all(space: Space) -> Padding {
		Padding {
			start: space,
			end: space,
			top: space,
			bottom: space,
		}
	}

	/// `horizontal` on the start and end, `vertical` on the top and bottom.
	pub const fn symmetric(horizontal: Space, vertical: Space) -> Padding {
		Padding {
			start: horizontal,
			end: horizontal,
			top: vertical,
			bottom: vertical,
		}
	}
}

/// A length along one axis.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub enum Dim {
	/// As the content or the container decides.
	#[default]
	Auto,
	/// Logical pixels.
	Px(f32),
	/// A share of the parent, 0 to 100.
	Percent(f32),
}

/// How children line up across the container's cross axis, or one child against its siblings.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Align {
	/// The leading edge.
	Start,
	/// The middle.
	Center,
	/// The trailing edge.
	End,
	/// Fill the cross axis.
	#[default]
	Stretch,
}

/// How children are spread along the container's main axis.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Justify {
	/// Packed at the start.
	#[default]
	Start,
	/// Packed in the middle.
	Center,
	/// Packed at the end.
	End,
	/// The first at the start, the last at the end, the rest evenly between.
	SpaceBetween,
}

/// One column of a [`grid`].
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Track {
	/// As wide as its widest cell.
	Auto,
	/// Logical pixels.
	Px(f32),
	/// A share of the free space.
	Fr(f32),
	/// As many columns as fit, each at least `min` logical pixels wide, sharing the width equally
	/// (`repeat(auto-fill, minmax(min, 1fr))`). It stands for several columns, so put it alone;
	/// see [`wrap_grid`].
	Fill {
		/// The narrowest a column may be.
		min: f32,
	},
}

/// What kind of container an element is.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Kind {
	/// A widget with no children, sized by its own measure.
	#[default]
	Leaf,
	/// Children in a line, along the reading direction.
	Row,
	/// Children in a line, top to bottom.
	Column,
	/// Children on top of each other, all filling the same area.
	Stack,
	/// Children in rows of the given columns.
	Grid,
}

/// Everything layout needs to know about an element.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutStyle {
	/// The container kind.
	pub kind: Kind,
	/// Space inside the edges.
	pub padding: Padding,
	/// Space between children.
	pub gap: Space,
	/// Cross-axis alignment of the children.
	pub align: Align,
	/// Main-axis spread of the children.
	pub justify: Justify,
	/// Width.
	pub width: Dim,
	/// Height.
	pub height: Dim,
	/// Smallest width.
	pub min_width: Dim,
	/// Smallest height.
	pub min_height: Dim,
	/// Largest width.
	pub max_width: Dim,
	/// Largest height.
	pub max_height: Dim,
	/// Share of the parent's free main-axis space this element takes.
	pub grow: f32,
	/// How readily this element gives up space when the parent is too small.
	pub shrink: f32,
	/// This element's own cross-axis alignment, overriding its parent's.
	pub align_self: Option<Align>,
	/// This element's own horizontal alignment inside a `Stack` or `Grid` cell.
	pub justify_self: Option<Align>,
	/// The columns of a `Grid`.
	pub columns: Vec<Track>,
	/// Clips and scrolls its content vertically.
	pub scroll: bool,
}

impl Default for LayoutStyle {
	fn default() -> Self {
		LayoutStyle {
			kind: Kind::Leaf,
			padding: Padding::default(),
			gap: Space::None,
			align: Align::Stretch,
			justify: Justify::Start,
			width: Dim::Auto,
			height: Dim::Auto,
			min_width: Dim::Auto,
			min_height: Dim::Auto,
			max_width: Dim::Auto,
			max_height: Dim::Auto,
			grow: 0.0,
			shrink: 1.0,
			align_self: None,
			justify_self: None,
			columns: Vec::new(),
			scroll: false,
		}
	}
}

// --- Builders on Element ------------------------------------------------------------------

impl<Msg: 'static> Element<Msg> {
	/// Space inside this element's edges.
	pub fn padding(mut self, padding: Padding) -> Self {
		self.style.padding = padding;
		self
	}

	/// Space between this element's children.
	pub fn gap(mut self, gap: Space) -> Self {
		self.style.gap = gap;
		self
	}

	/// Cross-axis alignment of this element's children.
	pub fn align(mut self, align: Align) -> Self {
		self.style.align = align;
		self
	}

	/// Main-axis spread of this element's children.
	pub fn justify(mut self, justify: Justify) -> Self {
		self.style.justify = justify;
		self
	}

	/// This element's width.
	pub fn width(mut self, width: Dim) -> Self {
		self.style.width = width;
		self
	}

	/// This element's height.
	pub fn height(mut self, height: Dim) -> Self {
		self.style.height = height;
		self
	}

	/// This element's smallest width.
	pub fn min_width(mut self, width: Dim) -> Self {
		self.style.min_width = width;
		self
	}

	/// This element's smallest height.
	pub fn min_height(mut self, height: Dim) -> Self {
		self.style.min_height = height;
		self
	}

	/// This element's largest width.
	pub fn max_width(mut self, width: Dim) -> Self {
		self.style.max_width = width;
		self
	}

	/// This element's largest height.
	pub fn max_height(mut self, height: Dim) -> Self {
		self.style.max_height = height;
		self
	}

	/// How much of the parent's free main-axis space this element takes.
	pub fn grow(mut self, grow: f32) -> Self {
		self.style.grow = grow;
		self
	}

	/// How readily this element gives up space. Zero keeps its size.
	pub fn shrink(mut self, shrink: f32) -> Self {
		self.style.shrink = shrink;
		self
	}

	/// This element's own cross-axis alignment.
	pub fn align_self(mut self, align: Align) -> Self {
		self.style.align_self = Some(align);
		self
	}

	/// This element's own horizontal alignment inside a `Stack` or `Grid` cell.
	pub fn justify_self(mut self, align: Align) -> Self {
		self.style.justify_self = Some(align);
		self
	}
}

// --- The containers ----------------------------------------------------------------------

/// A container widget: draws nothing and answers nothing.
struct Container;

impl<Msg: 'static> Widget<Msg> for Container {}

/// A container that scrolls its content vertically.
struct Scroll;

impl<Msg: 'static> Widget<Msg> for Scroll {
	fn scrolls(&self) -> bool {
		true
	}

	fn event(&self, cx: &mut crate::widget::EventCx<'_, Msg>, event: &crate::event::WidgetEvent) {
		use crate::event::{Key, WidgetEvent};
		match event {
			WidgetEvent::Wheel { delta } => {
				if cx.scroll_by(delta.y as f32) {
					cx.consume();
				}
			}
			WidgetEvent::Key(key) if key.pressed => {
				let page = cx.rect().height() as f32 * 0.9;
				let step = match key.key {
					Key::PageDown => page,
					Key::PageUp => -page,
					Key::Home => f32::MIN,
					Key::End => f32::MAX,
					_ => return,
				};
				if cx.scroll_by(step) {
					cx.consume();
				}
			}
			_ => {}
		}
	}
}

fn container<Msg: 'static>(
	kind: Kind,
	children: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
	let mut element = Element::new(Container);
	element.style.kind = kind;
	element.children = children.into_iter().collect();
	element
}

/// Children in a line along the reading direction: left to right, or right to left in a
/// right-to-left locale.
pub fn row<Msg: 'static>(children: impl IntoIterator<Item = Element<Msg>>) -> Element<Msg> {
	container(Kind::Row, children)
}

/// Children in a line from top to bottom.
pub fn column<Msg: 'static>(children: impl IntoIterator<Item = Element<Msg>>) -> Element<Msg> {
	container(Kind::Column, children)
}

/// Children on top of each other, each filling the area unless it aligns itself; later children
/// paint over earlier ones.
pub fn stack<Msg: 'static>(children: impl IntoIterator<Item = Element<Msg>>) -> Element<Msg> {
	container(Kind::Stack, children)
}

/// Children in rows of `columns`, filled in reading order.
pub fn grid<Msg: 'static>(
	columns: impl IntoIterator<Item = Track>,
	children: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
	let mut element = container(Kind::Grid, children);
	element.style.columns = columns.into_iter().collect();
	element
}

/// Children in rows that wrap: as many equal columns as fit, each at least `min_width` logical
/// pixels wide, filled in reading order. The width alone decides the column count, so the
/// grid reflows as its container grows and shrinks.
///
/// Every row is as tall as its tallest child and each child stretches to fill its cell, so a row
/// of cards is level. A child that sets `align_self(Align::Start)` (or a grid built with
/// `align(Align::Start)`) opts out and is only as tall as its content.
pub fn wrap_grid<Msg: 'static>(
	min_width: f32,
	children: impl IntoIterator<Item = Element<Msg>>,
) -> Element<Msg> {
	grid([Track::Fill { min: min_width }], children)
}

/// One child in a viewport that scrolls it vertically with the wheel, Page Up, Page Down, Home
/// and End. The offset is kept in the state map, so it survives rebuilds.
pub fn scroll<Msg: 'static>(child: Element<Msg>) -> Element<Msg> {
	let mut element = Element::new(Scroll);
	element.style.kind = Kind::Column;
	element.style.scroll = true;
	element.style.min_height = Dim::Px(0.0);
	// The content keeps its natural height; the viewport is what scrolls it.
	element.children = vec![child.shrink(0.0)];
	element
}

/// Empty space that grows to fill what the other children leave.
pub fn spacer<Msg: 'static>() -> Element<Msg> {
	Element::new(Container).grow(1.0)
}

// --- Taffy -------------------------------------------------------------------------------

fn dimension(dim: Dim) -> Dimension {
	match dim {
		Dim::Auto => Dimension::auto(),
		Dim::Px(px) => Dimension::length(px),
		Dim::Percent(share) => Dimension::percent(share / 100.0),
	}
}

fn length_or_auto(dim: Dim) -> LengthPercentageAuto {
	match dim {
		Dim::Auto => LengthPercentageAuto::auto(),
		Dim::Px(px) => LengthPercentageAuto::length(px),
		Dim::Percent(share) => LengthPercentageAuto::percent(share / 100.0),
	}
}

fn items(align: Align) -> AlignItems {
	match align {
		Align::Start => AlignItems::FLEX_START,
		Align::Center => AlignItems::CENTER,
		Align::End => AlignItems::FLEX_END,
		Align::Stretch => AlignItems::STRETCH,
	}
}

fn content(justify: Justify) -> AlignContent {
	match justify {
		Justify::Start => AlignContent::FLEX_START,
		Justify::Center => AlignContent::CENTER,
		Justify::End => AlignContent::FLEX_END,
		Justify::SpaceBetween => AlignContent::SPACE_BETWEEN,
	}
}

fn to_taffy(style: &LayoutStyle, parent: Option<Kind>, theme: &Theme) -> taffy::Style {
	let mut out = taffy::Style::default();
	let gap = LengthPercentage::length(style.gap.px(theme));
	out.gap = taffy::Size {
		width: gap,
		height: gap,
	};
	out.padding = taffy::Rect {
		left: LengthPercentage::length(style.padding.start.px(theme)),
		right: LengthPercentage::length(style.padding.end.px(theme)),
		top: LengthPercentage::length(style.padding.top.px(theme)),
		bottom: LengthPercentage::length(style.padding.bottom.px(theme)),
	};
	out.size = taffy::Size {
		width: dimension(style.width),
		height: dimension(style.height),
	};
	out.min_size = taffy::Size {
		width: length_or_auto(style.min_width),
		height: length_or_auto(style.min_height),
	};
	out.max_size = taffy::Size {
		width: length_or_auto(style.max_width),
		height: length_or_auto(style.max_height),
	};
	out.flex_grow = style.grow;
	out.flex_shrink = style.shrink;
	out.align_self = style.align_self.map(items);
	out.justify_self = style.justify_self.map(items);
	out.align_items = items(style.align);
	out.justify_content = content(style.justify);
	out.scrollbar_width = 0.0;
	if style.scroll {
		out.overflow = taffy::Point {
			x: Overflow::Visible,
			y: Overflow::Scroll,
		};
	}
	match style.kind {
		Kind::Leaf | Kind::Row => {
			out.display = Display::Flex;
			out.flex_direction = FlexDirection::Row;
		}
		Kind::Column => {
			out.display = Display::Flex;
			out.flex_direction = FlexDirection::Column;
		}
		Kind::Stack => {
			out.display = Display::Grid;
			// `minmax(0, 1fr)`, not `1fr`: the cell is the stack's box and no larger, so a child
			// taller than the window scrolls or clips inside it instead of stretching the window.
			out.grid_template_columns =
				vec![GridTemplateComponent::Single(minmax(length(0.0), fr(1.0)))];
			out.grid_template_rows =
				vec![GridTemplateComponent::Single(minmax(length(0.0), fr(1.0)))];
			// Everything in the same cell, each aligning itself.
			out.justify_items = AlignItems::STRETCH;
		}
		Kind::Grid => {
			out.display = Display::Grid;
			out.grid_template_columns = style
				.columns
				.iter()
				.map(|track| match *track {
					Track::Auto => GridTemplateComponent::Single(auto()),
					Track::Px(px) => GridTemplateComponent::Single(length(px)),
					Track::Fr(share) => GridTemplateComponent::Single(fr(share)),
					Track::Fill { min } => GridTemplateComponent::Repeat(GridTemplateRepetition {
						count: taffy::RepetitionCount::AutoFill,
						tracks: vec![minmax(length(min), fr(1.0))],
						line_names: Vec::new(),
					}),
				})
				.collect();
			out.justify_items = AlignItems::STRETCH;
			out.align_items = items(style.align);
		}
	}
	if parent == Some(Kind::Stack) {
		out.grid_row = taffy::Line {
			start: line(1),
			end: taffy::GridPlacement::Auto,
		};
		out.grid_column = taffy::Line {
			start: line(1),
			end: taffy::GridPlacement::Auto,
		};
	}
	out
}

/// What the layout engine reads of a node.
pub(crate) struct LayoutNode<'a> {
	pub style: &'a LayoutStyle,
	/// The children that take part in this node's layout: not the overlays among them.
	pub children: &'a [usize],
	pub parent: Option<Kind>,
	/// The node is the root of an overlay that fills the window.
	pub fill: bool,
}

/// What the engine needs to know about one overlay root to lay it out.
#[derive(Copy, Clone, Debug)]
pub(crate) struct OverlayLayout {
	/// The overlay root's node index.
	pub index: usize,
	/// The node whose width a `match_target_width` overlay takes as its least width.
	pub target: Option<usize>,
	/// The overlay is at least as wide as its target.
	pub match_width: bool,
	/// The overlay's own limit on its height, in logical pixels.
	pub max_height: Option<f32>,
}

/// The measure function of a leaf: its node index, the size it is already given and the space on
/// offer, and the size it wants.
pub(crate) trait MeasureLeaf:
	FnMut(usize, taffy::Size<Option<f32>>, taffy::Size<AvailableSpace>) -> taffy::Size<f32>
{
}

impl<F> MeasureLeaf for F where
	F: FnMut(usize, taffy::Size<Option<f32>>, taffy::Size<AvailableSpace>) -> taffy::Size<f32>
{
}

/// A reusable taffy tree, so a rebuild reuses its allocations.
pub(crate) struct Engine {
	taffy: TaffyTree<usize>,
	handles: Vec<NodeId>,
	overlays: Vec<OverlayLayout>,
}

impl Default for Engine {
	fn default() -> Self {
		let mut taffy = TaffyTree::new();
		// Positions stay fractional; renderers snap what they must.
		taffy.disable_rounding();
		Engine {
			taffy,
			handles: Vec::new(),
			overlays: Vec::new(),
		}
	}
}

fn compute_node(
	taffy: &mut TaffyTree<usize>,
	handle: NodeId,
	available: taffy::Size<AvailableSpace>,
	measure: &mut impl MeasureLeaf,
) {
	taffy
		.compute_layout_with_measure(
			handle,
			available,
			|inputs, _node, context: Option<&mut usize>, style: &taffy::Style| {
				taffy::compute_leaf_layout(
					inputs,
					style,
					|_, _| 0.0,
					|known, space| match context {
						Some(index) => measure(*index, known, space),
						None => taffy::Size::ZERO,
					},
				)
			},
		)
		.expect("taffy lays out the tree");
}

impl Engine {
	/// Lays out `count` nodes in tree order (parents before children) inside `viewport`, writing
	/// each node's box relative to its parent, unmirrored, into `out`. `measure` sizes a leaf:
	/// it gets the node's index, the width and height it is already given, and the space on offer.
	#[allow(clippy::too_many_arguments)]
	pub(crate) fn compute<'a>(
		&mut self,
		count: usize,
		node: impl Fn(usize) -> LayoutNode<'a>,
		theme: &Theme,
		viewport: Size,
		overlays: &[OverlayLayout],
		mut measure: impl MeasureLeaf,
		out: &mut Vec<Rect>,
	) {
		self.taffy.clear();
		self.handles.clear();
		self.handles.resize(count, NodeId::from(0_usize));
		self.overlays.clear();
		self.overlays.extend_from_slice(overlays);
		let mut child_handles: Vec<NodeId> = Vec::new();
		// Children come after their parents, so building from the back has them ready.
		for index in (0..count).rev() {
			let LayoutNode {
				style,
				children,
				parent,
				fill,
			} = node(index);
			let mut taffy_style = to_taffy(style, parent, theme);
			if index == 0 || fill {
				taffy_style.size = taffy::Size {
					width: Dimension::length(viewport.width as f32),
					height: Dimension::length(viewport.height as f32),
				};
			}
			let handle = if children.is_empty() {
				self.taffy.new_leaf_with_context(taffy_style, index)
			} else {
				child_handles.clear();
				child_handles.extend(children.iter().map(|child| self.handles[*child]));
				self.taffy.new_with_children(taffy_style, &child_handles)
			}
			.expect("taffy accepts a new node");
			self.handles[index] = handle;
		}
		let available = taffy::Size {
			width: AvailableSpace::Definite(viewport.width as f32),
			height: AvailableSpace::Definite(viewport.height as f32),
		};
		compute_node(&mut self.taffy, self.handles[0], available, &mut measure);
		// Each overlay is laid out as a tree of its own, at its content's size (the whole window
		// for one that fills it), narrowed to the window when it would be wider.
		for position in 0..self.overlays.len() {
			let spec = self.overlays[position];
			self.limit_overlay(&spec, None);
			self.lay_out_overlay(spec.index, viewport, &mut measure);
		}
		self.read(count, out);
	}

	/// Applies an overlay's limits to its root's style: its least width (the target's) and its
	/// greatest height (its own limit, and `room` when it is given).
	fn limit_overlay(&mut self, spec: &OverlayLayout, room: Option<f32>) {
		let handle = self.handles[spec.index];
		let mut style = self.taffy.style(handle).expect("a style").clone();
		if spec.match_width
			&& let Some(target) = spec.target
			&& style.min_size.width == LengthPercentageAuto::auto()
		{
			let width = self
				.taffy
				.layout(self.handles[target])
				.expect("laid out")
				.size
				.width;
			style.min_size.width = LengthPercentageAuto::length(width);
		}
		let height = match (spec.max_height, room) {
			(Some(own), Some(room)) => Some(own.min(room)),
			(own, room) => own.or(room),
		};
		if let Some(height) = height {
			style.max_size.height = LengthPercentageAuto::length(height);
		}
		self.taffy
			.set_style(handle, style)
			.expect("taffy accepts the style");
	}

	fn lay_out_overlay(&mut self, index: usize, viewport: Size, measure: &mut impl MeasureLeaf) {
		let handle = self.handles[index];
		let fits = taffy::Size {
			width: AvailableSpace::MaxContent,
			height: AvailableSpace::MaxContent,
		};
		compute_node(&mut self.taffy, handle, fits, measure);
		let size = self.taffy.layout(handle).expect("laid out").size;
		if size.width > viewport.width as f32 || size.height > viewport.height as f32 {
			let available = taffy::Size {
				width: AvailableSpace::Definite(viewport.width as f32),
				height: AvailableSpace::Definite(viewport.height as f32),
			};
			compute_node(&mut self.taffy, handle, available, measure);
		}
	}

	/// Lays the overlay at node `root` out again, no taller than `room`, and writes the boxes of
	/// its nodes (`root` up to `end`) into `out`. Called once the overlay's target is placed, when
	/// the room around it is known.
	pub(crate) fn fit_overlay(
		&mut self,
		root: usize,
		end: usize,
		room: f32,
		viewport: Size,
		mut measure: impl MeasureLeaf,
		out: &mut [Rect],
	) {
		let Some(spec) = self
			.overlays
			.iter()
			.find(|spec| spec.index == root)
			.copied()
		else {
			return;
		};
		self.limit_overlay(&spec, Some(room));
		self.lay_out_overlay(root, viewport, &mut measure);
		for (index, rect) in out.iter_mut().enumerate().take(end).skip(root) {
			*rect = self.rect_of(index);
		}
	}

	fn rect_of(&self, index: usize) -> Rect {
		let layout = self
			.taffy
			.layout(self.handles[index])
			.expect("every node has a layout");
		Rect::new(
			f64::from(layout.location.x),
			f64::from(layout.location.y),
			f64::from(layout.location.x + layout.size.width),
			f64::from(layout.location.y + layout.size.height),
		)
	}

	fn read(&self, count: usize, out: &mut Vec<Rect>) {
		out.clear();
		out.extend((0..count).map(|index| self.rect_of(index)));
	}
}

/// Mirrors `local`, a box inside a parent `parent_width` wide, across the parent's vertical
/// centre line: the box a right-to-left locale gets from the box a left-to-right layout produced.
pub fn mirror(local: Rect, parent_width: f64, direction: Direction) -> Rect {
	match direction {
		Direction::LeftToRight => local,
		Direction::RightToLeft => Rect::new(
			parent_width - local.x1,
			local.y0,
			parent_width - local.x0,
			local.y1,
		),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn mirroring_swaps_the_edges_and_keeps_the_size() {
		let local = Rect::new(10.0, 4.0, 40.0, 24.0);
		let mirrored = mirror(local, 100.0, Direction::RightToLeft);
		assert_eq!(mirrored, Rect::new(60.0, 4.0, 90.0, 24.0));
		assert_eq!(mirrored.width(), local.width());
		assert_eq!(mirror(local, 100.0, Direction::LeftToRight), local);
		assert_eq!(mirror(mirrored, 100.0, Direction::RightToLeft), local);
	}

	#[test]
	fn spacing_comes_from_the_theme() {
		let theme =
			Theme::load(lintel_tokens::ThemeId::Afterglow).expect("the default theme loads");
		assert_eq!(Space::None.px(&theme), 0.0);
		assert_eq!(Space::S2.px(&theme), 8.0);
		assert_eq!(Space::S4.px(&theme), 16.0);
	}
}
