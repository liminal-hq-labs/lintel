// The app menu button's flat list.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The app menu button's flat list.
//!
//! The button is a small square with three lines, or, when the app gives it a mark and a name
//! ([`AppButtonMark`]), the mark followed by the name, as GNOME and Windows apps show their menu.
//! It opens every menu of the model as one list,
//! menus separated by a single line, in the layer `menu_popup.rs` draws. The title bar puts it in
//! its `start` slot with `Menus::app_button`.
//!
//! A click, Enter, Space or Down opens the list; the keyboard ones highlight the first entry.

use accesskit::{Action, HasPopup, Node, Role};
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{BezPath, Rect, Size};
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_scene::image::{Image, ImageFilter};
use lintel_tokens::Theme;

use crate::menu_model::{Menus, Session, Source, first_selectable};

/// What the app menu button draws before the app's name.
#[derive(Clone, Debug)]
pub enum AppButtonMark {
	/// An icon from the paths of an SVG master on a 32 px grid, filled in the accent colour.
	Icon(&'static str),
	/// A picture, drawn smoothly at the mark's size: the app's own icon art. It is not tinted.
	Picture(Image),
}

/// The mark and the name of the app menu button.
#[derive(Clone, Debug)]
struct Branding {
	mark: AppButtonMark,
	name: UiText,
}

/// The mark's side, in logical pixels.
const MARK_SIDE: f64 = 22.0;
/// The mark's grid, for an [`AppButtonMark::Icon`].
const MARK_GRID: f64 = 32.0;

/// The button that opens the app menu.
pub struct AppMenuButton<Msg> {
	menus: Menus<Msg>,
	label: UiText,
	branding: Option<Branding>,
}

impl<Msg: Clone + 'static> AppMenuButton<Msg> {
	pub(crate) fn new(menus: Menus<Msg>, label: UiText) -> AppMenuButton<Msg> {
		AppMenuButton {
			menus,
			label,
			branding: None,
		}
	}

	/// A button of the app's `mark` and `name`; `label` stays its accessible name.
	pub(crate) fn branded(
		menus: Menus<Msg>,
		label: UiText,
		mark: AppButtonMark,
		name: UiText,
	) -> AppMenuButton<Msg> {
		AppMenuButton {
			menus,
			label,
			branding: Some(Branding { mark, name }),
		}
	}

	fn side(theme: &Theme) -> f64 {
		f64::from(theme.spacing.s8)
	}

	fn name_style(
		mut style: lintel_core::text_measure::TextStyle,
	) -> lintel_core::text_measure::TextStyle {
		style.weight = 600;
		style
	}

	fn paint_branded(&self, cx: &mut PaintCx<'_>, rect: Rect, branding: &Branding) {
		self.menus.state().anchors_mut().app_button = Some((cx.id(), rect));
		let interaction = cx.interaction();
		let radius = f64::from(cx.theme().radius.sm);
		if self.is_open() {
			cx.fill(Shape::rounded(rect, radius), cx.theme().chrome.accent_soft);
		} else if interaction.hovered {
			cx.fill(
				Shape::rounded(rect, radius),
				cx.theme().chrome.control_bg_hover,
			);
		}
		let pad = f64::from(cx.theme().spacing.s2);
		let rtl = cx.is_rtl();
		let mark_x = if rtl {
			rect.x1 - pad - MARK_SIDE
		} else {
			rect.x0 + pad
		};
		let top = (rect.y0 + rect.y1) / 2.0 - MARK_SIDE / 2.0;
		let slot = Rect::new(mark_x, top, mark_x + MARK_SIDE, top + MARK_SIDE);
		match &branding.mark {
			AppButtonMark::Icon(master) => {
				let mut path = crate::window_buttons::parse_master(master);
				path.apply_affine(
					peniko::kurbo::Affine::translate((slot.x0, slot.y0))
						* peniko::kurbo::Affine::scale(MARK_SIDE / MARK_GRID),
				);
				let accent = cx.theme().chrome.accent;
				cx.fill(Shape::Path(path), accent);
			}
			AppButtonMark::Picture(image) => cx.image_with(image, slot, ImageFilter::Smooth),
		}
		let area = if rtl {
			Rect::new(rect.x0 + pad, rect.y0, slot.x0 - pad, rect.y1)
		} else {
			Rect::new(slot.x1 + pad, rect.y0, rect.x1 - pad, rect.y1)
		};
		let style = Self::name_style(cx.text_style("ui-base"));
		let colour = cx.theme().text.primary;
		cx.draw_text(
			&branding.name.resolve(),
			&style,
			area,
			colour,
			TextAlign::Start,
		);
	}

	fn is_open(&self) -> bool {
		matches!(
			self.menus.state().session().map(|session| session.source),
			Some(Source::App)
		)
	}

	fn open(&self, cx: &mut EventCx<'_, Msg>, keyboard: bool) {
		let entries = self.menus.root_entries(&Source::App);
		let first = first_selectable(entries).filter(|_| keyboard);
		let session = Session::new(Source::App, Some(cx.id()))
			.highlighted(first)
			.keyboard(keyboard);
		self.menus.open(cx, session);
	}
}

impl<Msg: Clone + 'static> Widget<Msg> for AppMenuButton<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let side = Self::side(cx.theme());
		let Some(branding) = &self.branding else {
			return Size::new(side, side);
		};
		let pad = f64::from(cx.theme().spacing.s2);
		let text = cx.measure_text(
			&branding.name.resolve(),
			&Self::name_style(cx.text_style("ui-base")),
			None,
		);
		Size::new(pad * 3.0 + MARK_SIDE + text.width, side)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		if let Some(branding) = &self.branding {
			self.paint_branded(cx, rect, branding);
			return;
		}
		self.menus.state().anchors_mut().app_button = Some((cx.id(), rect));
		let interaction = cx.interaction();
		let radius = f64::from(cx.theme().radius.sm);
		if self.is_open() {
			cx.fill(Shape::rounded(rect, radius), cx.theme().chrome.accent_soft);
		} else if interaction.hovered {
			cx.fill(
				Shape::rounded(rect, radius),
				cx.theme().chrome.control_bg_hover,
			);
		}
		let colour = if interaction.hovered || self.is_open() {
			cx.theme().text.primary
		} else {
			cx.theme().text.secondary
		};
		let centre = ((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0);
		let half = f64::from(cx.theme().spacing.s2);
		let gap = f64::from(cx.theme().spacing.s1) + 1.0;
		for line in [-1.0, 0.0, 1.0] {
			let y = centre.1 + line * gap;
			let mut path = BezPath::new();
			path.move_to((centre.0 - half, y));
			path.line_to((centre.0 + half, y));
			cx.stroke(path, 1.5, colour);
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
				self.open(cx, false);
				cx.consume();
			}
			WidgetEvent::Key(key)
				if key.pressed
					&& !key.repeat && !key.modifiers.ctrl
					&& !key.modifiers.alt
					&& matches!(key.key, Key::Enter | Key::Space | Key::ArrowDown) =>
			{
				self.open(cx, true);
				cx.consume();
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Button);
		node.set_label(self.label.resolve());
		node.set_has_popup(HasPopup::Menu);
		node.set_expanded(self.is_open());
		node.add_action(Action::Click);
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, theme: &Theme) -> f32 {
		theme.radius.sm
	}
}
