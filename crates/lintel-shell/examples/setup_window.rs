// A setup window: fixed size, centred under the pointer, a default button and mnemonics.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A fixed-size, centred setup window, for checking by hand and by script what the headless tests
//! cannot: where the window opens, what the window system allows and what assistive technology
//! reads.
//!
//! ```sh
//! cargo run -p lintel-shell --features atspi --example setup_window
//! ```

use lintel_shell::app::ShellOptions;
use lintel_shell::window::WindowConfig;
use lintel_text::SharedText;
use lintel_tokens::{Theme, ThemeId};

#[path = "../../lintel-render/examples/shared/setup_page.rs"]
mod setup_page;
use setup_page::Page;

fn main() -> Result<(), Box<dyn std::error::Error>> {
	let options = ShellOptions {
		window: WindowConfig {
			title: "Setup".to_string(),
			size: (640.0, 420.0),
			min_size: (640.0, 420.0),
			resizable: false,
			centred: true,
			app_id: "lintel-setup-window".to_string(),
			..WindowConfig::default()
		},
		theme: Theme::load(ThemeId::AfterglowLight)?,
		follow_system_theme: false,
		theme_override: None,
		on_ready: None,
		#[cfg(feature = "drive")]
		drive: None,
	};
	lintel_shell::run(Page::default(), SharedText::new(), options)?;
	Ok(())
}
