// The open menu: the window-sized layer that draws panels over everything and takes their input.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The open menu: the window-sized layer that draws panels over everything and takes their input.
//!
//! Core has no overlay layer yet, so menus draw inside the window by composition (UIK-119): the
//! window root is a stack of the content and one [`MenuLayer`], last, so it paints over the
//! content and is hit first. The layer takes part in hit testing and focus only while a menu is
//! open. Then it has the keyboard focus (the widget that opened the menu asked for it and gets it
//! back on close), so every key reaches the menu's rules in `menu_model.rs`, and a click outside
//! the panels closes the menu.
//!
//! Panels are measured and placed here by [`layout`], from the model, the open [`Session`], the
//! anchors the bar and the app menu button recorded, and the window's size. Paint, pointer input
//! and the accessibility tree all read the same layout.

use std::sync::Arc;

use accesskit::{Action, HasPopup, Node, Orientation, Role, Toggled};
use lintel_core::event::{Key, PointerButton, WidgetEvent};
use lintel_core::geometry::{BezPath, Point, Rect, Size};
use lintel_core::text_measure::{TextFamily, TextStyle};
use lintel_core::widget::{
	Access, AccessCx, Bounds, EventCx, MeasureCx, PaintCx, TextAlign, Widget,
};
use lintel_i18n::{Direction, UiText, msg, t};
use lintel_scene::Shape;
use lintel_text::{Face, FontOptions, ShapedText, TextSystem};
use lintel_tokens::Theme;
use peniko::kurbo::{Affine, Vec2};

use lintel_core::popup::Placements;

use crate::menu_model::{
	AppMark, ItemKind, MenuEntry, MenuHeader, Menus, Mnemonic, Session, Source,
};
use crate::popup_seam::{self, PopupAware};

/// The width of a hairline, in logical pixels.
const HAIRLINE: f64 = 1.0;

thread_local! {
	static SYSTEM: TextSystem = TextSystem::new(FontOptions::bundled_only());
}

/// The base UI style for `theme`.
pub(crate) fn base_style(theme: &Theme, rtl: bool) -> TextStyle {
	match theme.type_style("ui-base") {
		Some(style) => TextStyle::from_token(style, rtl),
		None => TextStyle {
			family: TextFamily::Body,
			size: theme.font_size.base,
			weight: 400,
			line_height: theme.font_size.base * 1.45,
			rtl,
		},
	}
}

fn shape(text: &str, style: &TextStyle) -> Arc<ShapedText> {
	let face = match style.family {
		TextFamily::Body => Face::Body,
		TextFamily::Heading => Face::Heading,
		TextFamily::Mono => Face::Mono,
	};
	let mut shaped = lintel_text::TextStyle::new(face, style.size);
	shaped.line_height = (style.size > 0.0).then(|| style.line_height / style.size);
	shaped.direction = if style.rtl {
		lintel_text::Direction::Rtl
	} else {
		lintel_text::Direction::Ltr
	};
	SYSTEM.with(|system| system.shape(text, &shaped, None))
}

/// The width of `text` in `style`, in logical pixels.
pub(crate) fn text_width(text: &str, style: &TextStyle) -> f64 {
	if text.is_empty() {
		return 0.0;
	}
	f64::from(shape(text, style).width())
}

/// Every size a menu uses, from the theme's scales.
pub(crate) struct Metrics {
	pub style: TextStyle,
	pub row: f64,
	pub pad_x: f64,
	pub pad_y: f64,
	pub separator: f64,
	pub indicator: f64,
	/// The side of an item's icon, and the space after it.
	pub icon: f64,
	pub icon_gap: f64,
	pub column_gap: f64,
	pub min_width: f64,
	pub radius: f64,
	pub chevron: f64,
}

impl Metrics {
	pub(crate) fn new(theme: &Theme, rtl: bool) -> Metrics {
		let style = base_style(theme, rtl);
		let spacing = &theme.spacing;
		Metrics {
			row: f64::from(style.line_height) + f64::from(spacing.s1) * 2.0,
			pad_x: f64::from(spacing.s3),
			pad_y: f64::from(spacing.s1),
			separator: f64::from(spacing.s2),
			indicator: f64::from(theme.font_size.lg) + f64::from(spacing.s1),
			icon: 16.0,
			icon_gap: f64::from(spacing.s2),
			column_gap: f64::from(spacing.s6),
			min_width: f64::from(spacing.s14) * 3.0,
			radius: f64::from(theme.radius.sm),
			chevron: f64::from(spacing.s2),
			style,
		}
	}
}

/// The side of the app mark in the app menu's header, in logical pixels.
const MARK_SIDE: f64 = 24.0;

/// How tall a lockup is drawn in the header.
const LOCKUP_HEIGHT: f64 = 22.0;

/// The master's grid: `assets/icon.svg` is drawn on 32 units.
const MARK_GRID: f64 = 32.0;

impl Metrics {
	/// The style of a heading over a group of items: a little smaller, semibold.
	fn heading_style(&self) -> TextStyle {
		TextStyle {
			size: self.style.size * 0.86,
			weight: 600,
			line_height: self.style.line_height * 0.86,
			..self.style
		}
	}

	/// The style of the app's name in the header: a little larger, semibold.
	fn header_style(&self, mark: AppMark) -> TextStyle {
		let (grow, family) = match mark {
			AppMark::Icon(_) => (1.08, self.style.family),
			AppMark::Wordmark(_) => (1.5, TextFamily::Heading),
		};
		TextStyle {
			size: self.style.size * grow,
			weight: 600,
			line_height: self.style.line_height * grow,
			family,
			..self.style
		}
	}

	fn heading_height(&self) -> f64 {
		self.heading_style().line_height as f64 + self.pad_y * 2.0 + self.pad_y
	}

	fn header_height(&self) -> f64 {
		MARK_SIDE + self.pad_y * 3.0
	}

	/// How tall the row for `entry` is.
	fn height_of<Msg>(&self, entry: &MenuEntry<Msg>) -> f64 {
		match entry {
			MenuEntry::Separator => self.separator,
			MenuEntry::Heading(_) => self.heading_height(),
			MenuEntry::Header(_) => self.header_height(),
			_ => self.row,
		}
	}
}

/// One row of a panel: the box and the entry it shows.
#[derive(Clone, Debug)]
pub(crate) struct Row {
	pub rect: Rect,
	pub entry: usize,
}

/// One panel: its box, its rows, and which parts of a row it has room for.
#[derive(Clone, Debug)]
pub(crate) struct Panel {
	pub level: usize,
	pub rect: Rect,
	pub rows: Vec<Row>,
	/// A column at the start for ticks and dots.
	pub indicator: bool,
	/// A column for items' icons, kept on every row when any entry has one.
	pub icons: bool,
	/// The width of the shortcut and chevron column at the end, 0 when there is none.
	pub trailing: f64,
}

/// The text of an entry as shown: its label with the marker removed.
fn label_of<Msg>(entry: &MenuEntry<Msg>) -> Option<Mnemonic> {
	entry.label().map(|label| Mnemonic::parse(&label.resolve()))
}

fn shortcut_text<Msg>(entry: &MenuEntry<Msg>) -> Option<String> {
	match entry {
		MenuEntry::Item(item) => item.shortcut.map(|shortcut| shortcut.label()),
		_ => None,
	}
}

fn measure_panel<Msg>(
	entries: &[MenuEntry<Msg>],
	metrics: &Metrics,
	level: usize,
	theme: &Theme,
) -> Panel {
	let _ = theme;
	let indicator = entries.iter().any(|entry| {
		matches!(
			entry,
			MenuEntry::Item(item) if !matches!(item.kind, ItemKind::Action)
		)
	});
	let icons = entries.iter().any(|entry| entry.icon().is_some());
	let mut label_width = 0.0_f64;
	let mut trailing = 0.0_f64;
	let mut height = metrics.pad_y * 2.0;
	for entry in entries {
		match entry {
			MenuEntry::Separator => height += metrics.separator,
			MenuEntry::Heading(text) => {
				height += metrics.height_of(entry);
				let style = metrics.heading_style();
				label_width = label_width.max(text_width(&text.resolve(), &style));
			}
			MenuEntry::Header(header) => {
				height += metrics.height_of(entry);
				let style = metrics.header_style(header.mark);
				let (mark, name) = match header.mark {
					AppMark::Icon(_) => (
						MARK_SIDE + metrics.pad_y * 2.0,
						text_width(&header.name.resolve(), &style),
					),
					AppMark::Wordmark(master) => {
						(0.0, crate::lockup::width_at(master, LOCKUP_HEIGHT))
					}
				};
				label_width = label_width.max(mark + name);
			}
			_ => {
				height += metrics.row;
				if let Some(label) = label_of(entry) {
					label_width = label_width.max(text_width(&label.text, &metrics.style));
				}
				if let Some(text) = shortcut_text(entry) {
					trailing = trailing.max(text_width(&text, &metrics.style));
				}
				if matches!(entry, MenuEntry::Submenu(_)) {
					trailing = trailing.max(metrics.chevron * 2.0);
				}
			}
		}
	}
	let indicator_width = if indicator { metrics.indicator } else { 0.0 };
	let icon_width = if icons {
		metrics.icon + metrics.icon_gap
	} else {
		0.0
	};
	let gap = if trailing > 0.0 {
		metrics.column_gap
	} else {
		0.0
	};
	let width = (metrics.pad_x * 2.0 + indicator_width + icon_width + label_width + gap + trailing)
		.max(metrics.min_width)
		.ceil()
		+ metrics.pad_y * 2.0;
	Panel {
		level,
		rect: Rect::new(0.0, 0.0, width, height),
		rows: Vec::new(),
		indicator,
		icons,
		trailing,
	}
}

fn place_rows<Msg>(panel: &mut Panel, entries: &[MenuEntry<Msg>], metrics: &Metrics) {
	let mut y = panel.rect.y0 + metrics.pad_y;
	panel.rows.clear();
	for (index, entry) in entries.iter().enumerate() {
		let height = metrics.height_of(entry);
		panel.rows.push(Row {
			rect: Rect::new(
				panel.rect.x0 + metrics.pad_y,
				y,
				panel.rect.x1 - metrics.pad_y,
				y + height,
			),
			entry: index,
		});
		y += height;
	}
}

/// How far a submenu overlaps the panel it opens from, so the pointer can cross without a gap.
fn overlap(theme: &Theme) -> f64 {
	f64::from(theme.spacing.s1)
}

/// The gap between a title and the panel under it.
fn drop_gap(theme: &Theme) -> f64 {
	f64::from(theme.spacing.s1) / 2.0
}

/// Measures and places every open panel of `session` inside `viewport`.
pub(crate) fn layout<Msg: Clone + 'static>(
	menus: &Menus<Msg>,
	session: &Session,
	viewport: Rect,
	theme: &Theme,
	rtl: bool,
) -> Vec<Panel> {
	layout_placed(menus, session, viewport, theme, rtl, None)
}

/// As [`layout`], and with popups: `placed` holds where the shell put each panel's popup, which
/// replaces the panel's own idea of where it goes (the compositor may have flipped or slid it).
pub(crate) fn layout_placed<Msg: Clone + 'static>(
	menus: &Menus<Msg>,
	session: &Session,
	viewport: Rect,
	theme: &Theme,
	rtl: bool,
	placed: Option<&Placements>,
) -> Vec<Panel> {
	let metrics = Metrics::new(theme, rtl);
	let mut panels: Vec<Panel> = Vec::new();
	for level in 0..session.highlight.len() {
		let entries = menus.entries_at(session, level);
		if entries.is_empty() {
			break;
		}
		let mut panel = measure_panel(entries, &metrics, level, theme);
		let (width, height) = (panel.rect.width(), panel.rect.height());
		let (x0, y0) = if level == 0 {
			let anchors = menus.state().anchors();
			let (edge, top) = match session.source {
				Source::Bar { menu } => anchors.titles.get(menu).map_or(
					(if rtl { viewport.x1 } else { viewport.x0 }, viewport.y0),
					|title| {
						(
							if rtl { title.x1 } else { title.x0 },
							title.y1 + drop_gap(theme),
						)
					},
				),
				Source::App => anchors.app_button.map_or(
					(if rtl { viewport.x1 } else { viewport.x0 }, viewport.y0),
					|(_, button)| {
						(
							if rtl { button.x1 } else { button.x0 },
							button.y1 + drop_gap(theme),
						)
					},
				),
				Source::Context { at, .. } => (at.x, at.y),
			};
			(if rtl { edge - width } else { edge }, top)
		} else {
			let parent = &panels[level - 1];
			let chosen = session.highlight[level - 1];
			let row_top = parent
				.rows
				.iter()
				.find(|row| Some(row.entry) == chosen)
				.map_or(parent.rect.y0, |row| row.rect.y0);
			let lap = overlap(theme);
			let beside_end = if rtl {
				parent.rect.x0 + lap - width
			} else {
				parent.rect.x1 - lap
			};
			let beside_start = if rtl {
				parent.rect.x1 - lap
			} else {
				parent.rect.x0 + lap - width
			};
			let fits = |x: f64| x >= viewport.x0 && x + width <= viewport.x1;
			let x = if fits(beside_end) {
				beside_end
			} else if fits(beside_start) {
				beside_start
			} else {
				beside_end
			};
			(x, row_top - metrics.pad_y)
		};
		let x0 = x0.min(viewport.x1 - width).max(viewport.x0);
		let y0 = y0.min(viewport.y1 - height).max(viewport.y0);
		let (x0, y0) = match popup_seam::placed(placed, level) {
			Some(rect) => (rect.x0, rect.y0),
			None => (x0, y0),
		};
		panel.rect = Rect::new(x0, y0, x0 + width, y0 + height);
		place_rows(&mut panel, entries, &metrics);
		panels.push(panel);
	}
	panels
}

/// A span `width` wide that starts `offset` in from the start edge of `row`.
fn from_start(row: Rect, offset: f64, width: f64, rtl: bool) -> Rect {
	if rtl {
		Rect::new(row.x1 - offset - width, row.y0, row.x1 - offset, row.y1)
	} else {
		Rect::new(row.x0 + offset, row.y0, row.x0 + offset + width, row.y1)
	}
}

/// A span `width` wide that starts `offset` in from the end edge of `row`.
fn from_end(row: Rect, offset: f64, width: f64, rtl: bool) -> Rect {
	from_start(row, row.width() - offset - width, width, rtl)
}

/// Draws `label` into `area` and underlines its marked letter.
pub(crate) fn draw_label(
	cx: &mut PaintCx<'_>,
	label: &Mnemonic,
	style: &TextStyle,
	area: Rect,
	colour: lintel_tokens::Rgba,
	underline: bool,
) {
	cx.draw_text(&label.text, style, area, colour, TextAlign::Start);
	let Some((start, end)) = label.mark.filter(|_| underline) else {
		return;
	};
	let before = text_width(&label.text[..start], style);
	let marked = text_width(&label.text[start..end], style);
	let rtl = cx.is_rtl();
	let (x0, x1) = if rtl {
		let right = area.x1 - before;
		(right - marked, right)
	} else {
		(area.x0 + before, area.x0 + before + marked)
	};
	let size = f64::from(style.size);
	let y = area.y0 + (area.height() + f64::from(style.line_height)) / 2.0 - size * 0.12;
	let mut line = BezPath::new();
	line.move_to((x0, y));
	line.line_to((x1, y));
	cx.stroke(line, HAIRLINE, colour);
}

fn tick(centre: Point, size: f64) -> BezPath {
	let mut path = BezPath::new();
	path.move_to((centre.x - size * 0.45, centre.y + size * 0.02));
	path.line_to((centre.x - size * 0.12, centre.y + size * 0.36));
	path.line_to((centre.x + size * 0.48, centre.y - size * 0.32));
	path
}

fn chevron(centre: Point, size: f64, towards_right: bool) -> BezPath {
	let reach = if towards_right { size } else { -size };
	let mut path = BezPath::new();
	path.move_to((centre.x - reach / 2.0, centre.y - size));
	path.line_to((centre.x + reach / 2.0, centre.y));
	path.line_to((centre.x - reach / 2.0, centre.y + size));
	path
}

fn paint_panel<Msg: Clone + 'static>(
	cx: &mut PaintCx<'_>,
	menus: &Menus<Msg>,
	session: &Session,
	panel: &Panel,
	metrics: &Metrics,
	shadow: bool,
) {
	let entries = menus.entries_at(session, panel.level);
	let theme_shadow = cx.theme().shadow.panel;
	let outer = Shape::rounded(panel.rect, f64::from(cx.theme().radius.md));
	// A soft shadow: three growing rounded rectangles, each faint, under the panel. A popup has
	// the shell's own shadow, drawn around its surface.
	for step in 1..=(if shadow { 3_u32 } else { 0 }) {
		let grow = f64::from(step) * (f64::from(theme_shadow.blur.max(6.0)) / 6.0);
		let shape = Shape::rounded(
			Rect::new(
				panel.rect.x0 - grow + f64::from(theme_shadow.offset_x),
				panel.rect.y0 - grow + f64::from(theme_shadow.offset_y),
				panel.rect.x1 + grow + f64::from(theme_shadow.offset_x),
				panel.rect.y1 + grow + f64::from(theme_shadow.offset_y),
			),
			f64::from(cx.theme().radius.md) + grow,
		);
		cx.fill(shape, theme_shadow.colour.with_opacity(0.12 / step as f32));
	}
	cx.fill(outer, cx.theme().chrome.bg_menu);
	cx.stroke(
		Shape::rounded(
			panel.rect.inflate(-HAIRLINE / 2.0, -HAIRLINE / 2.0),
			f64::from(cx.theme().radius.md) - HAIRLINE / 2.0,
		),
		HAIRLINE,
		cx.theme().border.default,
	);
	let highlighted = session.highlight.get(panel.level).copied().flatten();
	for row in &panel.rows {
		let Some(entry) = entries.get(row.entry) else {
			continue;
		};
		match entry {
			MenuEntry::Separator => {
				let y = (row.rect.y0 + row.rect.y1) / 2.0;
				let mut line = BezPath::new();
				line.move_to((row.rect.x0 + metrics.pad_x / 2.0, y));
				line.line_to((row.rect.x1 - metrics.pad_x / 2.0, y));
				cx.stroke(line, HAIRLINE, cx.theme().border.default);
			}
			MenuEntry::Heading(text) => {
				let style = metrics.heading_style();
				let area = from_start(
					row.rect,
					metrics.pad_x,
					(row.rect.width() - metrics.pad_x * 2.0).max(0.0),
					cx.is_rtl(),
				);
				// Sat low in its row, so it reads as belonging to the items beneath it.
				let area = Rect::new(area.x0, area.y0 + metrics.pad_y * 2.0, area.x1, area.y1);
				cx.draw_text(
					&text.resolve(),
					&style,
					area,
					cx.theme().text.muted,
					TextAlign::Start,
				);
			}
			MenuEntry::Header(header) => paint_header(cx, header, row, metrics),
			_ => paint_row(
				cx,
				entry,
				row,
				panel,
				metrics,
				highlighted == Some(row.entry),
				menus.mnemonics_visible(Some(session)),
			),
		}
	}
}

/// The app's mark and name at the head of the app menu: an icon and the name in type, or a
/// lockup that is both ([`AppMark::Wordmark`]).
fn paint_header(cx: &mut PaintCx<'_>, header: &MenuHeader, row: &Row, metrics: &Metrics) {
	let rtl = cx.is_rtl();
	if let AppMark::Wordmark(master) = header.mark {
		let width = crate::lockup::width_at(master, LOCKUP_HEIGHT);
		let slot = from_start(row.rect, metrics.pad_x, width, rtl);
		let top = (row.rect.y0 + row.rect.y1) / 2.0 - LOCKUP_HEIGHT / 2.0;
		let (accent, ink) = (cx.theme().chrome.accent, cx.theme().text.primary);
		crate::lockup::paint(
			cx,
			master,
			lintel_core::geometry::Point::new(slot.x0, top),
			LOCKUP_HEIGHT,
			accent,
			ink,
		);
		return;
	}
	let style = metrics.header_style(header.mark);
	let mut offset = metrics.pad_x;
	if let AppMark::Icon(master) = header.mark {
		let slot = from_start(row.rect, offset, MARK_SIDE, rtl);
		let top = (row.rect.y0 + row.rect.y1) / 2.0 - MARK_SIDE / 2.0;
		let mut path = crate::window_buttons::parse_master(master);
		let scale = MARK_SIDE / MARK_GRID;
		path.apply_affine(
			peniko::kurbo::Affine::translate((slot.x0, top)) * peniko::kurbo::Affine::scale(scale),
		);
		let accent = cx.theme().chrome.accent;
		cx.fill(Shape::Path(path), accent);
		offset += MARK_SIDE + metrics.pad_y * 2.0;
	}
	let area = from_start(
		row.rect,
		offset,
		(row.rect.width() - offset - metrics.pad_x).max(0.0),
		rtl,
	);
	let colour = cx.theme().text.primary;
	cx.draw_text(
		&header.name.resolve(),
		&style,
		area,
		colour,
		TextAlign::Start,
	);
}

fn paint_row<Msg>(
	cx: &mut PaintCx<'_>,
	entry: &MenuEntry<Msg>,
	row: &Row,
	panel: &Panel,
	metrics: &Metrics,
	highlighted: bool,
	underline: bool,
) {
	let rtl = cx.is_rtl();
	let enabled = entry.selectable();
	if highlighted && enabled {
		cx.fill(
			Shape::rounded(row.rect, metrics.radius),
			cx.theme().chrome.accent_soft,
		);
	}
	let colour = if enabled {
		cx.theme().text.primary
	} else {
		cx.theme().text.muted
	};
	let accent = if enabled {
		cx.theme().chrome.accent
	} else {
		cx.theme().text.muted
	};
	let indicator_width = if panel.indicator {
		metrics.indicator
	} else {
		0.0
	};
	if let MenuEntry::Item(item) = entry {
		let box_ = from_start(row.rect, metrics.pad_x, metrics.indicator, rtl);
		let centre = Point::new((box_.x0 + box_.x1) / 2.0, (box_.y0 + box_.y1) / 2.0);
		match item.kind {
			ItemKind::Check(true) => {
				cx.stroke(
					tick(centre, f64::from(cx.theme().font_size.base)),
					1.75,
					accent,
				);
			}
			ItemKind::Radio(true) => {
				let radius = f64::from(cx.theme().spacing.s1) * 0.9;
				cx.fill(
					Shape::rounded(
						Rect::new(
							centre.x - radius,
							centre.y - radius,
							centre.x + radius,
							centre.y + radius,
						),
						radius,
					),
					accent,
				);
			}
			_ => {}
		}
	}
	let icon_width = if panel.icons {
		metrics.icon + metrics.icon_gap
	} else {
		0.0
	};
	if let Some(glyph) = entry.icon() {
		let box_ = from_start(row.rect, metrics.pad_x + indicator_width, metrics.icon, rtl);
		let top = ((row.rect.y0 + row.rect.y1) / 2.0 - metrics.icon / 2.0).round();
		let mut path = glyph.path().clone();
		let mirrored = rtl && glyph.mirrors_in_rtl();
		let flip = if mirrored {
			Affine::translate(Vec2::new(box_.x0 + metrics.icon, top))
				* Affine::scale_non_uniform(-1.0, 1.0)
		} else {
			Affine::translate(Vec2::new(box_.x0, top))
		};
		path.apply_affine(flip * Affine::scale(metrics.icon / 16.0));
		cx.stroke(Shape::Path(path), 1.25, colour);
	}
	let trailing = if panel.trailing > 0.0 {
		panel.trailing + metrics.column_gap
	} else {
		0.0
	};
	let label_width =
		row.rect.width() - metrics.pad_x - indicator_width - icon_width - trailing - metrics.pad_y;
	let area = from_start(
		row.rect,
		metrics.pad_x + indicator_width + icon_width,
		label_width.max(0.0),
		rtl,
	);
	if let Some(label) = label_of(entry) {
		draw_label(cx, &label, &metrics.style, area, colour, underline);
	}
	if let Some(text) = shortcut_text(entry) {
		let area = from_end(row.rect, metrics.pad_x, panel.trailing + 2.0, rtl);
		let muted = if enabled {
			cx.theme().text.secondary
		} else {
			cx.theme().text.muted
		};
		cx.draw_text(&text, &metrics.style, area, muted, TextAlign::End);
	}
	if matches!(entry, MenuEntry::Submenu(_)) {
		let edge = if rtl {
			row.rect.x0 + metrics.pad_x + metrics.chevron
		} else {
			row.rect.x1 - metrics.pad_x - metrics.chevron
		};
		let centre = Point::new(edge, (row.rect.y0 + row.rect.y1) / 2.0);
		let colour = if enabled {
			cx.theme().text.secondary
		} else {
			cx.theme().text.muted
		};
		cx.stroke(chevron(centre, metrics.chevron / 2.0, !rtl), 1.5, colour);
	}
}

/// The layer.
pub struct MenuLayer<Msg> {
	menus: Menus<Msg>,
}

impl<Msg: Clone + 'static> MenuLayer<Msg> {
	pub(crate) fn new(menus: Menus<Msg>) -> MenuLayer<Msg> {
		MenuLayer { menus }
	}

	fn open(&self) -> bool {
		self.menus.state().is_open()
	}

	/// The panel row under `pos`, topmost panel first: `(level, entry)`.
	fn row_at(panels: &[Panel], pos: Point) -> Option<(usize, usize)> {
		for panel in panels.iter().rev() {
			if panel.rect.contains(pos) {
				return panel
					.rows
					.iter()
					.find(|row| row.rect.contains(pos))
					.map(|row| (panel.level, row.entry));
			}
		}
		None
	}

	fn over_panel(panels: &[Panel], pos: Point) -> bool {
		panels.iter().any(|panel| panel.rect.contains(pos))
	}

	/// The bar title under `pos`, when the menu came from the bar.
	fn title_at(&self, session: &Session, pos: Point) -> Option<usize> {
		if !matches!(session.source, Source::Bar { .. }) {
			return None;
		}
		let anchors = self.menus.state().anchors();
		anchors.titles.iter().position(|title| title.contains(pos))
	}

	/// The open panels as an event sees them: inside the window, or where the shell put each popup.
	fn panels_for_event(&self, cx: &mut EventCx<'_, Msg>, session: &Session) -> Vec<Panel> {
		let rtl = cx.direction() == Direction::RightToLeft;
		if cx.wants_popups() {
			let placed = cx.state_mut::<Placements>().clone();
			layout_placed(
				&self.menus,
				session,
				popup_seam::UNBOUNDED,
				cx.theme(),
				rtl,
				Some(&placed),
			)
		} else {
			layout(&self.menus, session, cx.rect(), cx.theme(), rtl)
		}
	}

	/// What a popup for the panel at `level` asks of the shell: where it opens from and how it may
	/// be moved to stay on the screen.
	fn popup_spec(
		&self,
		owner: lintel_core::id::WidgetId,
		session: &Session,
		panels: &[Panel],
		level: usize,
		theme: &Theme,
		rtl: bool,
	) -> lintel_core::popup::PopupSpec {
		let size = panels[level].rect.size();
		if level == 0 {
			let anchors = self.menus.state().anchors();
			let gap = drop_gap(theme);
			let below = |rect: Rect| Rect::new(rect.x0, rect.y0, rect.x1, rect.y1 + gap);
			return match session.source {
				Source::Bar { menu } => {
					let title = anchors.titles.get(menu).copied().unwrap_or(panels[0].rect);
					popup_seam::below(owner, below(title), size, rtl)
				}
				Source::App => {
					let button = anchors
						.app_button
						.map_or(panels[0].rect, |(_, button)| button);
					popup_seam::below(owner, below(button), size, rtl)
				}
				Source::Context { at, .. } => popup_seam::at_point(owner, at, size, rtl),
			};
		}
		let parent = &panels[level - 1];
		let chosen = session.highlight[level - 1];
		let (top, bottom) = parent
			.rows
			.iter()
			.find(|row| Some(row.entry) == chosen)
			.map_or((parent.rect.y0, parent.rect.y0), |row| {
				(row.rect.y0 - Metrics::new(theme, rtl).pad_y, row.rect.y1)
			});
		let lap = overlap(theme);
		let anchor = Rect::new(parent.rect.x0 + lap, top, parent.rect.x1 - lap, bottom);
		popup_seam::beside(owner, level, anchor, size, rtl)
	}

	fn set(&self, cx: &mut EventCx<'_, Msg>, session: &Session, next: Session) {
		if &next != session {
			cx.emit(
				self.menus
					.send(crate::menu_model::MenuEvent::Set(Some(next))),
			);
			cx.request_repaint();
		}
	}

	fn hover(&self, cx: &mut EventCx<'_, Msg>, session: &Session, level: usize, entry: usize) {
		let entries = self.menus.entries_at(session, level);
		let Some(chosen) = entries.get(entry).filter(|entry| entry.selectable()) else {
			return;
		};
		let mut next = session.clone();
		if session.highlight.get(level) == Some(&Some(entry)) {
			// Already there: only a submenu not yet open needs opening.
			if !matches!(chosen, MenuEntry::Submenu(_)) || session.level() != level {
				return;
			}
		} else {
			next.highlight.truncate(level + 1);
			next.highlight[level] = Some(entry);
		}
		if matches!(chosen, MenuEntry::Submenu(_)) {
			next.open_submenu(&self.menus, false);
		}
		next.find.clear();
		self.set(cx, session, next);
	}

	fn click(&self, cx: &mut EventCx<'_, Msg>, session: &Session, pos: Point) {
		let panels = self.panels_for_event(cx, session);
		if let Some((level, entry)) = Self::row_at(&panels, pos) {
			let entries = self.menus.entries_at(session, level);
			match entries.get(entry) {
				Some(MenuEntry::Item(item)) if item.enabled => {
					cx.emit(item.message.clone());
					self.menus.close(cx, session);
				}
				Some(MenuEntry::Submenu(_)) => self.hover(cx, session, level, entry),
				_ => {}
			}
			return;
		}
		if Self::over_panel(&panels, pos) {
			return;
		}
		// On the title that is already open, a click closes it; elsewhere it closes too.
		self.menus.close(cx, session);
	}

	fn pointer_move(&self, cx: &mut EventCx<'_, Msg>, session: &Session, pos: Point) {
		let panels = self.panels_for_event(cx, session);
		if let Some((level, entry)) = Self::row_at(&panels, pos) {
			self.hover(cx, session, level, entry);
			return;
		}
		if Self::over_panel(&panels, pos) {
			return;
		}
		if let Some(title) = self.title_at(session, pos)
			&& session.source != (Source::Bar { menu: title })
			&& self
				.menus
				.model()
				.menus
				.get(title)
				.is_some_and(|menu| menu.enabled)
		{
			let source = Source::Bar { menu: title };
			let next = Session::new(source, session.return_focus).keyboard(session.by_keyboard);
			self.set(cx, session, next);
		}
	}
}

impl<Msg: Clone + 'static> Widget<Msg> for MenuLayer<Msg> {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::ZERO
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		self.menus.state().anchors_mut().layer = Some(cx.id());
		let Some(session) = self.menus.state().session() else {
			return;
		};
		let rtl = cx.is_rtl();
		let metrics = Metrics::new(cx.theme(), rtl);
		if cx.wants_popups() {
			// One popup surface for each open panel. The list is in window coordinates, and
			// the shell draws the part inside `panel.rect` into its own surface.
			let placed = cx.state::<Placements>().cloned();
			let panels = layout_placed(
				&self.menus,
				session,
				popup_seam::UNBOUNDED,
				cx.theme(),
				rtl,
				placed.as_ref(),
			);
			let owner = cx.id();
			for (level, panel) in panels.iter().enumerate() {
				let mut spec = self.popup_spec(owner, session, &panels, level, cx.theme(), rtl);
				spec.radius = f64::from(cx.theme().radius.md);
				cx.popup(spec, panel.rect, |inner| {
					paint_panel(inner, &self.menus, session, panel, &metrics, false);
				});
			}
			return;
		}
		let panels = layout(&self.menus, session, cx.rect(), cx.theme(), rtl);
		for panel in &panels {
			paint_panel(cx, &self.menus, session, panel, &metrics, true);
		}
	}

	fn event(&self, cx: &mut EventCx<'_, Msg>, event: &WidgetEvent) {
		let Some(session) = self.menus.state().session() else {
			return;
		};
		match event {
			WidgetEvent::PointerMove { pos } => self.pointer_move(cx, session, *pos),
			WidgetEvent::PointerDown { .. } => cx.consume(),
			WidgetEvent::Click {
				button: PointerButton::Primary,
				pos,
			} => {
				self.click(cx, session, *pos);
				cx.consume();
			}
			WidgetEvent::Click { .. } => {
				self.menus.close(cx, session);
				cx.consume();
			}
			WidgetEvent::PopupClosed => self.menus.close(cx, session),
			WidgetEvent::FocusLost => {
				cx.emit(self.menus.send(crate::menu_model::MenuEvent::Set(None)));
			}
			WidgetEvent::Key(key) => {
				if !key.pressed {
					// Alt pressed and released alone closes a menu it opened.
					if key.key == Key::Alt {
						self.menus.close(cx, session);
						cx.consume();
					}
					return;
				}
				let rtl = cx.direction() == Direction::RightToLeft;
				let navigation = self.menus.navigate(session, key, rtl);
				if !navigation.handled {
					return;
				}
				match (navigation.session, navigation.activate) {
					(_, Some(message)) => {
						cx.emit(message);
						self.menus.close(cx, session);
					}
					(None, None) => self.menus.close(cx, session),
					(Some(next), None) => self.set(cx, session, next),
				}
				cx.consume();
			}
			_ => {}
		}
	}

	fn access(&self, cx: &AccessCx<'_>) -> Option<Access> {
		let session = self.menus.state().session()?;
		let rtl = cx.direction() == Direction::RightToLeft;
		let panels = if cx.wants_popups() {
			layout_placed(
				&self.menus,
				session,
				popup_seam::UNBOUNDED,
				cx.theme(),
				rtl,
				cx.state::<Placements>(),
			)
		} else {
			layout(&self.menus, session, cx.rect(), cx.theme(), rtl)
		};
		let mut menu = Node::new(Role::Menu);
		menu.set_label(self.name(session));
		menu.set_orientation(Orientation::Vertical);
		menu.add_action(Action::Click);
		let mut parts = Vec::new();
		let mut active = None;
		for panel in &panels {
			let entries = self.menus.entries_at(session, panel.level);
			let count = entries
				.iter()
				.filter(|entry| {
					!matches!(
						entry,
						MenuEntry::Separator | MenuEntry::Heading(_) | MenuEntry::Header(_)
					)
				})
				.count();
			let mut position = 0;
			for row in &panel.rows {
				let Some(entry) = entries.get(row.entry) else {
					continue;
				};
				let Some(node) = self.entry_node(entry, row, cx) else {
					continue;
				};
				position += 1;
				let mut node = node;
				if !matches!(entry, MenuEntry::Heading(_) | MenuEntry::Header(_)) {
					node.set_position_in_set(position);
					node.set_size_of_set(count);
				}
				let part = cx.id().part(1 + (panel.level * 1000 + row.entry) as u64);
				if session.highlight.get(panel.level).copied().flatten() == Some(row.entry)
					&& panel.level == session.level()
				{
					active = Some(part);
				}
				parts.push((part, node));
			}
		}
		if let Some(active) = active {
			menu.set_active_descendant(lintel_core::a11y::node_id(active));
		}
		Some(Access { node: menu, parts })
	}

	fn focusable(&self) -> bool {
		self.open()
	}

	fn hit_testable(&self) -> bool {
		self.open()
	}
}

impl<Msg: Clone + 'static> MenuLayer<Msg> {
	fn name(&self, session: &Session) -> String {
		match session.source {
			Source::Bar { menu } => self
				.menus
				.model()
				.menus
				.get(menu)
				.map(|menu| Mnemonic::parse(&menu.label.resolve()).text)
				.unwrap_or_default(),
			Source::App => t(msg::MENU_APP).resolve(),
			Source::Context { .. } => t(msg::MENU_CONTEXT).resolve(),
		}
	}

	/// A heading's node: a name and where it is, and no action.
	fn static_node(&self, mut node: Node, row: &Row, cx: &AccessCx<'_>) -> Node {
		let scale = cx.scale();
		node.set_bounds(accesskit::Rect {
			x0: row.rect.x0 * scale,
			y0: row.rect.y0 * scale,
			x1: row.rect.x1 * scale,
			y1: row.rect.y1 * scale,
		});
		node
	}

	fn entry_node(&self, entry: &MenuEntry<Msg>, row: &Row, cx: &AccessCx<'_>) -> Option<Node> {
		let mut node = match entry {
			MenuEntry::Separator => return None,
			MenuEntry::Heading(text) => {
				let mut node = Node::new(Role::Heading);
				node.set_label(plain(text));
				return Some(self.static_node(node, row, cx));
			}
			MenuEntry::Header(header) => {
				let mut node = Node::new(Role::Heading);
				node.set_label(plain(&header.name));
				return Some(self.static_node(node, row, cx));
			}
			MenuEntry::Item(item) => {
				let role = match item.kind {
					ItemKind::Action => Role::MenuItem,
					ItemKind::Check(_) => Role::MenuItemCheckBox,
					ItemKind::Radio(_) => Role::MenuItemRadio,
				};
				let mut node = Node::new(role);
				match item.kind {
					ItemKind::Check(on) | ItemKind::Radio(on) => {
						node.set_toggled(if on { Toggled::True } else { Toggled::False });
					}
					ItemKind::Action => {}
				}
				if let Some(shortcut) = item.shortcut {
					node.set_keyboard_shortcut(shortcut.label());
				}
				node
			}
			MenuEntry::Submenu(_) => {
				let mut node = Node::new(Role::MenuItem);
				node.set_has_popup(HasPopup::Menu);
				node
			}
		};
		if let Some(label) = label_of(entry) {
			node.set_label(label.text);
		}
		if !entry.selectable() {
			node.set_disabled();
		}
		node.add_action(Action::Click);
		let scale = cx.scale();
		node.set_bounds(accesskit::Rect {
			x0: row.rect.x0 * scale,
			y0: row.rect.y0 * scale,
			x1: row.rect.x1 * scale,
			y1: row.rect.y1 * scale,
		});
		Some(node)
	}
}

/// The name of a label for the accessibility tree: its text with the marker removed.
pub(crate) fn plain(label: &UiText) -> String {
	Mnemonic::parse(&label.resolve()).text
}
