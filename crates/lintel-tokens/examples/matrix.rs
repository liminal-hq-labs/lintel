//! Prints the contrast of each text role on each surface, for every theme.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use lintel_tokens::{Theme, ThemeId, contrast};

fn main() {
	for id in ThemeId::ALL {
		let theme = Theme::load(id).expect("theme loads");
		println!("== {}", id.as_str());
		let texts = theme.text.entries();
		let surfaces = theme.surface.entries();
		print!("{:14}", "");
		for (name, _) in &texts {
			print!("{name:>10}");
		}
		println!();
		for (surface_name, surface) in surfaces {
			print!("{surface_name:14}");
			let flat = theme.flatten(surface);
			for (_, text) in &texts {
				print!("{:10.2}", contrast(text.over(flat), flat));
			}
			println!();
		}
		for (name, colour) in theme.status.entries().into_iter().chain([
			("accent", theme.accent.accent),
			("link", theme.text.link),
			("interactive", theme.accent.interactive),
		]) {
			print!("{name:14}");
			for surface in [
				theme.surface.app,
				theme.surface.panel,
				theme.surface.modal,
				theme.surface.card,
			] {
				let flat = theme.flatten(surface);
				print!("{:10.2}", contrast(colour, flat));
			}
			println!();
		}
		let c = &theme.chrome;
		println!(
			"on-accent {:.2} danger-fg {:.2} focus/app {:.2}",
			contrast(c.accent_contrast, c.accent),
			contrast(c.danger_fg, c.danger),
			contrast(c.focus_ring, theme.surface.app)
		);
	}
}
