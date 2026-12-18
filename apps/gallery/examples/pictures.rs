// A window with a picture, a gradient, an icon and F6 regions, for looking at them on a real shell.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The three things an app that shows its own artwork needs, on a real window:
//!
//! - **A picture**: [`Picture`] draws an RGBA8 bitmap, smooth or nearest, in its box.
//! - **A gradient**: `PaintCx::fill_linear_gradient` fills a rounded rectangle in one call.
//! - **A window icon**: `WindowConfig::icon` takes the pixels (X11 and Windows; Wayland takes the
//!   icon from the desktop file that matches `app_id`).
//! - **Focus regions**: F6 and Shift+F6 move between the sidebar, the content and the status bar,
//!   and the button in the content jumps to the status bar by name.

use lintel_core::app::App;
use lintel_core::element::Element;
use lintel_core::geometry::{Point, Size};
use lintel_core::layout::{Dim, Padding, Space, column, row};
use lintel_core::reference::{Label, LabelTone};
use lintel_core::region::{Landmark, Region};
use lintel_core::task::{Command, Task};
use lintel_core::widget::{Bounds, MeasureCx, PaintCx, Widget};
use lintel_i18n::UiText;
use lintel_scene::Shape;
use lintel_scene::image::{Image, ImageFilter};
use lintel_shell::app::ShellOptions;
use lintel_shell::window::{WindowConfig, WindowIcon};
use lintel_test::SharedText;
use lintel_tokens::{Rgba, Theme, ThemeId};
use lintel_widgets::button::Button;
use lintel_widgets::picture::Picture;
use lintel_widgets::status_bar::StatusBar;

#[derive(Clone, Debug)]
enum Msg {
	JumpToStatus,
	Nothing,
}

/// A 64 by 48 picture of hills under a sun, as straight RGBA8.
fn hills() -> Vec<u8> {
	let mut straight = Vec::with_capacity(64 * 48 * 4);
	for y in 0..48_i32 {
		for x in 0..64_i32 {
			let (dx, dy) = (x - 44, y - 14);
			let ridge = 30 - ((x - 24).abs() / 3);
			let pixel = if dx * dx + dy * dy < 49 {
				[0xf5, 0xc8, 0x2a, 255]
			} else if y > ridge {
				[0x2e, 0x8b, 0x4a, 255]
			} else {
				[0x3a, 0x7b, 0xd5, 255]
			};
			straight.extend_from_slice(&pixel);
		}
	}
	straight
}

/// A swatch filled with a three-stop gradient.
struct Swatch;

impl Widget<Msg> for Swatch {
	fn measure(&self, _cx: &MeasureCx<'_>, _bounds: Bounds) -> Size {
		Size::new(200.0, 32.0)
	}

	fn paint(&self, cx: &mut PaintCx<'_>) {
		let rect = cx.rect();
		let stop = |r, g, b| Rgba { r, g, b, a: 255 };
		cx.fill_linear_gradient(
			Shape::rounded(rect, 8.0),
			Point::new(rect.x0, rect.y0),
			Point::new(rect.x1, rect.y0),
			&[
				(0.0, stop(0xe8, 0x99, 0x30)),
				(0.5, stop(0xd8, 0x30, 0x60)),
				(1.0, stop(0x7a, 0x4a, 0xe0)),
			],
		);
	}

	fn hit_testable(&self) -> bool {
		false
	}
}

struct Pictures {
	image: Image,
}

fn text(text: &'static str) -> UiText {
	UiText::data(text) // check-i18n: allow
}

impl App for Pictures {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::JumpToStatus => Task::command(Command::focus_region("status")),
			Msg::Nothing => Task::none(),
		}
	}

	fn view(&self) -> Element<Msg> {
		let button = |label: &'static str, message: Msg| -> Element<Msg> {
			Button::new(text(label)).on_press(message).into()
		};
		let sidebar = column([
			button("Hills", Msg::Nothing),
			button("Sunsets", Msg::Nothing),
		])
		.gap(Space::S2)
		.padding(Padding::all(Space::S3))
		.width(Dim::Px(140.0))
		.region(Region::new("sidebar", text("Pictures")).landmark(Landmark::Navigation));
		let content = column([
			row([
				Element::from(Picture::new(self.image.clone()).label(text("Hills, smooth")))
					.width(Dim::Px(96.0)),
				Element::from(
					Picture::new(self.image.clone())
						.label(text("Hills, nearest"))
						.filter(ImageFilter::Nearest),
				)
				.width(Dim::Px(192.0)),
			])
			.gap(Space::S3),
			Element::new(Swatch),
			Label::new(text("F6 and Shift+F6 move between the three regions."))
				.tone(LabelTone::Muted)
				.into(),
			button("Jump to the status bar", Msg::JumpToStatus),
		])
		.gap(Space::S3)
		.padding(Padding::all(Space::S4))
		.grow(1.0)
		.region(Region::new("content", text("Gallery")).landmark(Landmark::Main));
		let status = Element::from(
			StatusBar::new()
				.text(text("Ready"))
				.end(Button::new(text("Zoom")).on_press(Msg::Nothing)),
		)
		.region(Region::new("status", text("Status")).landmark(Landmark::ContentInfo));
		column([row([sidebar, content]).grow(1.0), status])
	}

	fn title(&self) -> UiText {
		text("Lintel pictures")
	}
}

fn main() {
	#[cfg(windows)]
	lintel_shell::windows::console::attach_parent_console();
	let straight = hills();
	let image = Image::from_rgba8(64, 48, &straight).expect("64 by 48 pixels");
	let options = ShellOptions {
		window: WindowConfig {
			title: "Lintel pictures".to_string(),
			app_id: "lintel-pictures".to_string(),
			size: (640.0, 400.0),
			icon: WindowIcon::new(64, 48, straight),
			..WindowConfig::default()
		},
		theme: Theme::load(ThemeId::Afterglow).expect("a shipped theme loads"),
		follow_system_theme: false,
		theme_override: None,
		#[cfg(feature = "drive")]
		drive: None,
		on_ready: None,
	};
	if let Err(error) = lintel_shell::run(Pictures { image }, SharedText::new(), options) {
		eprintln!("{error}");
		std::process::exit(1);
	}
}
