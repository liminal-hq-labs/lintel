// The Liminal HQ ribbon: tabs of grouped commands, and the classic one-row toolbar.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Liminal HQ ribbon, after Folio's `@liminal-hq/folio-ribbon` (UIK-200).
//!
//! A [`RibbonModel`] is tabs of groups of items. [`Ribbon`] draws an accent **File** button, the
//! tab strip, an Easy and Expert switch and, under them, the active tab's groups: a hairline after
//! each, a quiet label at the bottom, large buttons (a 22 px glyph over a label) and small ones
//! (14 px glyph and label, three to a column). The app owns the state ([`RibbonState`]) and
//! applies the [`RibbonEvent`]s the ribbon sends, as it does a menu's state.
//!
//! - **Variants.** `Full` shows tabs and panel; `Simplified` is one row of tabs and the active
//!   tab's icon buttons; `Collapsed` shows the tabs only until a tab is clicked, which drops the
//!   panel in the layout below the tabs (Folio floats it over the page; here it is in the flow,
//!   and there is no Pin).
//! - **Density.** `Comfortable` is a 32 px tab row and a 102 px panel with group labels; `Compact`
//!   28 and 60 px and none.
//! - **Easy and Expert.** Items and groups marked `expert` show only in Expert. Contextual tabs
//!   show only while the app lists their ids in [`RibbonState::contextual`].
//! - **Toggles and menus.** A toggle's state is the item's `active`, which the app keeps; a menu
//!   item shows a caret and reports its id so the app can open a menu.
//! - **Classic toolbar.** [`classic_toolbar`] draws the same items as one 44 px row of icon
//!   buttons in groups.
//!
//! **Keyboard.** The tab strip is one Tab stop: Left, Right, Home and End move between tabs
//! (UIK-tabs). Tab leaves it for the File button, the panel's buttons in reading order and the
//! mode switch; Enter and Space press a button. **Not built:** the select, stepper and colour
//! swatch controls, dense row clusters, folding groups to fit, tooltips, Alt key tips, the Pin
//! and Esc-to-the-tab. Sizes and colours come from the theme (`chrome` roles, `spacing`, `radius`);
//! the heights are Folio's (102, 60, 58, 48 and 44) as named constants; the tab row is 40 and 34 px, not
//! Folio's 32 and 28, because the shared tab strip needs that much.

use std::rc::Rc;
use std::sync::OnceLock;

use accesskit::{Action, HasPopup, Node, Role, Toggled};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Rect, Size};
use lintel_core::layout::{Align, Dim, Justify, Padding, Space, column, row};
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::{UiText, msg, t};
use lintel_scene::{BezPath, Shape};
use lintel_tokens::Theme;
use peniko::kurbo::{Affine, Vec2};

use crate::control;
use crate::tabs::{TabItem, tabs, tabs_reselecting};

/// The tab row's height, comfortable and compact: Folio's 32 and 28 plus the room the shared tab
/// strip's own padding and underline need.
const TAB_ROW: (f64, f64) = (40.0, 34.0);
/// The panel's height, comfortable and compact.
const PANEL: (f64, f64) = (102.0, 60.0);
/// A large button's height, comfortable and compact.
const LARGE: (f64, f64) = (58.0, 48.0);
/// A small button's height.
const SMALL: f64 = 26.0;
/// The classic toolbar's row and its buttons.
const CLASSIC_ROW: f64 = 44.0;
const CLASSIC_BUTTON: f64 = 28.0;
/// The glyph sizes: large, small and icon only.
const GLYPH: (f64, f64, f64) = (22.0, 14.0, 16.0);
/// The narrowest a large button gets.
const LARGE_MIN: f64 = 52.0;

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
}

impl RibbonIcon {
	const ALL: [RibbonIcon; 17] = [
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
		}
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
		}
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

/// What the ribbon reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RibbonEvent {
	/// A tab was chosen (a position among the visible tabs).
	Tab(usize),
	/// The mode switch changed.
	Mode(RibbonMode),
	/// The File button was pressed: the app opens its menu.
	File,
	/// An item was used.
	Command(&'static str),
}

/// The app's part of the ribbon: apply every [`RibbonEvent`] with [`RibbonState::apply`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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
}

impl RibbonState {
	/// Applies an event the ribbon sent. Choosing the tab already chosen drops or lifts a
	/// collapsed ribbon's panel. [`RibbonEvent::File`] and [`RibbonEvent::Command`] are the app's.
	pub fn apply(&mut self, event: &RibbonEvent) {
		match event {
			RibbonEvent::Tab(tab) => {
				self.dropped = if *tab == self.tab {
					!self.dropped
				} else {
					true
				};
				self.tab = *tab;
			}
			RibbonEvent::Mode(mode) => self.mode = *mode,
			RibbonEvent::File | RibbonEvent::Command(_) => {}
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

// --- The button -----------------------------------------------------------------------------

type ToMessage<Msg> = Rc<dyn Fn(RibbonEvent) -> Msg>;

/// What a button is for, which decides how it is drawn.
#[derive(Clone, Debug, PartialEq)]
enum Look {
	/// A large item button.
	Large,
	/// A small item button.
	Small,
	/// An item button with no label (simplified and classic).
	IconOnly,
	/// The accent File button.
	File,
	/// One side of the Easy and Expert switch.
	Segment { chosen: bool },
}

struct RibbonButton<Msg> {
	look: Look,
	label: UiText,
	icon: Option<RibbonIcon>,
	kind: ItemKind,
	active: bool,
	disabled: bool,
	compact: bool,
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

impl<Msg: Clone + 'static> Widget<Msg> for RibbonButton<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let pad = f64::from(cx.theme().spacing.s2);
		let style = cx.text_style("ui-sm");
		let label = cx.measure_text(&self.label.resolve(), &style, None).width;
		let caret = if self.kind == ItemKind::Menu {
			10.0
		} else {
			0.0
		};
		let (large, compact_large) = (LARGE.0, LARGE.1);
		match self.look {
			Look::Large => Size::new(
				(label + pad * 1.5 + caret).max(LARGE_MIN),
				if self.compact { compact_large } else { large },
			),
			Look::Small => Size::new(GLYPH.1 + label + pad * 3.0 + caret, SMALL),
			Look::IconOnly => Size::new(CLASSIC_BUTTON + caret, CLASSIC_BUTTON),
			Look::File => Size::new(
				label + pad * 3.0,
				if self.compact { TAB_ROW.1 } else { TAB_ROW.0 } - 8.0,
			),
			Look::Segment { .. } => Size::new(label + pad * 2.5, 22.0),
		}
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let interaction = cx.interaction();
		let chrome = cx.theme().chrome.clone();
		let hover_strong = cx.theme().surface.hover_strong;
		let radius = f64::from(cx.theme().radius.sm);
		let opened = control::begin(cx);
		let style = cx.text_style("ui-sm");
		let lit = interaction.hovered || interaction.pressed;
		let (fill, ink) = match self.look {
			Look::File => (
				Some(control::lift(chrome.accent, interaction)),
				chrome.accent_contrast,
			),
			Look::Segment { chosen: true } => (Some(cx.theme().surface.raised), chrome.accent),
			Look::Segment { chosen: false } => (
				lit.then_some(chrome.control_bg_hover),
				chrome.text_secondary,
			),
			_ if self.active => (Some(chrome.accent_soft), chrome.accent),
			_ if interaction.pressed => (Some(hover_strong), chrome.text_primary),
			_ if interaction.hovered => (Some(chrome.control_bg_hover), chrome.text_primary),
			_ => (None, chrome.text_primary),
		};
		if let Some(fill) = fill {
			cx.fill(Shape::rounded(rect, radius), fill);
		}
		let caret_room = if self.kind == ItemKind::Menu {
			10.0
		} else {
			0.0
		};
		match self.look {
			Look::Large => {
				let glyph_area =
					Rect::new(rect.x0, rect.y0 + 4.0, rect.x1, rect.y0 + 4.0 + GLYPH.0);
				if let Some(icon) = self.icon {
					draw_glyph(cx, icon, glyph_area, GLYPH.0, ink);
				}
				let text = Rect::new(rect.x0, rect.y1 - 18.0, rect.x1 - caret_room, rect.y1 - 2.0);
				cx.draw_text(&self.label.resolve(), &style, text, ink, TextAlign::Center);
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
				let text = Rect::new(
					glyph_area.x1 + 2.0,
					rect.y0,
					rect.x1 - pad / 2.0 - caret_room,
					rect.y1,
				);
				cx.draw_text(&self.label.resolve(), &style, text, ink, TextAlign::Start);
			}
			Look::IconOnly => {
				let area = Rect::new(rect.x0, rect.y0, rect.x1 - caret_room, rect.y1);
				if let Some(icon) = self.icon {
					draw_glyph(cx, icon, area, GLYPH.2, ink);
				}
			}
			Look::File | Look::Segment { .. } => {
				cx.draw_text(&self.label.resolve(), &style, rect, ink, TextAlign::Center);
			}
		}
		if self.kind == ItemKind::Menu {
			let cx_x = rect.x1 - 7.0;
			let cy = match self.look {
				Look::Large => rect.y1 - 10.0,
				_ => (rect.y0 + rect.y1) / 2.0,
			};
			let mut caret = BezPath::new();
			caret.move_to((cx_x - 2.5, cy - 1.0));
			caret.line_to((cx_x, cy + 1.5));
			caret.line_to((cx_x + 2.5, cy - 1.0));
			cx.stroke(Shape::Path(caret), 1.25, ink);
		}
		control::end(cx, opened);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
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
			cx.emit((self.to_message)(self.event.clone()));
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(match (&self.look, self.kind) {
			(Look::Segment { .. }, _) => Role::RadioButton,
			(_, ItemKind::Toggle) => Role::Button,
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
		if self.disabled {
			node.set_disabled();
		}
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		!self.disabled
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.sm
	}
}

// --- Frames ---------------------------------------------------------------------------------

/// The ribbon's ground and bottom hairline, and its accessible name.
struct Frame {
	label: UiText,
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
		let mut node = Node::new(Role::Toolbar);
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

/// A group's label, drawn quietly at the bottom.
struct GroupLabel {
	label: UiText,
}

impl<Msg: 'static> Widget<Msg> for GroupLabel {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let style = cx.text_style("ui-sm");
		let size = cx.measure_text(&self.label.resolve(), &style, None);
		Size::new(size.width, size.height + 2.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let style = cx.text_style("ui-sm");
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

// --- The ribbon -----------------------------------------------------------------------------

/// The ribbon, ready to be turned into an [`Element`].
pub struct Ribbon<Msg> {
	model: RibbonModel,
	state: RibbonState,
	to_message: ToMessage<Msg>,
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
		}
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
			event,
			to_message: Rc::clone(&self.to_message),
		}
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
		Element::new(button).shrink(0.0)
	}

	fn shown<'a>(&self, group: &'a RibbonGroup) -> Vec<&'a RibbonItem> {
		group
			.items
			.iter()
			.filter(|item| self.state.mode == RibbonMode::Expert || !item.expert)
			.collect()
	}

	/// One group's buttons: large ones side by side, small ones in columns of three (two when
	/// compact).
	fn group_items(&self, group: &RibbonGroup) -> Element<Msg> {
		let per_column = if self.compact() { 2 } else { 3 };
		let mut cells: Vec<Element<Msg>> = Vec::new();
		let mut pending: Vec<Element<Msg>> = Vec::new();
		let flush = |pending: &mut Vec<Element<Msg>>, cells: &mut Vec<Element<Msg>>| {
			if !pending.is_empty() {
				cells.push(column(std::mem::take(pending)).align(Align::Stretch));
			}
		};
		for item in self.shown(group) {
			match item.size {
				ItemSize::Large => {
					flush(&mut pending, &mut cells);
					cells.push(self.item_button(item, Look::Large));
				}
				ItemSize::Small => {
					pending.push(self.item_button(item, Look::Small));
					if pending.len() == per_column {
						flush(&mut pending, &mut cells);
					}
				}
			}
		}
		flush(&mut pending, &mut cells);
		row(cells).gap(Space::S1).align(Align::Start)
	}

	fn panel(&self, tab: &RibbonTab) -> Element<Msg> {
		let height = if self.compact() { PANEL.1 } else { PANEL.0 };
		let groups: Vec<Element<Msg>> = tab
			.groups
			.iter()
			.filter(|group| self.state.mode == RibbonMode::Expert || !group.expert)
			.map(|group| {
				let mut parts = vec![self.group_items(group).grow(1.0)];
				if !self.compact() {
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
			})
			.collect();
		row(groups)
			.align(Align::Stretch)
			.height(Dim::Px(height as f32))
			.padding(Padding {
				start: Space::S2,
				end: Space::S2,
				top: Space::None,
				bottom: Space::None,
			})
	}

	fn header(&self, tabs_shown: &[&RibbonTab], tab: usize) -> Element<Msg> {
		let height = if self.compact() { TAB_ROW.1 } else { TAB_ROW.0 };
		let file =
			Element::new(self.button(Look::File, t(msg::RIBBON_FILE), None, RibbonEvent::File))
				.shrink(0.0)
				.align_self(Align::Center);
		let to_message = Rc::clone(&self.to_message);
		let make_tabs = if self.state.variant == RibbonVariant::Collapsed {
			tabs_reselecting::<Msg>
		} else {
			tabs::<Msg>
		};
		let strip = make_tabs(
			t(msg::RIBBON_TABS),
			tabs_shown.iter().map(|tab| TabItem::new(tab.label.clone())),
			tab,
			move |position| to_message(RibbonEvent::Tab(position)),
		);
		let mode = row([
			Element::new(self.button(
				Look::Segment {
					chosen: self.state.mode == RibbonMode::Easy,
				},
				t(msg::RIBBON_EASY),
				None,
				RibbonEvent::Mode(RibbonMode::Easy),
			))
			.shrink(0.0),
			Element::new(self.button(
				Look::Segment {
					chosen: self.state.mode == RibbonMode::Expert,
				},
				t(msg::RIBBON_EXPERT),
				None,
				RibbonEvent::Mode(RibbonMode::Expert),
			))
			.shrink(0.0),
		])
		.gap(Space::None)
		.align(Align::Center)
		.align_self(Align::Center);
		let mut cells = vec![file, strip.grow(1.0), mode];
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

	/// The ribbon as one element: its tab row and, under it, the panel when there is one.
	pub fn element(self) -> Element<Msg> {
		let visible = self.model.visible_tabs(&self.state);
		let tab = self.state.tab.min(visible.len().saturating_sub(1));
		let mut rows = vec![self.header(&visible, tab)];
		let panel_shown = match self.state.variant {
			RibbonVariant::Full => true,
			RibbonVariant::Simplified => false,
			RibbonVariant::Collapsed => self.state.dropped,
		};
		if panel_shown && let Some(tab) = visible.get(tab) {
			rows.push(self.panel(tab));
		}
		Element::new(Frame {
			label: t(msg::RIBBON_LABEL),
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

/// The classic toolbar: `groups` of icon buttons in one 44 px row, a hairline between groups. Each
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
					Element::new(RibbonButton {
						look: Look::IconOnly,
						label: item.label.clone(),
						icon: Some(item.icon),
						kind: item.kind,
						active: item.active,
						disabled: item.disabled,
						compact: false,
						event: RibbonEvent::Command(item.id),
						to_message: Rc::clone(&to_message),
					})
					.shrink(0.0)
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
