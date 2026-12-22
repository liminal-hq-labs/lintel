// The button: primary, secondary, danger and ghost.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The button: primary, secondary, danger and ghost.
//!
//! Core's reference `Button` has three looks and is the pattern widgets copy; this is the
//! toolkit's button, with the fourth. `ButtonKind` from core converts to [`ButtonVariant`], so
//! code written against the reference moves over with a `.into()`.
//!
//! A button sends its message when it is clicked, or when Space or Enter is pressed on it. Pressing
//! Space or Enter on a disabled button does nothing, because core does not deliver events to a
//! disabled element.
//!
//! Three additions serve a tool strip (UIK-330 to UIK-336):
//!
//! - **A glyph.** [`Button::icon`] puts a 16 px glyph from the ribbon's set before the label, tinted with
//!   it; [`Button::icon_only`] is a 28 px square holding only the glyph, with the label as its
//!   accessible name (wrap it in [`tooltip`](crate::tooltip::tooltip) to show the name).
//! - **A pressed state.** [`Button::toggled`] makes the button a toggle: it reports its state to
//!   assistive technology and, while on, is drawn as the segmented switch's chosen option is.
//! - **Holding.** [`Button::on_hold`] sends `start` when the button goes down by the pointer or Space and
//!   `end` when it comes up, when the pointer leaves while it is down, or when it loses the focus. The
//!   button looks pressed meanwhile. Repeated presses are ignored and Enter still clicks.

use accesskit::{Action, Node, Role, Toggled};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Rect, Size};
use lintel_core::reference::ButtonKind;
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::{Rgba, Theme};
use peniko::kurbo::{Affine, Vec2};

use crate::control::{self, HAIRLINE};
use crate::ribbon::RibbonIcon;

/// The side of the glyph in a button, in logical pixels.
const GLYPH: f64 = 16.0;
/// The side of an icon-only button.
const ICON_ONLY: f64 = 28.0;

/// How a button looks.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
	/// Accent fill: the one main action.
	Primary,
	/// An outline: the usual action.
	#[default]
	Secondary,
	/// Danger fill: a destructive action.
	Danger,
	/// No fill and no outline until hovered: a quiet action.
	Ghost,
}

impl From<ButtonKind> for ButtonVariant {
	fn from(kind: ButtonKind) -> Self {
		match kind {
			ButtonKind::Primary => ButtonVariant::Primary,
			ButtonKind::Secondary => ButtonVariant::Secondary,
			ButtonKind::Danger => ButtonVariant::Danger,
		}
	}
}

/// A push button.
#[derive(Clone, Debug, PartialEq)]
pub struct Button<Msg> {
	label: UiText,
	name: Option<UiText>,
	variant: ButtonVariant,
	invalid: bool,
	on_press: Option<Msg>,
	icon: Option<(RibbonIcon, bool)>,
	toggled: Option<bool>,
	hold: Option<(Msg, Msg)>,
	default: bool,
	mnemonic: Option<char>,
}

/// How a button is being held.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Held {
	Pointer,
	Key,
}

/// What a holdable button remembers while it is down.
#[derive(Default)]
struct HoldState {
	held: Option<Held>,
}

impl<Msg: Clone> Button<Msg> {
	/// A secondary button named and labelled `label`.
	pub fn new(label: UiText) -> Button<Msg> {
		Button {
			label,
			name: None,
			variant: ButtonVariant::Secondary,
			invalid: false,
			on_press: None,
			icon: None,
			toggled: None,
			hold: None,
			default: false,
			mnemonic: None,
		}
	}

	/// The name assistive technology and the drive interface read, when it says more than the label: a row of buttons that
	/// all read "Remove" is named "Remove Notepad", "Remove Paint". Start it with the label so a person who speaks the
	/// visible label finds the button.
	pub fn accessible_name(mut self, name: UiText) -> Button<Msg> {
		self.name = Some(name);
		self
	}

	/// The button's look.
	pub fn variant(mut self, variant: ButtonVariant) -> Button<Msg> {
		self.variant = variant;
		self
	}

	/// Marks the action as not valid yet (a form that cannot be submitted): the outline turns to
	/// the error colour and the button is announced as invalid. It still presses.
	pub fn invalid(mut self, invalid: bool) -> Button<Msg> {
		self.invalid = invalid;
		self
	}

	/// Makes this the window's default button: Enter presses it unless what has the focus keeps
	/// Enter for itself (a button, a list, a dropdown, a text field with its own submit), and
	/// Ctrl+Enter presses it from anywhere. A secondary button is drawn as the primary one. Give
	/// a view one default; with more, the first enabled one answers.
	pub fn default_button(mut self, default: bool) -> Button<Msg> {
		self.default = default;
		self
	}

	/// The letter that, with Alt, presses the button: underlined in the label while Alt is held,
	/// and reported to assistive technology as the access key "Alt+letter".
	pub fn mnemonic(mut self, letter: char) -> Button<Msg> {
		self.mnemonic = Some(letter);
		self
	}

	/// The message sent when the button is pressed.
	pub fn on_press(mut self, message: Msg) -> Button<Msg> {
		self.on_press = Some(message);
		self
	}

	/// A 16 px glyph before the label (at the start side, so after it in right to left), tinted with
	/// the label. A glyph that points along the reading direction is mirrored there.
	pub fn icon(mut self, icon: RibbonIcon) -> Button<Msg> {
		self.icon = Some((icon, false));
		self
	}

	/// A square 28 px button that draws only the glyph. The label is the button's name for assistive
	/// technology and the drive interface, so give it the full name (`accessible_name` can say more).
	pub fn icon_only(mut self, icon: RibbonIcon) -> Button<Msg> {
		self.icon = Some((icon, true));
		self
	}

	/// Makes the button a toggle: `Some(true)` is on and `Some(false)` is off, announced as such and drawn
	/// raised while on. `None` is a plain button. The app owns the state and flips it in `on_press`.
	pub fn toggled(mut self, on: Option<bool>) -> Button<Msg> {
		self.toggled = on;
		self
	}

	/// Sends `start` when the button goes down (the pointer or Space) and `end` when it comes up, when the
	/// pointer leaves while it is down, or when it loses the focus; it looks pressed in between. A
	/// repeated Space press sends nothing, and Enter clicks instead of holding.
	pub fn on_hold(mut self, start: Msg, end: Msg) -> Button<Msg> {
		self.hold = Some((start, end));
		self
	}
}

/// Draws `icon` with its top left at `at`, scaled to `size` (the stroke stays 1.25 px), mirrored in right
/// to left when it points along the reading direction. For a widget that paints a glyph of its own.
pub fn paint_glyph(
	cx: &mut PaintCx<'_>,
	icon: RibbonIcon,
	at: (f64, f64),
	size: f64,
	colour: Rgba,
) {
	let mut path = icon.path().clone();
	let scale = size / GLYPH;
	let place = if cx.is_rtl() && icon.mirrors_in_rtl() {
		Affine::translate(Vec2::new(at.0 + size, at.1)) * Affine::scale_non_uniform(-scale, scale)
	} else {
		Affine::translate(Vec2::new(at.0, at.1)) * Affine::scale(scale)
	};
	path.apply_affine(place);
	cx.stroke(Shape::Path(path), 1.25, colour);
}

impl<Msg: Clone + 'static> From<Button<Msg>> for Element<Msg> {
	fn from(button: Button<Msg>) -> Self {
		Element::new(button)
	}
}

/// The share of the primary text colour a disabled button's label keeps.
const DISABLED_TEXT: f32 = 0.4;

/// What a button paints: its fill, its text and its outline.
struct Look {
	fill: Option<Rgba>,
	text: Rgba,
	outline: Option<Rgba>,
	/// The fill is the raised one of a chosen option, so it has a hairline shadow.
	raised: bool,
}

/// A filled button's fill under `text`: lifted as [`control::lift`] does, except that a press moves away from the
/// text's own side, so dark text on a light fill is not pressed into a darker fill that it no longer reads on.
fn lift_under(base: Rgba, text: Rgba, interaction: lintel_core::state::Interaction) -> Rgba {
	if interaction.pressed && interaction.hovered && text.luminance() < base.luminance() {
		base.mix(88.0, Rgba::rgb(255, 255, 255))
	} else {
		control::lift(base, interaction)
	}
}

impl<Msg> Button<Msg> {
	/// The padding at each side of the label: a button with a glyph is tighter.
	fn side(&self, theme: &Theme) -> f64 {
		if self.icon.is_some() {
			f64::from(theme.spacing.s3)
		} else {
			f64::from(theme.spacing.s4)
		}
	}

	fn look(&self, theme: &Theme, hovered: bool, pressed: bool, disabled: bool) -> Look {
		let interaction = lintel_core::state::Interaction {
			hovered: hovered && !disabled,
			pressed: pressed && !disabled,
			..Default::default()
		};
		let variant = match self.variant {
			ButtonVariant::Secondary if self.default => ButtonVariant::Primary,
			other => other,
		};
		let mut look = match variant {
			ButtonVariant::Primary => Look {
				fill: Some(lift_under(
					theme.chrome.accent,
					theme.chrome.accent_contrast,
					interaction,
				)),
				text: theme.chrome.accent_contrast,
				outline: None,
				raised: false,
			},
			ButtonVariant::Danger => Look {
				fill: Some(lift_under(
					theme.chrome.danger,
					theme.chrome.danger_fg,
					interaction,
				)),
				text: theme.chrome.danger_fg,
				outline: None,
				raised: false,
			},
			ButtonVariant::Secondary => Look {
				fill: if interaction.pressed {
					Some(theme.surface.hover_strong)
				} else {
					interaction.hovered.then_some(theme.chrome.control_bg_hover)
				},
				text: theme.text.primary,
				outline: Some(if interaction.hovered {
					theme.border.strong
				} else {
					theme.border.default
				}),
				raised: false,
			},
			ButtonVariant::Ghost => Look {
				fill: if interaction.pressed {
					Some(theme.surface.hover_strong)
				} else {
					interaction.hovered.then_some(theme.surface.hover)
				},
				text: theme.text.secondary,
				outline: None,
				raised: false,
			},
		};
		if self.toggled == Some(true)
			&& !disabled
			&& matches!(variant, ButtonVariant::Secondary | ButtonVariant::Ghost)
		{
			// On: the chosen option's raised fill, with the pressed wash kept while it is down.
			look.text = theme.text.primary;
			if !interaction.pressed {
				look.fill = Some(theme.surface.raised);
				look.raised = true;
			}
		}
		if disabled {
			// A neutral look rather than a faded one: a faded accent fill with faded white text reads as a
			// washed-out colour, and a disabled button should read as plainly unavailable.
			// The label drops to 40% of the primary text colour and a bordered button's outline to the
			// subtle border, so the two states differ at a glance rather than by a shade.
			look.text = theme.text.primary.with_opacity(DISABLED_TEXT);
			if matches!(variant, ButtonVariant::Primary | ButtonVariant::Danger) {
				look.fill = Some(theme.surface.hover);
				look.outline = None;
			} else if look.outline.is_some() {
				look.outline = Some(theme.border.subtle);
			}
		}
		if self.invalid {
			look.outline = Some(theme.status.error);
		}
		look
	}
}

impl<Msg: Clone + 'static> Widget<Msg> for Button<Msg> {
	fn cursor(
		&self,
		_cx: &lintel_core::cursor::CursorCx<'_>,
		_pos: lintel_core::geometry::Point,
	) -> Option<lintel_core::cursor::CursorShape> {
		use lintel_core::cursor::CursorShape;
		Some(CursorShape::Pointer)
	}

	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		if matches!(self.icon, Some((_, true))) {
			return Size::new(ICON_ONLY, ICON_ONLY);
		}
		let theme = cx.theme();
		let style = cx.text_style("ui-base");
		let glyph = self
			.icon
			.map_or(0.0, |_| GLYPH + f64::from(theme.spacing.s2));
		let across = self.side(theme) * 2.0;
		let text_width = bounds
			.max_width
			.map(|width| (width - across as f32 - glyph as f32).max(0.0));
		let text = cx.measure_text(&self.label.resolve(), &style, text_width);
		let height = if self.icon.is_some() {
			// With a glyph the button is as tall as an icon-only one, so they share a row.
			ICON_ONLY
		} else {
			text.height + f64::from(theme.spacing.s2) * 2.0
		};
		Size::new(text.width + across + glyph, height)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let interaction = cx.interaction();
		let down = if self.hold.is_some() {
			cx.state::<HoldState>()
				.is_some_and(|state| state.held.is_some())
		} else {
			interaction.pressed
		};
		let look = self.look(cx.theme(), interaction.hovered, down, interaction.disabled);
		let radius = f64::from(cx.theme().radius.md);
		if let Some(fill) = look.fill {
			if look.raised {
				// The chosen option's hairline shadow, then its raised fill.
				let under = Rect::new(rect.x0, rect.y0 + 1.0, rect.x1, rect.y1 + 1.0);
				let shadow = cx.theme().shadow.card.colour;
				cx.fill(Shape::rounded(under, radius), shadow.with_opacity(0.25));
			}
			cx.fill(Shape::rounded(rect, radius), fill);
		}
		if let Some(outline) = look.outline {
			cx.stroke(
				Shape::rounded(
					rect.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0),
					radius - HAIRLINE / 2.0,
				),
				HAIRLINE,
				outline,
			);
		}
		let rtl = cx.is_rtl();
		let top = ((rect.y0 + rect.y1) / 2.0 - GLYPH / 2.0).round();
		match self.icon {
			Some((icon, true)) => {
				let left = ((rect.x0 + rect.x1) / 2.0 - GLYPH / 2.0).round();
				paint_glyph(cx, icon, (left, top), GLYPH, look.text);
			}
			Some((icon, false)) => {
				let style = cx.text_style("ui-base");
				let gap = f64::from(cx.theme().spacing.s2);
				let across = self.side(cx.theme());
				let room = (rect.width() - across * 2.0 - GLYPH - gap).max(0.0);
				let text = cx.measure_text(&self.label.resolve(), &style, Some(room as f32));
				let used = text.width.min(room);
				// The glyph and the label are centred together, the glyph at the start side.
				let start = ((rect.x0 + rect.x1) / 2.0 - (GLYPH + gap + used) / 2.0).round();
				let (glyph_x, text_area) = if rtl {
					let end = start + GLYPH + gap + used;
					(
						end - GLYPH,
						Rect::new(start, rect.y0, end - GLYPH - gap, rect.y1),
					)
				} else {
					(
						start,
						Rect::new(
							start + GLYPH + gap,
							rect.y0,
							start + GLYPH + gap + used,
							rect.y1,
						),
					)
				};
				paint_glyph(cx, icon, (glyph_x, top), GLYPH, look.text);
				cx.draw_text(
					&self.label.resolve(),
					&style,
					text_area,
					look.text,
					TextAlign::Center,
				);
				self.underline(cx, &style, text_area, look.text);
			}
			None => {
				let style = cx.text_style("ui-base");
				let across = f64::from(cx.theme().spacing.s4);
				let inner = Rect::new(rect.x0 + across, rect.y0, rect.x1 - across, rect.y1);
				cx.draw_text(
					&self.label.resolve(),
					&style,
					inner,
					look.text,
					TextAlign::Center,
				);
				self.underline(cx, &style, inner, look.text);
			}
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		if let Some((start, end)) = &self.hold
			&& self.hold_event(cx, event, start, end)
		{
			return;
		}
		let press = match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => {
				// Taking the press is what earns the release and the click.
				cx.consume();
				false
			}
			WidgetEvent::Click {
				button: PointerButton::Primary,
				..
			} => true,
			WidgetEvent::Key(key)
				if key.pressed
					&& !key.repeat && !key.modifiers.ctrl
					&& !key.modifiers.alt
					&& (key.key == Key::Enter
						|| (key.key == Key::Space && self.hold.is_none())) =>
			{
				true
			}
			_ => false,
		};
		if press {
			if let Some(message) = &self.on_press {
				cx.emit(message.clone());
			}
			cx.consume();
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Button);
		node.set_label(self.name.as_ref().unwrap_or(&self.label).resolve());
		node.add_action(Action::Click);
		if let Some(letter) = self.mnemonic {
			node.set_access_key(control::access_key(letter));
		}
		if self.invalid {
			node.set_invalid(accesskit::Invalid::True);
		}
		if let Some(on) = self.toggled {
			node.set_toggled(if on { Toggled::True } else { Toggled::False });
		}
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn is_default_button(&self) -> bool {
		self.default
	}

	fn mnemonic(&self) -> Option<char> {
		self.mnemonic
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.md
	}
}

impl<Msg: Clone + 'static> Button<Msg> {
	fn underline(
		&self,
		cx: &mut PaintCx<'_>,
		style: &lintel_core::text_measure::TextStyle,
		area: Rect,
		colour: Rgba,
	) {
		if let Some(letter) = self.mnemonic {
			cx.draw_mnemonic(
				&self.label.resolve(),
				style,
				area,
				colour,
				TextAlign::Center,
				letter,
			);
		}
	}

	/// Handles the events of a holdable button. Returns whether the event is done with.
	fn hold_event(
		&self,
		cx: &mut EventCx<'_, Msg>,
		event: &WidgetEvent,
		start: &Msg,
		end: &Msg,
	) -> bool {
		let held = cx.state_mut::<HoldState>().held;
		match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => {
				cx.consume();
				if held.is_none() {
					cx.state_mut::<HoldState>().held = Some(Held::Pointer);
					cx.emit(start.clone());
					cx.request_repaint();
				}
				true
			}
			WidgetEvent::PointerUp {
				button: PointerButton::Primary,
				..
			}
			| WidgetEvent::PointerLeave
				if held == Some(Held::Pointer) =>
			{
				self.release(cx, end);
				false
			}
			WidgetEvent::Key(key)
				if key.key == Key::Space && !key.modifiers.ctrl && !key.modifiers.alt =>
			{
				if key.pressed {
					if held.is_none() && !key.repeat {
						cx.state_mut::<HoldState>().held = Some(Held::Key);
						cx.emit(start.clone());
						cx.request_repaint();
					}
					cx.consume();
					true
				} else if held == Some(Held::Key) {
					self.release(cx, end);
					cx.consume();
					true
				} else {
					false
				}
			}
			WidgetEvent::FocusLost if held.is_some() => {
				self.release(cx, end);
				false
			}
			_ => false,
		}
	}

	fn release(&self, cx: &mut EventCx<'_, Msg>, end: &Msg) {
		cx.state_mut::<HoldState>().held = None;
		cx.emit(end.clone());
		cx.request_repaint();
	}
}

#[cfg(test)]
mod tests {
	use lintel_tokens::{Theme, ThemeId, contrast};

	use super::*;

	/// The least contrast a disabled button's label keeps against its own ground. WCAG exempts disabled controls
	/// from 4.5:1; at 40% of the primary text the label sits near 2.1:1 on the light theme, which is dim
	/// but still reads, and below 2:1 it would not.
	const DISABLED_FLOOR: f64 = 2.0;
	/// WCAG 2 AA for text.
	const TEXT: f64 = 4.5;

	fn button(variant: ButtonVariant) -> Button<()> {
		Button::new(lintel_i18n::t(lintel_i18n::msg::COMMON_OK)).variant(variant)
	}

	#[test]
	fn every_button_label_reads_on_its_ground_in_every_theme_and_state() {
		let mut misses = Vec::new();
		for id in ThemeId::ALL {
			let theme = Theme::load(id).expect("theme loads");
			for variant in [
				ButtonVariant::Primary,
				ButtonVariant::Secondary,
				ButtonVariant::Ghost,
				ButtonVariant::Danger,
			] {
				for (hovered, pressed, disabled) in [
					(false, false, false),
					(true, false, false),
					(true, true, false),
					(false, false, true),
				] {
					let look = button(variant).look(&theme, hovered, pressed, disabled);
					let ground = theme.flatten(look.fill.unwrap_or(theme.surface.panel));
					let ratio = contrast(theme.flatten(look.text), ground);
					let floor = if disabled { DISABLED_FLOOR } else { TEXT };
					if ratio < floor {
						misses.push(format!(
							"{} {variant:?} hovered={hovered} pressed={pressed} disabled={disabled}: {ratio:.2} < {floor}",
							id.as_str()
						));
					}
				}
			}
		}
		assert!(misses.is_empty(), "{}", misses.join("\n"));
	}

	#[test]
	fn a_disabled_button_is_neutral_not_a_faded_accent() {
		let theme = Theme::load(ThemeId::AfterglowLight).expect("theme loads");
		let primary = button(ButtonVariant::Primary).look(&theme, false, false, true);
		assert_eq!(primary.fill, Some(theme.surface.hover));
		assert_eq!(primary.text, theme.text.primary.with_opacity(DISABLED_TEXT));
	}

	#[test]
	fn a_disabled_bordered_button_drops_to_the_subtle_border_and_dim_text() {
		for id in ThemeId::ALL {
			let theme = Theme::load(id).expect("theme loads");
			let on = button(ButtonVariant::Secondary).look(&theme, false, false, false);
			let off = button(ButtonVariant::Secondary).look(&theme, false, false, true);
			assert_eq!(on.outline, Some(theme.border.default), "{}", id.as_str());
			assert_eq!(off.outline, Some(theme.border.subtle), "{}", id.as_str());
			assert_ne!(on.text, off.text, "{}", id.as_str());
			assert_eq!(off.text, theme.text.primary.with_opacity(DISABLED_TEXT));
		}
	}
}
