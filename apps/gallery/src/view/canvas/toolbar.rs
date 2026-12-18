// The toolbar section of the canvas page.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The toolbar section of the canvas page: a tool strip shaped like a scanning app's preview
//! strip (a view switch, detect, selection tools, rotate and zoom), and a second toolbar with a
//! labelled button, a switch of glyphs and a Before button that is held down to compare.
//!
//! The section owns what the widgets leave to the app: the chosen view and orientation, whether
//! the Add toggle is on, the zoom, the number of selections, the turn and whether Before is held.

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, column, row};
use lintel_core::task::Task;
use lintel_i18n::{Msg as Text, msg, t};
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::dropdown::{Dropdown, DropdownOption};
use lintel_widgets::label::{Label, LabelTone};
use lintel_widgets::ribbon::RibbonIcon;
use lintel_widgets::segmented::{Segmented, segmented, segmented_icons};
use lintel_widgets::toolbar::toolbar;
use lintel_widgets::tooltip::{TooltipContent, tooltip};

use crate::app::{Gallery, Msg};
use crate::view::{caption, section};

/// The zoom levels the dropdown offers.
const ZOOMS: [Text; 5] = [
	msg::GALLERY_CANVAS_TOOLBAR_ZOOM_FIT,
	msg::GALLERY_CANVAS_TOOLBAR_ZOOM_50,
	msg::GALLERY_CANVAS_TOOLBAR_ZOOM_100,
	msg::GALLERY_CANVAS_TOOLBAR_ZOOM_200,
	msg::GALLERY_CANVAS_TOOLBAR_ZOOM_400,
];

/// The width of the narrow column.
const NARROW_WIDTH: f32 = 168.0;

/// The width of the zoom dropdown.
const ZOOM_WIDTH: f32 = 124.0;

/// What this section remembers.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
	/// The chosen view: 0 for the glass, 1 for the items.
	view: usize,
	/// The chosen orientation: 0 for portrait, 1 for landscape.
	orientation: usize,
	/// Whether the Add toggle is on.
	adding: bool,
	/// The chosen zoom level, an index into [`ZOOMS`].
	zoom: usize,
	/// Whether the zoom list is open.
	zoom_open: bool,
	/// How many selections there are.
	selections: u32,
	/// How far the output is turned, in degrees, a multiple of 90 below 360.
	turn: u32,
	/// Whether the Before button is held down.
	held: bool,
}

impl Default for State {
	fn default() -> Self {
		State {
			view: 0,
			orientation: 0,
			adding: false,
			zoom: 0,
			zoom_open: false,
			selections: 2,
			turn: 0,
			held: false,
		}
	}
}

/// What happens in this section.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
	/// A view was chosen.
	View(usize),
	/// An orientation was chosen.
	Orientation(usize),
	/// Detect found two items.
	Detect,
	/// The Add toggle was pressed.
	Add,
	/// The selection was copied.
	Duplicate,
	/// The selection was removed.
	Remove,
	/// The output was turned a quarter, to the left when negative.
	Rotate(i32),
	/// The zoom was stepped, or set to a level.
	ZoomBy(i32),
	/// A zoom level was chosen from the list.
	ZoomTo(usize),
	/// The zoom list opened or closed.
	ZoomOpen(bool),
	/// The view was zoomed to the selection.
	ZoomSelection,
	/// The Before button went down or came up.
	Hold(bool),
	/// A button with nothing to show was pressed.
	Nothing,
}

impl State {
	/// Applies `event` to the section's state.
	pub fn update(&mut self, event: Event) -> Task<Msg> {
		match event {
			Event::View(view) => self.view = view,
			Event::Orientation(orientation) => self.orientation = orientation,
			Event::Detect => self.selections = 2,
			Event::Add => self.adding = !self.adding,
			Event::Duplicate => self.selections += 1,
			Event::Remove => self.selections = self.selections.saturating_sub(1),
			Event::Rotate(quarters) => {
				self.turn = (self.turn + 360).wrapping_add_signed(quarters * 90) % 360;
			}
			Event::ZoomBy(step) => {
				self.zoom = self
					.zoom
					.saturating_add_signed(step as isize)
					.min(ZOOMS.len() - 1);
			}
			Event::ZoomTo(level) => {
				self.zoom = level;
				self.zoom_open = false;
			}
			Event::ZoomOpen(open) => self.zoom_open = open,
			Event::ZoomSelection => self.zoom = 3,
			Event::Hold(held) => self.held = held,
			Event::Nothing => {}
		}
		Task::none()
	}
}

/// A button that shows only a glyph, with a tooltip that names it.
fn tool(icon: RibbonIcon, name: Text, event: Event) -> Button<Msg> {
	Button::new(t(name))
		.variant(ButtonVariant::Ghost)
		.icon_only(icon)
		.on_press(Msg::Toolbar(event))
}

fn tip(button: Button<Msg>, name: Text) -> Element<Msg> {
	tooltip(button.into(), TooltipContent::new(t(name)))
}

impl Gallery {
	pub(in crate::view) fn toolbar_section(&self) -> Element<Msg> {
		let state = &self.toolbar;
		let none = state.selections == 0;
		let view = segmented(
			t(msg::GALLERY_CANVAS_TOOLBAR_VIEW),
			[
				t(msg::GALLERY_CANVAS_TOOLBAR_GLASS),
				t(msg::GALLERY_CANVAS_TOOLBAR_ITEMS),
			],
			state.view,
			|view| Msg::Toolbar(Event::View(view)),
		);
		let zoom = Element::from(
			Dropdown::new(
				t(msg::GALLERY_CANVAS_TOOLBAR_ZOOM),
				ZOOMS.map(|level| DropdownOption::new(t(level))),
			)
			.selected(Some(state.zoom))
			.open(state.zoom_open)
			.on_open_change(|open| Msg::Toolbar(Event::ZoomOpen(open)))
			.on_select(|level| Msg::Toolbar(Event::ZoomTo(level))),
		)
		.width(Dim::Px(ZOOM_WIDTH));
		let remove_tip = if none {
			TooltipContent::new(t(msg::GALLERY_CANVAS_TOOLBAR_REMOVE))
				.reason(t(msg::GALLERY_CANVAS_TOOLBAR_REMOVE_OFF))
		} else {
			TooltipContent::new(t(msg::GALLERY_CANVAS_TOOLBAR_REMOVE))
		};
		let strip = toolbar(
			t(msg::GALLERY_CANVAS_TOOLBAR_STRIP),
			vec![
				vec![view],
				vec![tip(
					tool(
						RibbonIcon::Detect,
						msg::GALLERY_CANVAS_TOOLBAR_DETECT,
						Event::Detect,
					),
					msg::GALLERY_CANVAS_TOOLBAR_DETECT,
				)],
				vec![
					tip(
						tool(RibbonIcon::Add, msg::GALLERY_CANVAS_TOOLBAR_ADD, Event::Add)
							.toggled(Some(state.adding)),
						msg::GALLERY_CANVAS_TOOLBAR_ADD,
					),
					tooltip(
						Element::from(tool(
							RibbonIcon::Duplicate,
							msg::GALLERY_CANVAS_TOOLBAR_DUPLICATE,
							Event::Duplicate,
						))
						.disabled(none),
						TooltipContent::new(t(msg::GALLERY_CANVAS_TOOLBAR_DUPLICATE)),
					),
					tooltip(
						Element::from(tool(
							RibbonIcon::Remove,
							msg::GALLERY_CANVAS_TOOLBAR_REMOVE,
							Event::Remove,
						))
						.disabled(none),
						remove_tip,
					),
				],
				vec![
					tip(
						tool(
							RibbonIcon::RotateLeft,
							msg::GALLERY_CANVAS_TOOLBAR_ROTATE_LEFT,
							Event::Rotate(-1),
						),
						msg::GALLERY_CANVAS_TOOLBAR_ROTATE_LEFT,
					),
					tip(
						tool(
							RibbonIcon::RotateRight,
							msg::GALLERY_CANVAS_TOOLBAR_ROTATE_RIGHT,
							Event::Rotate(1),
						),
						msg::GALLERY_CANVAS_TOOLBAR_ROTATE_RIGHT,
					),
				],
				vec![
					tip(
						tool(
							RibbonIcon::ZoomOut,
							msg::GALLERY_CANVAS_TOOLBAR_ZOOM_OUT,
							Event::ZoomBy(-1),
						),
						msg::GALLERY_CANVAS_TOOLBAR_ZOOM_OUT,
					),
					zoom,
					tip(
						tool(
							RibbonIcon::ZoomIn,
							msg::GALLERY_CANVAS_TOOLBAR_ZOOM_IN,
							Event::ZoomBy(1),
						),
						msg::GALLERY_CANVAS_TOOLBAR_ZOOM_IN,
					),
					tip(
						tool(
							RibbonIcon::ZoomSelection,
							msg::GALLERY_CANVAS_TOOLBAR_ZOOM_SELECTION,
							Event::ZoomSelection,
						),
						msg::GALLERY_CANVAS_TOOLBAR_ZOOM_SELECTION,
					),
				],
			],
		);
		let compare = toolbar(
			t(msg::GALLERY_CANVAS_TOOLBAR_COMPARE),
			vec![
				vec![
					Button::new(t(msg::GALLERY_CANVAS_TOOLBAR_DETECT))
						.icon(RibbonIcon::Detect)
						.on_press(Msg::Toolbar(Event::Detect))
						.into(),
					tip(
						tool(
							RibbonIcon::Refresh,
							msg::GALLERY_CANVAS_TOOLBAR_REFRESH,
							Event::Nothing,
						),
						msg::GALLERY_CANVAS_TOOLBAR_REFRESH,
					),
				],
				vec![segmented_icons(
					t(msg::GALLERY_CANVAS_TOOLBAR_ORIENTATION),
					[
						(
							RibbonIcon::Portrait,
							t(msg::GALLERY_CANVAS_TOOLBAR_PORTRAIT),
						),
						(
							RibbonIcon::Landscape,
							t(msg::GALLERY_CANVAS_TOOLBAR_LANDSCAPE),
						),
					],
					state.orientation,
					|orientation| Msg::Toolbar(Event::Orientation(orientation)),
				)],
				vec![tooltip(
					Button::new(t(msg::GALLERY_CANVAS_TOOLBAR_BEFORE))
						.icon(RibbonIcon::Reset)
						.on_hold(
							Msg::Toolbar(Event::Hold(true)),
							Msg::Toolbar(Event::Hold(false)),
						)
						.into(),
					TooltipContent::new(t(msg::GALLERY_CANVAS_TOOLBAR_BEFORE))
						.description(t(msg::GALLERY_CANVAS_TOOLBAR_BEFORE_TIP)),
				)],
			],
		);
		let status = Label::new(
			t(msg::GALLERY_CANVAS_TOOLBAR_STATUS)
				.arg("count", state.selections)
				.arg("degrees", state.turn),
		)
		.style("ui-sm")
		.tone(LabelTone::Muted);
		let held = Label::new(t(if state.held {
			msg::GALLERY_CANVAS_TOOLBAR_HELD
		} else {
			msg::GALLERY_CANVAS_TOOLBAR_RELEASED
		}))
		.style("ui-sm")
		.tone(LabelTone::Muted);
		section(
			msg::GALLERY_CANVAS_TOOLBAR,
			[
				caption(msg::GALLERY_CANVAS_TOOLBAR_CAPTION),
				strip,
				compare,
				column([Element::from(status), Element::from(held)]),
				self.narrow_column(),
			],
		)
	}

	/// A column as narrow as Platen's side panel: a filling switch, a switch as wide as its options,
	/// a preset dropdown whose name is too long for its field, and an enabled and a disabled button.
	fn narrow_column(&self) -> Element<Msg> {
		let state = &self.toolbar;
		let switch = |fill: bool| -> Element<Msg> {
			Segmented::new(
				t(msg::GALLERY_CANVAS_TOOLBAR_VIEW),
				[
					t(msg::GALLERY_CANVAS_TOOLBAR_GLASS),
					t(msg::GALLERY_CANVAS_TOOLBAR_ITEMS),
				],
				state.view,
				|view| Msg::Toolbar(Event::View(view)),
			)
			.fill(fill)
			.into()
		};
		let preset = Element::from(
			Dropdown::new(
				t(msg::GALLERY_CANVAS_TOOLBAR_PRESET),
				[DropdownOption::new(t(
					msg::GALLERY_CANVAS_TOOLBAR_PRESET_CHANGED,
				))],
			)
			.selected(Some(0))
			.open(false)
			.on_open_change(|_| Msg::Toolbar(Event::Nothing))
			.on_select(|_| Msg::Toolbar(Event::Nothing)),
		);
		let detect = |off: bool| -> Element<Msg> {
			Element::from(
				Button::new(t(msg::GALLERY_CANVAS_TOOLBAR_DETECT))
					.on_press(Msg::Toolbar(Event::Detect)),
			)
			.disabled(off)
		};
		column([
			caption(msg::GALLERY_CANVAS_TOOLBAR_NARROW_CAPTION),
			column([
				switch(true),
				switch(false),
				preset,
				row([detect(false), detect(true)]).gap(Space::S2),
			])
			.gap(Space::S3)
			.width(Dim::Px(NARROW_WIDTH))
			.align(Align::Stretch),
		])
		.gap(Space::S3)
	}
}
