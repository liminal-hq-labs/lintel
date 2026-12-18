// The image viewer: painting, goldens and what is drawn, through the harness.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The image viewer drawn headless: an empty glass, a picture at fit, a picture partly ready with
//! its scan line, marquees with the dim, overlays (one under a marquee, two overlapping with the
//! top one at half opacity), nearest-neighbour pixels above 400%, the pseudo-locales and the light
//! theme. Goldens are in `tests/golden/widgets/image_view-*`.

use std::rc::Rc;

use lintel_core::app::App;
use lintel_core::cursor::CursorShape;
use lintel_core::element::Element;
use lintel_core::event::{Event, Key, KeyEvent, Modifiers, PointerButton};
use lintel_core::geometry::{Point, Rect, Size};
use lintel_core::layout::{Dim, Padding, Space, column};
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_scene::image::Image;
use lintel_test::Harness;
use lintel_tokens::ThemeId;
use lintel_widgets::image_view::{
	ImageView, MarqueeEvent, RegionOverlay, View, ViewGeometry, Zoom,
};
use lintel_widgets::marquee::{
	self, ChipPlacement, ChipStyle, Handle, Marquee, MarqueeId, MarqueeRect, MarqueeRules, Quarter,
};
use lintel_widgets::shortcuts::{NamedKey, Shortcut, ShortcutHost, Shortcuts};

/// The viewer's size in logical pixels.
const VIEWER: (f64, f64) = (360.0, 240.0);

/// The window's size: the viewer with a 16 px margin.
const WINDOW: (f64, f64) = (392.0, 272.0);

/// The content is 200 by 150 units, and the picture is 400 by 300 pixels: two pixels a unit.
const CONTENT: (f64, f64) = (200.0, 150.0);

fn text(text: &'static str) -> UiText {
	UiText::data(text) // check-i18n: allow
}

/// A test chart: a diagonal gradient, a grid every 50 pixels and four coloured squares, so a zoom
/// or a pan shows where it is and a nearest-neighbour edge is visible.
fn chart() -> Image {
	let (width, height) = (400_u32, 300_u32);
	let mut straight = Vec::with_capacity((width * height * 4) as usize);
	for y in 0..height {
		for x in 0..width {
			let grid = x % 50 == 0 || y % 50 == 0;
			let square = |cx: u32, cy: u32| x >= cx && x < cx + 24 && y >= cy && y < cy + 24;
			let pixel = if square(20, 20) {
				[0xe0, 0x40, 0x40, 255]
			} else if square(356, 20) {
				[0x40, 0xc0, 0x60, 255]
			} else if square(20, 256) {
				[0x40, 0x60, 0xe0, 255]
			} else if square(356, 256) {
				[0xf0, 0xc0, 0x30, 255]
			} else if grid {
				[0xff, 0xff, 0xff, 90]
			} else {
				let shade = ((x + y) * 255 / (width + height)) as u8;
				[0x30 + shade / 3, 0x50 + shade / 2, 0xa0 + shade / 3, 255]
			};
			straight.extend_from_slice(&pixel);
		}
	}
	Image::from_rgba8(width, height, &straight).expect("the chart's size is right")
}

/// A processed region: the chart's colours pushed to orange, `width` by `height` pixels.
fn tinted(width: u32, height: u32, alpha: u8) -> Image {
	let mut straight = Vec::new();
	for y in 0..height {
		for x in 0..width {
			let stripe = (x / 8 + y / 8) % 2 == 0;
			straight.extend_from_slice(&if stripe {
				[0xf0, 0x90, 0x30, alpha]
			} else {
				[0xc0, 0x50, 0x20, alpha]
			});
		}
	}
	Image::from_rgba8(width, height, &straight).expect("the tint's size is right")
}

fn marquee(id: u64, centre: (f64, f64), size: (f64, f64), angle: f64) -> Marquee {
	Marquee {
		id: MarqueeId(id),
		rect: MarqueeRect {
			centre: Point::new(centre.0, centre.1),
			size: Size::new(size.0, size.1),
			angle,
		},
		chip: Some(UiText::data(id.to_string())), // check-i18n: allow
		checked: None,
		turn: Quarter::Up,
		name: UiText::data(format!("Selection {id}")), // check-i18n: allow
		description: None,
		locked: false,
	}
}

/// Three marquees: one on the left, one turned in the middle, one locked at the right.
fn three() -> Vec<Marquee> {
	let mut left = marquee(1, (50.0, 60.0), (60.0, 50.0), 0.0);
	left.checked = Some(true);
	let turned = marquee(2, (110.0, 80.0), (50.0, 40.0), 20.0);
	let mut locked = marquee(3, (160.0, 100.0), (40.0, 50.0), 0.0);
	locked.locked = true;
	locked.turn = Quarter::Right;
	vec![left, turned, locked]
}

/// What the viewer tells the app.
#[derive(Clone, Debug, PartialEq)]
enum Msg {
	View(View),
	Marquee(MarqueeEvent),
	Pointer(Option<Point>),
	Context(Option<MarqueeId>, Point, Point),
	Escape,
}

#[derive(Clone)]
struct Lab {
	log: Vec<Msg>,
	picture: bool,
	view: View,
	ready: Option<u32>,
	scan: bool,
	marquees: Vec<Marquee>,
	active: Option<MarqueeId>,
	selected: Vec<MarqueeId>,
	dim: Option<f32>,
	overlays: Vec<RegionOverlay>,
	rules: MarqueeRules,
	/// The chip's style and placement, and whether an unticked marquee's outline is muted.
	chips: Option<(ChipStyle, ChipPlacement, bool)>,
	/// Whether the chips have a tooltip.
	chip_tip: bool,
}

impl Lab {
	fn new() -> Lab {
		Lab {
			log: Vec::new(),
			picture: true,
			view: View::FIT,
			ready: None,
			scan: false,
			marquees: Vec::new(),
			active: None,
			selected: Vec::new(),
			dim: None,
			overlays: Vec::new(),
			rules: MarqueeRules::default(),
			chips: None,
			chip_tip: false,
		}
	}

	fn viewer(&self) -> ImageView<Msg> {
		let mut viewer = ImageView::new(text("Preview"), Size::new(CONTENT.0, CONTENT.1))
			.picture_label(text("Test chart"))
			.pixels_per_unit(2.0)
			.view(self.view)
			.rows_ready(self.ready)
			.scan_line(self.scan)
			.marquees(self.marquees.clone())
			.active(self.active)
			.selected(&self.selected)
			.rules(self.rules)
			.dim_outside(self.dim)
			.overlays(self.overlays.clone())
			.empty_text(text("No preview yet"))
			.on_view(Msg::View)
			.on_marquee(Msg::Marquee)
			.on_context(Msg::Context)
			.on_pointer(Msg::Pointer);
		if let Some((style, placement, muted)) = self.chips {
			viewer = viewer
				.chip_style(style)
				.chip_placement(placement)
				.muted_unticked(muted);
		}
		if self.chip_tip {
			viewer = viewer.chip_tooltip(|marquee| {
				marquee.checked.map(|checked| {
					if checked {
						text("Included in the scan") // check-i18n: allow
					} else {
						text("Left out of the scan") // check-i18n: allow
					}
				})
			});
		}
		if self.picture {
			viewer = viewer.picture(chart(), Rect::new(0.0, 0.0, CONTENT.0, CONTENT.1));
		}
		viewer
	}
}

impl Lab {
	/// What an app does with each message: keeps what the viewer commits.
	fn apply(&mut self, message: &Msg) {
		match message {
			Msg::View(view) => self.view = *view,
			Msg::Marquee(event) => match event {
				MarqueeEvent::Changed(changes) => {
					for (id, rect) in changes {
						if let Some(marquee) = self.marquees.iter_mut().find(|m| m.id == *id) {
							marquee.rect = *rect;
						}
					}
				}
				MarqueeEvent::Create(rect) => {
					let id = self.marquees.iter().map(|m| m.id.0).max().unwrap_or(0) + 1;
					self.marquees.push(marquee(id, (0.0, 0.0), (1.0, 1.0), 0.0));
					self.marquees.last_mut().expect("just pushed").rect = *rect;
					self.active = Some(MarqueeId(id));
					self.selected = vec![MarqueeId(id)];
				}
				MarqueeEvent::Activate(id) => {
					self.active = *id;
					self.selected = id.iter().copied().collect();
				}
				MarqueeEvent::Select(ids) => self.selected = ids.clone(),
				MarqueeEvent::Remove(ids) => {
					self.marquees.retain(|m| !ids.contains(&m.id));
					self.active = self.active.filter(|id| !ids.contains(id));
					self.selected.retain(|id| !ids.contains(id));
				}
				MarqueeEvent::Toggle(id) => {
					if let Some(marquee) = self.marquees.iter_mut().find(|m| m.id == *id) {
						marquee.checked = marquee.checked.map(|checked| !checked);
					}
				}
				MarqueeEvent::Changing(_) | MarqueeEvent::Cancelled | MarqueeEvent::Open(_) => {}
			},
			Msg::Pointer(_) | Msg::Context(..) | Msg::Escape => {}
		}
	}
}

impl App for Lab {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.apply(&message);
		self.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([Element::from(self.viewer())
			.width(Dim::Px(VIEWER.0 as f32))
			.height(Dim::Px(VIEWER.1 as f32))])
		.padding(Padding::all(Space::S4))
	}

	fn title(&self) -> UiText {
		text("Image viewer")
	}
}

fn harness(lab: Lab) -> Harness<Lab> {
	let mut ui = Harness::builder().size(WINDOW.0, WINDOW.1).build(lab);
	ui.describe();
	ui
}

fn golden(lab: Lab, name: &str) {
	let mut ui = harness(lab);
	ui.assert_png(&format!("widgets/image_view-{name}"), 1.0);
	ui.assert_png(&format!("widgets/image_view-{name}"), 2.0);
}

fn marked() -> Lab {
	let mut lab = Lab::new();
	lab.marquees = three();
	lab.active = Some(MarqueeId(2));
	lab.selected = vec![MarqueeId(1)];
	lab.dim = Some(0.35);
	lab.rules = MarqueeRules {
		rotatable: true,
		..MarqueeRules::default()
	};
	lab
}

#[test]
fn an_empty_viewer_shows_its_text_on_the_glass() {
	let mut lab = Lab::new();
	lab.picture = false;
	golden(lab, "empty");
}

#[test]
fn a_picture_is_drawn_at_fit() {
	golden(Lab::new(), "fit");
}

#[test]
fn a_picture_partly_ready_stops_at_the_scan_line() {
	let mut lab = Lab::new();
	lab.ready = Some(120);
	lab.scan = true;
	golden(lab, "scan");
}

#[test]
fn marquees_draw_outlines_handles_chips_and_the_dim() {
	golden(marked(), "marquees");
}

#[test]
fn an_overlay_is_clipped_to_its_marquee() {
	let mut lab = marked();
	lab.overlays =
		vec![RegionOverlay::new(tinted(100, 80, 255), lab.marquees[1].rect).clip(MarqueeId(2))];
	golden(lab, "overlay");
}

#[test]
fn two_overlapping_overlays_draw_the_top_one_at_half_opacity() {
	let mut lab = Lab::new();
	let first = MarqueeRect::from_rect(Rect::new(30.0, 30.0, 110.0, 100.0));
	let second = MarqueeRect::from_rect(Rect::new(70.0, 50.0, 170.0, 120.0));
	lab.overlays = vec![
		RegionOverlay::new(tinted(160, 140, 255), first),
		RegionOverlay::new(tinted(200, 140, 255), second).opacity(0.5),
	];
	golden(lab, "overlays");
}

#[test]
fn zoomed_past_four_hundred_percent_the_pixels_are_hard() {
	let mut lab = Lab::new();
	lab.view = View {
		zoom: Zoom::Scale(6.0),
		centre: Some(Point::new(20.0, 20.0)),
	};
	golden(lab, "zoomed");
}

#[test]
fn the_pseudo_locales_and_the_light_theme() {
	for (locale, name) in [("en-XA", "en-xa"), ("ar-XB", "ar-xb")] {
		let mut ui = Harness::builder()
			.size(WINDOW.0, WINDOW.1)
			.locale(locale)
			.build(marked());
		ui.describe();
		ui.assert_png(&format!("widgets/image_view-{name}"), 1.0);
	}
	let mut ui = Harness::builder()
		.size(WINDOW.0, WINDOW.1)
		.theme(ThemeId::AfterglowLight)
		.build(marked());
	ui.describe();
	ui.assert_png("widgets/image_view-light", 1.0);
}

/// The distinct pixel buffers of the images in a display list, by address: what the CPU backend
/// keys its prepared images on.
fn image_keys(list: &lintel_scene::DisplayList) -> Vec<usize> {
	list.items()
		.iter()
		.filter_map(|item| match item {
			lintel_scene::Item::Image { image, .. } => {
				Some(std::sync::Arc::as_ptr(&image.pixels).cast::<u8>() as usize)
			}
			_ => None,
		})
		.collect()
}

#[test]
fn overlays_are_drawn_in_the_order_given_with_a_layer_only_below_full_opacity() {
	let mut lab = Lab::new();
	let place = MarqueeRect::from_rect(Rect::new(10.0, 10.0, 90.0, 80.0));
	let (a, b, c) = (
		tinted(40, 30, 255),
		tinted(41, 30, 255),
		tinted(42, 30, 255),
	);
	lab.overlays = vec![
		RegionOverlay::new(a.clone(), place),
		RegionOverlay::new(b.clone(), place).opacity(0.5),
		RegionOverlay::new(c.clone(), place),
	];
	let mut ui = harness(lab);
	let list = ui.display_list();
	let keys = image_keys(&list);
	let key = |image: &Image| std::sync::Arc::as_ptr(&image.pixels).cast::<u8>() as usize;
	let positions: Vec<_> = [&a, &b, &c]
		.into_iter()
		.map(|image| keys.iter().position(|k| *k == key(image)).expect("drawn"))
		.collect();
	assert!(
		positions[0] < positions[1] && positions[1] < positions[2],
		"{positions:?}"
	);
	let described = list.describe();
	assert_eq!(
		described.matches("layer opacity=").count(),
		1,
		"only the half-opaque overlay is in a layer:\n{described}"
	);
}

#[test]
fn replacing_one_overlay_leaves_the_others_images_alone() {
	let place = MarqueeRect::from_rect(Rect::new(10.0, 10.0, 90.0, 80.0));
	let (a, b, c) = (
		tinted(40, 30, 255),
		tinted(41, 30, 255),
		tinted(42, 30, 255),
	);
	let mut lab = Lab::new();
	lab.overlays = vec![
		RegionOverlay::new(a.clone(), place),
		RegionOverlay::new(b, place),
		RegionOverlay::new(c.clone(), place),
	];
	let mut ui = harness(lab.clone());
	let before = image_keys(&ui.display_list());
	lab.overlays[1] = RegionOverlay::new(tinted(41, 30, 255), place);
	let mut ui_after = harness(lab);
	let after = image_keys(&ui_after.display_list());
	// The picture and the outer overlays are the same buffers in both frames (the picture is the
	// chart built afresh by each frame here, so compare the overlays only).
	let key = |image: &Image| std::sync::Arc::as_ptr(&image.pixels).cast::<u8>() as usize;
	assert!(before.contains(&key(&a)) && before.contains(&key(&c)));
	assert!(after.contains(&key(&a)) && after.contains(&key(&c)));
	assert_eq!(before.len(), after.len());
}

#[test]
fn marquees_are_left_out_while_they_are_hidden() {
	let mut shown = harness(marked());
	let with = shown.display_list().describe();
	let mut hidden = Harness::builder()
		.size(WINDOW.0, WINDOW.1)
		.build(Hidden(marked()));
	hidden.describe();
	let without = hidden.display_list().describe();
	assert!(
		with.len() > without.len(),
		"hidden marquees add nothing to the list"
	);
	assert!(!without.contains("w=2 "), "no accent outline:\n{without}");
}

/// A lab whose viewer hides its marquees.
struct Hidden(Lab);

impl App for Hidden {
	type Msg = Msg;

	fn update(&mut self, _message: Msg) -> Task<Msg> {
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		column([Element::from(self.0.viewer().show_marquees(false))
			.width(Dim::Px(VIEWER.0 as f32))
			.height(Dim::Px(VIEWER.1 as f32))])
		.padding(Padding::all(Space::S4))
	}

	fn title(&self) -> UiText {
		text("Image viewer")
	}
}

// --- Input ---------------------------------------------------------------------------------

/// The viewer's top left corner in the window.
const ORIGIN: (f64, f64) = (16.0, 16.0);

fn geometry() -> ViewGeometry {
	ViewGeometry::new(
		Size::new(VIEWER.0, VIEWER.1),
		Size::new(CONTENT.0, CONTENT.1),
	)
	.pixels_per_unit(2.0)
}

/// Where the app's view puts the content point `(x, y)` in the window.
fn win(lab: &Lab, x: f64, y: f64) -> Point {
	let at = lab.view.resolve(&geometry()).to_screen(Point::new(x, y));
	Point::new(at.x + ORIGIN.0, at.y + ORIGIN.1)
}

fn scale(lab: &Lab) -> f64 {
	lab.view.resolve(&geometry()).scale()
}

fn events(ui: &Harness<Lab>) -> Vec<MarqueeEvent> {
	ui.app()
		.log
		.iter()
		.filter_map(|message| match message {
			Msg::Marquee(event) => Some(event.clone()),
			_ => None,
		})
		.collect()
}

fn count(events: &[MarqueeEvent], is: impl Fn(&MarqueeEvent) -> bool) -> usize {
	events.iter().filter(|event| is(event)).count()
}

fn near(a: f64, b: f64) -> bool {
	(a - b).abs() < 0.05
}

/// One marquee at (50, 60), 60 by 50 units.
fn one() -> Lab {
	let mut lab = Lab::new();
	lab.marquees = vec![marquee(1, (50.0, 60.0), (60.0, 50.0), 0.0)];
	lab
}

fn modifiers(ui: &mut Harness<Lab>, held: Modifiers) {
	ui.event(Event::ModifiersChanged(held));
}

#[test]
fn dragging_a_body_moves_it_with_changing_during_and_one_changed_after() {
	let mut ui = harness(one());
	let from = win(ui.app(), 50.0, 60.0);
	let to = Point::new(from.x + 40.0, from.y + 15.0);
	ui.drag(from, to, 8);
	let events = events(&ui);
	assert_eq!(events[0], MarqueeEvent::Activate(Some(MarqueeId(1))));
	assert!(count(&events, |e| matches!(e, MarqueeEvent::Changing(_))) >= 3);
	assert_eq!(count(&events, |e| matches!(e, MarqueeEvent::Changed(_))), 1);
	let k = scale(ui.app());
	let moved = ui.app().marquees[0].rect;
	assert!(near(moved.centre.x, 50.0 + 40.0 / k), "{moved:?}");
	assert!(near(moved.centre.y, 60.0 + 15.0 / k), "{moved:?}");
	assert!(near(moved.size.width, 60.0) && near(moved.angle, 0.0));
}

#[test]
fn a_click_without_movement_changes_nothing_but_the_active_marquee() {
	let mut ui = harness(one());
	let at = win(ui.app(), 50.0, 60.0);
	ui.click(at.x, at.y);
	assert_eq!(
		events(&ui),
		vec![MarqueeEvent::Activate(Some(MarqueeId(1)))]
	);
}

#[test]
fn dragging_a_handle_resizes() {
	let mut lab = one();
	lab.active = Some(MarqueeId(1));
	let mut ui = harness(lab);
	let corner = win(ui.app(), 80.0, 85.0);
	ui.drag(corner, Point::new(corner.x + 30.0, corner.y + 30.0), 6);
	let k = scale(ui.app());
	let size = ui.app().marquees[0].rect.size;
	assert!(near(size.width, 60.0 + 30.0 / k), "{size:?}");
	assert!(near(size.height, 50.0 + 30.0 / k), "{size:?}");
}

#[test]
fn a_turned_rectangles_handle_resizes_along_its_own_side() {
	let mut lab = one();
	lab.marquees[0].rect.angle = 30.0;
	lab.active = Some(MarqueeId(1));
	let mut ui = harness(lab);
	let k = scale(ui.app());
	let rect = ui.app().marquees[0].rect;
	let east = marquee::handle_position(&rect, Handle::E, 12.0 / k);
	let from = win(ui.app(), east.x, east.y);
	let (c, s) = (30.0_f64.to_radians().cos(), 30.0_f64.to_radians().sin());
	ui.drag(from, Point::new(from.x + 20.0 * c, from.y + 20.0 * s), 6);
	let size = ui.app().marquees[0].rect.size;
	assert!(near(size.width, 60.0 + 20.0 / k), "{size:?}");
	assert!(near(size.height, 50.0), "{size:?}");
}

#[test]
fn the_rotate_handle_turns_and_shift_catches_a_quarter() {
	let mut lab = one();
	lab.active = Some(MarqueeId(1));
	lab.rules.rotatable = true;
	let mut ui = harness(lab);
	let k = scale(ui.app());
	let rect = ui.app().marquees[0].rect;
	let knob = marquee::handle_position(&rect, Handle::Rotate, 12.0 / k);
	let from = win(ui.app(), knob.x, knob.y);
	let centre = win(ui.app(), 50.0, 60.0);
	let radius = centre.y - from.y;
	modifiers(&mut ui, Modifiers::SHIFT);
	ui.drag(from, Point::new(centre.x + radius, centre.y + 3.0), 6);
	modifiers(&mut ui, Modifiers::NONE);
	let turned = ui.app().marquees[0].rect;
	assert!(near(turned.angle, 90.0), "{turned:?}");
	assert!(near(turned.centre.x, 50.0) && near(turned.size.width, 60.0));
}

#[test]
fn drawing_on_empty_content_creates_a_rectangle() {
	let mut ui = harness(Lab::new());
	let from = win(ui.app(), 20.0, 20.0);
	ui.drag(from, Point::new(from.x + 60.0, from.y + 45.0), 6);
	let events = events(&ui);
	let k = scale(ui.app());
	let created: Vec<_> = events
		.iter()
		.filter_map(|e| match e {
			MarqueeEvent::Create(rect) => Some(*rect),
			_ => None,
		})
		.collect();
	assert_eq!(created.len(), 1, "{events:?}");
	assert!(near(created[0].size.width, 60.0 / k) && near(created[0].size.height, 45.0 / k));
	assert_eq!(ui.app().marquees.len(), 1, "the app added it");
}

#[test]
fn ctrl_click_changes_the_selection() {
	let mut lab = one();
	lab.marquees
		.push(marquee(2, (140.0, 100.0), (40.0, 30.0), 0.0));
	lab.active = Some(MarqueeId(1));
	let mut ui = harness(lab);
	let at = win(ui.app(), 140.0, 100.0);
	ui.click_with(at.x, at.y, Modifiers::CTRL);
	assert_eq!(
		events(&ui),
		vec![MarqueeEvent::Select(vec![MarqueeId(1), MarqueeId(2)])]
	);
	ui.advance(600);
	let again = win(ui.app(), 140.0, 100.0);
	ui.click_with(again.x, again.y, Modifiers::CTRL);
	assert_eq!(
		events(&ui).last(),
		Some(&MarqueeEvent::Select(vec![MarqueeId(1)]))
	);
}

#[test]
fn a_double_click_opens_the_marquee_or_the_empty_content() {
	let mut ui = harness(one());
	let body = win(ui.app(), 50.0, 60.0);
	ui.double_click(body.x, body.y);
	assert!(events(&ui).contains(&MarqueeEvent::Open(Some(MarqueeId(1)))));
	let empty = win(ui.app(), 170.0, 30.0);
	ui.double_click(empty.x, empty.y);
	assert_eq!(events(&ui).last(), Some(&MarqueeEvent::Open(None)));
}

#[test]
fn a_press_on_the_ticks_box_toggles_it() {
	let mut lab = one();
	lab.marquees[0].checked = Some(false);
	let mut ui = harness(lab);
	let k = scale(ui.app());
	let rect = ui.app().marquees[0].rect;
	let tick = marquee::tick_position(&rect, 12.0 / k);
	let at = win(ui.app(), tick.x, tick.y);
	ui.click(at.x, at.y);
	assert_eq!(events(&ui), vec![MarqueeEvent::Toggle(MarqueeId(1))]);
	assert_eq!(ui.app().marquees[0].checked, Some(true));
}

#[test]
fn the_cursor_follows_what_is_under_the_pointer() {
	let mut lab = one();
	lab.marquees
		.push(marquee(2, (140.0, 100.0), (40.0, 30.0), 0.0));
	lab.marquees[1].locked = true;
	lab.active = Some(MarqueeId(1));
	lab.rules.rotatable = true;
	let mut ui = harness(lab);
	let k = scale(ui.app());
	let rect = ui.app().marquees[0].rect;
	let at = |ui: &Harness<Lab>, p: Point| win(ui.app(), p.x, p.y);
	let slop = 12.0 / k;
	for (handle, shape) in [
		(Handle::SE, CursorShape::ResizeNwse),
		(Handle::NE, CursorShape::ResizeNesw),
		(Handle::N, CursorShape::ResizeNs),
		(Handle::E, CursorShape::ResizeEw),
		(Handle::Rotate, CursorShape::Grab),
	] {
		let p = at(&ui, marquee::handle_position(&rect, handle, slop));
		ui.hover(p.x, p.y);
		assert_eq!(ui.cursor(), shape, "{handle:?}");
	}
	let body = win(ui.app(), 50.0, 60.0);
	ui.hover(body.x, body.y);
	assert_eq!(ui.cursor(), CursorShape::Move);
	let locked = win(ui.app(), 140.0, 100.0);
	ui.hover(locked.x, locked.y);
	assert_eq!(
		ui.cursor(),
		CursorShape::Default,
		"a locked body cannot move"
	);
	let empty = win(ui.app(), 170.0, 20.0);
	ui.hover(empty.x, empty.y);
	assert_eq!(ui.cursor(), CursorShape::Crosshair);
}

#[test]
fn a_turned_rectangles_handles_point_where_they_are_on_screen() {
	let mut lab = one();
	lab.marquees[0].rect.angle = 90.0;
	lab.active = Some(MarqueeId(1));
	let mut ui = harness(lab);
	let k = scale(ui.app());
	let rect = ui.app().marquees[0].rect;
	// Turned a quarter, the unturned top handle is on the right, so its arrow is horizontal.
	let top = marquee::handle_position(&rect, Handle::N, 12.0 / k);
	let at = win(ui.app(), top.x, top.y);
	ui.hover(at.x, at.y);
	assert_eq!(ui.cursor(), CursorShape::ResizeEw);
}

#[test]
fn the_cursor_while_dragging_stays_the_drags() {
	let mut ui = harness(one());
	let body = win(ui.app(), 50.0, 60.0);
	ui.press_pointer(body.x, body.y);
	ui.hover(body.x + 50.0, body.y + 40.0);
	assert_eq!(ui.cursor(), CursorShape::Move);
	ui.release_pointer(body.x + 50.0, body.y + 40.0);
	let empty = win(ui.app(), 170.0, 20.0);
	ui.press_pointer(empty.x, empty.y);
	ui.hover(empty.x + 20.0, empty.y + 20.0);
	assert_eq!(ui.cursor(), CursorShape::Crosshair);
}

#[test]
fn a_middle_drag_pans_and_shows_the_grabbing_hand() {
	let mut lab = Lab::new();
	lab.view = View {
		zoom: Zoom::Scale(2.0),
		centre: None,
	};
	let mut ui = harness(lab);
	let from = Point::new(200.0, 140.0);
	ui.hover(from.x, from.y);
	ui.event(Event::PointerPressed {
		pos: from,
		button: PointerButton::Middle,
	});
	ui.hover(from.x - 40.0, from.y + 20.0);
	assert_eq!(ui.cursor(), CursorShape::Grabbing);
	ui.event(Event::PointerReleased {
		pos: Point::new(from.x - 40.0, from.y + 20.0),
		button: PointerButton::Middle,
	});
	let view = ui.app().view;
	let centre = view.centre.expect("a pan sets the centre");
	// Scale 2.0 at two pixels a unit is four logical pixels a unit.
	assert!(near(centre.x, 100.0 + 40.0 / 4.0), "{view:?}");
	assert!(near(centre.y, 75.0 - 20.0 / 4.0), "{view:?}");
	assert!(events(&ui).is_empty(), "a pan is not a marquee event");
}

#[test]
fn ctrl_wheel_zooms_about_the_pointer() {
	let mut lab = Lab::new();
	lab.view = View {
		zoom: Zoom::Scale(2.0),
		centre: Some(Point::new(100.0, 75.0)),
	};
	let mut ui = harness(lab);
	let before = ui.app().view.resolve(&geometry());
	let at = win(ui.app(), 120.0, 60.0);
	modifiers(&mut ui, Modifiers::CTRL);
	ui.hover(at.x, at.y);
	ui.wheel(at.x, at.y, 0.0, -40.0);
	let view = ui.app().view;
	assert!(matches!(view.zoom, Zoom::Scale(_)), "{view:?}");
	let after = view.resolve(&geometry());
	assert!(near(after.scale() / before.scale(), 1.25), "{view:?}");
	let anchor = Point::new(120.0, 60.0);
	let (b, a) = (before.to_screen(anchor), after.to_screen(anchor));
	assert!(near(a.x, b.x) && near(a.y, b.y), "{a:?} {b:?}");
}

#[test]
fn the_wheel_pans_and_shift_wheel_pans_sideways() {
	let mut lab = Lab::new();
	lab.view = View {
		zoom: Zoom::Scale(2.0),
		centre: None,
	};
	let mut ui = harness(lab);
	ui.wheel(200.0, 140.0, 0.0, 40.0);
	let centre = ui.app().view.centre.expect("a centre");
	assert!(
		near(centre.y, 75.0 + 10.0) && near(centre.x, 100.0),
		"{centre:?}"
	);
	modifiers(&mut ui, Modifiers::SHIFT);
	ui.wheel(200.0, 140.0, 0.0, 40.0);
	let centre = ui.app().view.centre.expect("a centre");
	assert!(near(centre.x, 110.0), "{centre:?}");
}

#[test]
fn the_wheel_at_fit_sends_no_view() {
	let mut ui = harness(Lab::new());
	ui.wheel(200.0, 140.0, 0.0, 40.0);
	assert!(ui.app().log.is_empty());
}

#[test]
fn a_secondary_click_reports_the_marquee_and_the_points() {
	let mut ui = harness(one());
	let body = win(ui.app(), 50.0, 60.0);
	ui.press_button(body.x, body.y, PointerButton::Secondary);
	let empty = win(ui.app(), 170.0, 30.0);
	ui.press_button(empty.x, empty.y, PointerButton::Secondary);
	let contexts: Vec<_> = ui
		.app()
		.log
		.iter()
		.filter_map(|m| match m {
			Msg::Context(id, window, content) => Some((*id, *window, *content)),
			_ => None,
		})
		.collect();
	assert_eq!(contexts.len(), 2, "{contexts:?}");
	assert_eq!(contexts[0].0, Some(MarqueeId(1)));
	assert!(near(contexts[0].2.x, 50.0) && near(contexts[0].2.y, 60.0));
	assert_eq!(contexts[1].0, None);
	assert!(near(contexts[1].1.x, empty.x));
}

#[test]
fn the_pointer_is_reported_in_content_units_once_per_change() {
	let mut ui = harness(Lab::new());
	let at = win(ui.app(), 100.0, 75.0);
	ui.hover(at.x, at.y);
	ui.hover(at.x, at.y);
	ui.leave();
	let points: Vec<_> = ui
		.app()
		.log
		.iter()
		.filter_map(|m| match m {
			Msg::Pointer(p) => Some(*p),
			_ => None,
		})
		.collect();
	assert_eq!(points.len(), 2, "{points:?}");
	let first = points[0].expect("over the content");
	assert!(near(first.x, 100.0) && near(first.y, 75.0), "{first:?}");
	assert_eq!(points[1], None);
}

#[test]
fn dragging_the_scroll_indicator_pans() {
	let mut lab = Lab::new();
	lab.view = View {
		zoom: Zoom::Scale(2.0),
		centre: None,
	};
	let mut ui = harness(lab);
	// The horizontal indicator runs along the bottom edge: press near its far end.
	let (x, y) = (ORIGIN.0 + VIEWER.0 - 20.0, ORIGIN.1 + VIEWER.1 - 6.0);
	ui.press_pointer(x, y);
	ui.release_pointer(x, y);
	let centre = ui.app().view.centre.expect("a centre");
	// At four logical pixels a unit the viewport shows 90 units, so the middle stops at 155.
	assert!(centre.x > 140.0, "{centre:?}");
	assert!(events(&ui).is_empty());
}

// --- Keyboard, Space and accessibility ---------------------------------------------------------

#[test]
fn escape_during_a_drag_cancels_and_puts_everything_back() {
	let mut ui = harness(one());
	let from = win(ui.app(), 50.0, 60.0);
	ui.press_pointer(from.x, from.y);
	ui.hover(from.x + 30.0, from.y);
	ui.hover(from.x + 40.0, from.y);
	ui.press(Key::Escape);
	ui.hover(from.x + 60.0, from.y);
	ui.release_pointer(from.x + 60.0, from.y);
	let events = events(&ui);
	assert_eq!(count(&events, |e| *e == MarqueeEvent::Cancelled), 1);
	assert_eq!(count(&events, |e| matches!(e, MarqueeEvent::Changed(_))), 0);
	assert_eq!(ui.app().marquees[0].rect.centre, Point::new(50.0, 60.0));
}

/// A viewer inside an app with its own Escape shortcut.
struct Guarded(Lab);

impl App for Guarded {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		self.0.apply(&message);
		self.0.log.push(message);
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		let table = Shortcuts::new().bind(Shortcut::named(NamedKey::Escape), Msg::Escape);
		let content = column([Element::from(self.0.viewer())
			.width(Dim::Px(VIEWER.0 as f32))
			.height(Dim::Px(VIEWER.1 as f32))])
		.padding(Padding::all(Space::S4));
		ShortcutHost::new(Rc::new(table), None).wrap(content)
	}

	fn title(&self) -> UiText {
		text("Image viewer")
	}
}

#[test]
fn escape_is_the_apps_unless_a_drag_is_running() {
	let mut ui = Harness::builder()
		.size(WINDOW.0, WINDOW.1)
		.build(Guarded(one()));
	ui.describe();
	ui.tab();
	ui.press(Key::Escape);
	assert_eq!(
		ui.app().0.log,
		vec![Msg::Escape],
		"the app's Escape still works"
	);
	let from = win(&ui.app().0, 50.0, 60.0);
	ui.press_pointer(from.x, from.y);
	ui.hover(from.x + 30.0, from.y);
	ui.press(Key::Escape);
	let escapes = ui.app().0.log.iter().filter(|m| **m == Msg::Escape).count();
	assert_eq!(escapes, 1, "a drag's Escape is the viewer's alone");
	assert!(
		ui.app()
			.0
			.log
			.contains(&Msg::Marquee(MarqueeEvent::Cancelled))
	);
}

/// A viewer with two marquees (one ticked), the first active, and the keyboard focus.
fn keyed() -> Harness<Lab> {
	let mut lab = Lab::new();
	let mut first = marquee(1, (50.0, 60.0), (60.0, 50.0), 0.0);
	first.checked = Some(false);
	lab.marquees = vec![first, marquee(2, (140.0, 100.0), (40.0, 30.0), 0.0)];
	lab.active = Some(MarqueeId(1));
	let mut ui = harness(lab);
	ui.tab();
	ui
}

fn changed(ui: &Harness<Lab>) -> Vec<(MarqueeId, MarqueeRect)> {
	events(ui)
		.into_iter()
		.rev()
		.find_map(|e| match e {
			MarqueeEvent::Changed(changes) => Some(changes),
			_ => None,
		})
		.expect("a Changed event")
}

#[test]
fn arrows_move_the_selection_by_the_small_large_and_fine_steps() {
	let mut ui = keyed();
	ui.press(Key::ArrowRight);
	assert!(near(changed(&ui)[0].1.centre.x, 51.0));
	ui.press_with(Key::ArrowDown, Modifiers::SHIFT);
	assert!(near(ui.app().marquees[0].rect.centre.y, 70.0));
	ui.press_with(Key::ArrowLeft, Modifiers::CTRL);
	assert!(near(ui.app().marquees[0].rect.centre.x, 50.9));
}

#[test]
fn alt_arrows_resize_from_the_bottom_right_corner() {
	let mut ui = keyed();
	ui.press_with(
		Key::ArrowRight,
		Modifiers {
			alt: true,
			..Modifiers::NONE
		},
	);
	let rect = ui.app().marquees[0].rect;
	assert!(
		near(rect.size.width, 61.0) && near(rect.size.height, 50.0),
		"{rect:?}"
	);
	assert!(
		near(rect.centre.x, 50.5),
		"the top left corner stays: {rect:?}"
	);
}

#[test]
fn a_locked_marquee_does_not_nudge() {
	let ui = keyed();
	let mut lab = ui.app().clone();
	lab.marquees[0].locked = true;
	let mut ui = harness(lab);
	ui.tab();
	ui.press(Key::ArrowRight);
	assert!(events(&ui).is_empty());
}

#[test]
fn arrows_pan_by_a_tenth_of_the_viewport_with_no_active_marquee() {
	let mut lab = Lab::new();
	lab.view = View {
		zoom: Zoom::Scale(2.0),
		centre: None,
	};
	let mut ui = harness(lab);
	ui.tab();
	ui.press(Key::ArrowDown);
	let centre = ui.app().view.centre.expect("a centre");
	assert!(near(centre.y, 75.0 + 0.1 * VIEWER.1 / 4.0), "{centre:?}");
	ui.press_with(Key::ArrowRight, Modifiers::SHIFT);
	let centre = ui.app().view.centre.expect("a centre");
	assert!(near(centre.x, 100.0 + 0.9 * VIEWER.0 / 4.0), "{centre:?}");
}

#[test]
fn tab_walks_the_marquees_then_leaves_the_viewer() {
	let mut lab = Lab::new();
	lab.marquees = vec![
		marquee(1, (30.0, 30.0), (20.0, 20.0), 0.0),
		marquee(2, (90.0, 30.0), (20.0, 20.0), 0.0),
		marquee(3, (150.0, 30.0), (20.0, 20.0), 0.0),
	];
	let mut ui = harness(lab);
	ui.tab();
	ui.tab();
	assert_eq!(
		ui.app().active,
		Some(MarqueeId(1)),
		"Tab with none active takes the first"
	);
	ui.tab();
	ui.tab();
	assert_eq!(ui.app().active, Some(MarqueeId(3)));
	let before = events(&ui).len();
	ui.tab();
	assert_eq!(
		events(&ui).len(),
		before,
		"past the last, Tab is left for core"
	);
	ui.shift_tab();
	assert_eq!(ui.app().active, Some(MarqueeId(2)));
}

#[test]
fn shift_tab_with_none_active_takes_the_last() {
	let mut lab = Lab::new();
	lab.marquees = vec![
		marquee(1, (30.0, 30.0), (20.0, 20.0), 0.0),
		marquee(2, (90.0, 30.0), (20.0, 20.0), 0.0),
	];
	let mut ui = harness(lab);
	ui.tab();
	ui.shift_tab();
	assert_eq!(ui.app().active, Some(MarqueeId(2)));
}

#[test]
fn delete_and_backspace_remove_the_selection() {
	let mut ui = keyed();
	ui.press(Key::Delete);
	assert_eq!(events(&ui), vec![MarqueeEvent::Remove(vec![MarqueeId(1)])]);
	assert_eq!(ui.app().marquees.len(), 1);
	assert_eq!(ui.app().active, None, "the app dropped the active one");
	let mut ui = keyed();
	ui.press(Key::Backspace);
	assert_eq!(events(&ui), vec![MarqueeEvent::Remove(vec![MarqueeId(1)])]);
}

#[test]
fn enter_opens_the_active_marquee_and_home_end_move_among_them() {
	let mut ui = keyed();
	ui.press(Key::Enter);
	assert_eq!(events(&ui), vec![MarqueeEvent::Open(Some(MarqueeId(1)))]);
	ui.press(Key::End);
	assert_eq!(ui.app().active, Some(MarqueeId(2)));
	ui.press(Key::Home);
	assert_eq!(ui.app().active, Some(MarqueeId(1)));
}

#[test]
fn space_toggles_the_tick_of_the_active_marquee() {
	let mut ui = keyed();
	ui.press(Key::Space);
	assert_eq!(events(&ui), vec![MarqueeEvent::Toggle(MarqueeId(1))]);
	assert_eq!(ui.app().marquees[0].checked, Some(true));
}

fn space(ui: &mut Harness<Lab>, down: bool) {
	let mut event = KeyEvent::press(Key::Space);
	event.pressed = down;
	ui.event(Event::Key(event));
}

#[test]
fn space_held_with_a_drag_pans_and_does_not_toggle() {
	let mut lab = keyed().app().clone();
	lab.view = View {
		zoom: Zoom::Scale(2.0),
		centre: None,
	};
	let mut ui = harness(lab);
	ui.tab();
	space(&mut ui, true);
	let from = Point::new(200.0, 140.0);
	ui.hover(from.x, from.y);
	assert_eq!(
		ui.cursor(),
		CursorShape::Grab,
		"Space held shows the open hand"
	);
	ui.press_pointer(from.x, from.y);
	ui.hover(from.x - 40.0, from.y);
	assert_eq!(ui.cursor(), CursorShape::Grabbing);
	ui.release_pointer(from.x - 40.0, from.y);
	space(&mut ui, false);
	let centre = ui.app().view.centre.expect("a centre");
	assert!(near(centre.x, 110.0), "{centre:?}");
	assert!(
		events(&ui).is_empty(),
		"no marquee event: {:?}",
		events(&ui)
	);
}

#[test]
fn the_accessibility_tree_names_the_group_picture_and_options() {
	let mut lab = marked();
	lab.marquees[0].description = Some(text("Left of the chart"));
	let mut ui = harness(lab);
	ui.assert_a11y("widgets/image_view");
	let tree = ui.a11y_text();
	assert!(tree.contains("Group name=\"Preview\""), "{tree}");
	assert!(tree.contains("Image name=\"Test chart\""), "{tree}");
	assert!(tree.contains("ListBox name=\"Selections\""), "{tree}");
	assert!(
		tree.contains("ListBoxOption name=\"Selection 2\""),
		"{tree}"
	);
}

#[test]
fn the_options_carry_their_place_selection_tick_and_the_active_descendant() {
	let mut lab = marked();
	lab.marquees[0].description = Some(text("Left of the chart"));
	let mut ui = harness(lab);
	let update = ui.accessibility();
	let options: Vec<_> = update
		.nodes
		.iter()
		.filter(|(_, node)| node.role() == accesskit::Role::ListBoxOption)
		.collect();
	assert_eq!(options.len(), 3);
	for (index, (_, node)) in options.iter().enumerate() {
		assert_eq!(node.position_in_set(), Some(index + 1));
		assert_eq!(node.size_of_set(), Some(3));
	}
	assert_eq!(options[0].1.description(), Some("Left of the chart"));
	assert_eq!(options[0].1.is_selected(), Some(true), "the selected one");
	assert_eq!(
		options[1].1.is_selected(),
		Some(true),
		"the active one is always selected"
	);
	assert_eq!(options[2].1.is_selected(), Some(false));
	assert_eq!(options[0].1.toggled(), Some(accesskit::Toggled::True));
	assert_eq!(options[1].1.toggled(), None, "no tick, no toggled state");
	let group = update
		.nodes
		.iter()
		.find(|(_, node)| node.role() == accesskit::Role::Group && node.label() == Some("Preview"))
		.expect("the group");
	assert_eq!(group.1.active_descendant(), Some(options[1].0));
}

// --- The drive interface -------------------------------------------------------------------

/// The app's actions for a driver: a query that reads the marquees' rectangles.
fn lab_actions() -> lintel_drive::DriveActions<Lab> {
	use lintel_drive::schema::Schema;
	let mut actions = lintel_drive::DriveActions::new();
	actions.query(
		"viewer.marquees",
		"Each marquee's id, centre, size and angle in content units.",
		Schema::empty_object(),
		|app: &Lab, _: serde_json::Value| {
			Ok(serde_json::Value::Array(
				app.marquees
					.iter()
					.map(|m| {
						serde_json::json!({
							"id": m.id.0,
							"x": m.rect.centre.x,
							"y": m.rect.centre.y,
							"w": m.rect.size.width,
							"h": m.rect.size.height,
							"angle": m.rect.angle,
						})
					})
					.collect(),
			))
		},
	);
	actions
}

#[test]
fn a_driver_drags_a_handle_with_act_drag_and_reads_the_new_rectangle() {
	let mut lab = one();
	lab.active = Some(MarqueeId(1));
	let mut ui = harness(lab).with_actions(lab_actions());
	let corner = win(ui.app(), 80.0, 85.0);
	let k = scale(ui.app());
	let reply = ui
		.drive(serde_json::json!({"method": "act", "params": {
			"action": "drag",
			"target": {"x": corner.x, "y": corner.y},
			"to": {"x": corner.x + 30.0, "y": corner.y + 30.0},
			"steps": 6,
		}}))
		.expect("the drag runs");
	assert_eq!(reply["settled"], true);
	let rects = ui
		.drive(serde_json::json!({"method": "call", "params": {"name": "viewer.marquees"}}))
		.expect("the query runs");
	let width = rects[0]["w"].as_f64().expect("a width");
	let height = rects[0]["h"].as_f64().expect("a height");
	assert!(near(width, 60.0 + 30.0 / k), "{rects}");
	assert!(near(height, 50.0 + 30.0 / k), "{rects}");
}

// --- The chip: a dark style, a placement outside small marquees, a muted unticked outline -----

/// A small marquee with an unticked chip and a large one with a ticked chip.
fn chips() -> Lab {
	let mut small = marquee(2, (60.0, 90.0), (40.0, 30.0), 0.0);
	small.checked = Some(false);
	let mut large = marquee(1, (130.0, 70.0), (110.0, 90.0), 0.0);
	large.checked = Some(true);
	let mut lab = Lab::new();
	lab.marquees = vec![large, small];
	lab.chips = Some((ChipStyle::Dark, ChipPlacement::OutsideWhenSmall, true));
	lab
}

#[test]
fn a_dark_chip_sits_outside_a_small_marquee_and_inside_a_large_one() {
	golden(chips(), "chips-dark-outside");
	let mut lab = chips();
	lab.chips = Some((ChipStyle::Themed, ChipPlacement::Inside, false));
	golden(lab, "chips-themed-inside");
}

#[test]
fn the_dark_chip_is_dark_with_light_text_in_the_light_theme_too() {
	let mut ui = Harness::builder()
		.size(WINDOW.0, WINDOW.1)
		.theme(ThemeId::AfterglowLight)
		.build(chips());
	ui.describe();
	ui.assert_png("widgets/image_view-chips-dark-light-theme", 1.0);
}

#[test]
fn the_tick_of_an_outside_chip_is_clicked_where_it_is_drawn() {
	let mut ui = harness(chips());
	let k = scale(ui.app());
	let rect = ui.app().marquees[1].rect;
	// Outside: the tick's centre is 13 logical pixels above the top edge.
	let inside = marquee::tick_position(&rect, 12.0 / k);
	let top = win(ui.app(), inside.x, rect.centre.y - rect.size.height / 2.0);
	ui.click(top.x, top.y - 13.0);
	assert_eq!(events(&ui), vec![MarqueeEvent::Toggle(MarqueeId(2))]);
	// A large marquee keeps its tick inside.
	let big = ui.app().marquees[0].rect;
	let tick = marquee::tick_position(&big, 12.0 / k);
	let at = win(ui.app(), tick.x, tick.y);
	ui.click(at.x, at.y);
	assert!(events(&ui).contains(&MarqueeEvent::Toggle(MarqueeId(1))));
}

// --- The chip's tooltip (G-PLT-31a, the leftover of UIK-406) -------------------------------------

fn tip_lab() -> Lab {
	let mut lab = Lab::new();
	let mut left = marquee(1, (50.0, 60.0), (60.0, 50.0), 0.0);
	left.checked = Some(true);
	let plain = marquee(2, (140.0, 90.0), (60.0, 50.0), 0.0);
	lab.marquees = vec![left, plain];
	lab.chip_tip = true;
	lab
}

/// Where a marquee's chip is: just inside its top start corner.
fn chip_spot(ui: &mut Harness<Lab>, name: &str) -> Point {
	let outline = ui.rect_named(name);
	Point::new(outline.x0 + 20.0, outline.y0 + 18.0)
}

/// Whether the tip "Included in the scan" is drawn: the display list names glyph runs by length,
/// and its 20 letters are the only run of that length in the viewer.
fn tip_drawn(ui: &mut Harness<Lab>) -> bool {
	ui.display_list().describe().contains("glyphs 20 ")
}

#[test]
fn a_chip_shows_its_tooltip_after_the_delay_and_not_before() {
	let mut ui = harness(tip_lab());
	let spot = chip_spot(&mut ui, "Selection 1");
	assert!(!tip_drawn(&mut ui));
	ui.hover(spot.x, spot.y);
	// The shell paints on the repaint the move asked for, and the delay counts from that frame.
	ui.display_list();
	ui.advance(449);
	assert!(!tip_drawn(&mut ui), "not yet");
	ui.advance(1);
	assert!(tip_drawn(&mut ui), "{}", ui.display_list().describe());
	ui.assert_png("widgets/image_view-chip-tooltip", 1.0);

	// Leaving the chip takes it away.
	ui.hover(5.0, 5.0);
	assert!(!tip_drawn(&mut ui));
}

#[test]
fn a_marquee_with_no_tooltip_text_shows_none_and_a_press_closes_one() {
	let mut ui = harness(tip_lab());
	let spot = chip_spot(&mut ui, "Selection 2");
	ui.hover(spot.x, spot.y);
	ui.display_list();
	ui.advance(1000);
	assert!(
		!tip_drawn(&mut ui),
		"the second marquee has no tick, so no tip"
	);
	let spot = chip_spot(&mut ui, "Selection 1");
	ui.hover(spot.x, spot.y);
	ui.display_list();
	ui.advance(500);
	assert!(tip_drawn(&mut ui));
	ui.press_pointer(spot.x, spot.y);
	assert!(!tip_drawn(&mut ui));
	ui.release_pointer(spot.x, spot.y);
}

#[test]
fn the_chip_tooltip_is_also_the_marquees_description_for_a_screen_reader() {
	let mut ui = harness(tip_lab());
	let update = ui.accessibility();
	let described = |name: &str| {
		update
			.nodes
			.iter()
			.find(|(_, node)| node.label() == Some(name))
			.and_then(|(_, node)| node.description().map(str::to_string))
	};
	assert_eq!(
		described("Selection 1").as_deref(),
		Some("Included in the scan")
	);
	assert_eq!(described("Selection 2"), None, "no tick, no tip");
}
