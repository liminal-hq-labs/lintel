// A view drawn to a PNG with no window and no GPU: a fixed-size setup page.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A view drawn to a PNG with no window and no GPU.
//!
//! ```sh
//! cargo run -p lintel-render --no-default-features --features png --example headless_png -- \
//!     page.png [--alt] [--dark] [--scale 2]
//! ```
//!
//! `--alt` draws the page as it looks while Alt is held, with the mnemonics underlined.

use lintel_core::event::{Event, Modifiers};
use lintel_core::geometry::Size;
use lintel_core::runtime::Runtime;
use lintel_render::picture;
use lintel_text::SharedText;
use lintel_tokens::{Theme, ThemeId};

#[path = "shared/setup_page.rs"]
mod setup_page;
use setup_page::Page;

fn main() -> Result<(), Box<dyn std::error::Error>> {
	let mut args = std::env::args().skip(1);
	let mut out = None;
	let (mut alt, mut theme, mut scale) = (false, ThemeId::AfterglowLight, 1.0);
	while let Some(arg) = args.next() {
		match arg.as_str() {
			"--alt" => alt = true,
			"--dark" => theme = ThemeId::AfterglowDark,
			"--scale" => scale = args.next().ok_or("--scale needs a number")?.parse()?,
			path => out = Some(path.to_string()),
		}
	}
	let out = out.ok_or("name the PNG to write")?;

	let size = Size::new(640.0, 420.0);
	let mut runtime = Runtime::new(Page::default(), Theme::load(theme)?, SharedText::new());
	runtime.set_resizable(false);
	runtime.set_viewport(size, scale);
	if alt {
		runtime.handle_event(Event::ModifiersChanged(Modifiers {
			alt: true,
			..Modifiers::NONE
		}));
	}
	let ground = runtime.theme().ground();
	let frame = picture::draw(
		runtime.frame(),
		[ground.r, ground.g, ground.b, ground.a],
		size.width,
		size.height,
		scale,
	)?;
	std::fs::write(out, picture::encode_png(&frame))?;
	Ok(())
}
