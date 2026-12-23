// The window controls: minimise, maximise, close and the always on top pin, in four styles.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The window controls, ported from the shared chrome's `TitleBar`: minimise, maximise or
//! restore, close, and the always on top pin, drawn in one of four [`ControlsStyle`]s.
//!
//! This module also holds the chrome's model: [`ChromeButton`] and [`ButtonLayout`] say which
//! buttons sit on each side, [`TitlebarAction`] and [`TitlebarActions`] say what a double, middle
//! or right click on empty title bar space does, and [`icon`] draws the 16 px icons whose SVG
//! masters are in `assets/icons/`.
//!
//! The buttons ask the window for what they do with a [`Command::Window`], so they work on any
//! shell. Colours come from the theme's chrome roles (`--lic-*`) and sizes from the theme's window
//! metrics, except the Windows 11 button width, which is Windows' own 46 px.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::OnceLock;

use accesskit::{Action, Node, Role, Toggled};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Size};
use lintel_core::layout::{Align, Justify};
use lintel_core::task::Command;
use lintel_core::widget::{Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, Widget};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::{UiText, msg, t};
use lintel_scene::{BezPath, Shape};
use lintel_tokens::{Rgba, Theme};
use peniko::kurbo::{Affine, Vec2};

/// The side of an icon, in logical pixels: the grid the SVG masters are drawn on.
pub const ICON_SIZE: f64 = 16.0;

/// The width of a Windows 11 caption button: Windows' own 46 px, so the buttons match the system's
/// and the snap layouts flyout sits over our maximise button.
pub const WIN11_CONTROL_WIDTH: f32 = 46.0;

/// A Cinnamon (Mint-Y metacity) button slot: 32 by 30 px, holding an 18 px disc. From
/// `/usr/share/themes/Mint-Y/metacity-1/metacity-theme-3.xml` (`button_width`, `button_height`) and
/// `button-bg.svg` (a 9 px radius).
const CINNAMON_SLOT: (f64, f64) = (32.0, 30.0);
/// A Cinnamon title bar: the 30 px button and Mint-Y's 3 px title border above and below.
const CINNAMON_BAR_HEIGHT: f32 = 36.0;
/// A Windows 10 title bar and its caption buttons, approximate (the review's C6).
const WIN10_BAR_HEIGHT: f32 = 30.0;
/// The disc behind a Cinnamon glyph, in logical pixels.
const CINNAMON_DISC: f64 = 18.0;
/// A macOS traffic light's hit box: the 12 px disc and the 8 px between lights.
const MAC_SLOT: f64 = 20.0;
/// A traffic light's diameter (approximate).
const MAC_DISC: f64 = 12.0;
/// The height of macOS' unified title bar with a plain title; approximate, like every macOS figure
/// here (the review's C7 found no Apple page that states them).
pub const MAC_BAR_HEIGHT: f32 = 28.0;
/// The corner radius of a macOS window.
pub const MAC_RADIUS: f32 = 10.0;
/// Windows 10's close button hover fill, `#E81123`.
const WIN10_CLOSE: Rgba = Rgba::rgb(0xE8, 0x11, 0x23);

// --- The model ------------------------------------------------------------------------------

/// How the window controls look: the shared chrome's four, then Windows 10 and macOS (UIK-197).
/// Every style can be shown on every system; the desktop's own setting only picks the default.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum ControlsStyle {
	/// GNOME: round, low-contrast buttons, 2 px apart.
	#[default]
	Gnome,
	/// KDE: small rounded squares that touch, with no resting fill.
	Kde,
	/// Cinnamon (Mint-Y): 32 by 30 slots holding an 18 px disc, a green close disc at rest, thin
	/// 8 px glyphs, the buttons packed on the end side.
	Cinnamon,
	/// Windows 11: full-height caption buttons, 46 px wide, flush with the window edge.
	Win11,
	/// Windows 10: the same caption buttons with square glyphs and a brighter red close.
	Win10,
	/// macOS: three traffic lights at the start, 12 px discs 8 px apart, glyphs on hover.
	MacOs,
}

impl ControlsStyle {
	/// Every style, `gnome` first.
	pub const ALL: [ControlsStyle; 6] = [
		ControlsStyle::Gnome,
		ControlsStyle::Kde,
		ControlsStyle::Cinnamon,
		ControlsStyle::Win11,
		ControlsStyle::Win10,
		ControlsStyle::MacOs,
	];

	/// The name the chrome, a settings file and `--controls` use: `gnome`, `kde`, `cinnamon`,
	/// `win11`, `win10` or `macos`.
	pub const fn name(self) -> &'static str {
		match self {
			ControlsStyle::Gnome => "gnome",
			ControlsStyle::Kde => "kde",
			ControlsStyle::Cinnamon => "cinnamon",
			ControlsStyle::Win11 => "win11",
			ControlsStyle::Win10 => "win10",
			ControlsStyle::MacOs => "macos",
		}
	}

	/// The style a name stands for. `windows` is Windows 11 and `mac` is macOS.
	pub fn from_name(name: &str) -> Option<ControlsStyle> {
		let name = name.trim().to_ascii_lowercase();
		match name.as_str() {
			"windows" => return Some(ControlsStyle::Win11),
			"mac" => return Some(ControlsStyle::MacOs),
			_ => {}
		}
		ControlsStyle::ALL
			.into_iter()
			.find(|style| style.name() == name)
	}

	/// The buttons the style puts on each side by itself, used unless the app gives a layout or
	/// reads the desktop's: macOS has its lights at the start, in the order close, minimise, zoom.
	pub fn default_layout(self) -> ButtonLayout {
		match self {
			ControlsStyle::MacOs => ButtonLayout {
				start: vec![
					ChromeButton::Close,
					ChromeButton::Minimise,
					ChromeButton::Maximise,
				],
				end: Vec::new(),
			},
			_ => ButtonLayout::default(),
		}
	}

	/// The title bar's height: the theme's, except for macOS' unified bar (28 px, UIK-197).
	pub fn bar_height(self, theme: &Theme) -> f32 {
		match self {
			ControlsStyle::MacOs => MAC_BAR_HEIGHT,
			ControlsStyle::Cinnamon => CINNAMON_BAR_HEIGHT,
			ControlsStyle::Win10 => WIN10_BAR_HEIGHT,
			_ => theme.window.title_bar_height,
		}
	}

	/// Whether the title is dimmed when the window is not focused (macOS dims it; the others
	/// only dim their buttons).
	pub const fn dims_title(self) -> bool {
		matches!(self, ControlsStyle::MacOs)
	}

	/// Whether a hairline sits under the bar. All do; macOS draws it one pixel lighter.
	pub const fn is_mac(self) -> bool {
		matches!(self, ControlsStyle::MacOs)
	}

	/// One button's box: the theme's control size square, or Windows' 46 px by the title bar's
	/// height.
	pub fn button_size(self, theme: &Theme) -> Size {
		match self {
			ControlsStyle::Win11 => Size::new(
				f64::from(WIN11_CONTROL_WIDTH),
				f64::from(theme.window.title_bar_height),
			),
			ControlsStyle::Win10 => {
				Size::new(f64::from(WIN11_CONTROL_WIDTH), f64::from(WIN10_BAR_HEIGHT))
			}
			ControlsStyle::Cinnamon => Size::new(CINNAMON_SLOT.0, CINNAMON_SLOT.1),
			ControlsStyle::MacOs => Size::new(MAC_SLOT, MAC_SLOT),
			_ => Size::new(
				f64::from(theme.window.control_size),
				f64::from(theme.window.control_size),
			),
		}
	}

	/// The space between buttons: the theme's control gap, or none where the style packs them.
	pub fn gap(self, theme: &Theme) -> f32 {
		match self {
			ControlsStyle::Gnome => theme.window.control_gap,
			_ => 0.0,
		}
	}

	/// Whether the buttons reach the window's edge, so the title bar gives them no padding.
	pub const fn is_flush(self) -> bool {
		matches!(self, ControlsStyle::Win11 | ControlsStyle::Win10)
	}

	/// Whether the window's top corners are rounded by the app. Windows rounds its own (Windows
	/// 10 has square ones).
	pub const fn rounds_corners(self) -> bool {
		!matches!(self, ControlsStyle::Win11 | ControlsStyle::Win10)
	}

	/// The window corner radius, in logical pixels: the theme's, or macOS' 10.
	pub fn corner_radius(self, theme: &Theme) -> f32 {
		match self {
			ControlsStyle::MacOs => MAC_RADIUS,
			_ => theme.window.radius,
		}
	}
}

/// A window manager button token. The chrome draws the first four of the ones it knows and skips
/// the rest, as the shared chrome does.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ChromeButton {
	/// The app menu (the app puts its own widget in the start slot).
	AppMenu,
	/// The window menu.
	WindowMenu,
	/// Minimise.
	Minimise,
	/// Maximise or restore.
	Maximise,
	/// Close.
	Close,
	/// Always on top.
	KeepAbove,
	/// Always below.
	KeepBelow,
	/// Roll up.
	Shade,
	/// Show on every workspace.
	Stick,
	/// Help.
	Help,
}

impl ChromeButton {
	/// The token as GNOME's `button-layout` setting spells it.
	pub fn from_gnome(token: &str) -> Option<ChromeButton> {
		Some(match token.trim() {
			"appmenu" => ChromeButton::AppMenu,
			"menu" => ChromeButton::WindowMenu,
			"minimize" => ChromeButton::Minimise,
			"maximize" => ChromeButton::Maximise,
			"close" => ChromeButton::Close,
			"above" => ChromeButton::KeepAbove,
			"below" => ChromeButton::KeepBelow,
			"shade" => ChromeButton::Shade,
			"stick" => ChromeButton::Stick,
			_ => return None,
		})
	}

	/// The letter KDE's `kwinrc` spells it with (`ButtonsOnLeft` and `ButtonsOnRight`).
	pub fn from_kde(letter: char) -> Option<ChromeButton> {
		Some(match letter {
			'M' => ChromeButton::AppMenu,
			'N' => ChromeButton::WindowMenu,
			'I' => ChromeButton::Minimise,
			'A' => ChromeButton::Maximise,
			'X' => ChromeButton::Close,
			'F' => ChromeButton::KeepAbove,
			'B' => ChromeButton::KeepBelow,
			'L' => ChromeButton::Shade,
			'S' => ChromeButton::Stick,
			'H' => ChromeButton::Help,
			_ => return None,
		})
	}

	/// Whether the chrome draws this button itself.
	pub const fn is_drawn(self) -> bool {
		matches!(
			self,
			ChromeButton::Minimise
				| ChromeButton::Maximise
				| ChromeButton::Close
				| ChromeButton::KeepAbove
		)
	}
}

/// Which buttons sit on each side of the title bar, in reading order from the leading edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ButtonLayout {
	/// The leading side.
	pub start: Vec<ChromeButton>,
	/// The trailing side.
	pub end: Vec<ChromeButton>,
}

impl Default for ButtonLayout {
	fn default() -> Self {
		ButtonLayout {
			start: Vec::new(),
			end: vec![
				ChromeButton::Minimise,
				ChromeButton::Maximise,
				ChromeButton::Close,
			],
		}
	}
}

impl ButtonLayout {
	/// A layout from GNOME's `button-layout` setting, such as `appmenu:minimize,maximize,close`.
	/// Tokens it does not know are dropped; a value with no colon is all on the leading side.
	pub fn from_gnome(setting: &str) -> ButtonLayout {
		let (start, end) = setting.split_once(':').unwrap_or((setting, ""));
		let side = |text: &str| {
			text.split(',')
				.filter_map(ChromeButton::from_gnome)
				.collect()
		};
		ButtonLayout {
			start: side(start),
			end: side(end),
		}
	}

	/// A layout from `kwinrc`'s `ButtonsOnLeft` and `ButtonsOnRight` letters.
	pub fn from_kde(left: &str, right: &str) -> ButtonLayout {
		let side = |text: &str| text.chars().filter_map(ChromeButton::from_kde).collect();
		ButtonLayout {
			start: side(left),
			end: side(right),
		}
	}

	/// The layout the system reported in core's appearance.
	pub fn from_setting(setting: &lintel_core::appearance::ButtonLayoutSetting) -> ButtonLayout {
		use lintel_core::appearance::ButtonLayoutSetting;
		match setting {
			ButtonLayoutSetting::Gnome(text) => ButtonLayout::from_gnome(text),
			ButtonLayoutSetting::Kde { left, right } => ButtonLayout::from_kde(left, right),
		}
	}

	/// The buttons the chrome draws on a side, with the always on top pin placed where the layout
	/// says or, when `show_always_on_top` asks for it and the layout has none, before the first
	/// window button on the trailing side.
	pub fn drawn(&self, show_always_on_top: bool) -> (Vec<ChromeButton>, Vec<ChromeButton>) {
		let mut start: Vec<ChromeButton> = self.start.clone();
		let mut end: Vec<ChromeButton> = self.end.clone();
		let has_pin =
			start.contains(&ChromeButton::KeepAbove) || end.contains(&ChromeButton::KeepAbove);
		if show_always_on_top && !has_pin {
			let at = end
				.iter()
				.position(|button| {
					matches!(
						button,
						ChromeButton::Minimise | ChromeButton::Maximise | ChromeButton::Close
					)
				})
				.unwrap_or(end.len());
			end.insert(at, ChromeButton::KeepAbove);
		}
		start.retain(|button| button.is_drawn());
		end.retain(|button| button.is_drawn());
		(start, end)
	}
}

/// What a click or double click on empty title bar space can be set to do. The chrome performs
/// only five of them (see [`TitlebarAction::performed`]).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum TitlebarAction {
	/// Maximise, or restore.
	ToggleMaximise,
	/// Maximise or restore across the width only.
	ToggleMaximiseHorizontally,
	/// Maximise or restore down the height only.
	ToggleMaximiseVertically,
	/// Roll the window up to its title bar.
	ToggleShade,
	/// Minimise.
	Minimise,
	/// Lower below the other windows.
	Lower,
	/// Raise or lower.
	ToggleRaiseLower,
	/// Raise above the other windows.
	Raise,
	/// Show on every workspace, or on one.
	ToggleAllDesktops,
	/// Keep above, or stop.
	ToggleAbove,
	/// Fill the free space.
	Fill,
	/// Close.
	Close,
	/// Open the window menu.
	Menu,
	/// Nothing.
	None,
}

impl TitlebarAction {
	/// The action a desktop's setting spells, as `gsettings`, `kwinrc` and `xfconf` do. The names
	/// are the shared chrome's own, plus the GNOME words `toggle-maximize` and `minimize`.
	pub fn from_name(name: &str) -> Option<TitlebarAction> {
		Some(match name.trim() {
			"toggle-maximize" | "toggleMaximise" | "Maximize" | "maximize" => {
				TitlebarAction::ToggleMaximise
			}
			"toggle-maximize-horizontally" | "toggleMaximiseHorizontally" => {
				TitlebarAction::ToggleMaximiseHorizontally
			}
			"toggle-maximize-vertically" | "toggleMaximiseVertically" => {
				TitlebarAction::ToggleMaximiseVertically
			}
			"toggle-shade" | "toggleShade" | "Shade" => TitlebarAction::ToggleShade,
			"minimize" | "minimise" | "Minimize" => TitlebarAction::Minimise,
			"lower" | "Lower" => TitlebarAction::Lower,
			"toggle-raise-lower" | "toggleRaiseLower" => TitlebarAction::ToggleRaiseLower,
			"raise" | "Raise" => TitlebarAction::Raise,
			"toggle-all-desktops" | "toggleAllDesktops" => TitlebarAction::ToggleAllDesktops,
			"toggle-above" | "toggleAbove" => TitlebarAction::ToggleAbove,
			"fill" | "Fill" => TitlebarAction::Fill,
			"close" | "Close" => TitlebarAction::Close,
			"menu" | "Menu" => TitlebarAction::Menu,
			"none" | "Nothing" | "nothing" => TitlebarAction::None,
			_ => return None,
		})
	}

	/// The action the chrome will really run: itself if it can, `None` if the window has no way
	/// to (shade, lower, raise, one-way maximise, all desktops, keep above, fill).
	pub const fn performed(self) -> TitlebarAction {
		match self {
			TitlebarAction::ToggleMaximise
			| TitlebarAction::Minimise
			| TitlebarAction::Close
			| TitlebarAction::Menu
			| TitlebarAction::None => self,
			_ => TitlebarAction::None,
		}
	}
}

/// A gesture on empty title bar space.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Gesture {
	/// Two primary clicks close together.
	DoubleClick,
	/// A middle click.
	MiddleClick,
	/// A secondary click.
	RightClick,
}

/// What each gesture on empty title bar space does.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TitlebarActions {
	/// A double click.
	pub double_click: TitlebarAction,
	/// A middle click.
	pub middle_click: TitlebarAction,
	/// A right click.
	pub right_click: TitlebarAction,
}

impl Default for TitlebarActions {
	fn default() -> Self {
		TitlebarActions {
			double_click: TitlebarAction::ToggleMaximise,
			middle_click: TitlebarAction::None,
			right_click: TitlebarAction::Menu,
		}
	}
}

impl TitlebarActions {
	/// The actions the system reported in core's appearance. A name it does not know keeps that
	/// gesture's default.
	pub fn from_setting(
		setting: &lintel_core::appearance::TitlebarActionSetting,
	) -> TitlebarActions {
		let default = TitlebarActions::default();
		let read = |name: &str, fallback: TitlebarAction| {
			TitlebarAction::from_name(name).unwrap_or(fallback)
		};
		TitlebarActions {
			double_click: read(&setting.double_click, default.double_click),
			middle_click: read(&setting.middle_click, default.middle_click),
			right_click: read(&setting.right_click, default.right_click),
		}
	}

	/// What the chrome does for `gesture`: the configured action, or `None` if it cannot.
	pub fn performed(&self, gesture: Gesture) -> TitlebarAction {
		match gesture {
			Gesture::DoubleClick => self.double_click,
			Gesture::MiddleClick => self.middle_click,
			Gesture::RightClick => self.right_click,
		}
		.performed()
	}
}

// --- Icons ----------------------------------------------------------------------------------

/// A window icon, drawn from its SVG master in `assets/icons/`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Icon {
	/// A line.
	Minimise,
	/// A rounded square.
	Maximise,
	/// Two overlapping squares.
	Restore,
	/// A cross.
	Close,
	/// A pin.
	Pin,
	/// A tick.
	Check,
	/// A four-way arrow.
	Move,
	/// Windows' minimise: a 10 px line.
	SharpMinimise,
	/// Windows' maximise: a square outline.
	SharpMaximise,
	/// Windows' restore: two squares.
	SharpRestore,
	/// Windows' close: a thin cross.
	SharpClose,
	/// Cinnamon's minimise: an 8 px line.
	CompactMinimise,
	/// Cinnamon's maximise: a square outline.
	CompactMaximise,
	/// Cinnamon's restore: two squares.
	CompactRestore,
	/// Cinnamon's close: a thin cross.
	CompactClose,
	/// A traffic light's close glyph.
	TrafficClose,
	/// A traffic light's minimise glyph.
	TrafficMinimise,
	/// A traffic light's zoom glyph: two triangles pointing out.
	TrafficZoom,
	/// A traffic light's zoom glyph for a full size window: two triangles pointing in.
	TrafficUnzoom,
}

impl Icon {
	const ALL: [Icon; 19] = [
		Icon::Minimise,
		Icon::Maximise,
		Icon::Restore,
		Icon::Close,
		Icon::Pin,
		Icon::Check,
		Icon::Move,
		Icon::SharpMinimise,
		Icon::SharpMaximise,
		Icon::SharpRestore,
		Icon::SharpClose,
		Icon::CompactMinimise,
		Icon::CompactMaximise,
		Icon::CompactRestore,
		Icon::CompactClose,
		Icon::TrafficClose,
		Icon::TrafficMinimise,
		Icon::TrafficZoom,
		Icon::TrafficUnzoom,
	];

	/// The SVG master's text.
	const fn master(self) -> &'static str {
		match self {
			Icon::Minimise => include_str!("../../../assets/icons/window-minimise.svg"),
			Icon::Maximise => include_str!("../../../assets/icons/window-maximise.svg"),
			Icon::Restore => include_str!("../../../assets/icons/window-restore.svg"),
			Icon::Close => include_str!("../../../assets/icons/window-close.svg"),
			Icon::Pin => include_str!("../../../assets/icons/window-pin.svg"),
			Icon::Check => include_str!("../../../assets/icons/window-check.svg"),
			Icon::Move => include_str!("../../../assets/icons/window-move.svg"),
			Icon::SharpMinimise => include_str!("../../../assets/icons/window-minimise-sharp.svg"),
			Icon::SharpMaximise => include_str!("../../../assets/icons/window-maximise-sharp.svg"),
			Icon::SharpRestore => include_str!("../../../assets/icons/window-restore-sharp.svg"),
			Icon::SharpClose => include_str!("../../../assets/icons/window-close-sharp.svg"),
			Icon::CompactMinimise => {
				include_str!("../../../assets/icons/window-minimise-compact.svg")
			}
			Icon::CompactMaximise => {
				include_str!("../../../assets/icons/window-maximise-compact.svg")
			}
			Icon::CompactRestore => {
				include_str!("../../../assets/icons/window-restore-compact.svg")
			}
			Icon::CompactClose => include_str!("../../../assets/icons/window-close-compact.svg"),
			Icon::TrafficClose => include_str!("../../../assets/icons/window-close-traffic.svg"),
			Icon::TrafficMinimise => {
				include_str!("../../../assets/icons/window-minimise-traffic.svg")
			}
			Icon::TrafficZoom => include_str!("../../../assets/icons/window-zoom-traffic.svg"),
			Icon::TrafficUnzoom => include_str!("../../../assets/icons/window-unzoom-traffic.svg"),
		}
	}

	const fn index(self) -> usize {
		self as usize
	}

	/// The icon's path on its 16 px grid. Every `<path d="…">` in the master is joined into one.
	pub fn path(self) -> &'static BezPath {
		static PATHS: OnceLock<Vec<BezPath>> = OnceLock::new();
		&PATHS.get_or_init(|| {
			Icon::ALL
				.iter()
				.map(|icon| parse_master(icon.master()))
				.collect()
		})[self.index()]
	}
}

/// Reads every `d` attribute of the `<path>` elements in an SVG master into one path.
pub(crate) fn parse_master(svg: &str) -> BezPath {
	let mut path = BezPath::new();
	for element in svg.split("<path").skip(1) {
		let Some(rest) = element.split_once(" d=\"").map(|(_, rest)| rest) else {
			continue;
		};
		let Some((data, _)) = rest.split_once('"') else {
			continue;
		};
		match BezPath::from_svg(data) {
			Ok(parsed) => path.extend(parsed.elements().iter().copied()),
			Err(error) => panic!("an icon master has a bad path ({error}): {data}"),
		}
	}
	path
}

impl Icon {
	/// How the master is inked: the stroke width in its `stroke-width`, or `None` for a filled one.
	fn stroke_width(self) -> Option<f64> {
		match self {
			Icon::SharpMinimise
			| Icon::SharpMaximise
			| Icon::SharpRestore
			| Icon::SharpClose
			| Icon::CompactMinimise
			| Icon::CompactMaximise
			| Icon::CompactRestore
			| Icon::CompactClose => Some(1.0),
			Icon::TrafficClose | Icon::TrafficMinimise => Some(1.2),
			Icon::TrafficZoom | Icon::TrafficUnzoom => None,
			_ => Some(1.25),
		}
	}
}

/// Draws `icon` with its top left at `at` in `colour`: stroked at its master's width (1.25 px with
/// round caps for the rounded set, 1 px for Windows' and Cinnamon's), or filled where the master
/// is filled.
pub fn icon(cx: &mut PaintCx<'_>, icon: Icon, at: Point, colour: Rgba) {
	let mut path = icon.path().clone();
	path.apply_affine(Affine::translate(Vec2::new(at.x, at.y)));
	match icon.stroke_width() {
		Some(width) => cx.stroke(Shape::Path(path), width, colour),
		None => cx.fill(Shape::Path(path), colour),
	}
}

// --- The buttons ----------------------------------------------------------------------------

/// What a window button does.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Kind {
	Minimise,
	Maximise,
	Close,
	KeepAbove,
}

/// What the buttons know that the window has not told the widget tree.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ControlsState {
	/// The window is maximised. Used for the maximise button's accessible name only; the icon
	/// follows the window's own state while painting.
	pub maximised: bool,
	/// The window is kept above the others.
	pub always_on_top: bool,
}

/// One window button.
struct WindowButton<Msg> {
	kind: Kind,
	style: ControlsStyle,
	state: ControlsState,
	on_always_on_top: Option<fn(bool) -> Msg>,
	/// Whether the pointer is over the group the button is in, for macOS' glyphs.
	group_hover: Option<Rc<Cell<bool>>>,
}

impl<Msg> WindowButton<Msg> {
	/// The accessible name. The maximise button says Restore when the window is maximised, which
	/// core reports (`maximised` is a hint that still counts, for a host that sends no events).
	fn name(&self, window_maximised: bool) -> UiText {
		match self.kind {
			Kind::Minimise => t(msg::WINDOW_MINIMISE),
			Kind::Maximise if self.state.maximised || window_maximised => t(msg::WINDOW_RESTORE),
			Kind::Maximise => t(msg::WINDOW_MAXIMISE),
			Kind::Close => t(msg::COMMON_CLOSE),
			Kind::KeepAbove => t(msg::WINDOW_ALWAYS_ON_TOP),
		}
	}
}

impl<Msg> WindowButton<Msg> {
	/// Gnome, KDE, Windows 11 and Windows 10: a fill that appears on hover, and a glyph.
	fn paint_flat(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let interaction = cx.interaction();
		let window = cx.window();
		let chrome = cx.theme().chrome.clone();
		let hover_strong = cx.theme().surface.hover_strong;
		let unfocused_opacity = cx.theme().window.unfocused_control_opacity;
		let style = self.style;
		let is_close = self.kind == Kind::Close;
		let lit = interaction.hovered || interaction.pressed;

		// The resting, hover and pressed fills, and the glyph colour, per style.
		let rest = match style {
			ControlsStyle::Gnome => Some(chrome.control_bg),
			_ => None,
		};
		let mut fill = rest;
		let mut glyph = if window.focused {
			chrome.text_primary
		} else {
			chrome.text_muted
		};
		if self.kind == Kind::KeepAbove && self.state.always_on_top {
			glyph = chrome.accent;
		}
		if lit {
			fill = Some(if interaction.pressed {
				hover_strong
			} else {
				chrome.control_bg_hover
			});
			if is_close {
				let (background, foreground) = match style {
					ControlsStyle::Win11 => {
						(chrome.window_close_hover_bg, chrome.window_close_hover_fg)
					}
					ControlsStyle::Win10 => (WIN10_CLOSE, Rgba::rgb(255, 255, 255)),
					_ => (chrome.danger, chrome.danger_fg),
				};
				fill = Some(if interaction.pressed {
					background.mix(85.0, Rgba::rgb(0, 0, 0))
				} else {
					background
				});
				glyph = foreground;
			}
		}

		let faded = !window.focused;
		if faded {
			cx.push_layer(unfocused_opacity);
		}
		let shape = match style {
			ControlsStyle::Gnome => Shape::rounded(rect.inflate(-2.0, -2.0), 12.0),
			ControlsStyle::Kde => Shape::rounded(rect.inflate(-1.0, -1.0), 4.0),
			_ => Shape::Rect(rect),
		};
		if let Some(fill) = fill {
			cx.fill(shape.clone(), fill);
		}
		self.draw_glyph(cx, rect, glyph);
		if faded {
			cx.pop_layer();
		}
	}

	/// Cinnamon, as Mint-Y draws it: an 18 px disc behind a thin glyph. The close disc is the
	/// accent at rest (lighter on hover, darker pressed); the others show a disc only when lit.
	fn paint_cinnamon(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let interaction = cx.interaction();
		let window = cx.window();
		let chrome = cx.theme().chrome.clone();
		let hover_strong = cx.theme().surface.hover_strong;
		let unfocused_opacity = cx.theme().window.unfocused_control_opacity;
		let is_close = self.kind == Kind::Close;
		let centre = rect.center();
		let radius = CINNAMON_DISC / 2.0;
		let disc = Shape::rounded(
			peniko::kurbo::Rect::new(
				centre.x - radius,
				centre.y - radius,
				centre.x + radius,
				centre.y + radius,
			),
			radius,
		);
		let mut glyph = if window.focused {
			chrome.text_primary
		} else {
			chrome.text_muted
		};
		let mut fill = None;
		if is_close {
			let base = if window.focused {
				chrome.accent
			} else {
				chrome.text_muted
			};
			fill = Some(if interaction.pressed {
				base.mix(80.0, Rgba::rgb(0, 0, 0))
			} else if interaction.hovered {
				base.mix(88.0, Rgba::rgb(255, 255, 255))
			} else {
				base
			});
			glyph = chrome.accent_contrast;
		} else if interaction.pressed {
			fill = Some(hover_strong);
		} else if interaction.hovered {
			fill = Some(chrome.control_bg_hover);
		}
		if self.kind == Kind::KeepAbove && self.state.always_on_top {
			glyph = chrome.accent;
		}
		let faded = !window.focused;
		if faded {
			cx.push_layer(unfocused_opacity);
		}
		if let Some(fill) = fill {
			cx.fill(disc, fill);
		}
		self.draw_glyph(cx, rect, glyph);
		if faded {
			cx.pop_layer();
		}
	}

	/// A macOS traffic light: a 12 px disc, grey when the window is not focused and the pointer is
	/// not over the group, with its glyph only while the pointer is over the group.
	fn paint_traffic_light(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let interaction = cx.interaction();
		let window = cx.window();
		let chrome = cx.theme().chrome.clone();
		let over_group = self.group_hover.as_ref().is_some_and(|cell| cell.get())
			|| interaction.hovered
			|| interaction.focus_visible;
		let coloured = window.focused || over_group;
		let (base, rim, ink) = match self.kind {
			Kind::Close => (
				Rgba::rgb(0xFF, 0x5F, 0x57),
				Rgba::rgb(0xE2, 0x46, 0x3F),
				Rgba::rgb(0x4D, 0x00, 0x00),
			),
			Kind::Minimise => (
				Rgba::rgb(0xFE, 0xBC, 0x2E),
				Rgba::rgb(0xE1, 0xA1, 0x16),
				Rgba::rgb(0x6B, 0x3F, 0x00),
			),
			// The pin has no light of its own; it takes the zoom light's look.
			Kind::Maximise | Kind::KeepAbove => (
				Rgba::rgb(0x28, 0xC8, 0x40),
				Rgba::rgb(0x14, 0xAE, 0x2B),
				Rgba::rgb(0x00, 0x4D, 0x0A),
			),
		};
		let (mut fill, mut edge) = if coloured {
			(base, rim)
		} else {
			// Grey, drawn from the bar's own text colour so it suits every theme.
			let ground = chrome.bg_chrome_unfocused;
			(
				chrome.text_muted.mix(35.0, ground),
				chrome.text_muted.mix(50.0, ground),
			)
		};
		if interaction.pressed {
			fill = fill.mix(78.0, Rgba::rgb(0, 0, 0));
			edge = edge.mix(78.0, Rgba::rgb(0, 0, 0));
		}
		let centre = rect.center();
		let radius = MAC_DISC / 2.0;
		let disc = peniko::kurbo::Rect::new(
			centre.x - radius,
			centre.y - radius,
			centre.x + radius,
			centre.y + radius,
		);
		cx.fill(Shape::rounded(disc, radius), fill);
		cx.stroke(
			Shape::rounded(disc.inflate(-0.25, -0.25), radius - 0.25),
			0.5,
			edge,
		);
		if over_group && coloured {
			self.draw_glyph(cx, rect, ink);
		}
	}

	/// The glyph for this button in this style, centred in `rect`.
	fn draw_glyph(&self, cx: &mut PaintCx<'_>, rect: peniko::kurbo::Rect, colour: Rgba) {
		let maximised = cx.window().maximised;
		let which = match (self.style, self.kind) {
			(ControlsStyle::MacOs, Kind::Close) => Icon::TrafficClose,
			(ControlsStyle::MacOs, Kind::Minimise) => Icon::TrafficMinimise,
			(ControlsStyle::MacOs, Kind::Maximise | Kind::KeepAbove) if maximised => {
				Icon::TrafficUnzoom
			}
			(ControlsStyle::MacOs, Kind::Maximise | Kind::KeepAbove) => Icon::TrafficZoom,
			(_, Kind::KeepAbove) => Icon::Pin,
			(ControlsStyle::Win10, Kind::Minimise) => Icon::SharpMinimise,
			(ControlsStyle::Win10, Kind::Maximise) if maximised => Icon::SharpRestore,
			(ControlsStyle::Win10, Kind::Maximise) => Icon::SharpMaximise,
			(ControlsStyle::Win10, Kind::Close) => Icon::SharpClose,
			(ControlsStyle::Cinnamon, Kind::Minimise) => Icon::CompactMinimise,
			(ControlsStyle::Cinnamon, Kind::Maximise) if maximised => Icon::CompactRestore,
			(ControlsStyle::Cinnamon, Kind::Maximise) => Icon::CompactMaximise,
			(ControlsStyle::Cinnamon, Kind::Close) => Icon::CompactClose,
			(_, Kind::Minimise) => Icon::Minimise,
			(_, Kind::Maximise) if maximised => Icon::Restore,
			(_, Kind::Maximise) => Icon::Maximise,
			(_, Kind::Close) => Icon::Close,
		};
		let at = Point::new(
			(rect.x0 + rect.x1) / 2.0 - ICON_SIZE / 2.0,
			(rect.y0 + rect.y1) / 2.0 - ICON_SIZE / 2.0,
		);
		icon(cx, which, at, colour);
	}
}

impl<Msg: Clone + 'static> Widget<Msg> for WindowButton<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		self.style.button_size(cx.theme())
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		match self.style {
			ControlsStyle::MacOs => self.paint_traffic_light(cx),
			ControlsStyle::Cinnamon => self.paint_cinnamon(cx),
			_ => self.paint_flat(cx),
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let activate = match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => {
				// Taking the press earns the release and the click, and keeps the title bar from
				// starting a drag.
				cx.consume();
				false
			}
			WidgetEvent::Click {
				button: PointerButton::Primary,
				..
			} => true,
			// Alt+Space belongs to the window menu: a button takes the plain keys only.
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
		if !activate {
			return;
		}
		cx.consume();
		match self.kind {
			Kind::Minimise => cx.command(Command::Window(WindowAction::Minimise)),
			Kind::Maximise => cx.command(Command::Window(WindowAction::ToggleMaximise)),
			Kind::Close => cx.command(Command::Window(WindowAction::Close)),
			Kind::KeepAbove => {
				let next = !self.state.always_on_top;
				cx.command(Command::Window(WindowAction::SetAlwaysOnTop(next)));
				if let Some(make) = self.on_always_on_top {
					cx.emit(make(next));
				}
			}
		}
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Button);
		node.set_label(self.name(cx.window().maximised).resolve());
		node.add_action(Action::Click);
		if self.kind == Kind::KeepAbove {
			node.set_toggled(if self.state.always_on_top {
				Toggled::True
			} else {
				Toggled::False
			});
		}
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		match self.style {
			ControlsStyle::Gnome => theme.window.control_size / 2.0,
			ControlsStyle::Kde => 4.0,
			ControlsStyle::Cinnamon => 9.0,
			ControlsStyle::Win11 | ControlsStyle::Win10 => 0.0,
			ControlsStyle::MacOs => 10.0,
		}
	}
}

/// The space between two buttons: the style's gap, with nothing to hit or to read.
struct Gap {
	style: ControlsStyle,
}

impl<Msg: 'static> Widget<Msg> for Gap {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(f64::from(self.style.gap(cx.theme())), 0.0)
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// The group of buttons on one side of the title bar. For macOS it also tells its lights whether
/// the pointer is anywhere over the group, since all three show their glyphs together.
struct ControlsGroup {
	hover: Option<Rc<Cell<bool>>>,
}

impl<Msg: 'static> Widget<Msg> for ControlsGroup {
	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let Some(cell) = &self.hover else {
			return;
		};
		let over = match event {
			WidgetEvent::PointerEnter => true,
			WidgetEvent::PointerLeave => false,
			_ => return,
		};
		cell.set(over);
		cx.request_repaint();
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Group);
		node.set_label(t(msg::WINDOW_CONTROLS).resolve());
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// The row of window buttons for one side of the title bar: `buttons` in `style`, or nothing when
/// none of them is one the chrome draws.
///
/// `state` says whether the window is maximised (for the maximise button's name) and whether it is
/// kept on top (for the pin). `on_always_on_top` is sent the new value when the pin is pressed,
/// beside the command that sets it, so the app can keep the flag for the next view.
pub fn window_controls<Msg: Clone + 'static>(
	style: ControlsStyle,
	buttons: &[ChromeButton],
	state: ControlsState,
	on_always_on_top: Option<fn(bool) -> Msg>,
) -> Option<Element<Msg>> {
	let mut children: Vec<Element<Msg>> = Vec::new();
	let group_hover = style.is_mac().then(|| Rc::new(Cell::new(false)));
	for button in buttons {
		let kind = match button {
			ChromeButton::Minimise => Kind::Minimise,
			ChromeButton::Maximise => Kind::Maximise,
			ChromeButton::Close => Kind::Close,
			ChromeButton::KeepAbove => Kind::KeepAbove,
			_ => continue,
		};
		if !children.is_empty() && style.gap_is_visible() {
			children.push(Element::new(Gap { style }));
		}
		let element = Element::new(WindowButton {
			kind,
			style,
			state,
			on_always_on_top,
			group_hover: group_hover.clone(),
		})
		.shrink(0.0);
		children.push(match kind {
			Kind::Maximise => element.needs_resizable(),
			_ => element,
		});
	}
	if children.is_empty() {
		return None;
	}
	let align = if style.is_flush() {
		Align::Stretch
	} else {
		Align::Center
	};
	Some(
		Element::new(ControlsGroup { hover: group_hover })
			.children(children)
			.align(align)
			.justify(Justify::Start)
			.shrink(0.0),
	)
}

impl ControlsStyle {
	/// Whether the style keeps any space between buttons.
	const fn gap_is_visible(self) -> bool {
		matches!(self, ControlsStyle::Gnome)
	}
}

// --- Tests ----------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
	use super::*;
	use lintel_tokens::ThemeId;

	#[test]
	fn the_four_styles_have_their_names_and_sizes() {
		let theme = Theme::load(ThemeId::Afterglow).expect("theme");
		assert_eq!(
			ControlsStyle::from_name("win11"),
			Some(ControlsStyle::Win11)
		);
		assert_eq!(
			ControlsStyle::from_name("GNOME"),
			Some(ControlsStyle::Gnome)
		);
		assert_eq!(ControlsStyle::from_name("mac"), Some(ControlsStyle::MacOs));
		assert_eq!(
			ControlsStyle::from_name("windows"),
			Some(ControlsStyle::Win11)
		);
		assert_eq!(ControlsStyle::from_name("beos"), None);
		for style in ControlsStyle::ALL {
			assert_eq!(ControlsStyle::from_name(style.name()), Some(style));
		}
		assert_eq!(
			ControlsStyle::Cinnamon.button_size(&theme),
			Size::new(32.0, 30.0)
		);
		assert_eq!(ControlsStyle::MacOs.bar_height(&theme), 28.0);
		assert_eq!(ControlsStyle::MacOs.default_layout().start.len(), 3);
		assert!(ControlsStyle::MacOs.default_layout().end.is_empty());
		assert_eq!(
			ControlsStyle::Gnome.button_size(&theme),
			Size::new(28.0, 28.0)
		);
		assert_eq!(
			ControlsStyle::Win11.button_size(&theme),
			Size::new(46.0, 40.0)
		);
		assert_eq!(ControlsStyle::Gnome.gap(&theme), 2.0);
		assert_eq!(ControlsStyle::Kde.gap(&theme), 0.0);
		assert_eq!(ControlsStyle::Win11.gap(&theme), 0.0);
		assert!(ControlsStyle::Win11.is_flush());
		assert!(!ControlsStyle::Win11.rounds_corners());
	}

	#[test]
	fn a_gnome_button_layout_setting_is_read_by_side() {
		let layout = ButtonLayout::from_gnome("appmenu:minimize,maximize,close");
		assert_eq!(layout.start, [ChromeButton::AppMenu]);
		assert_eq!(
			layout.end,
			[
				ChromeButton::Minimise,
				ChromeButton::Maximise,
				ChromeButton::Close
			]
		);
		let left = ButtonLayout::from_gnome("close,minimize,maximize:");
		assert_eq!(left.start.len(), 3);
		assert!(left.end.is_empty());
		assert_eq!(
			ButtonLayout::from_gnome("sparkle:close").end,
			[ChromeButton::Close]
		);
	}

	#[test]
	fn a_kde_setting_is_read_by_letter() {
		let layout = ButtonLayout::from_kde("MS", "IAX");
		assert_eq!(layout.start, [ChromeButton::AppMenu, ChromeButton::Stick]);
		assert_eq!(layout.end.len(), 3);
		assert_eq!(layout.end[2], ChromeButton::Close);
	}

	#[test]
	fn only_the_buttons_the_chrome_draws_are_kept_and_the_pin_goes_before_the_window_buttons() {
		let layout = ButtonLayout::from_gnome("appmenu,shade:below,minimize,close");
		let (start, end) = layout.drawn(true);
		assert!(start.is_empty());
		assert_eq!(
			end,
			[
				ChromeButton::KeepAbove,
				ChromeButton::Minimise,
				ChromeButton::Close
			]
		);
		let (_, plain) = layout.drawn(false);
		assert_eq!(plain, [ChromeButton::Minimise, ChromeButton::Close]);
		// A pin the layout names stays where it is.
		let named = ButtonLayout::from_gnome(":minimize,above,close");
		assert_eq!(
			named.drawn(true).1,
			[
				ChromeButton::Minimise,
				ChromeButton::KeepAbove,
				ChromeButton::Close
			]
		);
	}

	#[test]
	fn the_chrome_performs_five_actions_and_treats_the_rest_as_none() {
		let actions = TitlebarActions::default();
		assert_eq!(
			actions.performed(Gesture::DoubleClick),
			TitlebarAction::ToggleMaximise
		);
		assert_eq!(
			actions.performed(Gesture::MiddleClick),
			TitlebarAction::None
		);
		assert_eq!(actions.performed(Gesture::RightClick), TitlebarAction::Menu);
		let odd = TitlebarActions {
			double_click: TitlebarAction::ToggleShade,
			middle_click: TitlebarAction::Lower,
			right_click: TitlebarAction::Minimise,
		};
		assert_eq!(odd.performed(Gesture::DoubleClick), TitlebarAction::None);
		assert_eq!(odd.performed(Gesture::MiddleClick), TitlebarAction::None);
		assert_eq!(odd.performed(Gesture::RightClick), TitlebarAction::Minimise);
		assert_eq!(
			TitlebarAction::from_name("toggle-maximize"),
			Some(TitlebarAction::ToggleMaximise)
		);
		assert_eq!(TitlebarAction::from_name("sing"), None);
	}

	#[test]
	fn every_icon_master_parses_to_a_path_inside_its_grid() {
		for icon in Icon::ALL {
			let path = icon.path();
			assert!(!path.elements().is_empty(), "{icon:?} has a path");
			let bounds = peniko::kurbo::Shape::bounding_box(path);
			assert!(
				bounds.x0 >= 0.0
					&& bounds.y0 >= 0.0
					&& bounds.x1 <= ICON_SIZE
					&& bounds.y1 <= ICON_SIZE,
				"{icon:?} stays on the 16 px grid: {bounds:?}"
			);
		}
	}

	#[test]
	fn the_restore_icon_has_two_shapes() {
		let moves = |icon: Icon| {
			icon.path()
				.elements()
				.iter()
				.filter(|element| matches!(element, peniko::kurbo::PathEl::MoveTo(_)))
				.count()
		};
		assert_eq!(moves(Icon::Restore), 2);
		assert_eq!(moves(Icon::Maximise), 1);
		assert_eq!(moves(Icon::Close), 2);
	}
}
