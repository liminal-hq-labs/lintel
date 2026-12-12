// The Liminal HQ ribbon: tabs of grouped commands, and the classic one-row toolbar.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Liminal HQ ribbon, after Folio's `@liminal-hq/folio-ribbon` and Fizz Level Studio's
//! (UIK-200, UIK-221 to UIK-226).
//!
//! A [`RibbonModel`] is tabs of groups of items. [`Ribbon`] draws an accent **File** button, pill
//! tabs, an Easy and Expert switch and, under them, the active tab's groups: a hairline after
//! each, a quiet label at the bottom, large buttons (a 22 px glyph over a label that may wrap to
//! two lines) and small ones (14 px glyph and label, three to a column). The app owns the state
//! ([`RibbonState`]) and applies the [`RibbonEvent`]s the ribbon sends, as it does a menu's state.
//!
//! - **Variants.** `Full` shows tabs and panel; `Simplified` is one row of tabs and the active
//!   tab's icon buttons; `Collapsed` (Fizz's "folded") shows the tabs only, and a tab click floats
//!   the panel over the page with a **Pin** button that keeps it open. The chevron at the row's
//!   end folds and opens the ribbon.
//! - **Density.** `Comfortable` is a 32 px tab row and a 102 px panel with group labels; `Compact`
//!   28 and 60 px and none. [`RibbonState::icons_only`] drops every label.
//! - **Easy and Expert.** Items and groups marked `expert` show only in Expert. Contextual tabs
//!   show only while the app lists their ids in [`RibbonState::contextual`].
//! - **Fit to width (UIK-224).** The app tells the ribbon its width ([`RibbonState::width`], from
//!   `App::width_changed`). While the groups do not fit, from the last group backwards, small
//!   buttons lose their labels, then a group folds into one large button that drops its contents,
//!   then the last groups move under a **More** button.
//! - **Tooltips (UIK-220).** An item's name, shortcut and description, and the reason it is off.
//! - **Toggles and menus.** A toggle's state is the item's `active`, which the app keeps; a menu
//!   item shows a caret and reports its id so the app can open a menu.
//! - **Classic toolbar.** [`classic_toolbar`] draws the same items as one 44 px row of 30 px icon
//!   buttons in groups.
//!
//! **Keyboard.** The tab strip is one Tab stop: Left, Right, Home and End move between tabs.
//! Tab leaves it for the panel's buttons in reading order and the mode switch; Enter and Space
//! press a button; Escape closes a floating panel. **Not built:** the select, stepper and colour
//! swatch controls, dense row clusters, split buttons, Alt key tips, Down from a tab into the
//! panel and arrow keys across it as one Tab stop. Sizes and colours come from the theme
//! (`chrome` roles, `spacing`, `radius`); the heights are Folio's (32, 28, 102, 60, 58, 48).

use std::rc::Rc;
use std::sync::OnceLock;

use accesskit::{Action, HasPopup, Node, Role, Toggled};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Rect, Size};
use lintel_core::layout::{Align, Dim, Justify, Padding, Space, column, row};
use lintel_core::overlay::{Anchor, Overlay, Place, Side};
use lintel_core::text_measure::TextStyle;
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::{UiText, msg, t};
use lintel_scene::{BezPath, Shape};
use lintel_tokens::Theme;
use peniko::kurbo::{Affine, Vec2};

use crate::control;
use crate::tooltip::{self, Hover, TooltipContent};

/// The tab row's height, comfortable and compact: Folio's 32 and 28.
const TAB_ROW: (f64, f64) = (32.0, 28.0);
/// A tab pill's height and corner radius, and its padding along the row.
const TAB_PILL: (f64, f64, f64) = (26.0, 5.0, 12.0);
/// The File button's height, corner radius and padding along the row.
const FILE_BUTTON: (f64, f64, f64) = (24.0, 4.0, 14.0);
/// The Easy and Expert switch: the track's padding and radius, an option's height, radius and
/// padding.
const SWITCH: (f64, f64, f64, f64, f64) = (2.0, 6.0, 22.0, 4.0, 10.0);
/// The fold chevron's side.
const FOLD_SIDE: f64 = 26.0;
/// The panel's height, comfortable and compact.
const PANEL: (f64, f64) = (102.0, 60.0);
/// A large button's height, comfortable and compact.
const LARGE: (f64, f64) = (58.0, 48.0);
/// A small button's height.
const SMALL: f64 = 26.0;
/// The classic toolbar's row and its buttons.
const CLASSIC_ROW: f64 = 44.0;
const CLASSIC_BUTTON: f64 = 30.0;
/// The glyph sizes: large, small and icon only.
const GLYPH: (f64, f64, f64) = (22.0, 14.0, 16.0);
/// The narrowest a large button gets, and the width its label wraps at.
const LARGE_MIN: f64 = 52.0;
const LABEL_WRAP: f64 = 68.0;
/// How much of a disabled button shows.
const DISABLED: f32 = 0.55;
/// What the tab row, a group and the More button keep: the panel's side padding, a group's side
/// padding and a hairline, and the More button's width.
const PANEL_PAD: f64 = 16.0;
const MORE_WIDTH: f64 = 52.0;

// --- The model ------------------------------------------------------------------------------

/// A glyph on a 16 px grid, drawn from its SVG master in `assets/icons/`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RibbonIcon {
	/// A page.
	Page,
	/// A folder.
	Open,
	/// A disk.
	Save,
	/// Back.
	Undo,
	/// Forward.
	Redo,
	/// Light and dark.
	Theme,
	/// A globe.
	Language,
	/// A magnifier.
	Scale,
	/// A chip.
	Renderer,
	/// A window.
	Window,
	/// A window with its title bar picked out.
	TitleBar,
	/// A menu bar.
	MenuBar,
	/// Tabs over a panel.
	Ribbon,
	/// A row of buttons.
	Toolbar,
	/// A question mark.
	Help,
	/// An underlined letter.
	Letter,
	/// A power symbol.
	Quit,
	/// Three dots: the rest of the ribbon.
	More,
	/// A hammer.
	Build,
	/// A tick in a circle.
	Check,
	/// Two sliders.
	Preferences,
	/// A keyboard.
	Keyboard,
	/// An i in a circle.
	About,
	/// A stop square in a circle.
	Stop,
	/// A play triangle.
	Play,
	/// A clock face.
	Recent,
	/// A prompt in a box.
	Commands,
	/// A magnifier with a plus.
	ZoomIn,
	/// A magnifier with a minus.
	ZoomOut,
	/// Four corners pulled in around a box: fit the view.
	ZoomFit,
	/// A selection corner beside a magnifier: zoom to the selection.
	ZoomSelection,
	/// A page turning a quarter to the left.
	RotateLeft,
	/// A page turning a quarter to the right.
	RotateRight,
	/// A plus.
	Add,
	/// Two overlapping squares.
	Duplicate,
	/// A bin.
	Remove,
	/// A sparkle: find the items.
	Detect,
	/// Two arrows chasing round a circle.
	Refresh,
	/// A tall page.
	Portrait,
	/// A wide page.
	Landscape,
	/// An arrow curving back round to the start.
	Reset,
	/// A tick.
	Tick,
}

impl RibbonIcon {
	/// Every glyph, in declaration order.
	pub const ALL: [RibbonIcon; 42] = [
		RibbonIcon::Page,
		RibbonIcon::Open,
		RibbonIcon::Save,
		RibbonIcon::Undo,
		RibbonIcon::Redo,
		RibbonIcon::Theme,
		RibbonIcon::Language,
		RibbonIcon::Scale,
		RibbonIcon::Renderer,
		RibbonIcon::Window,
		RibbonIcon::TitleBar,
		RibbonIcon::MenuBar,
		RibbonIcon::Ribbon,
		RibbonIcon::Toolbar,
		RibbonIcon::Help,
		RibbonIcon::Letter,
		RibbonIcon::Quit,
		RibbonIcon::More,
		RibbonIcon::Build,
		RibbonIcon::Check,
		RibbonIcon::Preferences,
		RibbonIcon::Keyboard,
		RibbonIcon::About,
		RibbonIcon::Stop,
		RibbonIcon::Play,
		RibbonIcon::Recent,
		RibbonIcon::Commands,
		RibbonIcon::ZoomIn,
		RibbonIcon::ZoomOut,
		RibbonIcon::ZoomFit,
		RibbonIcon::ZoomSelection,
		RibbonIcon::RotateLeft,
		RibbonIcon::RotateRight,
		RibbonIcon::Add,
		RibbonIcon::Duplicate,
		RibbonIcon::Remove,
		RibbonIcon::Detect,
		RibbonIcon::Refresh,
		RibbonIcon::Portrait,
		RibbonIcon::Landscape,
		RibbonIcon::Reset,
		RibbonIcon::Tick,
	];

	const fn master(self) -> &'static str {
		match self {
			RibbonIcon::Page => include_str!("../../../assets/icons/ribbon-page.svg"),
			RibbonIcon::Open => include_str!("../../../assets/icons/ribbon-open.svg"),
			RibbonIcon::Save => include_str!("../../../assets/icons/ribbon-save.svg"),
			RibbonIcon::Undo => include_str!("../../../assets/icons/ribbon-undo.svg"),
			RibbonIcon::Redo => include_str!("../../../assets/icons/ribbon-redo.svg"),
			RibbonIcon::Theme => include_str!("../../../assets/icons/ribbon-theme.svg"),
			RibbonIcon::Language => include_str!("../../../assets/icons/ribbon-language.svg"),
			RibbonIcon::Scale => include_str!("../../../assets/icons/ribbon-scale.svg"),
			RibbonIcon::Renderer => include_str!("../../../assets/icons/ribbon-renderer.svg"),
			RibbonIcon::Window => include_str!("../../../assets/icons/ribbon-window.svg"),
			RibbonIcon::TitleBar => include_str!("../../../assets/icons/ribbon-titlebar.svg"),
			RibbonIcon::MenuBar => include_str!("../../../assets/icons/ribbon-menubar.svg"),
			RibbonIcon::Ribbon => include_str!("../../../assets/icons/ribbon-ribbon.svg"),
			RibbonIcon::Toolbar => include_str!("../../../assets/icons/ribbon-toolbar.svg"),
			RibbonIcon::Help => include_str!("../../../assets/icons/ribbon-help.svg"),
			RibbonIcon::Letter => include_str!("../../../assets/icons/ribbon-letter.svg"),
			RibbonIcon::Quit => include_str!("../../../assets/icons/ribbon-quit.svg"),
			RibbonIcon::More => include_str!("../../../assets/icons/ribbon-more.svg"),
			RibbonIcon::Build => include_str!("../../../assets/icons/ribbon-build.svg"),
			RibbonIcon::Check => include_str!("../../../assets/icons/ribbon-check.svg"),
			RibbonIcon::Preferences => include_str!("../../../assets/icons/ribbon-preferences.svg"),
			RibbonIcon::Keyboard => include_str!("../../../assets/icons/ribbon-keyboard.svg"),
			RibbonIcon::About => include_str!("../../../assets/icons/ribbon-about.svg"),
			RibbonIcon::Stop => include_str!("../../../assets/icons/ribbon-stop.svg"),
			RibbonIcon::Play => include_str!("../../../assets/icons/ribbon-play.svg"),
			RibbonIcon::Recent => include_str!("../../../assets/icons/ribbon-recent.svg"),
			RibbonIcon::Commands => include_str!("../../../assets/icons/ribbon-commands.svg"),
			RibbonIcon::ZoomIn => include_str!("../../../assets/icons/ribbon-zoom-in.svg"),
			RibbonIcon::ZoomOut => include_str!("../../../assets/icons/ribbon-zoom-out.svg"),
			RibbonIcon::ZoomFit => include_str!("../../../assets/icons/ribbon-zoom-fit.svg"),
			RibbonIcon::ZoomSelection => {
				include_str!("../../../assets/icons/ribbon-zoom-selection.svg")
			}
			RibbonIcon::RotateLeft => include_str!("../../../assets/icons/ribbon-rotate-left.svg"),
			RibbonIcon::RotateRight => {
				include_str!("../../../assets/icons/ribbon-rotate-right.svg")
			}
			RibbonIcon::Add => include_str!("../../../assets/icons/ribbon-add.svg"),
			RibbonIcon::Duplicate => include_str!("../../../assets/icons/ribbon-duplicate.svg"),
			RibbonIcon::Remove => include_str!("../../../assets/icons/ribbon-remove.svg"),
			RibbonIcon::Detect => include_str!("../../../assets/icons/ribbon-detect.svg"),
			RibbonIcon::Refresh => include_str!("../../../assets/icons/ribbon-refresh.svg"),
			RibbonIcon::Portrait => include_str!("../../../assets/icons/ribbon-portrait.svg"),
			RibbonIcon::Landscape => include_str!("../../../assets/icons/ribbon-landscape.svg"),
			RibbonIcon::Reset => include_str!("../../../assets/icons/ribbon-reset.svg"),
			RibbonIcon::Tick => include_str!("../../../assets/icons/ribbon-tick.svg"),
		}
	}

	/// Whether the glyph points along the reading direction, so a right-to-left layout draws it
	/// mirrored: back and forward arrows.
	pub fn mirrors_in_rtl(self) -> bool {
		matches!(self, RibbonIcon::Undo | RibbonIcon::Redo | RibbonIcon::Play)
	}

	/// The icon's path on its 16 px grid.
	pub fn path(self) -> &'static BezPath {
		static PATHS: OnceLock<Vec<BezPath>> = OnceLock::new();
		&PATHS.get_or_init(|| {
			RibbonIcon::ALL
				.iter()
				.map(|icon| crate::window_buttons::parse_master(icon.master()))
				.collect()
		})[self as usize]
	}
}

/// How big an item's button is.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ItemSize {
	/// A glyph over a label.
	#[default]
	Large,
	/// A glyph beside a label, three to a column.
	Small,
}

/// What an item does.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ItemKind {
	/// Sends its id.
	#[default]
	Button,
	/// Sends its id; shows pressed while `active`.
	Toggle,
	/// Sends its id so the app can open a menu; shows a caret.
	Menu,
}

/// One command.
#[derive(Clone, Debug)]
pub struct RibbonItem {
	/// What the app gets back when it is used.
	pub id: &'static str,
	/// The label, from the catalogue.
	pub label: UiText,
	/// The glyph.
	pub icon: RibbonIcon,
	/// Large or small.
	pub size: ItemSize,
	/// Button, toggle or menu.
	pub kind: ItemKind,
	/// A toggle's state, kept by the app.
	pub active: bool,
	/// Dimmed and ignored.
	pub disabled: bool,
	/// Hidden in Easy mode.
	pub expert: bool,
	/// What it does, for its tooltip.
	pub description: Option<UiText>,
	/// Its shortcut as the platform spells it, for its tooltip.
	pub shortcut: Option<UiText>,
	/// Why it is off, for its tooltip while `disabled`.
	pub reason: Option<UiText>,
}

impl RibbonItem {
	/// A large button.
	pub fn new(id: &'static str, label: UiText, icon: RibbonIcon) -> RibbonItem {
		RibbonItem {
			id,
			label,
			icon,
			size: ItemSize::Large,
			kind: ItemKind::Button,
			active: false,
			disabled: false,
			expert: false,
			description: None,
			shortcut: None,
			reason: None,
		}
	}

	/// What the item does, for its tooltip.
	pub fn describe(mut self, description: UiText) -> RibbonItem {
		self.description = Some(description);
		self
	}

	/// The item's shortcut, for its tooltip.
	pub fn shortcut(mut self, shortcut: UiText) -> RibbonItem {
		self.shortcut = Some(shortcut);
		self
	}

	/// Why the item is off, for its tooltip while it is.
	pub fn reason(mut self, reason: UiText) -> RibbonItem {
		self.reason = Some(reason);
		self
	}

	/// Small instead of large.
	pub fn small(mut self) -> RibbonItem {
		self.size = ItemSize::Small;
		self
	}

	/// A toggle that is `active` or not.
	pub fn toggle(mut self, active: bool) -> RibbonItem {
		self.kind = ItemKind::Toggle;
		self.active = active;
		self
	}

	/// A button that opens a menu.
	pub fn menu(mut self) -> RibbonItem {
		self.kind = ItemKind::Menu;
		self
	}

	/// Whether it can be used.
	pub fn enabled(mut self, enabled: bool) -> RibbonItem {
		self.disabled = !enabled;
		self
	}

	/// Shown only in Expert mode.
	pub fn expert(mut self) -> RibbonItem {
		self.expert = true;
		self
	}
}

/// A labelled set of items.
#[derive(Clone, Debug)]
pub struct RibbonGroup {
	/// The label under the group.
	pub label: UiText,
	/// The items.
	pub items: Vec<RibbonItem>,
	/// Hidden in Easy mode.
	pub expert: bool,
}

impl RibbonGroup {
	/// A group.
	pub fn new(label: UiText, items: impl IntoIterator<Item = RibbonItem>) -> RibbonGroup {
		RibbonGroup {
			label,
			items: items.into_iter().collect(),
			expert: false,
		}
	}

	/// Shown only in Expert mode.
	pub fn expert(mut self) -> RibbonGroup {
		self.expert = true;
		self
	}
}

/// A tab of groups.
#[derive(Clone, Debug)]
pub struct RibbonTab {
	/// What the app calls it: the id [`RibbonState::contextual`] lists.
	pub id: &'static str,
	/// The label.
	pub label: UiText,
	/// Shown only while the app lists its id in `contextual`.
	pub contextual: bool,
	/// The groups.
	pub groups: Vec<RibbonGroup>,
}

impl RibbonTab {
	/// A tab.
	pub fn new(
		id: &'static str,
		label: UiText,
		groups: impl IntoIterator<Item = RibbonGroup>,
	) -> RibbonTab {
		RibbonTab {
			id,
			label,
			contextual: false,
			groups: groups.into_iter().collect(),
		}
	}

	/// A tab that shows only while the app lists it as contextual.
	pub fn contextual(mut self) -> RibbonTab {
		self.contextual = true;
		self
	}
}

/// The ribbon's content.
#[derive(Clone, Debug, Default)]
pub struct RibbonModel {
	/// The tabs, in order.
	pub tabs: Vec<RibbonTab>,
}

/// Easy hides what is marked expert.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum RibbonMode {
	/// Fewer commands.
	#[default]
	Easy,
	/// All of them.
	Expert,
}

/// How much of the ribbon shows.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum RibbonVariant {
	/// Tabs and panel.
	#[default]
	Full,
	/// One row: tabs and the active tab's icon buttons.
	Simplified,
	/// Tabs only; a tab click drops the panel.
	Collapsed,
}

/// How tall the parts are.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum RibbonDensity {
	/// 32 px tabs, a 102 px panel with group labels.
	#[default]
	Comfortable,
	/// 28 px tabs, a 60 px panel, no labels.
	Compact,
}

/// A drop-down the ribbon has open under one of its buttons.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Flyout {
	/// The contents of a group that was folded into a button, by the group's position among the
	/// groups shown.
	Group(usize),
	/// The groups moved under the More button.
	More,
}

/// What the ribbon reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RibbonEvent {
	/// A tab was chosen (a position among the visible tabs).
	Tab(usize),
	/// The mode switch changed.
	Mode(RibbonMode),
	/// The File button was pressed: the app opens its file menu at (`x`, `y`), the button's
	/// bottom start corner in window coordinates, rounded to whole pixels.
	File {
		/// Across.
		x: i32,
		/// Down.
		y: i32,
	},
	/// An item was used.
	Command(&'static str),
	/// A drop-down opened or closed (`None`).
	Flyout(Option<Flyout>),
	/// The fold chevron: fold the ribbon to its tabs (`true`) or open it.
	Fold(bool),
	/// The floating panel's Pin button: keep the ribbon open.
	Pin,
	/// The floating panel or a drop-down was dismissed (Escape, a press outside it).
	Dismiss,
}

/// The app's part of the ribbon: apply every [`RibbonEvent`] with [`RibbonState::apply`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RibbonState {
	/// The chosen tab, among the visible ones.
	pub tab: usize,
	/// Easy or Expert.
	pub mode: RibbonMode,
	/// Full, simplified or collapsed.
	pub variant: RibbonVariant,
	/// Comfortable or compact.
	pub density: RibbonDensity,
	/// A collapsed ribbon with its panel dropped.
	pub dropped: bool,
	/// The contextual tabs that show.
	pub contextual: Vec<&'static str>,
	/// The window's width, when the ribbon should fit its groups to it. `None` shows every group
	/// in full.
	pub width: Option<f32>,
	/// The drop-down that is open, if any.
	pub open: Option<Flyout>,
	/// Show no labels: every item is an icon button.
	pub icons_only: bool,
	/// Draw a collapsed ribbon's dropped panel in the layout, under the tabs, instead of floating
	/// it over the page: for a page that shows the ribbon as a sample.
	pub inline_panel: bool,
}

impl RibbonState {
	/// Applies an event the ribbon sent. Choosing the tab already chosen drops or lifts a
	/// collapsed ribbon's panel. [`RibbonEvent::File`] is the app's; using an item closes a
	/// drop-down and a floating panel.
	pub fn apply(&mut self, event: &RibbonEvent) {
		match event {
			RibbonEvent::Tab(tab) => {
				self.dropped = if *tab == self.tab {
					!self.dropped
				} else {
					true
				};
				self.tab = *tab;
				self.open = None;
			}
			RibbonEvent::Mode(mode) => self.mode = *mode,
			RibbonEvent::File { .. } => {}
			RibbonEvent::Command(_) => {
				self.open = None;
				if self.variant == RibbonVariant::Collapsed {
					self.dropped = false;
				}
			}
			RibbonEvent::Flyout(open) => {
				self.open = if self.open == *open { None } else { *open };
			}
			RibbonEvent::Fold(true) => {
				self.variant = RibbonVariant::Collapsed;
				self.dropped = false;
				self.open = None;
			}
			RibbonEvent::Fold(false) | RibbonEvent::Pin => {
				self.variant = RibbonVariant::Full;
				self.dropped = false;
				self.open = None;
			}
			RibbonEvent::Dismiss => {
				self.dropped = false;
				self.open = None;
			}
		}
	}
}

impl RibbonModel {
	/// The tabs that show: the ordinary ones and the contextual ones the state lists.
	pub fn visible_tabs<'a>(&'a self, state: &RibbonState) -> Vec<&'a RibbonTab> {
		self.tabs
			.iter()
			.filter(|tab| !tab.contextual || state.contextual.contains(&tab.id))
			.collect()
	}
}

// --- Sizes ----------------------------------------------------------------------------------

/// A style to estimate widths with before layout: the 12 px UI face.
fn estimate_style() -> TextStyle {
	TextStyle {
		family: lintel_core::text_measure::TextFamily::Body,
		size: 12.0,
		weight: 500,
		line_height: 14.4,
		rtl: false,
	}
}

/// The width `text` takes at the ribbon's size, for deciding what fits.
fn estimate(text: &str) -> f64 {
	crate::menu_popup::text_width(text, &estimate_style())
}

/// The ribbon's label style: the 12 px UI style with a tighter line, so a label can take two
/// lines inside a large button.
fn label_style(base: TextStyle) -> TextStyle {
	TextStyle {
		line_height: base.size * 1.2,
		..base
	}
}

/// The room a menu caret takes beside a label.
const CARET: f64 = 10.0;

fn caret_room(kind: ItemKind) -> f64 {
	if kind == ItemKind::Menu { CARET } else { 0.0 }
}

// --- The button -----------------------------------------------------------------------------

type ToMessage<Msg> = Rc<dyn Fn(RibbonEvent) -> Msg>;

/// What a button is for, which decides how it is drawn.
#[derive(Clone, Debug, PartialEq)]
enum Look {
	/// A large item button.
	Large,
	/// A small item button.
	Small,
	/// An item button with no label (simplified, icons only and classic).
	IconOnly,
	/// The accent File button.
	File,
	/// One side of the Easy and Expert switch.
	Segment { chosen: bool },
	/// The chevron that folds the ribbon to its tabs, or opens it.
	Fold { folded: bool },
	/// The floating panel's text button.
	Text,
}

struct RibbonButton<Msg> {
	look: Look,
	label: UiText,
	icon: Option<RibbonIcon>,
	kind: ItemKind,
	active: bool,
	disabled: bool,
	compact: bool,
	/// The side of an icon-only button.
	side: f64,
	tip: Option<TooltipContent>,
	event: RibbonEvent,
	to_message: ToMessage<Msg>,
}

fn draw_glyph(
	cx: &mut PaintCx<'_>,
	icon: RibbonIcon,
	at: Rect,
	size: f64,
	colour: lintel_tokens::Rgba,
) {
	let mut path = icon.path().clone();
	let scale = size / 16.0;
	let x = (at.x0 + at.x1) / 2.0 - size / 2.0;
	let y = (at.y0 + at.y1) / 2.0 - size / 2.0;
	path.apply_affine(Affine::translate(Vec2::new(x, y)) * Affine::scale(scale));
	cx.stroke(Shape::Path(path), 1.25, colour);
}

/// A small chevron centred in `at`, pointing down (or up when `up`).
fn draw_chevron(cx: &mut PaintCx<'_>, at: Rect, up: bool, width: f64, colour: lintel_tokens::Rgba) {
	let (x, y) = ((at.x0 + at.x1) / 2.0, (at.y0 + at.y1) / 2.0);
	let lift = if up { 1.5 } else { -1.5 };
	let mut path = BezPath::new();
	path.move_to((x - 3.5, y + lift));
	path.line_to((x, y - lift));
	path.line_to((x + 3.5, y + lift));
	cx.stroke(Shape::Path(path), width, colour);
}

impl<Msg: Clone + 'static> Widget<Msg> for RibbonButton<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let pad = f64::from(cx.theme().spacing.s2);
		let base = label_style(cx.text_style("ui-sm"));
		let caret = caret_room(self.kind);
		let text = self.label.resolve();
		match self.look {
			Look::Large => {
				let wrap = (!self.compact).then_some(LABEL_WRAP as f32);
				let label = cx.measure_text(&text, &base, wrap).width;
				Size::new(
					(label + 12.0 + caret).max(LARGE_MIN),
					if self.compact { LARGE.1 } else { LARGE.0 },
				)
			}
			Look::Small => {
				let label = cx.measure_text(&text, &base, None).width;
				Size::new(GLYPH.1 + label + pad * 3.0 + caret, SMALL)
			}
			Look::IconOnly => Size::new(self.side + caret, self.side),
			Look::File => {
				let bold = TextStyle {
					weight: 600,
					..base
				};
				let label = cx.measure_text(&text, &bold, None).width;
				Size::new(label + FILE_BUTTON.2 * 2.0, FILE_BUTTON.0)
			}
			Look::Segment { .. } => {
				let bold = TextStyle {
					weight: 700,
					..base
				};
				let label = cx.measure_text(&text, &bold, None).width;
				Size::new(label + SWITCH.4 * 2.0, SWITCH.2)
			}
			Look::Fold { .. } => Size::new(FOLD_SIDE, FOLD_SIDE),
			Look::Text => {
				let label = cx.measure_text(&text, &base, None).width;
				Size::new(label + SWITCH.4 * 2.0, FILE_BUTTON.0)
			}
		}
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let interaction = cx.interaction();
		let chrome = cx.theme().chrome.clone();
		let hover_strong = cx.theme().surface.hover_strong;
		let radius = match self.look {
			Look::Segment { .. } => SWITCH.3,
			Look::File | Look::Fold { .. } | Look::Text => FILE_BUTTON.1,
			_ => f64::from(cx.theme().radius.sm),
		};
		let faded = self.disabled || interaction.disabled;
		if faded {
			cx.push_layer(DISABLED);
		}
		let base = label_style(cx.text_style("ui-sm"));
		let lit = (interaction.hovered || interaction.pressed) && !self.disabled;
		let pressed_fill = chrome.accent.with_opacity(0.22);
		let (fill, ink) = match self.look {
			Look::File => (
				Some(control::lift(chrome.accent, interaction)),
				chrome.accent_contrast,
			),
			Look::Segment { chosen: true } => {
				(Some(cx.theme().surface.raised), chrome.text_primary)
			}
			Look::Segment { chosen: false } => (
				lit.then_some(chrome.control_bg_hover),
				chrome.text_secondary,
			),
			Look::Fold { .. } | Look::Text => (
				lit.then_some(chrome.control_bg_hover),
				chrome.text_secondary,
			),
			_ if self.active => (Some(pressed_fill), chrome.accent),
			_ if interaction.pressed && !self.disabled => (Some(hover_strong), chrome.text_primary),
			_ if lit => (Some(chrome.control_bg_hover), chrome.text_primary),
			_ => (None, chrome.text_primary),
		};
		if let Some(fill) = fill {
			cx.fill(Shape::rounded(rect, radius), fill);
		}
		match self.look {
			Look::Segment { chosen: true } => {
				// A raised option has a one pixel ring.
				let ring = chrome.border_subtle;
				cx.stroke(
					Shape::rounded(rect.inflate(-0.5, -0.5), radius - 0.5),
					1.0,
					ring,
				);
			}
			Look::Text => {
				let ring = chrome.border_subtle;
				cx.stroke(
					Shape::rounded(rect.inflate(-0.5, -0.5), radius - 0.5),
					1.0,
					ring,
				);
			}
			_ => {}
		}
		let caret = caret_room(self.kind);
		let text = self.label.resolve();
		match self.look {
			Look::Large => {
				let glyph_area =
					Rect::new(rect.x0, rect.y0 + 4.0, rect.x1, rect.y0 + 4.0 + GLYPH.0);
				if let Some(icon) = self.icon {
					draw_glyph(cx, icon, glyph_area, GLYPH.0, ink);
				}
				let width = (rect.width() - 4.0 - caret).max(1.0);
				let wrap = (!self.compact).then_some(width as f32);
				let size = cx.measure_text(&text, &base, wrap);
				let area = Rect::new(
					rect.x0 + 2.0,
					rect.y1 - 2.0 - size.height,
					rect.x1 - 2.0 - caret,
					rect.y1 - 2.0,
				);
				cx.draw_text(&text, &base, area, ink, TextAlign::Center);
			}
			Look::Small => {
				let pad = f64::from(cx.theme().spacing.s2);
				let glyph_area = Rect::new(
					rect.x0 + pad / 2.0,
					rect.y0,
					rect.x0 + pad / 2.0 + GLYPH.1 + 4.0,
					rect.y1,
				);
				if let Some(icon) = self.icon {
					draw_glyph(cx, icon, glyph_area, GLYPH.1, ink);
				}
				let area = Rect::new(
					glyph_area.x1 + 2.0,
					rect.y0,
					rect.x1 - pad / 2.0 - caret,
					rect.y1,
				);
				cx.draw_text(&text, &base, area, ink, TextAlign::Start);
			}
			Look::IconOnly => {
				let area = Rect::new(rect.x0, rect.y0, rect.x1 - caret, rect.y1);
				if let Some(icon) = self.icon {
					draw_glyph(cx, icon, area, GLYPH.2, ink);
				}
			}
			Look::File => {
				let bold = TextStyle {
					weight: 600,
					..base
				};
				cx.draw_text(&text, &bold, rect, ink, TextAlign::Center);
			}
			Look::Segment { chosen } => {
				let style = TextStyle {
					weight: if chosen { 700 } else { 500 },
					..base
				};
				cx.draw_text(&text, &style, rect, ink, TextAlign::Center);
			}
			Look::Text => cx.draw_text(&text, &base, rect, ink, TextAlign::Center),
			Look::Fold { folded } => draw_chevron(cx, rect, !folded, 1.5, ink),
		}
		if self.kind == ItemKind::Menu {
			let cx_x = rect.x1 - 7.0;
			let cy = match self.look {
				Look::Large => rect.y1 - 10.0,
				_ => (rect.y0 + rect.y1) / 2.0,
			};
			let mut path = BezPath::new();
			path.move_to((cx_x - 2.5, cy - 1.0));
			path.line_to((cx_x, cy + 1.5));
			path.line_to((cx_x + 2.5, cy - 1.0));
			cx.stroke(Shape::Path(path), 1.25, ink);
		}
		if faded {
			cx.pop_layer();
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		if self.tip.is_some() {
			Hover::handle(cx, event);
		}
		if self.disabled {
			return;
		}
		let activate = match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => {
				cx.consume();
				false
			}
			WidgetEvent::Click {
				button: PointerButton::Primary,
				..
			} => true,
			WidgetEvent::Key(key)
				if key.pressed
					&& !key.repeat && !key.modifiers.alt
					&& !key.modifiers.ctrl
					&& matches!(key.key, Key::Space | Key::Enter) =>
			{
				true
			}
			_ => false,
		};
		if activate {
			cx.consume();
			let event = match self.event {
				RibbonEvent::File { .. } => {
					let rect = cx.rect();
					let x = if cx.direction() == lintel_i18n::Direction::RightToLeft {
						rect.x1
					} else {
						rect.x0
					};
					RibbonEvent::File {
						x: x.round() as i32,
						y: (rect.y1 + 2.0).round() as i32,
					}
				}
				_ => self.event.clone(),
			};
			cx.emit((self.to_message)(event));
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(match self.look {
			Look::Segment { .. } => Role::RadioButton,
			_ => Role::Button,
		});
		node.set_label(self.label.resolve());
		node.add_action(Action::Click);
		match (&self.look, self.kind) {
			(Look::Segment { chosen }, _) => node.set_toggled(if *chosen {
				Toggled::True
			} else {
				Toggled::False
			}),
			(_, ItemKind::Toggle) => node.set_toggled(if self.active {
				Toggled::True
			} else {
				Toggled::False
			}),
			(_, ItemKind::Menu) => node.set_has_popup(HasPopup::Menu),
			_ => {}
		}
		if let Some(tip) = &self.tip {
			let spoken = tip.spoken();
			if !spoken.is_empty() {
				node.set_description(spoken);
			}
		}
		if self.disabled {
			node.set_disabled();
		}
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		!self.disabled
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		match self.look {
			Look::File | Look::Fold { .. } | Look::Text => FILE_BUTTON.1 as f32,
			Look::Segment { .. } => SWITCH.3 as f32,
			_ => theme.radius.sm,
		}
	}
}

// --- The tab strip --------------------------------------------------------------------------

/// The strip: it owns the focus and the keyboard, and holds the pills. It draws nothing of its
/// own, so the ribbon has one hairline, along its bottom.
struct TabList<Msg> {
	label: UiText,
	selected: usize,
	count: usize,
	to_message: ToMessage<Msg>,
}

impl<Msg: 'static> Widget<Msg> for TabList<Msg> {
	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let WidgetEvent::Key(key) = event else {
			return;
		};
		if !key.pressed || key.modifiers.ctrl || key.modifiers.alt || self.count == 0 {
			return;
		}
		let rtl = cx.direction() == lintel_i18n::Direction::RightToLeft;
		let (forward, backward) = if rtl {
			(Key::ArrowLeft, Key::ArrowRight)
		} else {
			(Key::ArrowRight, Key::ArrowLeft)
		};
		let target = if key.key == forward {
			(self.selected + 1 < self.count).then_some(self.selected + 1)
		} else if key.key == backward {
			self.selected.checked_sub(1)
		} else if key.key == Key::Home {
			Some(0)
		} else if key.key == Key::End {
			Some(self.count - 1)
		} else {
			return;
		};
		if let Some(target) = target.filter(|target| *target != self.selected) {
			cx.emit((self.to_message)(RibbonEvent::Tab(target)));
		}
		cx.consume();
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::TabList);
		node.set_label(self.label.resolve());
		node.set_orientation(accesskit::Orientation::Horizontal);
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, _theme: &Theme) -> f32 {
		TAB_PILL.1 as f32
	}
}

/// One tab: a 26 px pill with the tab's label.
struct Tab<Msg> {
	label: UiText,
	position: usize,
	count: usize,
	selected: bool,
	contextual: bool,
	to_message: ToMessage<Msg>,
}

impl<Msg: Clone + 'static> Widget<Msg> for Tab<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let style = TextStyle {
			weight: 600,
			..label_style(cx.text_style("ui-sm"))
		};
		let text = cx.measure_text(&self.label.resolve(), &style, None);
		Size::new(text.width + TAB_PILL.2 * 2.0, TAB_PILL.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let interaction = cx.interaction();
		let chrome = cx.theme().chrome.clone();
		let pill = Rect::new(rect.x0, rect.y0, rect.x1, rect.y1);
		let base = label_style(cx.text_style("ui-sm"));
		let (fill, ink, weight) = if self.selected {
			(Some(chrome.accent.with_opacity(0.20)), chrome.accent, 600)
		} else if interaction.hovered {
			(
				Some(chrome.control_bg),
				if self.contextual {
					chrome.accent
				} else {
					chrome.text_primary
				},
				base.weight,
			)
		} else {
			(
				None,
				if self.contextual {
					chrome.accent
				} else {
					chrome.text_secondary
				},
				base.weight,
			)
		};
		if let Some(fill) = fill {
			cx.fill(Shape::rounded(pill, TAB_PILL.1), fill);
		}
		let style = TextStyle { weight, ..base };
		cx.draw_text(&self.label.resolve(), &style, pill, ink, TextAlign::Center);
		if self.contextual {
			// A contextual tab is underlined in the accent, 5 px up from the pill's foot.
			cx.fill(
				Rect::new(pill.x0 + 10.0, pill.y1 - 5.0, pill.x1 - 10.0, pill.y1 - 3.0),
				chrome.accent,
			);
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => cx.consume(),
			WidgetEvent::Click {
				button: PointerButton::Primary,
				..
			} => {
				cx.emit((self.to_message)(RibbonEvent::Tab(self.position)));
				cx.consume();
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Tab);
		node.set_label(self.label.resolve());
		node.set_selected(self.selected);
		node.set_position_in_set(self.position + 1);
		node.set_size_of_set(self.count);
		node.add_action(Action::Click);
		Some(Access::new(node))
	}
}

// --- Frames ---------------------------------------------------------------------------------

/// The ribbon's ground and its one bottom hairline, and its accessible name.
struct Frame {
	label: UiText,
	role: Role,
}

impl<Msg: 'static> Widget<Msg> for Frame {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let (ground, line) = {
			let chrome = &cx.theme().chrome;
			(chrome.bg_chrome, chrome.border_subtle)
		};
		cx.fill(Shape::Rect(rect), ground);
		cx.fill(
			Shape::Rect(Rect::new(rect.x0, rect.y1 - 1.0, rect.x1, rect.y1)),
			line,
		);
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(self.role);
		node.set_label(self.label.resolve());
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// A named region the ribbon's panel is read as: the tab panel and the toolbar inside it.
struct Region {
	label: UiText,
	role: Role,
}

impl<Msg: 'static> Widget<Msg> for Region {
	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(self.role);
		node.set_label(self.label.resolve());
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// A group: a hairline at its end edge and its accessible name.
struct GroupFrame {
	label: UiText,
}

impl<Msg: 'static> Widget<Msg> for GroupFrame {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let line = cx.theme().chrome.border_subtle;
		let x = if cx.is_rtl() { rect.x0 } else { rect.x1 - 1.0 };
		cx.fill(
			Shape::Rect(Rect::new(x, rect.y0 + 4.0, x + 1.0, rect.y1 - 4.0)),
			line,
		);
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Group);
		node.set_label(self.label.resolve());
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// A group's label: 11 px, muted, centred at the bottom.
struct GroupLabel {
	label: UiText,
}

impl GroupLabel {
	fn style(base: TextStyle) -> TextStyle {
		TextStyle {
			weight: 400,
			..label_style(base)
		}
	}
}

impl<Msg: 'static> Widget<Msg> for GroupLabel {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let style = GroupLabel::style(cx.text_style("ui-xs"));
		let size = cx.measure_text(&self.label.resolve(), &style, None);
		Size::new(size.width, size.height + 2.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let style = GroupLabel::style(cx.text_style("ui-xs"));
		let colour = cx.theme().chrome.text_muted;
		cx.draw_text(
			&self.label.resolve(),
			&style,
			cx.rect(),
			colour,
			TextAlign::Center,
		);
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// The track behind the Easy and Expert options: a radio group named by `label`.
struct SwitchTrack {
	label: UiText,
}

impl<Msg: 'static> Widget<Msg> for SwitchTrack {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		let fill = cx.theme().chrome.control_bg;
		cx.fill(Shape::rounded(cx.rect(), SWITCH.1), fill);
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::RadioGroup);
		node.set_label(self.label.resolve());
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// A floating panel: the menu fill, a hairline and a shadow, for a drop-down and the folded
/// ribbon's panel.
struct Float;

impl<Msg: 'static> Widget<Msg> for Float {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		control::paint_float(cx, cx.rect(), 8.0);
	}
}

/// Empty space of a fixed width.
struct Gap;

impl<Msg: 'static> Widget<Msg> for Gap {
	fn hit_testable(&self) -> bool {
		false
	}
}

// --- The ribbon -----------------------------------------------------------------------------

/// How a group is shown, from the roomiest form to the tightest.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Fit {
	/// Every button as it is.
	Full,
	/// Small buttons without their labels.
	Icons,
	/// One large button that drops the group's contents.
	Folded,
	/// Under the More button.
	Moved,
}

/// The ribbon, ready to be turned into an [`Element`].
pub struct Ribbon<Msg> {
	model: RibbonModel,
	state: RibbonState,
	to_message: ToMessage<Msg>,
	end_slot: Option<Element<Msg>>,
}

impl<Msg: Clone + 'static> Ribbon<Msg> {
	/// A ribbon for `model` in `state`, wrapping each [`RibbonEvent`] with `to_message`.
	pub fn new(
		model: RibbonModel,
		state: &RibbonState,
		to_message: impl Fn(RibbonEvent) -> Msg + 'static,
	) -> Ribbon<Msg> {
		Ribbon {
			model,
			state: state.clone(),
			to_message: Rc::new(to_message),
			end_slot: None,
		}
	}

	/// An element at the end of the tab row, before the Easy and Expert switch: an update chip,
	/// say.
	pub fn end_slot(mut self, slot: impl Into<Element<Msg>>) -> Ribbon<Msg> {
		self.end_slot = Some(slot.into());
		self
	}

	fn compact(&self) -> bool {
		self.state.density == RibbonDensity::Compact
	}

	fn button(
		&self,
		look: Look,
		label: UiText,
		icon: Option<RibbonIcon>,
		event: RibbonEvent,
	) -> RibbonButton<Msg> {
		RibbonButton {
			look,
			label,
			icon,
			kind: ItemKind::Button,
			active: false,
			disabled: false,
			compact: self.compact(),
			side: 28.0,
			tip: None,
			event,
			to_message: Rc::clone(&self.to_message),
		}
	}

	/// `button` as an element, with its tooltip as its last child.
	fn with_tip(button: RibbonButton<Msg>) -> Element<Msg> {
		let tip = button.tip.clone();
		let element = Element::new(button).shrink(0.0);
		match tip {
			Some(tip) => element.child(tooltip::bubble(tip)),
			None => element,
		}
	}

	fn item_tip(item: &RibbonItem) -> TooltipContent {
		let mut tip = TooltipContent::new(item.label.clone());
		tip.shortcut = item.shortcut.clone();
		tip.description = item.description.clone();
		if item.disabled {
			tip.reason = item.reason.clone();
		}
		tip
	}

	fn item_button(&self, item: &RibbonItem, look: Look) -> Element<Msg> {
		let mut button = self.button(
			look,
			item.label.clone(),
			Some(item.icon),
			RibbonEvent::Command(item.id),
		);
		button.kind = item.kind;
		button.active = item.active;
		button.disabled = item.disabled;
		button.tip = Some(Ribbon::<Msg>::item_tip(item));
		Ribbon::with_tip(button)
	}

	fn shown<'a>(&self, group: &'a RibbonGroup) -> Vec<&'a RibbonItem> {
		group
			.items
			.iter()
			.filter(|item| self.state.mode == RibbonMode::Expert || !item.expert)
			.collect()
	}

	fn per_column(&self) -> usize {
		if self.compact() { 2 } else { 3 }
	}

	/// One group's buttons: large ones side by side, small ones in columns of three (two when
	/// compact). With `icons` the small ones have no labels, and when the whole ribbon is icons
	/// only, so do the large ones.
	fn group_items(&self, group: &RibbonGroup, icons: bool) -> Element<Msg> {
		let all_icons = self.state.icons_only;
		let mut cells: Vec<Element<Msg>> = Vec::new();
		let mut pending: Vec<Element<Msg>> = Vec::new();
		let flush = |pending: &mut Vec<Element<Msg>>, cells: &mut Vec<Element<Msg>>| {
			if !pending.is_empty() {
				cells.push(column(std::mem::take(pending)).align(Align::Stretch));
			}
		};
		for item in self.shown(group) {
			let large = item.size == ItemSize::Large && !all_icons;
			if large {
				flush(&mut pending, &mut cells);
				cells.push(self.item_button(item, Look::Large));
			} else {
				let look = if icons || all_icons {
					Look::IconOnly
				} else {
					Look::Small
				};
				pending.push(self.item_button(item, look));
				if pending.len() == self.per_column() {
					flush(&mut pending, &mut cells);
				}
			}
		}
		flush(&mut pending, &mut cells);
		row(cells).gap(Space::S1).align(Align::Start)
	}

	/// The widths of the cells `group` has in `fit`.
	fn cell_widths(&self, group: &RibbonGroup, icons: bool) -> Vec<f64> {
		let all_icons = self.state.icons_only;
		let mut widths = Vec::new();
		let mut column: Vec<f64> = Vec::new();
		let flush = |column: &mut Vec<f64>, widths: &mut Vec<f64>| {
			if !column.is_empty() {
				widths.push(column.drain(..).fold(0.0, f64::max));
			}
		};
		for item in self.shown(group) {
			let caret = caret_room(item.kind);
			let label = estimate(&item.label.resolve());
			if item.size == ItemSize::Large && !all_icons {
				flush(&mut column, &mut widths);
				let label = if self.compact() {
					label
				} else {
					label.min(LABEL_WRAP)
				};
				widths.push((label + 12.0 + caret).max(LARGE_MIN));
			} else {
				column.push(if icons || all_icons {
					28.0 + caret
				} else {
					GLYPH.1 + label + 24.0 + caret
				});
				if column.len() == self.per_column() {
					flush(&mut column, &mut widths);
				}
			}
		}
		flush(&mut column, &mut widths);
		widths
	}

	fn folded_width(group: &RibbonGroup) -> f64 {
		(estimate(&group.label.resolve()).min(LABEL_WRAP) + 12.0 + CARET).max(LARGE_MIN) + 16.0
	}

	fn group_width(&self, group: &RibbonGroup, fit: Fit) -> f64 {
		match fit {
			Fit::Moved => 0.0,
			Fit::Folded => Ribbon::<Msg>::folded_width(group),
			Fit::Full | Fit::Icons => {
				let cells = self.cell_widths(group, fit == Fit::Icons);
				let gaps = cells.len().saturating_sub(1) as f64 * 4.0;
				cells.iter().sum::<f64>() + gaps + 16.0
			}
		}
	}

	/// How each of `groups` is shown at the width the app gave, from the last group backwards:
	/// small buttons lose their labels, then groups fold into one button, then the last ones move
	/// under More. With no width everything is full.
	fn plan(&self, groups: &[&RibbonGroup]) -> Vec<Fit> {
		let mut fits = vec![Fit::Full; groups.len()];
		let Some(width) = self.state.width else {
			return fits;
		};
		let available = f64::from(width) - PANEL_PAD;
		let total = |fits: &[Fit]| -> f64 {
			let sum: f64 = groups
				.iter()
				.zip(fits)
				.map(|(group, fit)| self.group_width(group, *fit))
				.sum();
			if fits.contains(&Fit::Moved) {
				sum + MORE_WIDTH
			} else {
				sum
			}
		};
		for index in (0..groups.len()).rev() {
			if total(&fits) <= available {
				return fits;
			}
			let has_small = self
				.shown(groups[index])
				.iter()
				.any(|item| item.size == ItemSize::Small);
			if has_small && !self.state.icons_only {
				fits[index] = Fit::Icons;
			}
		}
		for index in (0..groups.len()).rev() {
			if total(&fits) <= available {
				return fits;
			}
			fits[index] = Fit::Folded;
		}
		for index in (1..groups.len()).rev() {
			if total(&fits) <= available {
				break;
			}
			fits[index] = Fit::Moved;
		}
		fits
	}

	/// A floating panel holding `content`, an overlay of the element it is a child of.
	fn flyout(&self, content: Element<Msg>, width: Option<f32>) -> Element<Msg> {
		let to_message = Rc::clone(&self.to_message);
		let mut panel = Element::new(Float).child(content.padding(Padding {
			start: Space::S2,
			end: Space::S2,
			top: Space::S1,
			bottom: Space::S1,
		}));
		if let Some(width) = width {
			panel = panel.max_width(Dim::Px(width));
		}
		panel.overlay(
			Overlay::new(Anchor::Parent {
				side: Side::Below,
				align: Place::Start,
			})
			.gap(2.0)
			.opener_toggles(true)
			.dismiss(move || to_message(RibbonEvent::Dismiss)),
		)
	}

	/// A group framed with its hairline and, when comfortable, its label.
	fn framed(&self, group: &RibbonGroup, body: Element<Msg>, labelled: bool) -> Element<Msg> {
		let mut parts = vec![body.grow(1.0)];
		if labelled && !self.compact() {
			parts.push(Element::new(GroupLabel {
				label: group.label.clone(),
			}));
		}
		Element::new(GroupFrame {
			label: group.label.clone(),
		})
		.child(
			column(parts)
				.align(Align::Stretch)
				.padding(Padding {
					start: Space::S2,
					end: Space::S2,
					top: Space::S1,
					bottom: Space::None,
				})
				.grow(1.0),
		)
	}

	/// The groups of `tab` that show in `mode`.
	fn groups_of<'a>(&self, tab: &'a RibbonTab) -> Vec<&'a RibbonGroup> {
		tab.groups
			.iter()
			.filter(|group| self.state.mode == RibbonMode::Expert || !group.expert)
			.collect()
	}

	/// The panel's groups, fitted to the width, and the More button when some moved.
	fn panel_row(&self, groups: &[&RibbonGroup]) -> Element<Msg> {
		let fits = self.plan(groups);
		let mut cells: Vec<Element<Msg>> = Vec::new();
		for (index, (group, fit)) in groups.iter().zip(&fits).enumerate() {
			match fit {
				Fit::Full => cells.push(self.framed(group, self.group_items(group, false), true)),
				Fit::Icons => cells.push(self.framed(group, self.group_items(group, true), true)),
				Fit::Folded => {
					let open = self.state.open == Some(Flyout::Group(index));
					let first = group
						.items
						.first()
						.map_or(RibbonIcon::Page, |item| item.icon);
					let mut button = self.button(
						Look::Large,
						group.label.clone(),
						Some(first),
						RibbonEvent::Flyout(Some(Flyout::Group(index))),
					);
					button.kind = ItemKind::Menu;
					button.active = open;
					let mut element = Element::new(button).shrink(0.0);
					if open {
						let content = self.group_items(group, false);
						element =
							element.child(self.flyout(content, self.state.width.map(|w| w - 16.0)));
					}
					cells.push(self.framed(group, row([element]).align(Align::Start), false));
				}
				Fit::Moved => {}
			}
		}
		if fits.contains(&Fit::Moved) {
			let open = self.state.open == Some(Flyout::More);
			let mut button = self.button(
				Look::Large,
				t(msg::RIBBON_MORE),
				Some(RibbonIcon::More),
				RibbonEvent::Flyout(Some(Flyout::More)),
			);
			button.active = open;
			button.tip = (!open).then(|| TooltipContent::new(t(msg::RIBBON_MORE)));
			let tip = button.tip.clone();
			let mut element = Element::new(button).shrink(0.0);
			if open {
				let moved: Vec<Element<Msg>> = groups
					.iter()
					.zip(&fits)
					.filter(|(_, fit)| **fit == Fit::Moved)
					.map(|(group, _)| self.framed(group, self.group_items(group, false), true))
					.collect();
				let content = row(moved)
					.align(Align::Stretch)
					.height(Dim::Px(self.panel_height() as f32));
				element = element.child(self.flyout(content, self.state.width.map(|w| w - 16.0)));
			} else if let Some(tip) = tip {
				element = element.child(tooltip::bubble(tip));
			}
			cells.push(element.align_self(Align::Center));
		}
		row(cells).align(Align::Stretch).padding(Padding {
			start: Space::S2,
			end: Space::S2,
			top: Space::None,
			bottom: Space::None,
		})
	}

	fn panel_height(&self) -> f64 {
		if self.compact() { PANEL.1 } else { PANEL.0 }
	}

	/// The panel for `tab`: a tab panel holding the toolbar of its groups.
	fn panel(&self, tab: &RibbonTab) -> Element<Msg> {
		let groups = self.groups_of(tab);
		let toolbar = Element::new(Region {
			label: tab.label.clone(),
			role: Role::Toolbar,
		})
		.child(self.panel_row(&groups).grow(1.0))
		.height(Dim::Px(self.panel_height() as f32));
		Element::new(Region {
			label: tab.label.clone(),
			role: Role::TabPanel,
		})
		.child(toolbar)
	}

	/// The segmented Easy and Expert switch.
	fn mode_switch(&self) -> Element<Msg> {
		let option = |mode: RibbonMode, label: UiText| -> Element<Msg> {
			Element::new(self.button(
				Look::Segment {
					chosen: self.state.mode == mode,
				},
				label,
				None,
				RibbonEvent::Mode(mode),
			))
			.shrink(0.0)
			.align_self(Align::Center)
		};
		let inset = || Element::new(Gap).width(Dim::Px(SWITCH.0 as f32));
		Element::new(SwitchTrack {
			label: t(msg::RIBBON_MODE_LABEL),
		})
		.child(
			row([
				inset(),
				option(RibbonMode::Easy, t(msg::RIBBON_EASY)),
				option(RibbonMode::Expert, t(msg::RIBBON_EXPERT)),
				inset(),
			])
			.align(Align::Center)
			.grow(1.0),
		)
		.height(Dim::Px((SWITCH.2 + SWITCH.0 * 2.0) as f32))
		.shrink(0.0)
		.align_self(Align::Center)
	}

	/// The fold chevron: Fizz's, at the end of the row.
	fn fold_button(&self) -> Element<Msg> {
		let folded = self.state.variant == RibbonVariant::Collapsed;
		let label = t(if folded {
			msg::RIBBON_UNFOLD
		} else {
			msg::RIBBON_FOLD
		});
		let mut button = self.button(
			Look::Fold { folded },
			label.clone(),
			None,
			RibbonEvent::Fold(!folded),
		);
		button.tip = Some(TooltipContent::new(label));
		Ribbon::with_tip(button).align_self(Align::Center)
	}

	fn header(
		&self,
		tabs_shown: &[&RibbonTab],
		tab: usize,
		slot: Option<Element<Msg>>,
	) -> Element<Msg> {
		let height = if self.compact() { TAB_ROW.1 } else { TAB_ROW.0 };
		let file = Ribbon::with_tip(self.button(
			Look::File,
			t(msg::RIBBON_FILE),
			None,
			RibbonEvent::File { x: 0, y: 0 },
		))
		.align_self(Align::Center);
		let count = tabs_shown.len();
		let pills = tabs_shown.iter().enumerate().map(|(position, tab_item)| {
			Element::new(Tab {
				label: tab_item.label.clone(),
				position,
				count,
				selected: position == tab,
				contextual: tab_item.contextual,
				to_message: Rc::clone(&self.to_message),
			})
			.key(position)
			.align_self(Align::Center)
		});
		let strip = Element::new(TabList {
			label: t(msg::RIBBON_TABS),
			selected: tab,
			count,
			to_message: Rc::clone(&self.to_message),
		})
		.children(pills)
		.align(Align::Center)
		.gap(Space::None);
		let mut cells = vec![file, strip.grow(1.0)];
		if self.state.variant == RibbonVariant::Simplified {
			// One row: the active tab's icon buttons sit between the tabs and the switch.
			let icons: Vec<Element<Msg>> = tabs_shown
				.get(tab)
				.into_iter()
				.flat_map(|tab| tab.groups.iter())
				.filter(|group| self.state.mode == RibbonMode::Expert || !group.expert)
				.flat_map(|group| self.shown(group))
				.map(|item| {
					self.item_button(item, Look::IconOnly)
						.align_self(Align::Center)
				})
				.collect();
			cells.insert(2, row(icons).gap(Space::S1).align(Align::Center));
		}
		cells.extend(slot);
		cells.push(self.mode_switch());
		if self.state.variant != RibbonVariant::Simplified {
			cells.push(self.fold_button());
		}
		row(cells)
			.gap(Space::S2)
			.align(Align::Center)
			.height(Dim::Px(height as f32))
			.padding(Padding {
				start: Space::S2,
				end: Space::S2,
				top: Space::None,
				bottom: Space::None,
			})
	}

	/// The panel a collapsed ribbon floats over the page, with its Pin button.
	fn floating_panel(&self, tab: &RibbonTab) -> Element<Msg> {
		let pin_tip = TooltipContent::new(t(msg::RIBBON_PIN_TIP));
		let mut pin = self.button(Look::Text, t(msg::RIBBON_PIN), None, RibbonEvent::Pin);
		pin.tip = Some(pin_tip);
		let pin = row([Ribbon::with_tip(pin)])
			.justify(Justify::End)
			.padding(Padding {
				start: Space::S2,
				end: Space::S2,
				top: Space::None,
				bottom: Space::S1,
			});
		let content = column([self.panel(tab), pin]).align(Align::Stretch);
		let mut panel = Element::new(Float).child(content);
		if let Some(width) = self.state.width {
			panel = panel.width(Dim::Px(width));
		}
		let to_message = Rc::clone(&self.to_message);
		panel.overlay(
			Overlay::new(Anchor::Parent {
				side: Side::Below,
				align: Place::Start,
			})
			.opener_toggles(true)
			.dismiss(move || to_message(RibbonEvent::Dismiss)),
		)
	}

	/// The ribbon as one element: its tab row and, under it, the panel when there is one.
	pub fn element(mut self) -> Element<Msg> {
		let visible = self.model.visible_tabs(&self.state);
		let tab = self.state.tab.min(visible.len().saturating_sub(1));
		let slot = self.end_slot.take();
		let mut header = self.header(&visible, tab, slot);
		let dropped = self.state.variant == RibbonVariant::Collapsed && self.state.dropped;
		if dropped
			&& !self.state.inline_panel
			&& let Some(tab) = visible.get(tab)
		{
			header = header.child(self.floating_panel(tab));
		}
		let mut rows = vec![header];
		let in_layout = match self.state.variant {
			RibbonVariant::Full => true,
			RibbonVariant::Collapsed => dropped && self.state.inline_panel,
			RibbonVariant::Simplified => false,
		};
		if in_layout && let Some(tab) = visible.get(tab) {
			rows.push(self.panel(tab));
		}
		Element::new(Frame {
			label: t(msg::RIBBON_LABEL),
			role: Role::Group,
		})
		.child(column(rows).align(Align::Stretch).grow(1.0))
	}
}

impl<Msg: Clone + 'static> From<Ribbon<Msg>> for Element<Msg> {
	fn from(ribbon: Ribbon<Msg>) -> Self {
		ribbon.element()
	}
}

// --- The classic toolbar --------------------------------------------------------------------

/// The classic toolbar: `groups` of 30 px icon buttons in one 44 px row, a hairline between groups. Each
/// button's accessible name is its label; the ids come back as [`RibbonEvent::Command`].
pub fn classic_toolbar<Msg: Clone + 'static>(
	groups: &[Vec<RibbonItem>],
	to_message: impl Fn(RibbonEvent) -> Msg + 'static,
) -> Element<Msg> {
	let to_message: ToMessage<Msg> = Rc::new(to_message);
	let cells: Vec<Element<Msg>> = groups
		.iter()
		.map(|items| {
			let buttons: Vec<Element<Msg>> = items
				.iter()
				.map(|item| {
					let tip = Ribbon::<Msg>::item_tip(item);
					Ribbon::with_tip(RibbonButton {
						look: Look::IconOnly,
						label: item.label.clone(),
						icon: Some(item.icon),
						kind: item.kind,
						active: item.active,
						disabled: item.disabled,
						compact: false,
						side: CLASSIC_BUTTON,
						tip: Some(tip),
						event: RibbonEvent::Command(item.id),
						to_message: Rc::clone(&to_message),
					})
				})
				.collect();
			Element::new(GroupFrame {
				label: t(msg::RIBBON_CLASSIC_GROUP),
			})
			.child(
				row(buttons)
					.gap(Space::S1)
					.align(Align::Center)
					.padding(Padding {
						start: Space::S1,
						end: Space::S2,
						top: Space::None,
						bottom: Space::None,
					}),
			)
		})
		.collect();
	Element::new(Frame {
		label: t(msg::RIBBON_CLASSIC_LABEL),
		role: Role::Toolbar,
	})
	.child(
		row(cells)
			.align(Align::Center)
			.justify(Justify::Start)
			.height(Dim::Px(CLASSIC_ROW as f32))
			.padding(Padding::all(Space::S2))
			.grow(1.0),
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_ribbon_icon_master_parses_inside_its_grid() {
		for icon in RibbonIcon::ALL {
			let bounds = peniko::kurbo::Shape::bounding_box(icon.path());
			assert!(
				bounds.x0 >= 0.0 && bounds.y0 >= 0.0 && bounds.x1 <= 16.0 && bounds.y1 <= 16.0,
				"{icon:?}: {bounds:?}"
			);
		}
	}

	#[test]
	fn choosing_the_chosen_tab_again_toggles_a_collapsed_panel() {
		let mut state = RibbonState::default();
		state.apply(&RibbonEvent::Tab(1));
		assert!(state.dropped && state.tab == 1);
		state.apply(&RibbonEvent::Tab(1));
		assert!(!state.dropped);
		state.apply(&RibbonEvent::Mode(RibbonMode::Expert));
		assert_eq!(state.mode, RibbonMode::Expert);
	}
}
