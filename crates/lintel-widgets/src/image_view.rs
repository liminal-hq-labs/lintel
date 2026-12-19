// The image viewer: zoom, pan, a picture and its selection rectangles.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The image viewer: zoom, pan, a picture and its selection rectangles.
//!
//! [`ImageView`] shows a picture in a viewport with zoom and pan, and a layer of selection
//! rectangles over it ([`marquee`](crate::marquee)). It is controlled: the app owns the [`View`],
//! the marquees, the active one and the selection, and the widget reports what the user did as
//! [`MarqueeEvent`]s and new [`View`]s. What it remembers itself is only transient: a drag in
//! progress, Space held for panning.
//!
//! Coordinates are **content units**, whatever the app chooses (Platen: device millimetres).
//! [`ImageView::pixels_per_unit`] ties them to the picture's pixels and so defines 100%. The
//! picture and its coordinates never mirror in a right-to-left locale; the chrome around them
//! (the chip's corner, the scroll indicators) does.
//!
//! During a drag the widget draws the proposed rectangles from its own state and sends
//! [`MarqueeEvent::Changing`]; on release it sends one [`MarqueeEvent::Changed`] (or
//! [`MarqueeEvent::Create`]) with the constrained, snapped result. Escape during a drag sends
//! [`MarqueeEvent::Cancelled`] and the rectangles go back.

mod access;
mod input;
mod keys;
mod paint;
mod transform;

use std::rc::Rc;

use lintel_core::cursor::{CursorCx, CursorShape};
use lintel_core::element::Element;
use lintel_core::event::WidgetEvent;
use lintel_core::geometry::{Point, Rect, Size};
use lintel_core::widget::{Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, Widget};
use lintel_i18n::UiText;
use lintel_scene::image::Image;

use crate::marquee::{ChipPlacement, ChipStyle, Marquee, MarqueeId, MarqueeRect, MarqueeRules};

pub use transform::{DEFAULT_LIMITS, FIT_MARGIN, STEP, Transform, View, ViewGeometry, Zoom};

/// A processed picture for one region, drawn over the picture and under the marquees.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionOverlay {
	/// The processed pixels for this region, straight alpha kept.
	pub image: Image,
	/// Where the image lies, in content units. The scene draws images upright, so a turned place
	/// is drawn as its unturned rectangle about the same centre.
	pub place: MarqueeRect,
	/// Clip to this marquee's current outline, even in the middle of a drag; `None` clips to
	/// `place`.
	pub clip: Option<MarqueeId>,
	/// 0.0 to 1.0. Below 1.0 the overlay is drawn in its own layer, which is how a draft
	/// cross-fades to the full result; 1.0 draws without one.
	pub opacity: f32,
}

impl RegionOverlay {
	/// An overlay of `image` at `place`, clipped to `place` and fully opaque.
	pub fn new(image: Image, place: MarqueeRect) -> Self {
		RegionOverlay {
			image,
			place,
			clip: None,
			opacity: 1.0,
		}
	}

	/// The same overlay clipped to a marquee's outline.
	pub fn clip(mut self, marquee: MarqueeId) -> Self {
		self.clip = Some(marquee);
		self
	}

	/// The same overlay at `opacity`.
	pub fn opacity(mut self, opacity: f32) -> Self {
		self.opacity = opacity;
		self
	}
}

/// What a primary drag on empty content does.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum EmptyDrag {
	/// Draws a new rectangle. The default.
	#[default]
	Draw,
	/// Pans the picture.
	Pan,
	/// Does nothing.
	Nothing,
}

/// What the user did to the marquees.
#[derive(Clone, Debug, PartialEq)]
pub enum MarqueeEvent {
	/// A drag is in progress: the proposed rectangles, for readouts. The app may ignore it. A
	/// rectangle being drawn comes as [`Drag::NEW`](crate::marquee::Drag::NEW).
	Changing(Vec<(MarqueeId, MarqueeRect)>),
	/// A drag or nudge committed, constrained and snapped.
	Changed(Vec<(MarqueeId, MarqueeRect)>),
	/// Escape during a drag: nothing changed.
	Cancelled,
	/// A drawn rectangle, committed; the app adds it, or refuses.
	Create(MarqueeRect),
	/// A marquee was made the active one, or none.
	Activate(Option<MarqueeId>),
	/// Ctrl+click or Shift+click made this the selection.
	Select(Vec<MarqueeId>),
	/// Delete or Backspace on the selection.
	Remove(Vec<MarqueeId>),
	/// Space, or a click on the chip's tick.
	Toggle(MarqueeId),
	/// Double-click or Enter; `None` on empty content.
	Open(Option<MarqueeId>),
}

/// What the viewer's builder methods keep for the callbacks.
type Callback<In, Msg> = Rc<dyn Fn(In) -> Msg>;

/// What says a chip's tooltip for a marquee.
type ChipTip = Rc<dyn Fn(&Marquee) -> Option<UiText>>;

/// The context callback's arguments: the marquee under the pointer, the window point and the
/// content point.
type ContextCallback<Msg> = Rc<dyn Fn(Option<MarqueeId>, Point, Point) -> Msg>;

/// The image viewer.
pub struct ImageView<Msg> {
	label: UiText,
	content: Size,
	picture: Option<(Image, Rect)>,
	picture_label: Option<UiText>,
	pixels_per_unit: f64,
	rows_ready: Option<u32>,
	scan_line: bool,
	nearest_above: f64,
	empty_text: Option<UiText>,
	view: View,
	limits: (f64, f64),
	marquees: Vec<Marquee>,
	active: Option<MarqueeId>,
	selected: Vec<MarqueeId>,
	rules: MarqueeRules,
	nudge_steps: (f64, f64, f64),
	empty_drag: EmptyDrag,
	dim_outside: Option<f32>,
	show_marquees: bool,
	chip_style: ChipStyle,
	chip_placement: ChipPlacement,
	muted_unticked: bool,
	chip_tip: Option<ChipTip>,
	overlays: Vec<RegionOverlay>,
	marquee_label: Option<UiText>,
	on_view: Option<Callback<View, Msg>>,
	on_marquee: Option<Callback<MarqueeEvent, Msg>>,
	on_context: Option<ContextCallback<Msg>>,
	on_pointer: Option<Callback<Option<Point>, Msg>>,
}

impl<Msg> ImageView<Msg> {
	/// A viewer for content `content` units across, as a group named `label`. It shows no picture
	/// and no marquees until it is given them.
	pub fn new(label: UiText, content: Size) -> Self {
		ImageView {
			label,
			content,
			picture: None,
			picture_label: None,
			pixels_per_unit: 1.0,
			rows_ready: None,
			scan_line: false,
			nearest_above: 4.0,
			empty_text: None,
			view: View::FIT,
			limits: DEFAULT_LIMITS,
			marquees: Vec::new(),
			active: None,
			selected: Vec::new(),
			rules: MarqueeRules::default(),
			nudge_steps: (1.0, 10.0, 0.1),
			empty_drag: EmptyDrag::Draw,
			dim_outside: None,
			show_marquees: true,
			chip_style: ChipStyle::Themed,
			chip_placement: ChipPlacement::Inside,
			muted_unticked: false,
			chip_tip: None,
			overlays: Vec::new(),
			marquee_label: None,
			on_view: None,
			on_marquee: None,
			on_context: None,
			on_pointer: None,
		}
	}

	/// The picture, placed in content units.
	pub fn picture(mut self, image: Image, place: Rect) -> Self {
		self.picture = Some((image, place));
		self
	}

	/// What the picture shows, for assistive technology: an `Image` node.
	pub fn picture_label(mut self, label: UiText) -> Self {
		self.picture_label = Some(label);
		self
	}

	/// Picture pixels per content unit: what makes 100% one picture pixel per logical pixel.
	pub fn pixels_per_unit(mut self, pixels_per_unit: f64) -> Self {
		self.pixels_per_unit = pixels_per_unit;
		self
	}

	/// The picture rows that are valid; below them the glass shows. `None` means all of them.
	pub fn rows_ready(mut self, rows: Option<u32>) -> Self {
		self.rows_ready = rows;
		self
	}

	/// Whether a 2 px accent line marks the last ready row.
	pub fn scan_line(mut self, on: bool) -> Self {
		self.scan_line = on;
		self
	}

	/// Pixels are drawn hard above this zoom, smooth at or below it (default 4.0).
	pub fn nearest_above(mut self, scale: f64) -> Self {
		self.nearest_above = scale;
		self
	}

	/// Text centred on the glass while there is no picture.
	pub fn empty_text(mut self, text: UiText) -> Self {
		self.empty_text = Some(text);
		self
	}

	/// The zoom and pan.
	pub fn view(mut self, view: View) -> Self {
		self.view = view;
		self
	}

	/// The least and greatest zoom scale (default 0.1 to 16.0).
	pub fn limits(mut self, min: f64, max: f64) -> Self {
		self.limits = (min, max);
		self
	}

	/// The marquees, in drawing order: the last is on top.
	pub fn marquees(mut self, marquees: Vec<Marquee>) -> Self {
		self.marquees = marquees;
		self
	}

	/// The active marquee: the one with handles, and the keyboard's.
	pub fn active(mut self, id: Option<MarqueeId>) -> Self {
		self.active = id;
		self
	}

	/// The selected marquees. The active one is always selected.
	pub fn selected(mut self, ids: &[MarqueeId]) -> Self {
		self.selected = ids.to_vec();
		self
	}

	/// What constrains the rectangles.
	pub fn rules(mut self, rules: MarqueeRules) -> Self {
		self.rules = rules;
		self
	}

	/// How far an arrow key nudges, in content units: `small` for a plain arrow, `large` with
	/// Shift and `fine` with Ctrl.
	pub fn nudge_steps(mut self, small: f64, large: f64, fine: f64) -> Self {
		self.nudge_steps = (small, large, fine);
		self
	}

	/// What a primary drag on empty content does (default: draw a rectangle).
	pub fn empty_drag(mut self, what: EmptyDrag) -> Self {
		self.empty_drag = what;
		self
	}

	/// Dims the content outside the marquees by `opacity` (Platen: 0.35). `None` draws no dim.
	pub fn dim_outside(mut self, opacity: Option<f32>) -> Self {
		self.dim_outside = opacity;
		self
	}

	/// Whether the marquees, their handles and the dim are drawn and take the pointer. Hide them
	/// while a preview runs.
	pub fn show_marquees(mut self, show: bool) -> Self {
		self.show_marquees = show;
		self
	}

	/// How the chips are coloured: [`ChipStyle::Dark`] is dark with light text in every theme.
	pub fn chip_style(mut self, style: ChipStyle) -> Self {
		self.chip_style = style;
		self
	}

	/// The tooltip of a marquee's chip: the badge in words ("Selected, 2 of 3, turned a quarter
	/// clockwise"). `f` is asked for each marquee as its chip is hovered; `None` gives that chip
	/// none. It shows after the usual tooltip delay, below the chip (above it when there is no
	/// room), is drawn inside the viewer's box, and goes when the pointer leaves the chip or a
	/// button is pressed. It is a mouse affordance: a screen reader gets the same words as the
	/// description of the marquee's list option when the marquee has none of its own.
	pub fn chip_tooltip(mut self, f: impl Fn(&Marquee) -> Option<UiText> + 'static) -> Self {
		self.chip_tip = Some(Rc::new(f));
		self
	}

	/// Where the chips go: [`ChipPlacement::OutsideWhenSmall`] lifts a small marquee's chip above
	/// its top edge.
	pub fn chip_placement(mut self, placement: ChipPlacement) -> Self {
		self.chip_placement = placement;
		self
	}

	/// Draws the outline of a marquee whose tick is off (`checked == Some(false)`) in a muted
	/// tone, so ticked ones stand out.
	pub fn muted_unticked(mut self, muted: bool) -> Self {
		self.muted_unticked = muted;
		self
	}

	/// Processed pictures for regions, over the picture and under the marquees, in the order
	/// given: the last is on top. Each is prepared from its own image, so replacing one leaves
	/// the others cached.
	pub fn overlays(mut self, overlays: Vec<RegionOverlay>) -> Self {
		self.overlays = overlays;
		self
	}

	/// The accessible name of the list of marquees (default "Selections").
	pub fn marquee_label(mut self, label: UiText) -> Self {
		self.marquee_label = Some(label);
		self
	}

	/// Reports a new [`View`] when the user zooms or pans.
	pub fn on_view(mut self, f: impl Fn(View) -> Msg + 'static) -> Self {
		self.on_view = Some(Rc::new(f));
		self
	}

	/// Reports what the user did to the marquees.
	pub fn on_marquee(mut self, f: impl Fn(MarqueeEvent) -> Msg + 'static) -> Self {
		self.on_marquee = Some(Rc::new(f));
		self
	}

	/// Reports a secondary click: the marquee under it, the window point and the content point.
	pub fn on_context(
		mut self,
		f: impl Fn(Option<MarqueeId>, Point, Point) -> Msg + 'static,
	) -> Self {
		self.on_context = Some(Rc::new(f));
		self
	}

	/// Reports the content point under the pointer whenever it changes, and `None` when the
	/// pointer leaves.
	pub fn on_pointer(mut self, f: impl Fn(Option<Point>) -> Msg + 'static) -> Self {
		self.on_pointer = Some(Rc::new(f));
		self
	}

	/// Where the content is inside `rect`, the widget's box in window coordinates.
	fn layout(&self, rect: Rect) -> paint::Layout {
		paint::Layout {
			rect,
			transform: self.view.resolve(&self.geometry(rect.size())),
			content: self.content,
		}
	}

	/// What a [`View`] resolves against, for a viewport of `viewport` logical pixels.
	pub fn geometry(&self, viewport: Size) -> ViewGeometry {
		ViewGeometry {
			viewport,
			content: self.content,
			pixels_per_unit: self.pixels_per_unit,
			limits: self.limits,
		}
	}
}

/// The size a viewer asks for when layout gives it none.
const PREFERRED: Size = Size::new(480.0, 320.0);

impl<Msg: 'static> From<ImageView<Msg>> for Element<Msg> {
	fn from(view: ImageView<Msg>) -> Self {
		Element::new(view)
	}
}

impl<Msg: 'static> Widget<Msg> for ImageView<Msg> {
	fn measure(&self, _cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let width = bounds
			.known_width
			.map_or(PREFERRED.width, f64::from)
			.min(bounds.max_width.map_or(f64::INFINITY, f64::from));
		let height = bounds.known_height.map_or(PREFERRED.height, f64::from);
		Size::new(width, height)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let proposal = cx
			.state::<input::Interact>()
			.map_or_else(Vec::new, |state| state.proposal().to_vec());
		paint::paint(self, cx, &proposal);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		self.handle(cx, event);
	}

	fn cursor(&self, cx: &CursorCx<'_>, pos: Point) -> Option<CursorShape> {
		self.cursor_at(cx, pos)
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		self.describe(cx)
	}

	fn focusable(&self) -> bool {
		true
	}
}
