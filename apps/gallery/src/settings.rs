// What the gallery is showing in: theme, language, scale and renderer, and the command line.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The gallery's four switches and the command line that sets them.
//!
//! The shell owns the window's theme, scale and renderer, and a locale's reading direction is read
//! when the window opens, so none of them can change under a running window. The gallery changes
//! them by starting itself again with new arguments and closing the old window ([`Settings::args`]
//! is that command line). That is the one place the gallery works around the shell, and the
//! request for an in-process change is in `docs/gallery.md`.

use lintel_i18n::{Msg, msg};
use lintel_tokens::ThemeId;
use lintel_widgets::menu_model::MnemonicMode;
use lintel_widgets::window_buttons::ControlsStyle;

use crate::pages::Page;

/// The renderer the gallery asks for: `LINTEL_RENDERER` in the child process.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Renderer {
	/// The GPU when there is a real one, the CPU otherwise.
	#[default]
	Auto,
	/// The CPU backend.
	Cpu,
	/// The GPU backend.
	Gpu,
}

impl Renderer {
	/// Every renderer, in the order the menu lists them.
	pub const ALL: [Renderer; 3] = [Renderer::Auto, Renderer::Cpu, Renderer::Gpu];

	/// The name `LINTEL_RENDERER` and `--renderer` take.
	pub const fn name(self) -> &'static str {
		match self {
			Renderer::Auto => "auto",
			Renderer::Cpu => "cpu",
			Renderer::Gpu => "gpu",
		}
	}

	/// The renderer called `name`.
	pub fn from_name(name: &str) -> Option<Renderer> {
		Renderer::ALL
			.into_iter()
			.find(|renderer| renderer.name() == name)
	}

	/// The catalogue message that names it.
	pub const fn label(self) -> Msg {
		match self {
			Renderer::Auto => msg::GALLERY_RENDERER_AUTO,
			Renderer::Cpu => msg::GALLERY_RENDERER_CPU,
			Renderer::Gpu => msg::GALLERY_RENDERER_GPU,
		}
	}
}

/// The languages the gallery offers: the source catalogue, the two generated pseudo-locales that
/// expose truncation and mirroring, and the small Arabic sample.
pub const LOCALES: [(&str, Msg); 4] = [
	("en-CA", msg::GALLERY_LOCALE_EN_CA),
	("en-XA", msg::GALLERY_LOCALE_EN_XA),
	("ar-XB", msg::GALLERY_LOCALE_AR_XB),
	("ar", msg::GALLERY_LOCALE_AR),
];

/// The scales the gallery offers, as a percentage.
pub const SCALES: [u32; 3] = [100, 150, 200];

/// The catalogue message that names a shipped theme.
pub const fn theme_label(theme: ThemeId) -> Msg {
	match theme {
		ThemeId::Afterglow => msg::GALLERY_THEME_AFTERGLOW,
		ThemeId::AfterglowDark => msg::GALLERY_THEME_DARK,
		ThemeId::AfterglowLight => msg::GALLERY_THEME_LIGHT,
		ThemeId::AfterglowClassic => msg::GALLERY_THEME_CLASSIC,
	}
}

/// The four switches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
	/// The theme.
	pub theme: ThemeId,
	/// The locale tag.
	pub locale: String,
	/// The window scale as a percentage; `None` leaves it to the system. Applied through winit's
	/// `WINIT_X11_SCALE_FACTOR`, so it takes effect on X11 only.
	pub scale: Option<u32>,
	/// The renderer.
	pub renderer: Renderer,
	/// When menu labels underline their marked letters (UIK-194).
	pub mnemonics: MnemonicMode,
	/// The window controls' look; `None` is this system's own (UIK-195). Every style can be shown
	/// on every system.
	pub controls: Option<ControlsStyle>,
}

impl Default for Settings {
	fn default() -> Settings {
		Settings {
			theme: ThemeId::Afterglow,
			locale: "en-CA".to_string(),
			scale: None,
			renderer: Renderer::Auto,
			mnemonics: MnemonicMode::default(),
			controls: None,
		}
	}
}

impl Settings {
	/// The command line arguments that open the gallery on `page` with these settings.
	pub fn args(&self, page: Page) -> Vec<String> {
		let mut args = vec![
			"--page".to_string(),
			page.name().to_string(),
			"--theme".to_string(),
			self.theme.as_str().to_string(),
			"--locale".to_string(),
			self.locale.clone(),
			"--renderer".to_string(),
			self.renderer.name().to_string(),
			"--mnemonics".to_string(),
			self.mnemonics.name().to_string(),
		];
		if let Some(style) = self.controls {
			args.push("--controls".to_string());
			args.push(style.name().to_string());
		}
		if let Some(scale) = self.scale {
			args.push("--scale".to_string());
			args.push(scale.to_string());
		}
		args
	}
}

/// What the command line asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
	/// Print the version and stop.
	Version,
	/// Print the usage and stop.
	Help,
	/// Open the window.
	Run(Options),
}

/// The options the window opens with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
	/// The four switches.
	pub settings: Settings,
	/// The page shown first.
	pub page: Page,
}

/// The usage text.
pub const USAGE: &str = "\
Usage: lintel-gallery [options]

  --page NAME       chrome, forms, menus, lists, progress, toasts or dialogs
  --theme NAME      afterglow, afterglow-dark, afterglow-light or afterglow-classic
  --locale TAG      en-CA, en-XA, ar-XB or ar
  --scale PERCENT   100, 150 or 200 (X11 only)
  --renderer NAME   auto, cpu or gpu
  --controls NAME   gnome, kde, cinnamon, win11, win10 or macos (any, on any system)
  --mnemonics MODE  on-alt (underline marked letters after Alt) or always
  --version         print the version
  --help            print this text
";

/// Reads the arguments after the program name.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
	let mut options = Options {
		settings: Settings::default(),
		page: Page::default(),
	};
	let mut args = args.into_iter();
	while let Some(flag) = args.next() {
		if flag == "--version" || flag == "-V" {
			return Ok(Command::Version);
		}
		if flag == "--help" || flag == "-h" {
			return Ok(Command::Help);
		}
		let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
		match flag.as_str() {
			"--page" => {
				options.page =
					Page::from_name(&value).ok_or_else(|| format!("no page called {value}"))?;
			}
			"--theme" => {
				options.settings.theme =
					ThemeId::parse(&value).map_err(|_| format!("no theme called {value}"))?;
			}
			"--locale" => {
				if !LOCALES.iter().any(|(tag, _)| *tag == value) {
					return Err(format!("no locale called {value}"));
				}
				options.settings.locale = value;
			}
			"--scale" => {
				let percent: u32 = value
					.parse()
					.map_err(|_| format!("{value} is not a percentage"))?;
				if !SCALES.contains(&percent) {
					return Err(format!("the scale is one of {SCALES:?}, not {percent}"));
				}
				options.settings.scale = Some(percent);
			}
			"--renderer" => {
				options.settings.renderer = Renderer::from_name(&value)
					.ok_or_else(|| format!("no renderer called {value}"))?;
			}
			"--controls" => {
				options.settings.controls = Some(
					ControlsStyle::from_name(&value)
						.ok_or_else(|| format!("no window controls called {value}"))?,
				);
			}
			"--mnemonics" => {
				options.settings.mnemonics = MnemonicMode::from_name(&value)
					.ok_or_else(|| format!("{value} is not on-alt or always"))?;
			}
			_ => return Err(format!("unknown option {flag}")),
		}
	}
	Ok(Command::Run(options))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn parsed(args: &[&str]) -> Result<Command, String> {
		parse(args.iter().map(|arg| (*arg).to_string()))
	}

	#[test]
	fn no_arguments_open_the_first_page_with_the_defaults() {
		assert_eq!(
			parsed(&[]),
			Ok(Command::Run(Options {
				settings: Settings::default(),
				page: Page::Chrome,
			}))
		);
	}

	#[test]
	fn every_switch_is_read() {
		let Ok(Command::Run(options)) = parsed(&[
			"--page",
			"lists",
			"--theme",
			"afterglow-light",
			"--locale",
			"ar-XB",
			"--scale",
			"200",
			"--renderer",
			"cpu",
			"--mnemonics",
			"always",
			"--controls",
			"macos",
		]) else {
			panic!("the arguments parse");
		};
		assert_eq!(options.page, Page::Lists);
		assert_eq!(options.settings.theme, ThemeId::AfterglowLight);
		assert_eq!(options.settings.locale, "ar-XB");
		assert_eq!(options.settings.scale, Some(200));
		assert_eq!(options.settings.renderer, Renderer::Cpu);
		assert_eq!(options.settings.mnemonics, MnemonicMode::Always);
		assert_eq!(options.settings.controls, Some(ControlsStyle::MacOs));
	}

	#[test]
	fn the_arguments_a_relaunch_passes_read_back_the_same() {
		let settings = Settings {
			theme: ThemeId::AfterglowClassic,
			locale: "en-XA".to_string(),
			scale: Some(150),
			renderer: Renderer::Gpu,
			mnemonics: MnemonicMode::Always,
			controls: Some(ControlsStyle::Win10),
		};
		let command = parse(settings.args(Page::Toasts)).expect("parses");
		assert_eq!(
			command,
			Command::Run(Options {
				settings,
				page: Page::Toasts
			})
		);
	}

	#[test]
	fn a_wrong_value_is_said_plainly() {
		assert!(parsed(&["--page", "nope"]).is_err());
		assert!(parsed(&["--theme", "nope"]).is_err());
		assert!(parsed(&["--locale", "xx"]).is_err());
		assert!(parsed(&["--scale", "175"]).is_err());
		assert!(parsed(&["--scale"]).is_err());
		assert!(parsed(&["--mnemonics", "sometimes"]).is_err());
		assert!(parsed(&["--controls", "beos"]).is_err());
		assert!(parsed(&["--what", "1"]).is_err());
	}

	#[test]
	fn version_and_help_stop_early() {
		assert_eq!(parsed(&["--version"]), Ok(Command::Version));
		assert_eq!(parsed(&["--help"]), Ok(Command::Help));
	}
}
