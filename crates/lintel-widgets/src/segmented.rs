// A segmented switch: a tab list with the options in one rounded track.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A segmented switch (UIK-227): a tab list that looks like Folio's About switch. The options sit
//! in a track (2 px padding, radius 8, the control fill); each is 24 px tall with 14 px of padding
//! and radius 6, and the chosen one is raised, in semibold, with a hairline shadow.
//!
//! It is one Tab stop, as a tab list is: Left and Right (swapped when reading right to left),
//! Home and End choose the first and last option, and a click chooses one. A key that would not
//! change the choice is left alone, so a toolbar around the switch can take it (UIK-336). The
//! app owns which is chosen and what shows under it. Accessibility: a tab list whose tabs say
//! whether they are selected, with their position and the size of the set.
//!
//! [`segmented_icons`] is the same switch with a 16 px glyph in each option instead of a label
//! (UIK-335). The option's name is its accessible name and its tooltip.

use std::rc::Rc;

use accesskit::{Action, Node, Orientation, Role};
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Rect, Size};
use lintel_core::layout::{Align, Dim, Space};
use lintel_core::text_measure::TextStyle;
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_tokens::Theme;

use crate::button::paint_glyph;
use crate::ribbon::RibbonIcon;
use crate::tooltip::{self, Hover, TooltipContent};

/// The track's padding and corner radius.
const TRACK: (f64, f64) = (2.0, 8.0);
/// An option's height, side padding and corner radius.
const OPTION: (f64, f64, f64) = (24.0, 14.0, 6.0);
/// The glyph's side and an icon option's side padding.
const GLYPH: (f64, f64) = (16.0, 8.0);

type Select<Msg> = Rc<dyn Fn(usize) -> Msg>;

struct Track<Msg> {
	label: UiText,
	selected: usize,
	count: usize,
	on_select: Select<Msg>,
}

impl<Msg: 'static> Widget<Msg> for Track<Msg> {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		let fill = cx.theme().chrome.control_bg;
		cx.fill(Shape::rounded(cx.rect(), TRACK.1), fill);
	}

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
		let Some(target) = target.filter(|target| *target != self.selected) else {
			// Already at that end: whatever holds the switch may use the key.
			return;
		};
		cx.emit((self.on_select)(target));
		cx.consume();
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::TabList);
		node.set_label(self.label.resolve());
		node.set_orientation(Orientation::Horizontal);
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, _theme: &Theme) -> f32 {
		TRACK.1 as f32
	}
}

/// The track's 2 px padding at either end of the row.
struct Inset;

impl<Msg: 'static> Widget<Msg> for Inset {
	fn hit_testable(&self) -> bool {
		false
	}
}

struct Option_<Msg> {
	label: UiText,
	icon: Option<RibbonIcon>,
	position: usize,
	count: usize,
	selected: bool,
	on_select: Select<Msg>,
}

impl<Msg: 'static> Option_<Msg> {
	fn style(base: TextStyle, selected: bool) -> TextStyle {
		TextStyle {
			weight: if selected { 600 } else { base.weight },
			..base
		}
	}
}

impl<Msg: 'static> Widget<Msg> for Option_<Msg> {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		// Measured in the bold weight so choosing an option never moves its neighbours.
		if self.icon.is_some() {
			return Size::new(GLYPH.0 + GLYPH.1 * 2.0, OPTION.0);
		}
		let style = Option_::<Msg>::style(cx.text_style("ui-sm"), true);
		let text = cx.measure_text(&self.label.resolve(), &style, None);
		Size::new(text.width + OPTION.1 * 2.0, OPTION.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let hovered = cx.interaction().hovered;
		let (raised, hover, primary, secondary, shadow) = {
			let theme = cx.theme();
			(
				theme.surface.raised,
				theme.chrome.control_bg_hover,
				theme.chrome.text_primary,
				theme.chrome.text_secondary,
				theme.shadow.card.colour,
			)
		};
		if self.selected {
			// A hairline shadow, then the raised fill.
			let under = Rect::new(rect.x0, rect.y0 + 1.0, rect.x1, rect.y1 + 1.0);
			cx.fill(Shape::rounded(under, OPTION.2), shadow.with_opacity(0.25));
			cx.fill(Shape::rounded(rect, OPTION.2), raised);
		} else if hovered {
			cx.fill(Shape::rounded(rect, OPTION.2), hover);
		}
		let ink = if self.selected { primary } else { secondary };
		if let Some(icon) = self.icon {
			let left = ((rect.x0 + rect.x1) / 2.0 - GLYPH.0 / 2.0).round();
			let top = ((rect.y0 + rect.y1) / 2.0 - GLYPH.0 / 2.0).round();
			paint_glyph(cx, icon, (left, top), GLYPH.0, ink);
			return;
		}
		let style = Option_::<Msg>::style(cx.text_style("ui-sm"), self.selected);
		cx.draw_text(&self.label.resolve(), &style, rect, ink, TextAlign::Center);
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		if self.icon.is_some() {
			Hover::handle(cx, event);
		}
		match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => cx.consume(),
			WidgetEvent::Click {
				button: PointerButton::Primary,
				..
			} => {
				if !self.selected {
					cx.emit((self.on_select)(self.position));
				}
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

/// A segmented switch named `label` (what the options switch between) holding `options`, with
/// `selected` chosen. `on_select` receives the position of the option to choose.
pub fn segmented<Msg: 'static>(
	label: UiText,
	options: impl IntoIterator<Item = UiText>,
	selected: usize,
	on_select: impl Fn(usize) -> Msg + 'static,
) -> Element<Msg> {
	build(
		label,
		options.into_iter().map(|label| (None, label)).collect(),
		selected,
		Rc::new(on_select),
	)
}

/// A segmented switch whose options are glyphs: each is a 16 px `RibbonIcon` with the name that
/// assistive technology reads and a tooltip shows. `selected` is chosen; `on_select` receives the
/// position of the option to choose.
pub fn segmented_icons<Msg: 'static>(
	label: UiText,
	options: impl IntoIterator<Item = (RibbonIcon, UiText)>,
	selected: usize,
	on_select: impl Fn(usize) -> Msg + 'static,
) -> Element<Msg> {
	build(
		label,
		options
			.into_iter()
			.map(|(icon, name)| (Some(icon), name))
			.collect(),
		selected,
		Rc::new(on_select),
	)
}

fn build<Msg: 'static>(
	label: UiText,
	options: Vec<(Option<RibbonIcon>, UiText)>,
	selected: usize,
	on_select: Select<Msg>,
) -> Element<Msg> {
	let count = options.len();
	let track = Track {
		label,
		selected,
		count,
		on_select: Rc::clone(&on_select),
	};
	let inset = || {
		Element::new(Inset)
			.width(Dim::Px(TRACK.0 as f32))
			.shrink(0.0)
	};
	Element::new(track)
		.child(inset())
		.children(
			options
				.into_iter()
				.enumerate()
				.map(|(position, (icon, label))| {
					let tip = icon.map(|_| tooltip::bubble(TooltipContent::new(label.clone())));
					let option = Element::new(Option_ {
						label,
						icon,
						position,
						count,
						selected: position == selected,
						on_select: Rc::clone(&on_select),
					})
					.key(position)
					.align_self(Align::Center)
					.shrink(0.0);
					match tip {
						Some(tip) => option.child(tip),
						None => option,
					}
				}),
		)
		.child(inset())
		.align(Align::Center)
		.gap(Space::None)
		.padding(lintel_core::layout::Padding::all(Space::None))
		.height(Dim::Px((OPTION.0 + TRACK.0 * 2.0) as f32))
		.shrink(0.0)
}
