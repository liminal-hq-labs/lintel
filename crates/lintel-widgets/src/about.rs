// The About window: art, name, a version chip, three panes, links and a footer.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The About window (UIK-229), after Folio's and Fizz Level Studio's designs: a hero of art with
//! a gentle motion, the app's name and tagline, a version chip that copies the build details, a
//! segmented switch over three panes (About, Credits and Licence, with Third-party when the app
//! lists dependencies), a row of links and a footer.
//!
//! An app fills an [`AboutModel`] and shows it in a child window with [`AboutDialog`] (a ready
//! made [`App`]); `AboutDialog::view` is also an element, so a test or a preview can draw it
//! inside a window of its own. The window is 560 by 700 ([`ABOUT_WINDOW`]), modal, with a title
//! bar that has only Close; Escape closes it too. It has no button row: Close is in the bar.
//!
//! - **Art.** [`AboutArt::Mark`] is the app's mark on a tile with a soft glow. It sways (a few
//!   degrees about its centre at 0.45 Hz, a bob at 0.6 Hz), spins about its vertical axis when
//!   dragged and keeps going with inertia. Under reduced motion it rests, and a drag still turns
//!   it, without the coast. [`AboutArt::Panel`] draws a lockup on a fixed dark panel, as Planboard
//!   does, and does not move.
//! - **Version chip.** 24 px tall, mono 11 px. A click or Enter copies the model's `copy_text`;
//!   the chip reads "Copied" with a tick for 1.6 s and the copy is announced politely.
//! - **Panes.** The pane under the switch scrolls inside the window.
//! - **Links.** Each is a 28 px outlined button. The window never opens one itself: it calls the
//!   app's [`OpenUrl`], which owns how a link is opened.
//!
//! Not built: the click on the art that calls back to the app, and the five-click Easter egg of the
//! review; 3D art; an italic tagline (core's text styles have no italic).

use std::sync::Arc;
use std::time::Duration;

use accesskit::{Action, Node, Role};
use lintel_core::anim::AnimCx;
use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{Point, Rect, Size};
use lintel_core::layout::{Align, Dim, Justify, Padding, Space, column, row};
use lintel_core::task::{Command, Task};
use lintel_core::text_measure::{TextFamily, TextStyle};
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_core::window_controls::WindowAction;
use lintel_i18n::{UiText, msg, t};
use lintel_scene::{BezPath, Shape};
use lintel_tokens::Rgba;
use peniko::kurbo::{Affine, Shape as _};

use crate::scroll::scroll_view;
use crate::segmented::segmented;
use crate::title_bar::TitleBar;
use crate::window_buttons::{ButtonLayout, ChromeButton, ControlsStyle};

/// The About window's size, in logical pixels.
pub const ABOUT_WINDOW: (f64, f64) = (560.0, 700.0);

/// The width of the content: the window less 32 px of padding on each side.
const CONTENT: f64 = ABOUT_WINDOW.0 - 64.0;
/// The width of a pane, which has the scroll bar's room taken off.
const PANE: f64 = CONTENT - 16.0;

/// The size of the hero box the art is drawn in.
const HERO: f64 = 200.0;
/// The tile the mark sits on.
const TILE: f64 = 128.0;
/// How long the chip says "Copied".
const COPIED_MS: u64 = 1600;

/// What an app tells the About window.
#[derive(Clone, Debug)]
pub struct AboutModel {
	/// The window's title: "About Lintel".
	pub title: UiText,
	/// The app's name, set large.
	pub name: UiText,
	/// One line under the name.
	pub tagline: UiText,
	/// The art at the top.
	pub art: AboutArt,
	/// The text on the version chip: `Version 0.0.0 (debug)`.
	pub version: String,
	/// What a click on the chip copies: the app, its version, the toolkit, the system.
	pub copy_text: String,
	/// The paragraph on the About pane.
	pub summary: UiText,
	/// The facts under it: a name and a value, in two columns.
	pub facts: Vec<(UiText, String)>,
	/// The Credits pane: a role and a name.
	pub credits: Vec<(UiText, UiText)>,
	/// The Licence pane's paragraph.
	pub licence: UiText,
	/// Lines under it in mono: the bundled fonts' licence.
	pub licence_notes: Vec<UiText>,
	/// The dependencies and their licences. When there are any, a Third-party pane is added.
	pub third_party: Vec<(String, String)>,
	/// The links: a label and the address the app opens.
	pub links: Vec<(UiText, String)>,
	/// The footer line.
	pub footer: UiText,
}

/// The art at the top of the window.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum AboutArt {
	/// The mark, from the paths of an SVG master on a 32 px grid (`assets/icon.svg`), on a tile
	/// that sways and spins.
	Mark(&'static str),
	/// A lockup (`assets/wordmark.svg`) on a fixed dark panel: Planboard's.
	Panel(&'static str),
}

/// How the app opens a link: the window passes the address and does nothing else.
pub type OpenUrl = Arc<dyn Fn(&str) + Send + Sync>;

/// What happens in the About window.
#[derive(Clone, Debug, PartialEq)]
pub enum AboutMsg {
	/// A pane was chosen.
	Pane(usize),
	/// A link was pressed, by its position.
	Link(usize),
	/// Close the window.
	Close,
}

/// An app that shows the About window. Open it in a child window with
/// `lintel_shell::dialog_window::open`.
pub struct AboutDialog {
	model: AboutModel,
	style: ControlsStyle,
	pane: usize,
	open: OpenUrl,
}

impl AboutDialog {
	/// The About window for `model`, with the title bar's controls in `style`, passing a pressed
	/// link's address to `open`.
	pub fn new(model: AboutModel, style: ControlsStyle, open: OpenUrl) -> AboutDialog {
		AboutDialog {
			model,
			style,
			pane: 0,
			open,
		}
	}

	/// The pane showing: 0 About, 1 Credits, 2 Licence, 3 Third-party.
	pub fn pane(&self) -> usize {
		self.pane
	}

	fn panes(&self) -> Vec<UiText> {
		let mut panes = vec![
			t(msg::ABOUT_PANE_ABOUT),
			t(msg::ABOUT_PANE_CREDITS),
			t(msg::ABOUT_PANE_LICENCE),
		];
		if !self.model.third_party.is_empty() {
			panes.push(t(msg::ABOUT_PANE_THIRD_PARTY));
		}
		panes
	}
}

impl App for AboutDialog {
	type Msg = AboutMsg;

	fn update(&mut self, message: AboutMsg) -> Task<AboutMsg> {
		match message {
			AboutMsg::Pane(pane) => self.pane = pane,
			AboutMsg::Link(position) => {
				if let Some((_, url)) = self.model.links.get(position) {
					(self.open)(url);
				}
			}
			AboutMsg::Close => return Task::command(Command::Window(WindowAction::Close)),
		}
		Task::none()
	}

	fn view(&self) -> Element<AboutMsg> {
		let model = &self.model;
		// The window is the About page of an app: "About Lintel" is its instance name, in the bar's
		// centre and in the task bar; the app's own name is the fallback `App::title`.
		let bar = TitleBar::new()
			.instance_title(Some(model.title.clone()))
			.controls_style(self.style)
			.button_layout(ButtonLayout {
				start: Vec::new(),
				end: vec![ChromeButton::Close],
			});
		let panes = self.panes();
		let pane = self.pane.min(panes.len() - 1);
		let hero = Element::new(Art { art: model.art })
			.width(Dim::Px(HERO as f32))
			.height(Dim::Px(HERO as f32))
			.align_self(Align::Center)
			.shrink(0.0);
		let chip = Element::new(Chip {
			label: model.version.clone(),
			copy_text: model.copy_text.clone(),
		})
		.align_self(Align::Center)
		.shrink(0.0);
		let switch =
			segmented(t(msg::ABOUT_PANES), panes, pane, AboutMsg::Pane).align_self(Align::Center);
		let links: Vec<Element<AboutMsg>> = model
			.links
			.iter()
			.enumerate()
			.map(|(position, (label, _))| {
				Element::new(LinkButton {
					label: label.clone(),
					position,
				})
				.shrink(0.0)
			})
			.collect();
		let content = column([
			hero,
			Element::new(Text::new(model.name.clone(), TextKind::Name))
				.width(Dim::Px(CONTENT as f32)),
			Element::new(Text::new(model.tagline.clone(), TextKind::Tagline))
				.width(Dim::Px(CONTENT as f32)),
			chip,
			switch,
			scroll_view(t(msg::ABOUT_PANES), self.pane_content(pane)).grow(1.0),
			row(links)
				.gap(Space::S2)
				.justify(Justify::Center)
				.align(Align::Center),
			Element::new(Text::new(model.footer.clone(), TextKind::Footer))
				.width(Dim::Px(CONTENT as f32)),
		])
		.gap(Space::S3)
		.align(Align::Start)
		.padding(Padding {
			start: Space::S8,
			end: Space::S8,
			top: Space::S1,
			bottom: Space::S5,
		})
		.grow(1.0);
		Element::new(Root {
			title: model.title.clone(),
		})
		.child(
			column([
				bar.into(),
				Element::new(Backdrop).child(content.grow(1.0)).grow(1.0),
			])
			.align(Align::Stretch)
			.grow(1.0)
			.height(Dim::Percent(100.0)),
		)
	}

	fn title(&self) -> UiText {
		self.model.name.clone()
	}

	fn instance_title(&self) -> Option<UiText> {
		Some(self.model.title.clone())
	}
}

impl AboutDialog {
	fn pane_content(&self, pane: usize) -> Element<AboutMsg> {
		let model = &self.model;
		let mut rows: Vec<Element<AboutMsg>> = Vec::new();
		match pane {
			0 => {
				rows.push(
					Element::new(Text::new(model.summary.clone(), TextKind::Body))
						.width(Dim::Px(PANE as f32)),
				);
				for pair in model.facts.chunks(2) {
					let cells = pair.iter().map(|(name, value)| {
						Element::new(Fact {
							name: name.clone(),
							value: value.clone(),
						})
						.grow(1.0)
						.min_width(Dim::Px(0.0))
					});
					rows.push(
						row(cells)
							.gap(Space::S2)
							.align(Align::Stretch)
							.width(Dim::Px(PANE as f32)),
					);
				}
			}
			1 => {
				for (role, name) in &model.credits {
					rows.push(
						Element::new(Line {
							name: role.resolve(),
							value: name.resolve(),
							mono: false,
						})
						.width(Dim::Px(PANE as f32)),
					);
				}
			}
			2 => {
				rows.push(
					Element::new(Text::new(model.licence.clone(), TextKind::Body))
						.width(Dim::Px(PANE as f32)),
				);
				for note in &model.licence_notes {
					rows.push(
						Element::new(Text::new(note.clone(), TextKind::Mono))
							.width(Dim::Px(PANE as f32)),
					);
				}
			}
			_ => {
				for (name, licence) in &model.third_party {
					rows.push(
						Element::new(Line {
							name: name.clone(),
							value: licence.clone(),
							mono: true,
						})
						.width(Dim::Px(PANE as f32)),
					);
				}
			}
		}
		column(rows).gap(Space::S2).align(Align::Start)
	}
}

// --- Frames ---------------------------------------------------------------------------------

/// The window's root: it answers Escape and names the dialog for assistive technology.
struct Root {
	title: UiText,
}

impl Widget<AboutMsg> for Root {
	fn event(&self, cx: &mut EventCx<'_, AboutMsg>, event: &WidgetEvent) {
		let WidgetEvent::Key(key) = event else {
			return;
		};
		if key.pressed && !key.repeat && key.key == Key::Escape {
			cx.emit(AboutMsg::Close);
			cx.consume();
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Dialog);
		node.set_label(self.title.resolve());
		node.set_modal();
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// A soft glow of `colour` centred at `at`, `reach` wide at its edge and `colour`'s own alpha
/// at its heart.
///
/// It is drawn as rings that never overlap, each one alpha step stronger than the one outside it,
/// so every pixel is covered once and the alpha it gets is a whole number the CPU and GPU
/// backends round the same way. A stack of faint overlapping discs drifts apart between the two.
fn glow(cx: &mut PaintCx<'_>, at: Point, reach: f64, colour: Rgba) {
	let steps = u32::from(colour.a.max(1));
	for step in 1..=steps {
		let outer = reach * f64::from(steps - step + 1) / f64::from(steps);
		let inner = reach * f64::from(steps - step) / f64::from(steps);
		let mut path = peniko::kurbo::Circle::new((at.x, at.y), outer).to_path(0.1);
		if inner > 0.0 {
			let hole = peniko::kurbo::Circle::new((at.x, at.y), inner)
				.to_path(0.1)
				.reverse_subpaths();
			path.extend(hole.elements().iter().copied());
		}
		cx.fill(
			Shape::Path(path),
			Rgba {
				a: step as u8,
				..colour
			},
		);
	}
}

/// The window's ground with the two glows Folio's About has: purple above and orange under the art.
struct Backdrop;

impl Widget<AboutMsg> for Backdrop {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let (purple, orange) = {
			let accent = &cx.theme().accent;
			(accent.brand_purple, accent.brand_orange)
		};
		cx.push_clip(Shape::Rect(rect));
		let centre = (rect.x0 + rect.x1) / 2.0;
		glow(
			cx,
			Point::new(centre, rect.y0 + 0.30 * rect.height().min(560.0)),
			330.0,
			Rgba { a: 36, ..purple },
		);
		glow(
			cx,
			Point::new(centre, rect.y0 + 0.46 * rect.height().min(560.0)),
			260.0,
			Rgba { a: 30, ..orange },
		);
		cx.pop_clip();
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

// --- Text -----------------------------------------------------------------------------------

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum TextKind {
	/// The app's name: heading face, 30 px, bold.
	Name,
	/// The tagline: 14 px, secondary.
	Tagline,
	/// A paragraph: 12.5 px with a 1.6 line.
	Body,
	/// A line of mono: 11 px.
	Mono,
	/// The footer: 11 px, muted.
	Footer,
}

/// Centred text wrapped to the width it is given.
struct Text {
	text: UiText,
	kind: TextKind,
}

impl Text {
	fn new(text: UiText, kind: TextKind) -> Text {
		Text { text, kind }
	}

	fn style(&self, base: TextStyle) -> TextStyle {
		match self.kind {
			TextKind::Name => TextStyle {
				family: TextFamily::Heading,
				size: 30.0,
				weight: 700,
				line_height: 36.0,
				..base
			},
			TextKind::Tagline => TextStyle {
				size: 14.0,
				weight: 400,
				line_height: 20.0,
				..base
			},
			TextKind::Body => TextStyle {
				size: 12.5,
				weight: 400,
				line_height: 20.0,
				..base
			},
			TextKind::Mono => TextStyle {
				family: TextFamily::Mono,
				size: 11.0,
				weight: 400,
				line_height: 17.0,
				..base
			},
			TextKind::Footer => TextStyle {
				size: 11.0,
				weight: 400,
				line_height: 16.0,
				..base
			},
		}
	}
}

/// `text` broken into lines no wider than `width`, at spaces, measured by `measure`.
fn wrap(text: &str, width: f64, measure: &dyn Fn(&str) -> f64) -> Vec<String> {
	let mut lines: Vec<String> = Vec::new();
	let mut line = String::new();
	for word in text.split_whitespace() {
		let candidate = if line.is_empty() {
			word.to_string()
		} else {
			format!("{line} {word}")
		};
		if line.is_empty() || measure(&candidate) <= width {
			line = candidate;
		} else {
			lines.push(std::mem::take(&mut line));
			line = word.to_string();
		}
	}
	if !line.is_empty() {
		lines.push(line);
	}
	lines
}

impl Widget<AboutMsg> for Text {
	fn measure(&self, cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		let style = self.style(cx.text_style("ui-sm"));
		let text = self.text.resolve();
		let width = bounds.max_width.map_or(CONTENT, f64::from);
		let lines = wrap(&text, width, &|line| {
			cx.measure_text(line, &style, None).width
		});
		let widest = lines
			.iter()
			.map(|line| cx.measure_text(line, &style, None).width)
			.fold(0.0, f64::max);
		Size::new(
			widest,
			lines.len().max(1) as f64 * f64::from(style.line_height),
		)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let style = self.style(cx.text_style("ui-sm"));
		let ink = {
			let chrome = &cx.theme().chrome;
			match self.kind {
				TextKind::Name => cx.theme().text.bright,
				TextKind::Tagline | TextKind::Mono => chrome.text_secondary,
				TextKind::Body => chrome.text_primary,
				TextKind::Footer => chrome.text_muted,
			}
		};
		let text = self.text.resolve();
		let width = rect.width();
		let lines = wrap(&text, width, &|line| {
			cx.measure_text(line, &style, None).width
		});
		let height = f64::from(style.line_height);
		for (index, line) in lines.iter().enumerate() {
			let top = rect.y0 + index as f64 * height;
			let area = Rect::new(rect.x0, top, rect.x1, top + height);
			cx.draw_text(line, &style, area, ink, TextAlign::Center);
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Label);
		node.set_label(self.text.resolve());
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// A fact: its name at the start and its value in mono at the end, on a pill.
struct Fact {
	name: UiText,
	value: String,
}

impl Widget<AboutMsg> for Fact {
	fn measure(&self, _cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		Size::new(f64::from(bounds.max_width.unwrap_or(160.0)), 30.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let (fill, muted, ink) = {
			let chrome = &cx.theme().chrome;
			(chrome.control_bg, chrome.text_muted, chrome.text_primary)
		};
		cx.fill(Shape::rounded(rect, 7.0), fill);
		let base = cx.text_style("ui-sm");
		let key_style = TextStyle {
			size: 12.0,
			weight: 400,
			..base
		};
		let value_style = TextStyle {
			family: TextFamily::Mono,
			size: 11.0,
			weight: 400,
			line_height: 17.0,
			..base
		};
		let inner = Rect::new(rect.x0 + 10.0, rect.y0, rect.x1 - 10.0, rect.y1);
		cx.draw_text(
			&self.name.resolve(),
			&key_style,
			inner,
			muted,
			TextAlign::Start,
		);
		cx.draw_text(&self.value, &value_style, inner, ink, TextAlign::End);
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Label);
		node.set_label(format!("{}: {}", self.name.resolve(), self.value));
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

/// A row of the Credits and Third-party panes: a name at the start, a value at the end and a
/// hairline under it.
struct Line {
	name: String,
	value: String,
	mono: bool,
}

impl Widget<AboutMsg> for Line {
	fn measure(&self, _cx: &MeasureCx<'_>, bounds: Bounds) -> Size {
		Size::new(f64::from(bounds.max_width.unwrap_or(200.0)), 30.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let (muted, ink, line) = {
			let chrome = &cx.theme().chrome;
			(chrome.text_muted, chrome.text_primary, chrome.border_subtle)
		};
		let base = cx.text_style("ui-sm");
		let name_style = TextStyle {
			size: 12.0,
			weight: 400,
			..base
		};
		let value_style = TextStyle {
			family: if self.mono {
				TextFamily::Mono
			} else {
				TextFamily::Body
			},
			size: if self.mono { 11.0 } else { 12.0 },
			weight: 400,
			..base
		};
		let inner = Rect::new(rect.x0 + 10.0, rect.y0, rect.x1 - 10.0, rect.y1 - 1.0);
		cx.draw_text(&self.name, &name_style, inner, muted, TextAlign::Start);
		cx.draw_text(&self.value, &value_style, inner, ink, TextAlign::End);
		cx.fill(Rect::new(rect.x0, rect.y1 - 1.0, rect.x1, rect.y1), line);
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Label);
		node.set_label(format!("{}: {}", self.name, self.value));
		Some(Access::new(node))
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

// --- Controls -------------------------------------------------------------------------------

/// The version chip: the version in mono and a copy glyph; a press copies the build details.
struct Chip {
	label: String,
	copy_text: String,
}

/// When the chip was last pressed, on the frame clock.
#[derive(Default)]
struct Copied(Option<Duration>);

impl Chip {
	fn style(base: TextStyle) -> TextStyle {
		TextStyle {
			family: TextFamily::Mono,
			size: 11.0,
			weight: 400,
			line_height: 16.0,
			..base
		}
	}

	fn press(&self, cx: &mut EventCx<'_, AboutMsg>) {
		let now = cx.frame_time();
		cx.state_mut::<Copied>().0 = Some(now);
		cx.command(Command::SetClipboard(self.copy_text.clone()));
		cx.command(Command::announce(t(msg::ABOUT_COPIED_ANNOUNCEMENT)));
		cx.request_frame();
	}
}

impl Widget<AboutMsg> for Chip {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let style = Chip::style(cx.text_style("ui-xs"));
		let widest = [self.label.clone(), t(msg::ABOUT_COPIED).resolve()]
			.iter()
			.map(|text| cx.measure_text(text, &style, None).width)
			.fold(0.0, f64::max);
		Size::new(widest + 12.0 + 16.0 + 18.0, 24.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let now = cx.frame_time();
		let copied = cx
			.state::<Copied>()
			.and_then(|copied| copied.0)
			.is_some_and(|at| now.saturating_sub(at) < Duration::from_millis(COPIED_MS));
		if copied {
			cx.request_frame();
		}
		let hovered = cx.interaction().hovered;
		let (fill, hover, border, ink, accent) = {
			let chrome = &cx.theme().chrome;
			(
				chrome.control_bg,
				chrome.control_bg_hover,
				chrome.border_subtle,
				chrome.text_secondary,
				chrome.accent,
			)
		};
		cx.fill(
			Shape::rounded(rect, 12.0),
			if hovered { hover } else { fill },
		);
		cx.stroke(Shape::rounded(rect.inflate(-0.5, -0.5), 11.5), 1.0, border);
		let style = Chip::style(cx.text_style("ui-xs"));
		let text = if copied {
			t(msg::ABOUT_COPIED).resolve()
		} else {
			self.label.clone()
		};
		let area = Rect::new(rect.x0 + 12.0, rect.y0, rect.x1 - 12.0 - 18.0, rect.y1);
		cx.draw_text(&text, &style, area, ink, TextAlign::Center);
		// A 12 px glyph at the end: two overlapping sheets, or a tick once copied.
		let glyph = Rect::new(
			rect.x1 - 12.0 - 12.0,
			rect.y0 + 6.0,
			rect.x1 - 12.0,
			rect.y0 + 18.0,
		);
		let mut path = BezPath::new();
		if copied {
			path.move_to((glyph.x0 + 1.5, glyph.y0 + 6.5));
			path.line_to((glyph.x0 + 4.8, glyph.y0 + 9.8));
			path.line_to((glyph.x1 - 1.0, glyph.y0 + 2.5));
			cx.stroke(Shape::Path(path), 1.4, accent);
		} else {
			let back = Rect::new(glyph.x0 + 3.0, glyph.y0, glyph.x1, glyph.y0 + 8.5);
			let front = Rect::new(glyph.x0, glyph.y0 + 3.5, glyph.x1 - 3.0, glyph.y1);
			path.extend(back.to_path(0.1).elements().iter().copied());
			path.extend(front.to_path(0.1).elements().iter().copied());
			cx.stroke(Shape::Path(path), 1.1, ink);
		}
	}

	fn event(&self, cx: &mut EventCx<'_, AboutMsg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => cx.consume(),
			WidgetEvent::Click {
				button: PointerButton::Primary,
				..
			} => {
				self.press(cx);
				cx.consume();
			}
			WidgetEvent::Key(key)
				if key.pressed
					&& !key.repeat && !key.modifiers.ctrl
					&& !key.modifiers.alt
					&& matches!(key.key, Key::Enter | Key::Space) =>
			{
				self.press(cx);
				cx.consume();
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Button);
		node.set_label(t(msg::ABOUT_COPY).resolve());
		node.set_description(self.label.clone());
		node.add_action(Action::Click);
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, _theme: &lintel_tokens::Theme) -> f32 {
		12.0
	}
}

/// A link: a 28 px outlined button that asks the app to open an address.
struct LinkButton {
	label: UiText,
	position: usize,
}

impl Widget<AboutMsg> for LinkButton {
	fn measure(&self, cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		let style = TextStyle {
			size: 12.0,
			..cx.text_style("ui-sm")
		};
		let text = cx.measure_text(&self.label.resolve(), &style, None);
		Size::new(text.width + 24.0, 28.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let interaction = cx.interaction();
		let (hover, border, ink) = {
			let chrome = &cx.theme().chrome;
			(
				chrome.control_bg_hover,
				cx.theme().border.default,
				chrome.text_primary,
			)
		};
		if interaction.hovered {
			cx.fill(Shape::rounded(rect, 7.0), hover);
		}
		cx.stroke(Shape::rounded(rect.inflate(-0.5, -0.5), 6.5), 1.0, border);
		let style = TextStyle {
			size: 12.0,
			..cx.text_style("ui-sm")
		};
		cx.draw_text(&self.label.resolve(), &style, rect, ink, TextAlign::Center);
	}

	fn event(&self, cx: &mut EventCx<'_, AboutMsg>, event: &WidgetEvent) {
		match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				..
			} => cx.consume(),
			WidgetEvent::Click {
				button: PointerButton::Primary,
				..
			} => {
				cx.emit(AboutMsg::Link(self.position));
				cx.consume();
			}
			WidgetEvent::Key(key)
				if key.pressed
					&& !key.repeat && !key.modifiers.ctrl
					&& !key.modifiers.alt
					&& matches!(key.key, Key::Enter | Key::Space) =>
			{
				cx.emit(AboutMsg::Link(self.position));
				cx.consume();
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		let mut node = Node::new(Role::Link);
		node.set_label(self.label.resolve());
		node.add_action(Action::Click);
		Some(Access::new(node))
	}

	fn focusable(&self) -> bool {
		true
	}

	fn focus_radius(&self, _theme: &lintel_tokens::Theme) -> f32 {
		7.0
	}
}

// --- The art --------------------------------------------------------------------------------

/// What a drag has made of the art: its turn about the vertical axis, and the coast after a
/// release.
#[derive(Default)]
struct Spin {
	/// The turn in radians when the pointer was last on it, or when the coast began.
	angle: f64,
	/// The speed it was let go at, in radians a second.
	velocity: f64,
	dragging: bool,
	last_x: f64,
	last_at: Duration,
	/// When it was let go.
	released: Option<Duration>,
}

/// How long the coast takes to lose most of its speed, in seconds.
const COAST: f64 = 0.25;
/// Radians of turn for each pixel of drag.
const PER_PIXEL: f64 = 0.012;

impl Spin {
	/// Where the art is turned to at `now`.
	fn at(&self, now: Duration, coasting: bool) -> f64 {
		match self.released {
			Some(released) if coasting && !self.dragging => {
				let seconds = now.saturating_sub(released).as_secs_f64();
				self.angle + self.velocity * COAST * (1.0 - (-seconds / COAST).exp())
			}
			_ => self.angle,
		}
	}

	fn moving(&self, now: Duration) -> bool {
		self.released.is_some_and(|released| {
			!self.dragging
				&& self.velocity.abs() > 0.05
				&& now.saturating_sub(released).as_secs_f64() < COAST * 6.0
		})
	}
}

struct Art {
	art: AboutArt,
}

/// A shape's path, moved by `by`.
fn moved(shape: &impl peniko::kurbo::Shape, by: Affine) -> BezPath {
	let mut path = shape.to_path(0.1);
	path.apply_affine(by);
	path
}

impl Art {
	fn paint_mark(&self, cx: &mut PaintCx<'_>, master: &'static str) {
		let rect = cx.rect();
		let centre = Point::new((rect.x0 + rect.x1) / 2.0, (rect.y0 + rect.y1) / 2.0);
		// The sway and the bob. Under reduced motion each cycle rests, so the art is still.
		let sway =
			((f64::from(cx.cycle(2222)) * std::f64::consts::TAU).sin()) * 3.0_f64.to_radians();
		let bob = (f64::from(cx.cycle(1667)) * std::f64::consts::TAU).sin() * 3.0;
		let now = cx.frame_time();
		let (angle, moving) = cx.state::<Spin>().map_or((0.0, false), |spin| {
			(spin.at(now, !cx.reduced_motion()), spin.moving(now))
		});
		if moving && !cx.reduced_motion() {
			cx.request_frame();
		}
		let across = angle.cos();
		let accent = cx.theme().chrome.accent;
		glow(cx, centre, 96.0, Rgba { a: 60, ..accent });
		let lift = Affine::translate((centre.x, centre.y - bob))
			* Affine::rotate(sway)
			* Affine::scale_non_uniform(across, 1.0)
			* Affine::translate((-centre.x, -centre.y));
		// The shadow squeezes as the tile turns and softens as it bobs up.
		let shadow_width = 56.0 * across.abs().max(0.08);
		let shadow = Rect::new(
			centre.x - shadow_width,
			centre.y + TILE / 2.0 + 22.0,
			centre.x + shadow_width,
			centre.y + TILE / 2.0 + 30.0,
		);
		cx.fill(
			Shape::rounded(shadow, 4.0),
			Rgba {
				r: 0,
				g: 0,
				b: 0,
				a: (70.0 - bob * 4.0).clamp(30.0, 90.0) as u8,
			},
		);
		let tile = Rect::new(
			centre.x - TILE / 2.0,
			centre.y - TILE / 2.0,
			centre.x + TILE / 2.0,
			centre.y + TILE / 2.0,
		);
		let facing = (0.55 + 0.45 * across.abs()) as f32;
		cx.fill(
			Shape::Path(moved(
				&peniko::kurbo::RoundedRect::from_rect(tile, 28.0),
				lift,
			)),
			Rgba::rgb(0x0e, 0x0d, 0x12),
		);
		cx.stroke(
			Shape::Path(moved(
				&peniko::kurbo::RoundedRect::from_rect(tile.inflate(-0.5, -0.5), 27.5),
				lift,
			)),
			1.0,
			Rgba::rgb(255, 255, 255).with_opacity(0.10),
		);
		// The mark: a 32 unit master, drawn 72 px across the middle of the tile.
		let mut mark = crate::window_buttons::parse_master(master);
		let side = 72.0;
		mark.apply_affine(
			lift * Affine::translate((centre.x - side / 2.0, centre.y - side / 2.0))
				* Affine::scale(side / 32.0),
		);
		cx.fill(Shape::Path(mark), accent.with_opacity(facing));
	}

	fn paint_panel(&self, cx: &mut PaintCx<'_>, master: &'static str) {
		let rect = cx.rect();
		let panel = Rect::new(
			rect.x0 + 20.0,
			rect.y0 + 40.0,
			rect.x1 - 20.0,
			rect.y1 - 40.0,
		);
		cx.fill(Shape::rounded(panel, 10.0), Rgba::rgb(0x0a, 0x0a, 0x0d));
		let width = 160.0;
		let height = width / crate::lockup::width_at(master, 1.0);
		let (accent, ink) = (cx.theme().chrome.accent, Rgba::rgb(0xf4, 0xf1, 0xea));
		crate::lockup::paint(
			cx,
			master,
			Point::new(
				(rect.x0 + rect.x1) / 2.0 - width / 2.0,
				(rect.y0 + rect.y1) / 2.0 - height / 2.0,
			),
			height,
			accent,
			ink,
		);
	}
}

impl Widget<AboutMsg> for Art {
	fn paint(&self, cx: &mut PaintCx<'_>) {
		match self.art {
			AboutArt::Mark(master) => self.paint_mark(cx, master),
			AboutArt::Panel(master) => self.paint_panel(cx, master),
		}
	}

	fn event(&self, cx: &mut EventCx<'_, AboutMsg>, event: &WidgetEvent) {
		if !matches!(self.art, AboutArt::Mark(_)) {
			return;
		}
		let now = cx.frame_time();
		let reduced = cx.reduced_motion();
		match event {
			WidgetEvent::PointerDown {
				button: PointerButton::Primary,
				pos,
			} => {
				let spin = cx.state_mut::<Spin>();
				spin.angle = spin.at(now, !reduced);
				spin.velocity = 0.0;
				spin.released = None;
				spin.dragging = true;
				spin.last_x = pos.x;
				spin.last_at = now;
				cx.consume();
			}
			WidgetEvent::PointerMove { pos } => {
				let spin = cx.state_mut::<Spin>();
				if spin.dragging {
					let turn = (pos.x - spin.last_x) * PER_PIXEL;
					spin.angle += turn;
					let seconds = now.saturating_sub(spin.last_at).as_secs_f64();
					if seconds > 0.0 {
						spin.velocity = 0.6 * spin.velocity + 0.4 * (turn / seconds);
					}
					spin.last_x = pos.x;
					spin.last_at = now;
					cx.request_repaint();
				}
			}
			WidgetEvent::PointerUp {
				button: PointerButton::Primary,
				..
			} => {
				let spin = cx.state_mut::<Spin>();
				if spin.dragging {
					spin.dragging = false;
					spin.released = Some(now);
					if reduced {
						spin.velocity = 0.0;
					}
					cx.request_frame();
				}
			}
			_ => {}
		}
	}

	fn access(&self, _cx: &AccessCx<'_>) -> Option<Access> {
		// The art is decorative.
		None
	}
}
