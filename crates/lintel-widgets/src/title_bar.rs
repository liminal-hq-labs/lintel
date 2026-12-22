// The title bar with its start, centre and end slots.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The title bar with its start, centre and end slots, ported from the shared chrome's `TitleBar`.
//!
//! - **Layout.** A three-column grid, `minmax(0, 1fr) auto minmax(0, 1fr)`, so the centre slot is
//!   exactly centred whatever the start and end slots hold. With [`TitleAlign::Start`] (the
//!   Windows convention) the columns are `auto 1fr auto` and the title follows the start group.
//! - **Window buttons.** The [`ButtonLayout`] puts [`window_controls`] on either side, in one of
//!   four [`ControlsStyle`]s.
//! - **Gestures.** A press on empty space that moves drags the window. A double click, a middle
//!   click and a right click run the configured [`TitlebarActions`]. Alt+Space opens the window
//!   menu.
//! - **Focus.** An unfocused window quiets the bar: the unfocused ground, a muted title and
//!   controls at the theme's unfocused opacity.
//!
//! The bar asks the window for what it does with [`Command::Window`], so it works on any shell.
//! When the right click is set to open the menu, the bar sends the message made by
//! [`TitleBar::on_window_menu`], and the app shows a [`WindowMenu`](crate::window_menu::WindowMenu);
//! without one it asks the desktop's own window menu where the shell has one.
//!
//! **Not done in this module.** The chrome's 120 ms transitions need a frame clock that core does
//! not have yet, so colour changes are instant. [`transition_ms`] is the duration a shell's clock
//! will use, which is zero under reduced motion.

use std::cell::Cell;
use std::time::{Duration, Instant};

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::event::{PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Rect, Size};
use lintel_core::layout::{Align, Dim, Justify, Space, Track, grid, row};
use lintel_core::task::Command;
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::UiText;
use lintel_scene::{RoundedRect, Shape};
use lintel_tokens::Theme;

use crate::control;
use crate::window_buttons::{
	ButtonLayout, ControlsState, ControlsStyle, Gesture, TitlebarAction, TitlebarActions,
	window_controls,
};

/// How far the pointer must move, in logical pixels, before a press on the bar starts a drag.
pub const DRAG_THRESHOLD: f64 = 4.0;

/// How long a second click may follow the first and still be a double click.
pub const DOUBLE_CLICK: Duration = Duration::from_millis(500);

/// How far apart two clicks may be, in logical pixels, and still be a double click.
pub const DOUBLE_CLICK_SLOP: f64 = 6.0;

/// Where the title sits.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum TitleAlign {
	/// Exactly centred in the bar, whatever the start and end slots hold.
	#[default]
	Center,
	/// Following the start group, as Windows places it.
	Start,
}

/// How long the chrome's colour transitions last: the theme's fast duration, or none when the
/// person has asked for reduced motion.
pub fn transition_ms(theme: &Theme, reduced_motion: bool) -> u32 {
	if reduced_motion {
		theme.motion.reduced().fast_ms
	} else {
		theme.motion.fast_ms
	}
}

/// What the Windows shell needs to know of the bar to make the caption: the maximise button's
/// box and the bar's height, in logical pixels. Built by [`TitleBar::metrics`].
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct BarMetrics {
	/// The bar's height.
	pub height: f64,
	/// One caption button's width.
	pub control_width: f64,
	/// How many caption buttons the bar draws on its trailing side.
	pub end_buttons: usize,
	/// How many it draws on its leading side.
	pub start_buttons: usize,
}

// --- The pieces -----------------------------------------------------------------------------

/// Gives the bar its height: the bar's cells are as tall as their tallest child.
struct Strut {
	style: ControlsStyle,
}

impl<Msg: 'static> Widget<Msg> for Strut {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(0.0, f64::from(self.style.bar_height(cx.theme())))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// The title and the subtitle after it, on one line.
struct TitleText {
	title: UiText,
	subtitle: Option<UiText>,
	align: TitleAlign,
	/// The widths measured last, so painting can place the text without a measurer.
	widths: Cell<(f32, f32)>,
	/// Whether the title is bold (macOS draws it so).
	bold: bool,
}

impl TitleText {
	fn title_style(&self, cx: &impl TextStyleSource) -> lintel_core::text_measure::TextStyle {
		let mut style = cx.style("ui-base");
		if self.bold {
			style.weight = 700;
		}
		style
	}
}

/// What a measuring or painting context offers: a named text style.
trait TextStyleSource {
	fn style(&self, token: &str) -> lintel_core::text_measure::TextStyle;
}

impl TextStyleSource for MeasureCx<'_> {
	fn style(&self, token: &str) -> lintel_core::text_measure::TextStyle {
		self.text_style(token)
	}
}

impl TextStyleSource for PaintCx<'_> {
	fn style(&self, token: &str) -> lintel_core::text_measure::TextStyle {
		self.text_style(token)
	}
}

impl TitleText {
	fn gap(theme: &Theme) -> f64 {
		f64::from(theme.spacing.s2)
	}
}

/// The room the start group's fixed parts take besides the strip, at a text scale of 1: the window
/// buttons and the app menu button, in logical pixels. It is one figure for every
/// [`ControlsStyle`], the largest case: three 46 px caption buttons (Windows) or three 20 px
/// traffic lights (macOS) at the start, or three 28 px round buttons with their gaps (GNOME), plus
/// the app menu button the app puts in the start slot. The bar cannot measure those at the moment
/// it decides, because it decides while the view is built, before layout, and the app menu
/// button is the app's own widget. A style that has its buttons at the end therefore collapses
/// the strip a little early, never late.
pub const QUICK_RESERVED_WIDTH: f64 = 190.0;
/// The room a bar with no title keeps beside the strip, at a text scale of 1.
pub const QUICK_SLACK_WIDTH: f64 = 60.0;
/// The room a start-aligned title keeps beside the strip, at a text scale of 1.
pub const QUICK_TITLE_WIDTH: f64 = 140.0;

/// How many ems of the title must fit beside a subtitle for the subtitle to stay.
const MIN_TITLE_EMS: f64 = 6.0;

impl<Msg: 'static> Widget<Msg> for TitleText {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let title_style = self.title_style(cx);
		let title = cx.measure_text(&self.title.resolve(), &title_style, None);
		let mut width = title.width;
		let mut height = title.height;
		let mut subtitle_width = 0.0;
		if let Some(subtitle) = &self.subtitle {
			let style = cx.text_style("ui-sm");
			let size = cx.measure_text(&subtitle.resolve(), &style, None);
			subtitle_width = size.width;
			width += TitleText::gap(cx.theme()) + size.width;
			height = height.max(size.height);
		}
		self.widths.set((title.width as f32, subtitle_width as f32));
		Size::new(width, height)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let focused = cx.window().focused;
		let rtl = cx.is_rtl();
		let (title_width, subtitle_width) = {
			let (title, subtitle) = self.widths.get();
			(f64::from(title), f64::from(subtitle))
		};
		let gap = TitleText::gap(cx.theme());
		let title_style = self.title_style(cx);
		let subtitle_style = cx.text_style("ui-sm");
		let total = if self.subtitle.is_some() {
			title_width + gap + subtitle_width
		} else {
			title_width
		};
		let fits = total <= rect.width();
		// What is drawn. A text that does not fit is cut at a character and ends in an ellipsis;
		// the subtitle goes first, and stays only while the title keeps room for a few
		// characters beside it.
		let mut title = self.title.resolve().to_string();
		let mut title_width = title_width;
		let mut subtitle = self.subtitle.as_ref().map(|subtitle| subtitle.resolve());
		if !fits {
			let beside = rect.width() - gap - subtitle_width;
			if subtitle.is_some() && beside >= f64::from(title_style.size) * MIN_TITLE_EMS {
				(title, title_width) = control::ellipsise(cx, &title, &title_style, beside);
			} else {
				subtitle = None;
				(title, title_width) = control::ellipsise(cx, &title, &title_style, rect.width());
			}
		}
		let total = match &subtitle {
			Some(_) => title_width + gap + subtitle_width,
			None => title_width,
		};
		// Where the text starts, as a distance in from the leading edge.
		let lead = if self.align == TitleAlign::Center {
			((rect.width() - total) / 2.0).max(0.0)
		} else {
			0.0
		};
		let span = |offset: f64, width: f64| -> Rect {
			// A little slack, so a width measured on its own never wraps when it is drawn.
			let width = width + 2.0;
			if rtl {
				Rect::new(rect.x1 - offset - width, rect.y0, rect.x1 - offset, rect.y1)
			} else {
				Rect::new(rect.x0 + offset, rect.y0, rect.x0 + offset + width, rect.y1)
			}
		};
		let (title_colour, subtitle_colour) = {
			let chrome = &cx.theme().chrome;
			if focused {
				(chrome.text_primary, chrome.text_muted)
			} else {
				(chrome.text_muted, chrome.text_muted)
			}
		};
		cx.draw_text(
			&title,
			&title_style,
			span(lead, title_width),
			title_colour,
			TextAlign::Start,
		);
		if let Some(subtitle) = subtitle {
			cx.draw_text(
				&subtitle,
				&subtitle_style,
				span(lead + title_width + gap, subtitle_width),
				subtitle_colour,
				TextAlign::Start,
			);
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Label);
		let mut text = self.title.resolve();
		if let Some(subtitle) = &self.subtitle {
			text.push(' ');
			text.push_str(&subtitle.resolve());
		}
		node.set_value(text);
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// What the bar remembers between events.
#[derive(Default)]
struct BarState {
	/// Where the primary button went down on the bar, until it comes up.
	press: Option<Point>,
	/// A drag started from that press, so its release is not a click.
	dragged: bool,
	/// The last primary click on empty space, for double clicks.
	last_click: Option<(Instant, Point)>,
}

/// The bar itself: its ground, its gestures and its accessible node.
struct TitleBarWidget<Msg> {
	style: ControlsStyle,
	actions: TitlebarActions,
	on_window_menu: Option<fn(Point) -> Msg>,
}

impl<Msg> TitleBarWidget<Msg> {
	/// Does what `action` says, for a gesture at `at`.
	fn perform(&self, cx: &mut EventCx<'_, Msg>, action: TitlebarAction, at: Point) {
		match action.performed() {
			TitlebarAction::ToggleMaximise if cx.window().resizable => {
				cx.command(Command::Window(WindowAction::ToggleMaximise));
			}
			TitlebarAction::Minimise => cx.command(Command::Window(WindowAction::Minimise)),
			TitlebarAction::Close => cx.command(Command::Window(WindowAction::Close)),
			TitlebarAction::Menu => match self.on_window_menu {
				Some(make) => cx.emit(make(at)),
				None => cx.command(Command::Window(WindowAction::ShowSystemMenu(at))),
			},
			_ => {}
		}
	}
}

impl<Msg: 'static> Widget<Msg> for TitleBarWidget<Msg> {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let window = cx.window();
		let (ground, border, radius) = {
			let theme = cx.theme();
			let ground = if window.focused {
				theme.chrome.bg_chrome
			} else {
				theme.chrome.bg_chrome_unfocused
			};
			let radius = if self.style.rounds_corners() && !window.maximised {
				f64::from(self.style.corner_radius(theme))
			} else {
				0.0
			};
			(ground, theme.chrome.border_subtle, radius)
		};
		let shape = if radius > 0.0 {
			Shape::RoundedRect(RoundedRect::new(
				rect.x0,
				rect.y0,
				rect.x1,
				rect.y1,
				(radius, radius, 0.0, 0.0),
			))
		} else {
			Shape::Rect(rect)
		};
		cx.fill(shape, ground);
		cx.fill(
			Shape::Rect(Rect::new(rect.x0, rect.y1 - 1.0, rect.x1, rect.y1)),
			border,
		);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown { pos, button } => {
				// Whatever is pressed here is empty space: the buttons and slots took their own.
				cx.consume();
				let state = cx.state_mut::<BarState>();
				if *button == PointerButton::Primary {
					state.press = Some(*pos);
					state.dragged = false;
				}
			}
			WidgetEvent::PointerMove { pos } => {
				let interaction = cx.interaction();
				let state = cx.state_mut::<BarState>();
				let Some(origin) = state.press else {
					return;
				};
				if !interaction.pressed || state.dragged {
					return;
				}
				let moved = ((pos.x - origin.x).powi(2) + (pos.y - origin.y).powi(2)).sqrt();
				if moved >= DRAG_THRESHOLD {
					state.dragged = true;
					state.last_click = None;
					cx.command(Command::Window(WindowAction::StartDragging));
					cx.consume();
				}
			}
			WidgetEvent::Click { pos, button } => {
				cx.consume();
				match button {
					PointerButton::Primary => {
						let now = Instant::now();
						let state = cx.state_mut::<BarState>();
						state.press = None;
						if std::mem::take(&mut state.dragged) {
							return;
						}
						let double = state.last_click.take().is_some_and(|(then, at)| {
							now.duration_since(then) <= DOUBLE_CLICK
								&& (at.x - pos.x).abs() <= DOUBLE_CLICK_SLOP
								&& (at.y - pos.y).abs() <= DOUBLE_CLICK_SLOP
						});
						if double {
							let action = self.actions.performed(Gesture::DoubleClick);
							self.perform(cx, action, *pos);
						} else {
							state.last_click = Some((now, *pos));
						}
					}
					PointerButton::Middle => {
						let action = self.actions.performed(Gesture::MiddleClick);
						self.perform(cx, action, *pos);
					}
					PointerButton::Secondary => {
						let action = self.actions.performed(Gesture::RightClick);
						self.perform(cx, action, *pos);
					}
				}
			}
			WidgetEvent::Key(key)
				if key.pressed
					&& key.modifiers.alt
					&& !key.modifiers.ctrl
					&& key.key == lintel_core::event::Key::Space =>
			{
				let rect = cx.rect();
				self.perform(cx, TitlebarAction::Menu, Point::new(rect.x0, rect.y1));
				cx.consume();
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		Some(Access::new(Node::new(Role::TitleBar)))
	}
}

// --- The builder ----------------------------------------------------------------------------

/// The title bar: build it, then turn it into an [`Element`] and put it at the top of the window.
pub struct TitleBar<Msg> {
	start: Option<Element<Msg>>,
	center: Option<Element<Msg>>,
	end: Option<Element<Msg>>,
	title: Option<UiText>,
	subtitle: Option<UiText>,
	quick: Option<crate::quick_actions::QuickActions<Msg>>,
	/// The bar's width and the text scale, for the strip's collapse.
	width: Option<f32>,
	text_scale: f32,
	style: ControlsStyle,
	/// The layout the app or the desktop gave; the style's own when there is none.
	layout: Option<ButtonLayout>,
	actions: TitlebarActions,
	align: TitleAlign,
	show_always_on_top: bool,
	state: ControlsState,
	reduced_motion: bool,
	on_always_on_top: Option<fn(bool) -> Msg>,
	on_window_menu: Option<fn(Point) -> Msg>,
}

impl<Msg: Clone + 'static> Default for TitleBar<Msg> {
	fn default() -> Self {
		TitleBar::new()
	}
}

impl<Msg: Clone + 'static> TitleBar<Msg> {
	/// A title bar with GNOME controls, the default button layout, a centred title and the default
	/// gestures, and nothing in its slots.
	pub fn new() -> TitleBar<Msg> {
		TitleBar {
			start: None,
			center: None,
			end: None,
			title: None,
			subtitle: None,
			quick: None,
			width: None,
			text_scale: 1.0,
			style: ControlsStyle::Gnome,
			layout: None,
			actions: TitlebarActions::default(),
			align: TitleAlign::Center,
			show_always_on_top: false,
			state: ControlsState::default(),
			reduced_motion: false,
			on_always_on_top: None,
			on_window_menu: None,
		}
	}

	/// The start slot: the app mark and the app menu button. It sits after any start-side window
	/// buttons.
	pub fn start(mut self, element: impl Into<Element<Msg>>) -> Self {
		self.start = Some(element.into());
		self
	}

	/// The centre slot, after the title when there is one.
	pub fn center(mut self, element: impl Into<Element<Msg>>) -> Self {
		self.center = Some(element.into());
		self
	}

	/// The end slot: the app's own actions, next to the end-side window buttons.
	pub fn end(mut self, element: impl Into<Element<Msg>>) -> Self {
		self.end = Some(element.into());
		self
	}

	/// The title, in the centre slot. Kept from before the names rule: it is
	/// [`instance_title`](TitleBar::instance_title) under its old name, so an app that already
	/// passes its document's name here keeps working.
	pub fn title(mut self, title: UiText) -> Self {
		self.title = Some(title);
		self
	}

	/// The name of what the window holds (the open document, scanner or project), in the centre
	/// slot. `None` leaves the centre empty: the app's own name belongs on the app menu button, and
	/// the window's title in the task bar falls back to it (`App::window_title`).
	pub fn instance_title(mut self, title: Option<UiText>) -> Self {
		self.title = title;
		self
	}

	/// The quick actions: a strip of icon buttons right of the app menu button, in the start
	/// group. It collapses when [`available_width`](TitleBar::available_width) says there is no
	/// room for it.
	pub fn quick_actions(mut self, actions: crate::quick_actions::QuickActions<Msg>) -> Self {
		self.quick = Some(actions);
		self
	}

	/// The window's logical width, from `App::width_changed`, so the bar can collapse its quick
	/// actions when there is no room. Without it the strip is always shown.
	pub fn available_width(mut self, width: f32) -> Self {
		self.width = Some(width);
		self
	}

	/// Whether the strip fits at `width` with text at `scale`: `width` is at least
	/// [`quick_actions_needed`](TitleBar::quick_actions_needed).
	pub fn quick_actions_fit(&self, width: f32, scale: f32) -> bool {
		f64::from(width) >= self.quick_actions_needed(scale)
	}

	/// The window width, in logical pixels, from which the strip stays, with text at `scale` (a
	/// scale under 1 counts as 1); `0` when there is no strip. This is an estimate from the
	/// constants [`QUICK_RESERVED_WIDTH`], [`QUICK_SLACK_WIDTH`] and [`QUICK_TITLE_WIDTH`] and the
	/// strip's own width, not a measurement (see [`QUICK_RESERVED_WIDTH`] for why). With a centred
	/// title it keeps the start group, buttons and strip, to under half the bar, so the title
	/// never meets it: twice the start group. A bar with no title keeps the start group and the
	/// slack; one with its title at the start keeps the start group and the title room.
	pub fn quick_actions_needed(&self, scale: f32) -> f64 {
		let Some(quick) = &self.quick else {
			return 0.0;
		};
		let scale = f64::from(scale.max(1.0));
		let reserved = (QUICK_RESERVED_WIDTH + quick.width()) * scale;
		match (self.align, self.title.is_some()) {
			(TitleAlign::Center, true) => reserved * 2.0,
			(TitleAlign::Center, false) => reserved + QUICK_SLACK_WIDTH * scale,
			(TitleAlign::Start, true) => reserved + QUICK_TITLE_WIDTH * scale,
			(TitleAlign::Start, false) => reserved,
		}
	}

	/// A quieter line after the title.
	pub fn subtitle(mut self, subtitle: UiText) -> Self {
		self.subtitle = Some(subtitle);
		self
	}

	/// How the window controls look.
	pub fn controls_style(mut self, style: ControlsStyle) -> Self {
		self.style = style;
		self
	}

	/// Which window buttons sit on each side.
	pub fn button_layout(mut self, layout: ButtonLayout) -> Self {
		self.layout = Some(layout);
		self
	}

	/// The layout in force: the one given, or the style's own (macOS has its lights at the start).
	fn effective_layout(&self) -> ButtonLayout {
		self.layout
			.clone()
			.unwrap_or_else(|| self.style.default_layout())
	}

	/// Takes the system's button layout, title bar actions and reduced motion from the
	/// appearance core reported (what an app keeps from `App::appearance_changed`). A setting the
	/// system did not give leaves what the bar already has.
	pub fn appearance(mut self, appearance: &lintel_core::appearance::Appearance) -> Self {
		if let Some(layout) = &appearance.button_layout {
			self.layout = Some(ButtonLayout::from_setting(layout));
		}
		if let Some(actions) = &appearance.titlebar_actions {
			self.actions = TitlebarActions::from_setting(actions);
		}
		self.reduced_motion = appearance.reduced_motion;
		self.text_scale = appearance.clamped_text_scale();
		self
	}

	/// What a double, middle and right click on empty space do.
	pub fn titlebar_actions(mut self, actions: TitlebarActions) -> Self {
		self.actions = actions;
		self
	}

	/// Where the title sits.
	pub fn title_align(mut self, align: TitleAlign) -> Self {
		self.align = align;
		self
	}

	/// Shows the always on top pin when the button layout has none.
	pub fn show_always_on_top(mut self, show: bool) -> Self {
		self.show_always_on_top = show;
		self
	}

	/// Whether the window is kept above the others, for the pin's look. The app keeps the flag; the
	/// pin sends [`on_always_on_top`](TitleBar::on_always_on_top) when it is pressed.
	pub fn always_on_top(mut self, on_top: bool) -> Self {
		self.state.always_on_top = on_top;
		self
	}

	/// Whether the window is maximised, for the maximise button's accessible name (Maximise or
	/// Restore). A hint only: the buttons read the window's own state from core, and so do their
	/// icons, so an app that sends core the shell's window events needs none.
	pub fn maximised(mut self, maximised: bool) -> Self {
		self.state.maximised = maximised;
		self
	}

	/// The person asked for reduced motion: [`TitleBar::transition_ms`] answers zero.
	pub fn reduced_motion(mut self, reduced: bool) -> Self {
		self.reduced_motion = reduced;
		self
	}

	/// The message sent, with the new value, when the always on top pin is pressed.
	pub fn on_always_on_top(mut self, make: fn(bool) -> Msg) -> Self {
		self.on_always_on_top = Some(make);
		self
	}

	/// The message sent, with the window point, when a gesture or Alt+Space asks for the window
	/// menu. The app then shows a [`WindowMenu`](crate::window_menu::WindowMenu) there.
	pub fn on_window_menu(mut self, make: fn(Point) -> Msg) -> Self {
		self.on_window_menu = Some(make);
		self
	}

	/// How long the colour transitions last under `theme`, which is zero under reduced motion.
	pub fn transition_ms(&self, theme: &Theme) -> u32 {
		transition_ms(theme, self.reduced_motion)
	}

	/// The bar's measures for a shell that makes the system caption from them.
	pub fn metrics(&self, theme: &Theme) -> BarMetrics {
		let (start, end) = self.effective_layout().drawn(self.show_always_on_top);
		let is_caption = |button: &&crate::window_buttons::ChromeButton| {
			matches!(
				button,
				crate::window_buttons::ChromeButton::Minimise
					| crate::window_buttons::ChromeButton::Maximise
					| crate::window_buttons::ChromeButton::Close
			)
		};
		BarMetrics {
			height: f64::from(self.style.bar_height(theme)),
			control_width: self.style.button_size(theme).width,
			end_buttons: end.iter().filter(is_caption).count(),
			start_buttons: start.iter().filter(is_caption).count(),
		}
	}

	fn into_element(mut self) -> Element<Msg> {
		let fits = self
			.width
			.is_none_or(|width| self.quick_actions_fit(width, self.text_scale));
		let quick = self.quick.take();
		let (start_buttons, end_buttons) = self.effective_layout().drawn(self.show_always_on_top);
		let style = self.style;
		let controls = |buttons: &[crate::window_buttons::ChromeButton]| {
			window_controls(style, buttons, self.state, self.on_always_on_top)
		};
		// Window buttons come last in the Tab order, whichever side they are drawn on.
		let start_controls = controls(&start_buttons).map(Element::tab_last);
		let end_controls = controls(&end_buttons).map(Element::tab_last);

		// A flush style gives the buttons the window's edge, so the bar pads that side by nothing.
		let flush = style.is_flush();
		let padding = lintel_core::layout::Padding {
			start: if flush && start_controls.is_some() {
				Space::None
			} else if style.is_mac() && start_controls.is_some() {
				// The 20 px light slots hold a 12 px disc: 4 + 4 puts it 8 px from the edge.
				Space::S1
			} else {
				Space::S2
			},
			end: if flush && end_controls.is_some() {
				Space::None
			} else {
				Space::S2
			},
			top: Space::None,
			bottom: Space::None,
		};

		let centred = |element: Element<Msg>| element.align_self(Align::Center).shrink(0.0);
		let mut start_group: Vec<Element<Msg>> = Vec::new();
		start_group.extend(start_controls);
		start_group.extend(self.start.map(centred));
		if let Some(quick) = quick {
			start_group.extend(quick.collapsed(!fits).element());
		}
		let mut end_group: Vec<Element<Msg>> = Vec::new();
		end_group.extend(self.end.map(centred));
		end_group.extend(end_controls);

		// The title and the app's own centre content sit in one row, after a strut that gives the
		// bar its height; the strut has no gap beside it, so it never moves the title.
		let mut centre_content: Vec<Element<Msg>> = Vec::new();
		if let Some(title) = self.title {
			centre_content.push(
				Element::new(TitleText {
					title,
					subtitle: self.subtitle,
					align: self.align,
					widths: Cell::new((0.0, 0.0)),
					bold: style.is_mac(),
				})
				.min_width(Dim::Px(0.0))
				.align_self(Align::Center),
			);
		}
		centre_content.extend(self.center.map(|element| element.align_self(Align::Center)));

		let centre_justify = match self.align {
			TitleAlign::Center => Justify::Center,
			TitleAlign::Start => Justify::Start,
		};
		let centre_group = vec![
			Element::new(Strut { style }),
			row(centre_content)
				.gap(Space::S2)
				.justify(centre_justify)
				.align(Align::Center)
				.min_width(Dim::Px(0.0)),
		];
		let groups = [
			row(start_group).gap(Space::S2).justify(Justify::Start),
			row(centre_group)
				.justify(centre_justify)
				.align(Align::Stretch)
				.min_width(Dim::Px(0.0)),
			row(end_group).gap(Space::S2).justify(Justify::End),
		];
		let tracks = match self.align {
			TitleAlign::Center => [Track::Fr(1.0), Track::Auto, Track::Fr(1.0)],
			TitleAlign::Start => [Track::Auto, Track::Fr(1.0), Track::Auto],
		};
		let cells = grid(tracks, groups)
			.padding(padding)
			.gap(Space::S2)
			.align(Align::Stretch)
			.grow(1.0)
			.min_width(Dim::Px(0.0));
		Element::new(TitleBarWidget {
			style,
			actions: self.actions,
			on_window_menu: self.on_window_menu,
		})
		.child(cells)
	}
}

impl<Msg: Clone + 'static> From<TitleBar<Msg>> for Element<Msg> {
	fn from(bar: TitleBar<Msg>) -> Self {
		bar.into_element()
	}
}

// --- Tests ----------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
	use super::*;
	use crate::window_buttons::ChromeButton;
	use lintel_tokens::ThemeId;

	#[test]
	fn reduced_motion_removes_the_transition_time() {
		let theme = Theme::load(ThemeId::Afterglow).expect("theme");
		assert_eq!(transition_ms(&theme, false), 120);
		assert_eq!(transition_ms(&theme, true), 0);
		let bar: TitleBar<()> = TitleBar::new().reduced_motion(true);
		assert_eq!(bar.transition_ms(&theme), 0);
	}

	/// A strip of `count` buttons in a bar with the given title settings.
	fn bar_with_strip(count: usize, align: TitleAlign, titled: bool) -> TitleBar<u8> {
		use crate::quick_actions::{QuickAction, QuickActions};
		use crate::ribbon::RibbonIcon;
		let actions = (0..count)
			.map(|_| {
				QuickAction::new(
					"a",
					UiText::data("A"), // check-i18n: allow
					RibbonIcon::Save,
					0_u8,
				)
			})
			.collect();
		let bar = TitleBar::new()
			.title_align(align)
			.quick_actions(QuickActions::new(
				UiText::data("Quick actions"), // check-i18n: allow
				actions,
			));
		bar.instance_title(titled.then(|| UiText::data("Doc"))) // check-i18n: allow
	}

	#[test]
	fn the_strip_needs_a_stated_width_and_flips_exactly_there() {
		// Three buttons are 3 * 28 + 2 * 2 = 88 px: the start group is 190 + 88 = 278.
		let cases = [
			(TitleAlign::Center, true, 556.0),
			(TitleAlign::Center, false, 338.0),
			(TitleAlign::Start, true, 418.0),
			(TitleAlign::Start, false, 278.0),
		];
		for style in ControlsStyle::ALL {
			for (align, titled, needed) in cases {
				let bar = bar_with_strip(3, align, titled).controls_style(style);
				assert_eq!(bar.quick_actions_needed(1.0), needed, "{style:?} {align:?}");
				assert!(bar.quick_actions_fit(needed as f32, 1.0));
				assert!(!bar.quick_actions_fit(needed as f32 - 1.0, 1.0));
			}
		}
	}

	#[test]
	fn the_needed_width_grows_with_the_text_scale_and_not_below_one() {
		let bar = bar_with_strip(3, TitleAlign::Center, true);
		assert_eq!(bar.quick_actions_needed(2.0), 1112.0);
		assert_eq!(bar.quick_actions_needed(0.5), 556.0);
		let none: TitleBar<u8> = TitleBar::new();
		assert_eq!(none.quick_actions_needed(2.0), 0.0);
		assert!(none.quick_actions_fit(0.0, 1.0), "no strip always fits");
	}

	#[test]
	fn the_metrics_count_the_caption_buttons_on_each_side() {
		let theme = Theme::load(ThemeId::Afterglow).expect("theme");
		let bar: TitleBar<()> = TitleBar::new()
			.controls_style(ControlsStyle::Win11)
			.show_always_on_top(true);
		let metrics = bar.metrics(&theme);
		assert_eq!(metrics.height, 40.0);
		assert_eq!(metrics.control_width, 46.0);
		assert_eq!(metrics.end_buttons, 3, "the pin is not a caption button");
		assert_eq!(metrics.start_buttons, 0);
		let left: TitleBar<()> = TitleBar::new().button_layout(ButtonLayout {
			start: vec![ChromeButton::Close],
			end: vec![ChromeButton::Maximise],
		});
		assert_eq!(left.metrics(&theme).start_buttons, 1);
	}
}
