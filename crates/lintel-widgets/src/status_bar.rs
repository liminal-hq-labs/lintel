// The status bar along the bottom of the window, with a start slot and an end slot.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The status bar: a 28 px strip along the bottom of the window, on the same ground as the title
//! bar, with a start slot (usually the current status as text) and an end slot (a count, a
//! version, a spinner).
//!
//! It rounds its bottom corners by the window's radius unless the window is maximised, and its
//! height comes from the theme, like the title bar's.

use accesskit::{Node, Role};
use lintel_core::element::Element;
use lintel_core::geometry::{Rect, Size};
use lintel_core::layout::{Align, Dim, Justify, Padding, Space, row};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::widget::{Access, AccessCx, Bounds, MeasureCx, PaintCx, Widget};
use lintel_i18n::{UiText, msg, t};
use lintel_scene::{RoundedRect, Shape};

/// Gives the bar its height from the theme.
struct Strut;

impl<Msg: 'static> Widget<Msg> for Strut {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(0.0, f64::from(cx.theme().window.status_bar_height))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// The bar's ground and its accessible node.
struct StatusBarWidget {
	rounded: bool,
}

impl<Msg: 'static> Widget<Msg> for StatusBarWidget {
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
			let radius = if self.rounded && !window.maximised {
				f64::from(theme.window.radius)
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
				(0.0, 0.0, radius, radius),
			))
		} else {
			Shape::Rect(rect)
		};
		cx.fill(shape, ground);
		cx.fill(
			Shape::Rect(Rect::new(rect.x0, rect.y0, rect.x1, rect.y0 + 1.0)),
			border,
		);
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Group);
		node.set_label(t(msg::WINDOW_STATUS_BAR).resolve());
		Some(Access::new(node))
	}
}

/// The status bar: build it, then turn it into an [`Element`] and put it at the bottom of the
/// window.
pub struct StatusBar<Msg> {
	start: Option<Element<Msg>>,
	end: Option<Element<Msg>>,
	rounded: bool,
}

impl<Msg: 'static> Default for StatusBar<Msg> {
	fn default() -> Self {
		StatusBar::new()
	}
}

impl<Msg: 'static> StatusBar<Msg> {
	/// An empty status bar with rounded bottom corners.
	pub fn new() -> StatusBar<Msg> {
		StatusBar {
			start: None,
			end: None,
			rounded: true,
		}
	}

	/// The start slot.
	pub fn start(mut self, element: impl Into<Element<Msg>>) -> StatusBar<Msg> {
		self.start = Some(element.into());
		self
	}

	/// The start slot as a line of secondary small text.
	pub fn text(self, text: UiText) -> StatusBar<Msg> {
		self.start(Label::new(text).style("ui-sm").tone(LabelTone::Secondary))
	}

	/// The end slot.
	pub fn end(mut self, element: impl Into<Element<Msg>>) -> StatusBar<Msg> {
		self.end = Some(element.into());
		self
	}

	/// Whether the bottom corners are rounded by the window's radius. Turn it off where the
	/// system rounds the window (Windows 11).
	pub fn rounded(mut self, rounded: bool) -> StatusBar<Msg> {
		self.rounded = rounded;
		self
	}
}

impl<Msg: 'static> From<StatusBar<Msg>> for Element<Msg> {
	fn from(bar: StatusBar<Msg>) -> Self {
		let mut cells: Vec<Element<Msg>> = vec![Element::new(Strut)];
		cells.extend(
			bar.start
				.map(|element| element.align_self(Align::Center).shrink(1.0)),
		);
		cells.push(lintel_core::layout::spacer());
		cells.extend(
			bar.end
				.map(|element| element.align_self(Align::Center).shrink(0.0)),
		);
		Element::new(StatusBarWidget {
			rounded: bar.rounded,
		})
		.child(
			row(cells)
				.padding(Padding::symmetric(Space::S3, Space::None))
				.gap(Space::S2)
				.justify(Justify::Start)
				.min_width(Dim::Px(0.0))
				.grow(1.0),
		)
	}
}
