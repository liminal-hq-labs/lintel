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

mod transform;

use lintel_scene::image::Image;

use crate::marquee::{MarqueeId, MarqueeRect};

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
