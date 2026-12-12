// The image viewer section of the canvas page.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The image viewer section of the canvas page: a test target drawn in code, three selection
//! rectangles (one turned, one locked), a switch for the dim outside them, zoom buttons built on
//! `View::step` and `Zoom::Fit`, and a readout of the pointer and the active rectangle.
//!
//! The section owns its state: the view, the marquees and what is active. The viewer is
//! controlled, so every message it sends is applied here.

use lintel_core::element::Element;
use lintel_core::geometry::{Point, Rect, Size};
use lintel_core::layout::{Dim, Space, row};
use lintel_core::task::Task;
use lintel_i18n::{UiText, msg, t};
use lintel_scene::image::Image;
use lintel_widgets::button::Button;
use lintel_widgets::image_view::{ImageView, MarqueeEvent, View, ViewGeometry, Zoom};
use lintel_widgets::label::{Label, LabelTone};
use lintel_widgets::marquee::{Marquee, MarqueeId, MarqueeRect, MarqueeRules, Quarter};
use lintel_widgets::switch::Switch;

use crate::app::{Gallery, Msg};
use crate::view::{TEXT_WIDTH, caption, section};

/// The viewer's size in logical pixels.
const VIEWER: Size = Size::new(TEXT_WIDTH as f64, 300.0);

/// The content: a 240 by 160 unit page (think millimetres), drawn at two picture pixels a unit.
const CONTENT: Size = Size::new(240.0, 160.0);
const PIXELS_PER_UNIT: f64 = 2.0;

/// What this section remembers.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
	picture: Image,
	view: View,
	marquees: Vec<Marquee>,
	active: Option<MarqueeId>,
	selected: Vec<MarqueeId>,
	dim: bool,
	pointer: Option<Point>,
}

/// What happens in this section.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
	/// The viewer asks for another zoom or pan.
	View(View),
	/// The viewer reports something done to the marquees.
	Marquee(MarqueeEvent),
	/// A zoom button: this many steps.
	Zoom(i32),
	/// The Fit button.
	Fit,
	/// The 100% button.
	Actual,
	/// The dim switch.
	Dim(bool),
	/// The content point under the pointer.
	Pointer(Option<Point>),
}

/// A test target: a gradient with rings, a grid and colour bars, so zoom, pan and the marquees
/// have something to move over.
fn test_target() -> Image {
	let (width, height) = (
		(CONTENT.width * PIXELS_PER_UNIT) as u32,
		(CONTENT.height * PIXELS_PER_UNIT) as u32,
	);
	let mut straight = Vec::with_capacity((width * height * 4) as usize);
	let (cx, cy) = (f64::from(width) * 0.5, f64::from(height) * 0.42);
	for y in 0..height {
		for x in 0..width {
			let fx = f64::from(x) / f64::from(width);
			let fy = f64::from(y) / f64::from(height);
			let mut pixel = [
				(40.0 + 90.0 * fx) as u8,
				(70.0 + 110.0 * (1.0 - fy)) as u8,
				(150.0 + 80.0 * fy) as u8,
				255,
			];
			let distance = ((f64::from(x) - cx).powi(2) + (f64::from(y) - cy).powi(2)).sqrt();
			if (distance as u32 / 14).is_multiple_of(2) && distance < 130.0 {
				pixel = [
					pixel[0] / 2 + 100,
					pixel[1] / 2 + 90,
					pixel[2] / 2 + 40,
					255,
				];
			}
			if x.is_multiple_of(40) || y.is_multiple_of(40) {
				pixel = [255, 255, 255, 255];
				pixel[..3]
					.iter_mut()
					.for_each(|c| *c = (u16::from(*c) * 3 / 4) as u8);
			}
			if y > height * 4 / 5 {
				let bar = (x * 6 / width) as usize;
				pixel = [
					[0xe0, 0x40, 0x40, 255],
					[0xf0, 0xa0, 0x30, 255],
					[0xe8, 0xd8, 0x40, 255],
					[0x40, 0xb0, 0x60, 255],
					[0x40, 0x90, 0xe0, 255],
					[0x90, 0x60, 0xd0, 255],
				][bar.min(5)];
			}
			straight.extend_from_slice(&pixel);
		}
	}
	Image::from_rgba8(width, height, &straight).expect("the target's size is right")
}

fn marquee(id: u64, centre: (f64, f64), size: (f64, f64), angle: f64) -> Marquee {
	Marquee {
		id: MarqueeId(id),
		rect: MarqueeRect {
			centre: Point::new(centre.0, centre.1),
			size: Size::new(size.0, size.1),
			angle,
		},
		chip: Some(t(msg::GALLERY_CANVAS_IMAGE_VIEW_CHIP).arg("number", id)),
		checked: Some(true),
		turn: Quarter::Up,
		name: t(msg::GALLERY_CANVAS_IMAGE_VIEW_SELECTION).arg("number", id),
		description: None,
		locked: false,
	}
}

impl Default for State {
	fn default() -> Self {
		let mut turned = marquee(2, (120.0, 85.0), (64.0, 40.0), 20.0);
		turned.turn = Quarter::Right;
		let mut locked = marquee(3, (200.0, 60.0), (44.0, 56.0), 0.0);
		locked.locked = true;
		locked.checked = Some(false);
		State {
			picture: test_target(),
			view: View::FIT,
			marquees: vec![marquee(1, (55.0, 55.0), (70.0, 50.0), 0.0), turned, locked],
			active: Some(MarqueeId(2)),
			selected: Vec::new(),
			dim: true,
			pointer: None,
		}
	}
}

fn geometry() -> ViewGeometry {
	ViewGeometry::new(VIEWER, CONTENT).pixels_per_unit(PIXELS_PER_UNIT)
}

fn rules() -> MarqueeRules {
	MarqueeRules {
		bounds: Some(Rect::new(0.0, 0.0, CONTENT.width, CONTENT.height)),
		min_size: Size::new(6.0, 6.0),
		snap: Some(Size::new(0.5, 0.5)),
		rotatable: true,
		..MarqueeRules::default()
	}
}

impl State {
	/// Applies `event` to the section's state.
	pub fn update(&mut self, event: Event) -> Task<Msg> {
		match event {
			Event::View(view) => self.view = view,
			Event::Zoom(steps) => self.view = self.view.step(steps, None, &geometry()),
			Event::Fit => self.view = View::FIT,
			Event::Actual => {
				self.view = View {
					zoom: Zoom::Scale(1.0),
					centre: self.view.centre,
				};
			}
			Event::Dim(on) => self.dim = on,
			Event::Pointer(at) => self.pointer = at,
			Event::Marquee(event) => self.apply(event),
		}
		Task::none()
	}

	fn apply(&mut self, event: MarqueeEvent) {
		match event {
			MarqueeEvent::Changed(changes) => {
				for (id, rect) in changes {
					if let Some(marquee) = self.marquees.iter_mut().find(|m| m.id == id) {
						marquee.rect = rect;
					}
				}
			}
			MarqueeEvent::Create(rect) => {
				let id = self.marquees.iter().map(|m| m.id.0).max().unwrap_or(0) + 1;
				let mut added = marquee(id, (0.0, 0.0), (1.0, 1.0), 0.0);
				added.rect = rect;
				self.marquees.push(added);
				self.active = Some(MarqueeId(id));
				self.selected = vec![MarqueeId(id)];
			}
			MarqueeEvent::Activate(id) => {
				self.active = id;
				self.selected = id.into_iter().collect();
			}
			MarqueeEvent::Select(ids) => self.selected = ids,
			MarqueeEvent::Remove(ids) => {
				self.marquees.retain(|m| !ids.contains(&m.id));
				self.active = self.active.filter(|id| !ids.contains(id));
				self.selected.retain(|id| !ids.contains(id));
			}
			MarqueeEvent::Toggle(id) => {
				if let Some(marquee) = self.marquees.iter_mut().find(|m| m.id == id) {
					marquee.checked = marquee.checked.map(|checked| !checked);
				}
			}
			MarqueeEvent::Changing(_) | MarqueeEvent::Cancelled | MarqueeEvent::Open(_) => {}
		}
	}

	/// The readout under the viewer: the pointer, then the active rectangle.
	fn readout(&self) -> (UiText, UiText) {
		let pointer = match self.pointer {
			Some(at) => t(msg::GALLERY_CANVAS_IMAGE_VIEW_POINTER)
				.arg("x", format!("{:.1}", at.x))
				.arg("y", format!("{:.1}", at.y)),
			None => t(msg::GALLERY_CANVAS_IMAGE_VIEW_POINTER_NONE),
		};
		let active = match self
			.active
			.and_then(|id| self.marquees.iter().find(|m| m.id == id))
		{
			Some(marquee) => t(msg::GALLERY_CANVAS_IMAGE_VIEW_ACTIVE)
				.arg("number", marquee.id.0)
				.arg("width", format!("{:.1}", marquee.rect.size.width))
				.arg("height", format!("{:.1}", marquee.rect.size.height))
				.arg("angle", format!("{:.0}", marquee.rect.angle)),
			None => t(msg::GALLERY_CANVAS_IMAGE_VIEW_ACTIVE_NONE),
		};
		(pointer, active)
	}
}

/// A message that forwards `event` to this section.
fn forward(event: Event) -> Msg {
	Msg::ImageView(event)
}

impl Gallery {
	pub(in crate::view) fn image_view_section(&self) -> Element<Msg> {
		let state = &self.image_view;
		let viewer = ImageView::new(t(msg::GALLERY_CANVAS_IMAGE_VIEW_LABEL), CONTENT)
			.picture(
				state.picture.clone(),
				Rect::new(0.0, 0.0, CONTENT.width, CONTENT.height),
			)
			.picture_label(t(msg::GALLERY_CANVAS_IMAGE_VIEW_PICTURE))
			.pixels_per_unit(PIXELS_PER_UNIT)
			.view(state.view)
			.marquees(state.marquees.clone())
			.active(state.active)
			.selected(&state.selected)
			.rules(rules())
			.nudge_steps(1.0, 10.0, 0.5)
			.dim_outside(state.dim.then_some(0.35))
			.on_view(|view| forward(Event::View(view)))
			.on_marquee(|event| forward(Event::Marquee(event)))
			.on_pointer(|at| forward(Event::Pointer(at)));
		let controls = row([
			Button::new(t(msg::GALLERY_CANVAS_IMAGE_VIEW_ZOOM_OUT))
				.on_press(forward(Event::Zoom(-1)))
				.into(),
			Button::new(t(msg::GALLERY_CANVAS_IMAGE_VIEW_ZOOM_IN))
				.on_press(forward(Event::Zoom(1)))
				.into(),
			Button::new(t(msg::GALLERY_CANVAS_IMAGE_VIEW_FIT))
				.on_press(forward(Event::Fit))
				.into(),
			Button::new(t(msg::GALLERY_CANVAS_IMAGE_VIEW_ACTUAL))
				.on_press(forward(Event::Actual))
				.into(),
			Switch::new(t(msg::GALLERY_CANVAS_IMAGE_VIEW_DIM), state.dim)
				.on_change(|on| forward(Event::Dim(on)))
				.into(),
		])
		.gap(Space::S2);
		let (pointer, active) = state.readout();
		section(
			msg::GALLERY_CANVAS_IMAGE_VIEW,
			[
				caption(msg::GALLERY_CANVAS_IMAGE_VIEW_CAPTION),
				controls,
				Element::from(viewer)
					.width(Dim::Px(VIEWER.width as f32))
					.height(Dim::Px(VIEWER.height as f32)),
				Element::from(Label::new(pointer).style("ui-sm").tone(LabelTone::Muted)),
				Element::from(Label::new(active).style("ui-sm").tone(LabelTone::Muted)),
			],
		)
	}
}
