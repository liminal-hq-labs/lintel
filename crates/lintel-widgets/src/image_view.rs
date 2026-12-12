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

mod paint;
mod transform;

use std::marker::PhantomData;

use lintel_core::element::Element;
use lintel_core::geometry::{Rect, Size};
use lintel_core::widget::{Bounds, MeasureCx, PaintCx, Widget};
use lintel_i18n::UiText;
use lintel_scene::image::Image;

use crate::marquee::{Marquee, MarqueeId, MarqueeRect, MarqueeRules};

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

/// The image viewer.
pub struct ImageView<Msg> {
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
	dim_outside: Option<f32>,
	show_marquees: bool,
	overlays: Vec<RegionOverlay>,
	messages: PhantomData<fn() -> Msg>,
}

impl<Msg> ImageView<Msg> {
	/// A viewer for content `content` units across. It shows no picture
	/// and no marquees until it is given them.
	pub fn new(content: Size) -> Self {
		ImageView {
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
			dim_outside: None,
			show_marquees: true,
			overlays: Vec::new(),
			messages: PhantomData,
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

	/// Processed pictures for regions, over the picture and under the marquees, in the order
	/// given: the last is on top. Each is prepared from its own image, so replacing one leaves
	/// the others cached.
	pub fn overlays(mut self, overlays: Vec<RegionOverlay>) -> Self {
		self.overlays = overlays;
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
		paint::paint(self, cx, &[]);
	}

	fn focusable(&self) -> bool {
		true
	}
}
