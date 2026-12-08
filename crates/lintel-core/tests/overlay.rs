// Tests of the overlay layer: placement, paint and hit order, dismissal, modality and focus.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Tests of the overlay layer: an overlay leaves its parent's layout and is placed by its anchor,
//! is painted last and hit first, closes on an outside press or Escape, shuts the content out when
//! modal, and takes the focus on opening and gives it back on closing.

mod common;

use accesskit::Role;
use common::{Msg, Probe, centre, click, press, runtime};
use lintel_core::a11y;
use lintel_core::element::Element;
use lintel_core::event::{Event, Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Rect, Size, Vec2};
use lintel_core::layout::{Align, Dim, column, row, scroll};
use lintel_core::overlay::{Anchor, Overlay, Place, Side};
use lintel_core::reference::Button;
use lintel_core::runtime::Runtime;
use lintel_core::state::ScrollState;
use lintel_core::widget::{EventCx, FocusRequest, Widget};
use lintel_i18n::{Direction, msg, t};
use lintel_scene::Item;

/// Whether the last of the "open" and "close" presses is "open".
fn open(log: &[Msg]) -> bool {
	log.iter()
		.rev()
		.find_map(|message| match message {
			Msg::Pressed("open") => Some(true),
			Msg::Pressed("close") => Some(false),
			_ => None,
		})
		.unwrap_or(false)
}

fn opener() -> Element<Msg> {
	Button::new(t(msg::COMMON_OK))
		.on_press(Msg::Pressed("open"))
		.into()
}

fn popup_button() -> Element<Msg> {
	Button::new(t(msg::COMMON_CANCEL))
		.on_press(Msg::Pressed("picked"))
		.into()
}

/// A window with a button and, while open, a popup of one button over the content.
fn with_popup(
	anchor: Anchor,
	configure: impl Fn(Overlay<Msg>) -> Overlay<Msg> + 'static,
) -> Runtime<Probe<impl Fn(&[Msg]) -> Element<Msg>>> {
	runtime(move |log| {
		let mut content = vec![opener()];
		if open(log) {
			content.push(column([popup_button()]).overlay(configure(
				Overlay::new(anchor).dismiss(|| Msg::Pressed("close")),
			)));
		}
		column(content)
	})
}

fn click_first<A: lintel_core::app::App>(app: &mut Runtime<A>) {
	let id = app.focus_order()[0];
	let at = centre(app.rect_of(id).expect("a box"));
	click(app, at);
}

fn named(runtime: &mut Runtime<impl lintel_core::app::App<Msg = Msg>>, role_index: usize) -> Rect {
	let id = runtime.focus_order()[role_index];
	runtime.rect_of(id).expect("a box")
}

#[test]
fn an_overlay_leaves_its_parents_layout_and_is_placed_by_its_anchor() {
	let anchor = Anchor::Rect {
		rect: Rect::new(100.0, 100.0, 180.0, 120.0),
		side: Side::Below,
		align: Place::Start,
	};
	let mut app = with_popup(anchor, |overlay| overlay);
	let before = named(&mut app, 0);
	click(&mut app, centre(before));
	let order = app.focus_order();
	assert_eq!(order.len(), 2, "the popup's button is in the Tab order");
	assert_eq!(named(&mut app, 0), before, "the opener did not move");
	let popup = named(&mut app, 1);
	assert_eq!((popup.x0, popup.y0), (100.0, 120.0));
	assert_eq!(app.overlays().len(), 1);
}

#[test]
fn the_overlay_is_painted_after_everything_and_hit_before_everything() {
	// The popup sits right over the opener, which is first in the tree.
	let anchor = Anchor::Rect {
		rect: Rect::new(0.0, 0.0, 10.0, 0.0),
		side: Side::Below,
		align: Place::Start,
	};
	let mut app = with_popup(anchor, |overlay| overlay);
	let opener_box = named(&mut app, 0);
	click(&mut app, centre(opener_box));
	let popup = named(&mut app, 1);
	assert!(popup.intersect(opener_box).area() > 0.0, "they overlap");
	// Painted last: the last glyph run is the popup's own label.
	let list = app.frame().clone();
	let last_run = list
		.items()
		.iter()
		.rev()
		.find_map(|item| match item {
			Item::Glyphs(run) => Some(run.origin),
			_ => None,
		})
		.expect("text was painted");
	assert!(last_run.y >= popup.y0 && last_run.y <= popup.y1 + 16.0);
	// Hit first: a press where they overlap goes to the popup's button.
	let at = centre(popup.intersect(opener_box));
	app.handle_event(Event::PointerPressed {
		pos: at,
		button: PointerButton::Primary,
	});
	app.handle_event(Event::PointerReleased {
		pos: at,
		button: PointerButton::Primary,
	});
	assert!(app.app().log.contains(&Msg::Pressed("picked")));
}

#[test]
fn a_parent_anchor_opens_beside_the_element_it_belongs_to_and_flips_at_the_edge() {
	let mut app = runtime(|log| {
		let mut trigger = opener();
		if open(log) {
			trigger = trigger.child(column([popup_button()]).overlay(Overlay::new(
				Anchor::Parent {
					side: Side::Below,
					align: Place::Start,
				},
			)));
		}
		column([
			trigger.align_self(Align::Start),
			// Push a second opener to the bottom of the window.
			column([]).grow(1.0),
		])
	});
	let trigger = named(&mut app, 0);
	click(&mut app, centre(trigger));
	let popup = named(&mut app, 1);
	assert_eq!(popup.y0, trigger.y1, "it opens below its parent");
	assert_eq!(popup.x0, trigger.x0);
	// Scrolling aside, moving the parent to the bottom flips the popup above it.
	let mut low = runtime(|log| {
		let mut trigger = opener();
		if open(log) {
			trigger = trigger.child(column([popup_button()]).overlay(Overlay::new(
				Anchor::Parent {
					side: Side::Below,
					align: Place::Start,
				},
			)));
		}
		column([column([]).grow(1.0), row([trigger]).align(Align::End)])
	});
	let trigger = named(&mut low, 0);
	click(&mut low, centre(trigger));
	let popup = named(&mut low, 1);
	assert_eq!(popup.y1, trigger.y0, "no room below: it opens above");
}

#[test]
fn a_press_outside_closes_it_and_a_press_inside_does_not() {
	let anchor = Anchor::Rect {
		rect: Rect::new(200.0, 100.0, 260.0, 120.0),
		side: Side::Below,
		align: Place::Start,
	};
	let mut app = with_popup(anchor, |overlay| overlay);
	let trigger = named(&mut app, 0);
	click(&mut app, centre(trigger));
	assert!(open(&app.app().log));
	let popup = named(&mut app, 1);
	click(&mut app, centre(popup));
	assert!(app.app().log.contains(&Msg::Pressed("picked")));
	assert!(open(&app.app().log), "a press inside leaves it open");
	// Outside, on empty window.
	click(&mut app, Point::new(350.0, 250.0));
	assert!(!open(&app.app().log), "a press outside closes it");
	assert!(app.overlays().is_empty());
}

#[test]
fn the_element_an_overlay_belongs_to_can_keep_its_own_presses() {
	let build = |toggles: bool| {
		runtime(move |log| {
			let mut trigger = opener();
			if open(log) {
				trigger = trigger.child(
					column([popup_button()]).overlay(
						Overlay::new(Anchor::Parent {
							side: Side::Below,
							align: Place::Start,
						})
						.opener_toggles(toggles)
						.dismiss(|| Msg::Pressed("close")),
					),
				);
			}
			column([trigger.align_self(Align::Start)])
		})
	};
	for (toggles, expected) in [
		(false, vec!["open", "close", "open"]),
		(true, vec!["open", "open"]),
	] {
		let mut app = build(toggles);
		let trigger = named(&mut app, 0);
		click(&mut app, centre(trigger));
		click(&mut app, centre(trigger));
		let presses: Vec<&str> = app
			.app()
			.log
			.iter()
			.filter_map(|message| match message {
				Msg::Pressed(name) => Some(*name),
				_ => None,
			})
			.collect();
		// Without the exemption the second press is both an outside press (close) and a click on
		// the opener (open); with it, only the click.
		assert_eq!(presses, expected, "opener_toggles = {toggles}");
	}
}

#[test]
fn escape_closes_it_unless_something_inside_took_the_key() {
	let anchor = Anchor::Window {
		horizontal: Place::Center,
		vertical: Place::Center,
	};
	let mut app = with_popup(anchor, |overlay| overlay);
	click_first(&mut app);
	assert!(open(&app.app().log));
	press(&mut app, Key::Escape);
	assert!(!open(&app.app().log));

	struct Hog;
	impl Widget<Msg> for Hog {
		fn focusable(&self) -> bool {
			true
		}
		fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
			if let WidgetEvent::Key(key) = event
				&& key.key == Key::Escape
			{
				cx.consume();
			}
		}
	}
	let mut app = runtime(|log| {
		let mut content = vec![opener()];
		if open(log) {
			content.push(
				column([Element::new(Hog).width(Dim::Px(40.0)).height(Dim::Px(20.0))]).overlay(
					Overlay::new(Anchor::Window {
						horizontal: Place::Center,
						vertical: Place::Center,
					})
					.take_focus(true)
					.dismiss(|| Msg::Pressed("close")),
				),
			);
		}
		column(content)
	});
	click_first(&mut app);
	assert!(open(&app.app().log));
	press(&mut app, Key::Escape);
	assert!(open(&app.app().log), "the focused widget took Escape");
}

#[test]
fn a_modal_overlay_shuts_the_content_out() {
	let anchor = Anchor::Window {
		horizontal: Place::Center,
		vertical: Place::Center,
	};
	let mut app = with_popup(anchor, |overlay| overlay.modal(true));
	let trigger = named(&mut app, 0);
	click(&mut app, centre(trigger));
	assert!(open(&app.app().log));
	// Tab stays inside.
	assert_eq!(app.focus_order().len(), 1);
	press(&mut app, Key::Tab);
	press(&mut app, Key::Tab);
	let popup_id = app.focus_order()[0];
	assert_eq!(app.focused(), Some(popup_id));
	// A press on the content closes it and goes no further.
	let presses = app
		.app()
		.log
		.iter()
		.filter(|message| **message == Msg::Pressed("open"))
		.count();
	click(&mut app, centre(trigger));
	assert!(!open(&app.app().log));
	let after = app
		.app()
		.log
		.iter()
		.filter(|message| **message == Msg::Pressed("open"))
		.count();
	assert_eq!(after, presses, "the opener did not see the press");
}

#[test]
fn an_overlay_in_a_right_to_left_window_mirrors_its_alignment() {
	let anchor = Anchor::Window {
		horizontal: Place::End,
		vertical: Place::End,
	};
	let mut app = with_popup(anchor, |overlay| overlay);
	app.set_direction(Direction::RightToLeft);
	click_first(&mut app);
	let popup = named(&mut app, 1);
	assert_eq!(popup.x0, 0.0, "the end is the left");
	assert_eq!(popup.y1, 300.0);
}

#[test]
fn an_overlay_is_a_child_of_its_parent_in_the_accessibility_tree() {
	let anchor = Anchor::Window {
		horizontal: Place::Center,
		vertical: Place::Center,
	};
	let mut app = with_popup(anchor, |overlay| overlay);
	click_first(&mut app);
	let tree = a11y::dump(&app.accessibility());
	assert!(tree.contains("Button name=\"Cancel\""), "{tree}");
	let update = app.accessibility();
	let popup = update
		.nodes
		.iter()
		.find(|(_, node)| node.label() == Some("Cancel"))
		.expect("the popup's button has a node");
	assert_eq!(popup.1.role(), Role::Button);
	let bounds = popup.1.bounds().expect("bounds");
	assert!(
		bounds.x0 > 50.0,
		"its box is where the overlay put it: {bounds:?}"
	);
}

// --- Focus ------------------------------------------------------------------------------

#[test]
fn an_overlay_that_takes_the_focus_moves_it_in_and_gives_it_back() {
	let anchor = Anchor::Window {
		horizontal: Place::Center,
		vertical: Place::Center,
	};
	let mut app = with_popup(anchor, |overlay| overlay.take_focus(true));
	let trigger_id = app.focus_order()[0];
	// Focus the opener from the keyboard and open with Enter.
	press(&mut app, Key::Tab);
	assert_eq!(app.focused(), Some(trigger_id));
	press(&mut app, Key::Enter);
	assert!(open(&app.app().log));
	let popup_id = app.focus_order()[1];
	assert_eq!(
		app.focused(),
		Some(popup_id),
		"the focus went into the popup"
	);
	assert!(app.focus_visible());
	// Close it with Escape: the focus returns to the opener, ring and all.
	press(&mut app, Key::Escape);
	assert!(!open(&app.app().log));
	assert_eq!(app.focused(), Some(trigger_id));
	assert!(app.focus_visible());
}

#[test]
fn a_popup_opened_with_nothing_focused_leaves_nothing_focused_when_it_closes() {
	let anchor = Anchor::Window {
		horizontal: Place::Center,
		vertical: Place::Center,
	};
	let mut app = with_popup(anchor, |overlay| overlay.take_focus(true));
	assert_eq!(app.focused(), None);
	app.dispatch(Msg::Pressed("open"));
	assert!(app.focused().is_some(), "the popup took it");
	app.dispatch(Msg::Pressed("close"));
	assert_eq!(app.focused(), None, "there was nothing to give back");
}

#[test]
fn focus_the_user_moved_elsewhere_is_not_taken_back() {
	let anchor = Anchor::Window {
		horizontal: Place::Center,
		vertical: Place::Center,
	};
	// A non-modal popup: the user clicks the opener's neighbour, then the popup closes.
	let mut app = runtime(move |log| {
		let mut content = vec![opener(), popup_button()];
		if open(log) {
			content.push(
				column([Button::new(t(msg::COMMON_CLOSE))
					.on_press(Msg::Pressed("inside"))
					.into()])
				.overlay(Overlay::new(anchor).take_focus(true)),
			);
		}
		column(content)
	});
	press(&mut app, Key::Tab);
	let opener_id = app.focused().expect("focused");
	app.dispatch(Msg::Pressed("open"));
	let other = app.focus_order()[1];
	let at = centre(app.rect_of(other).expect("a box"));
	click(&mut app, at);
	assert_eq!(app.focused(), Some(other));
	app.dispatch(Msg::Pressed("close"));
	assert_eq!(app.focused(), Some(other), "it stays where the user put it");
	assert_ne!(app.focused(), Some(opener_id));
}

/// A widget that asks for the focus back when pressed.
struct GiveBack;

impl Widget<Msg> for GiveBack {
	fn focusable(&self) -> bool {
		true
	}

	fn measure(
		&self,
		_cx: &lintel_core::widget::MeasureCx<'_>,
		_bounds: lintel_core::widget::Bounds,
	) -> Size {
		Size::new(40.0, 20.0)
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		if let WidgetEvent::Key(key) = event
			&& key.key == Key::Enter
		{
			// What had it before, and where everything is.
			assert!(cx.focused().is_some());
			assert!(cx.rect_of(cx.id()).is_some());
			cx.request_focus(FocusRequest::Restore);
			cx.emit(Msg::Pressed("restored"));
			cx.consume();
		}
	}
}

#[test]
fn a_layer_can_hand_the_focus_back_before_it_closes() {
	let mut app = runtime(|log| {
		let mut content = vec![opener()];
		if open(log) {
			content.push(
				column([Element::new(GiveBack)]).overlay(
					Overlay::new(Anchor::Window {
						horizontal: Place::Center,
						vertical: Place::Center,
					})
					.take_focus(true),
				),
			);
		}
		column(content)
	});
	let opener_id = app.focus_order()[0];
	press(&mut app, Key::Tab);
	app.dispatch(Msg::Pressed("open"));
	assert_ne!(app.focused(), Some(opener_id));
	press(&mut app, Key::Enter);
	assert_eq!(app.focused(), Some(opener_id));
	assert!(app.app().log.contains(&Msg::Pressed("restored")));
}

#[test]
fn nested_overlays_stack_in_tree_order() {
	let mut app = runtime(|log| {
		let mut content = vec![opener()];
		if open(log) {
			let inner = column([popup_button()]).overlay(Overlay::new(Anchor::Window {
				horizontal: Place::End,
				vertical: Place::End,
			}));
			content.push(
				column([
					Button::new(t(msg::COMMON_CLOSE))
						.on_press(Msg::Pressed("outer"))
						.into(),
					inner,
				])
				.overlay(Overlay::new(Anchor::Window {
					horizontal: Place::Start,
					vertical: Place::Start,
				})),
			);
		}
		column(content)
	});
	app.dispatch(Msg::Pressed("open"));
	assert_eq!(app.overlays().len(), 2);
	let outer = named(&mut app, 1);
	let inner = named(&mut app, 2);
	assert_eq!((outer.x0, outer.y0), (0.0, 0.0));
	assert_eq!((inner.x1, inner.y1), (400.0, 300.0));
}

// --- What a pop-up list needs: width, room, wheel, scrolling away and an inactive window ------

/// A widget with nothing to draw: a box of a size.
struct Block;
impl Widget<Msg> for Block {}

fn block(width: f32, height: f32) -> Element<Msg> {
	Element::new(Block)
		.width(Dim::Px(width))
		.height(Dim::Px(height))
}

fn closed(log: &[Msg]) -> bool {
	log.contains(&Msg::Pressed("close"))
}

fn wheel<A: lintel_core::app::App>(app: &mut Runtime<A>, at: Point, dy: f64) {
	app.handle_event(Event::Wheel {
		pos: at,
		delta: Vec2::new(0.0, dy),
	});
}

/// A window whose content is a scroll view: a field, then padding, with a list floating under the
/// field. `configure` sets the overlay up; `rows` is how many 20 px rows the list has.
fn page_with_list(
	rows: usize,
	spacer: f32,
	configure: impl Fn(Overlay<Msg>) -> Overlay<Msg> + 'static,
) -> Runtime<Probe<impl Fn(&[Msg]) -> Element<Msg>>> {
	runtime(move |log| {
		let list = scroll(column((0..rows).map(|_| block(60.0, 20.0)))).overlay(configure(
			Overlay::new(Anchor::Parent {
				side: Side::Below,
				align: Place::Start,
			})
			.dismiss(|| Msg::Pressed("close")),
		));
		let field = block(200.0, 24.0).child(list);
		let field = if closed(log) {
			block(200.0, 24.0)
		} else {
			field
		};
		scroll(column([
			field.align_self(Align::Start),
			block(10.0, spacer),
		]))
	})
}

fn overlay_rect<A: lintel_core::app::App>(app: &mut Runtime<A>) -> Rect {
	let id = app.overlays()[0];
	app.rect_of(id).expect("the overlay has a box")
}

#[test]
fn an_overlay_can_be_at_least_as_wide_as_its_target() {
	let mut app = page_with_list(3, 100.0, |overlay| overlay.match_target_width(true));
	let width = overlay_rect(&mut app).width();
	assert_eq!(width, 200.0, "the list takes the field's width");
	let mut plain = page_with_list(3, 100.0, |overlay| overlay);
	assert_eq!(overlay_rect(&mut plain).width(), 60.0, "else its content's");
	// A list wider than the field keeps its own width.
	let mut wide = runtime(|_| {
		column([block(40.0, 24.0)
			.child(
				column([block(90.0, 20.0)]).overlay(
					Overlay::new(Anchor::Parent {
						side: Side::Below,
						align: Place::Start,
					})
					.match_target_width(true),
				),
			)
			.align_self(Align::Start)])
	});
	let id = wide.overlays()[0];
	assert_eq!(wide.rect_of(id).expect("a box").width(), 90.0);
}

#[test]
fn an_overlay_is_no_taller_than_its_limit_and_then_scrolls() {
	let mut app = page_with_list(30, 100.0, |overlay| overlay.max_height(Dim::Px(100.0)));
	let list = overlay_rect(&mut app);
	assert_eq!(list.height(), 100.0, "the limit");
	let id = app.overlays()[0];
	let at = centre(list);
	wheel(&mut app, at, 40.0);
	let offset = app.state().get::<ScrollState>(id).expect("scroll").offset;
	assert_eq!(offset, 40.0, "the list scrolled, not the page");
}

#[test]
fn an_overlay_fits_the_room_below_its_target_and_scrolls_inside_it() {
	// 30 rows of 20 px would be 600 px in a 300 px window.
	let mut app = page_with_list(30, 100.0, |overlay| overlay.fit_to_room(true));
	let list = overlay_rect(&mut app);
	assert!(list.y1 <= 300.0, "inside the window: {list:?}");
	assert_eq!(list.y0, 24.0, "under the field");
	assert_eq!(list.y1, 300.0, "all the room there is");
	// Without it the whole list is laid out and clamped to the window's top.
	let mut plain = page_with_list(30, 100.0, |overlay| overlay);
	assert!(overlay_rect(&mut plain).height() > 300.0);
}

#[test]
fn an_overlay_fits_the_room_above_when_that_is_the_larger() {
	let mut app = runtime(|_| {
		column([
			column([]).grow(1.0),
			block(200.0, 24.0)
				.child(
					scroll(column((0..30).map(|_| block(60.0, 20.0)))).overlay(
						Overlay::new(Anchor::Parent {
							side: Side::Below,
							align: Place::Start,
						})
						.fit_to_room(true),
					),
				)
				.align_self(Align::Start),
		])
	});
	let field = id_rect_of(&mut app, 2);
	let list = overlay_rect(&mut app);
	assert_eq!(list.y1, field.y0, "it opens over the field");
	assert_eq!(list.y0, 0.0, "and takes the room there is");
}

fn id_rect_of<A: lintel_core::app::App>(app: &mut Runtime<A>, n: usize) -> Rect {
	let id = app.ids()[n];
	app.rect_of(id).expect("a box")
}

#[test]
fn a_wheel_over_an_overlay_does_not_scroll_the_page_under_it() {
	// A short list that has nothing to scroll: the wheel it cannot use stops at the overlay.
	let mut app = runtime(|_| {
		scroll(column([
			block(200.0, 24.0)
				.child(
					column([block(60.0, 20.0)]).overlay(Overlay::new(Anchor::Parent {
						side: Side::Below,
						align: Place::Start,
					})),
				)
				.align_self(Align::Start),
			block(10.0, 600.0),
		]))
	});
	let list = overlay_rect(&mut app);
	let page = app.ids()[0];
	wheel(&mut app, centre(list), 50.0);
	assert_eq!(
		app.state()
			.get::<ScrollState>(page)
			.map_or(0.0, |s| s.offset),
		0.0,
		"the page stayed"
	);
	wheel(&mut app, Point::new(300.0, 250.0), 50.0);
	assert_eq!(
		app.state().get::<ScrollState>(page).expect("scroll").offset,
		50.0,
		"a wheel over the page still scrolls it"
	);
}

#[test]
fn an_overlay_asks_to_close_when_the_page_scrolls_under_its_target() {
	let mut app = page_with_list(3, 600.0, |overlay| overlay.close_on_target_hidden(true));
	assert!(!closed(&app.app().log));
	wheel(&mut app, Point::new(300.0, 250.0), 30.0);
	assert!(closed(&app.app().log), "the page scrolled under the list");
	let mut stays = page_with_list(3, 600.0, |overlay| overlay);
	wheel(&mut stays, Point::new(300.0, 250.0), 30.0);
	assert!(!closed(&stays.app().log), "not unless it asked");
}

#[test]
fn an_overlay_does_not_ask_to_close_before_the_page_moves() {
	let mut app = page_with_list(3, 600.0, |overlay| overlay.close_on_target_hidden(true));
	app.handle_event(Event::PointerMoved {
		pos: Point::new(300.0, 250.0),
	});
	app.rebuild();
	assert!(!closed(&app.app().log));
}

#[test]
fn a_window_that_loses_the_focus_or_is_resized_closes_a_dismissable_overlay() {
	for how in ["blur", "resize", "disturb"] {
		let mut app = page_with_list(3, 100.0, |overlay| overlay);
		app.frame();
		assert!(!closed(&app.app().log));
		match how {
			"blur" => {
				app.handle_event(Event::WindowFocused(true));
				app.handle_event(Event::WindowFocused(false));
			}
			"resize" => {
				app.set_viewport(Size::new(320.0, 300.0), 1.0);
			}
			_ => {
				app.handle_event(Event::WindowDisturbed);
			}
		}
		assert!(closed(&app.app().log), "{how} asks it to close");
	}
}

#[test]
fn a_modal_overlay_or_one_that_opts_out_stays_when_the_window_loses_the_focus() {
	for configure in [
		(|overlay: Overlay<Msg>| overlay.modal(true)) as fn(Overlay<Msg>) -> Overlay<Msg>,
		|overlay| overlay.close_on_window_inactive(false),
	] {
		let mut app = page_with_list(3, 100.0, configure);
		app.handle_event(Event::WindowFocused(true));
		app.handle_event(Event::WindowFocused(false));
		assert!(!closed(&app.app().log));
	}
}

#[test]
fn a_key_an_overlay_does_not_take_stops_at_its_root() {
	use std::cell::Cell;
	use std::rc::Rc;
	struct Listens(Rc<Cell<u32>>);
	impl Widget<Msg> for Listens {
		fn event(&self, _cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
			if matches!(event, WidgetEvent::Key(_)) {
				self.0.set(self.0.get() + 1);
			}
		}
	}
	struct Focusable;
	impl Widget<Msg> for Focusable {
		fn focusable(&self) -> bool {
			true
		}
	}
	let seen = Rc::new(Cell::new(0));
	let probe = seen.clone();
	let mut app = runtime(move |_| {
		column([Element::new(Listens(probe.clone())).child(
			column([Element::new(Focusable)
				.width(Dim::Px(40.0))
				.height(Dim::Px(20.0))])
			.overlay(
				Overlay::new(Anchor::Window {
					horizontal: Place::Center,
					vertical: Place::Center,
				})
				.take_focus(true),
			),
		)])
	});
	app.frame();
	assert!(app.focused().is_some(), "the overlay took the focus");
	press(&mut app, Key::ArrowDown);
	assert_eq!(seen.get(), 0, "the page's widget did not see the key");
}

#[test]
fn a_press_on_a_part_of_an_overlay_that_cannot_take_the_focus_leaves_it_where_it_is() {
	let mut app = runtime(|log| {
		let mut trigger = opener();
		if open(log) {
			trigger = trigger.child(
				column([block(60.0, 20.0)]).overlay(
					Overlay::new(Anchor::Parent {
						side: Side::Below,
						align: Place::Start,
					})
					.opener_toggles(true)
					.dismiss(|| Msg::Pressed("close")),
				),
			);
		}
		column([trigger.align_self(Align::Start)])
	});
	let trigger = named(&mut app, 0);
	click(&mut app, centre(trigger));
	assert_eq!(app.focused(), Some(app.focus_order()[0]));
	let list = app.overlays()[0];
	let at = centre(app.rect_of(list).expect("a box"));
	click(&mut app, at);
	assert!(app.focused().is_some(), "the opener kept the focus");
	assert!(!closed(&app.app().log), "and the press was not outside");
	// A press on the page, outside the overlay, still moves the focus away.
	click(&mut app, Point::new(380.0, 280.0));
	assert!(closed(&app.app().log));
	assert!(app.focused().is_none());
}
