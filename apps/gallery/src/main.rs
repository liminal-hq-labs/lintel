// The gallery app: every widget, in every state, on the real shell.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The gallery binary: parses the command line, picks the locale and the theme, and runs
//! [`Gallery`] on the shell. See `docs/gallery.md`.
//!
//! The scale and the renderer reach the shell through environment variables (`WINIT_X11_SCALE_FACTOR`
//! and `LINTEL_RENDERER`), which are read before the window exists, so a run that asks for one the
//! environment does not have yet starts itself again with it set.

use std::process::{Command, ExitCode};

use lintel_gallery::settings::{self, Options, Settings};
use lintel_gallery::{Gallery, Page};
use lintel_i18n::{msg, t};
use lintel_shell::app::ShellOptions;
use lintel_shell::window::WindowConfig;
use lintel_text::SharedText;
use lintel_tokens::Theme;

/// The window's logical size.
const SIZE: (f64, f64) = (880.0, 720.0);

const SCALE_VARIABLE: &str = "WINIT_X11_SCALE_FACTOR";
const RENDERER_VARIABLE: &str = "LINTEL_RENDERER";

/// The value `WINIT_X11_SCALE_FACTOR` takes for a percentage: `1`, `1.5` or `2`.
fn scale_factor(percent: u32) -> String {
	format!("{}", f64::from(percent) / 100.0)
}

/// The child process that shows `page` with `settings`, with the environment it needs.
fn command(settings: &Settings, page: Page) -> std::io::Result<Command> {
	let mut command = Command::new(std::env::current_exe()?);
	command.args(settings.args(page));
	command.env(RENDERER_VARIABLE, settings.renderer.name());
	match settings.scale {
		Some(percent) => command.env(SCALE_VARIABLE, scale_factor(percent)),
		None => command.env_remove(SCALE_VARIABLE),
	};
	Ok(command)
}

/// Whether the environment already holds what `settings` ask of the shell.
fn environment_matches(settings: &Settings) -> bool {
	let renderer = std::env::var(RENDERER_VARIABLE).ok();
	let scale = std::env::var(SCALE_VARIABLE).ok();
	renderer.as_deref() == Some(settings.renderer.name())
		&& match settings.scale {
			Some(percent) => scale.as_deref() == Some(scale_factor(percent).as_str()),
			None => true,
		}
}

fn run(options: Options) -> ExitCode {
	#[cfg(windows)]
	lintel_shell::windows::console::attach_parent_console();
	if !environment_matches(&options.settings) {
		return match command(&options.settings, options.page)
			.and_then(|mut command| command.status())
		{
			Ok(status) if status.success() => ExitCode::SUCCESS,
			Ok(_) => ExitCode::FAILURE,
			Err(error) => {
				eprintln!("lintel-gallery: {error}");
				ExitCode::FAILURE
			}
		};
	}
	if let Err(error) = lintel_i18n::set_locale(&options.settings.locale) {
		eprintln!("lintel-gallery: {error}");
		return ExitCode::from(2);
	}
	let theme = match Theme::load(options.settings.theme) {
		Ok(theme) => theme,
		Err(error) => {
			eprintln!("lintel-gallery: {error}");
			return ExitCode::FAILURE;
		}
	};
	// Started without `--theme`, the gallery follows the desktop's light or dark setting; a theme named on
	// the command line (the picker relaunches with one) is kept.
	let follow_system_theme = !std::env::args().any(|argument| argument == "--theme");
	let launcher = Box::new(|settings: &Settings, page: Page| {
		if let Err(error) = command(settings, page).and_then(|mut command| command.spawn()) {
			eprintln!("lintel-gallery: cannot start again: {error}");
		}
	});
	let app = Gallery::new(options.settings, options.page, launcher)
		.with_persistence(Box::new(settings::save))
		.with_system_menu(cfg!(any(windows, target_os = "linux")))
		.with_sizing(cfg!(windows));
	let slot = app.shell_slot();
	let shell_options = ShellOptions {
		window: WindowConfig {
			title: t(msg::GALLERY_TITLE).resolve(),
			app_id: "lintel-gallery".to_string(),
			size: SIZE,
			..WindowConfig::default()
		},
		theme,
		follow_system_theme,
		theme_override: None,
		on_ready: Some(Box::new(move |proxy| {
			let _ = slot.set(proxy);
		})),
		#[cfg(feature = "drive")]
		drive: Some(Box::new(lintel_gallery::drive::actions())),
	};
	match lintel_shell::run(app, SharedText::new(), shell_options) {
		Ok(()) => ExitCode::SUCCESS,
		Err(error) => {
			eprintln!("lintel-gallery: {error}");
			ExitCode::FAILURE
		}
	}
}

fn main() -> ExitCode {
	match settings::parse_over(settings::load(), std::env::args().skip(1)) {
		Ok(settings::Command::Version) => {
			println!("lintel-gallery {}", env!("CARGO_PKG_VERSION"));
			ExitCode::SUCCESS
		}
		Ok(settings::Command::Help) => {
			print!("{}", settings::USAGE);
			ExitCode::SUCCESS
		}
		Ok(settings::Command::Run(options)) => run(options),
		Err(error) => {
			eprintln!("lintel-gallery: {error}\n\n{}", settings::USAGE);
			ExitCode::from(2)
		}
	}
}
