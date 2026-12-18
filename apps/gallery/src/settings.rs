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
		ThemeId::AfterglowCharcoal => msg::GALLERY_THEME_CHARCOAL,
		ThemeId::AfterglowLight => msg::GALLERY_THEME_LIGHT,
		ThemeId::AfterglowClassic => msg::GALLERY_THEME_CLASSIC,
	}
}

/// What sits under the menu bar: the ribbon, the classic toolbar or nothing (UIK-200).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum CommandsRow {
	/// The tabbed ribbon.
	#[default]
	Ribbon,
	/// One row of icon buttons.
	Classic,
	/// Neither.
	Hidden,
}

impl CommandsRow {
	/// Every choice, in the order the menu lists them.
	pub const ALL: [CommandsRow; 3] = [
		CommandsRow::Ribbon,
		CommandsRow::Classic,
		CommandsRow::Hidden,
	];

	/// The name the settings file and `--commands` use.
	pub const fn name(self) -> &'static str {
		match self {
			CommandsRow::Ribbon => "ribbon",
			CommandsRow::Classic => "classic",
			CommandsRow::Hidden => "hidden",
		}
	}

	/// The choice called `name`.
	pub fn from_name(name: &str) -> Option<CommandsRow> {
		CommandsRow::ALL.into_iter().find(|row| row.name() == name)
	}

	/// The catalogue message that names it.
	pub const fn label(self) -> Msg {
		match self {
			CommandsRow::Ribbon => msg::GALLERY_COMMANDS_RIBBON,
			CommandsRow::Classic => msg::GALLERY_COMMANDS_CLASSIC,
			CommandsRow::Hidden => msg::GALLERY_COMMANDS_HIDDEN,
		}
	}
}

/// The four switches, and what the app menu toggles.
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
	/// When menu labels underline their marked letters (UIK-196).
	pub mnemonics: MnemonicMode,
	/// The window controls' look; `None` is this system's own (UIK-197). Every style can be shown
	/// on every system.
	pub controls: Option<ControlsStyle>,
	/// Whether the menu bar shows. Saved in the settings file.
	pub menu_bar: bool,
	/// Whether the title bar shows. With it hidden, the menu bar's row takes the window buttons
	/// and the drag, so one of the two is always on (UIK-198). Saved in the settings file.
	pub title_bar: bool,
	/// What sits under the menu bar. Saved in the settings file.
	pub commands: CommandsRow,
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
			menu_bar: true,
			title_bar: true,
			commands: CommandsRow::default(),
		}
	}
}

/// `on` or `off`.
const fn on_off(on: bool) -> &'static str {
	if on { "on" } else { "off" }
}

/// Reads `on` or `off`.
fn read_on_off(value: &str) -> Option<bool> {
	match value {
		"on" | "true" => Some(true),
		"off" | "false" => Some(false),
		_ => None,
	}
}

impl Settings {
	/// Makes sure one of the menu bar and the title bar shows, as the one that stays on carries
	/// the window buttons and the app menu: the one most recently turned off gives way when both
	/// would be. `title_just_hidden` says which that was.
	pub fn keep_a_row(&mut self, title_just_hidden: bool) {
		if !self.menu_bar && !self.title_bar {
			if title_just_hidden {
				self.menu_bar = true;
			} else {
				self.title_bar = true;
			}
		}
	}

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
		args.push("--menu-bar".to_string());
		args.push(on_off(self.menu_bar).to_string());
		args.push("--title-bar".to_string());
		args.push(on_off(self.title_bar).to_string());
		args.push("--commands".to_string());
		args.push(self.commands.name().to_string());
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

  --page NAME       chrome, forms, menus, lists, progress, toasts, dialogs, ribbon, canvas, inputs,
                    layout or tasks
  --theme NAME      afterglow, afterglow-dark, afterglow-charcoal, afterglow-light or
                    afterglow-classic
  --locale TAG      en-CA, en-XA, ar-XB or ar
  --scale PERCENT   100, 150 or 200 (X11 only)
  --renderer NAME   auto, cpu or gpu
  --controls NAME   gnome, kde, cinnamon, win11, win10 or macos (any, on any system)
  --menu-bar on|off   show the menu bar (also saved in the settings file)
  --title-bar on|off  show the title bar; off puts its buttons in the menu bar row
  --commands NAME   ribbon, classic or hidden (what sits under the menu bar)
  --mnemonics MODE  on-alt (underline marked letters after Alt) or always
  --version         print the version
  --help            print this text
";

/// Reads the arguments after the program name.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
	parse_over(Settings::default(), args)
}

/// Reads the arguments over `base` (the saved settings): a flag wins over the file, and the file
/// over the defaults.
pub fn parse_over(
	base: Settings,
	args: impl IntoIterator<Item = String>,
) -> Result<Command, String> {
	let mut options = Options {
		settings: base,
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
			"--menu-bar" => {
				options.settings.menu_bar =
					read_on_off(&value).ok_or_else(|| format!("{value} is not on or off"))?;
			}
			"--title-bar" => {
				options.settings.title_bar =
					read_on_off(&value).ok_or_else(|| format!("{value} is not on or off"))?;
			}
			"--commands" => {
				options.settings.commands = CommandsRow::from_name(&value)
					.ok_or_else(|| format!("no commands row called {value}"))?;
			}
			"--mnemonics" => {
				options.settings.mnemonics = MnemonicMode::from_name(&value)
					.ok_or_else(|| format!("{value} is not on-alt or always"))?;
			}
			_ => return Err(format!("unknown option {flag}")),
		}
	}
	options.settings.keep_a_row(false);
	Ok(Command::Run(options))
}

// --- The settings file ----------------------------------------------------------------------

/// The folder the settings file lives in: `$XDG_CONFIG_HOME/lintel-gallery`, else
/// `~/.config/lintel-gallery` (and `%APPDATA%\lintel-gallery` on Windows).
pub fn settings_path() -> Option<std::path::PathBuf> {
	let base = std::env::var_os("XDG_CONFIG_HOME")
		.filter(|value| !value.is_empty())
		.map(std::path::PathBuf::from)
		.or_else(|| std::env::var_os("APPDATA").map(std::path::PathBuf::from))
		.or_else(|| {
			std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".config"))
		})?;
	Some(base.join("lintel-gallery").join("settings.toml"))
}

/// The text of the settings file for `settings`: only what the app menu and the View menu change.
pub fn render(settings: &Settings) -> String {
	let mut text = String::from(
		"# Saved by the gallery's app menu.\n#\n# (c) Copyright 2026 Liminal HQ, Scott Morris\n# SPDX-License-Identifier: Apache-2.0 OR MIT\n\n",
	);
	text.push_str(&format!("menu_bar = {}\n", settings.menu_bar));
	text.push_str(&format!("title_bar = {}\n", settings.title_bar));
	text.push_str(&format!("commands = \"{}\"\n", settings.commands.name()));
	text.push_str(&format!("mnemonics = \"{}\"\n", settings.mnemonics.name()));
	if let Some(style) = settings.controls {
		text.push_str(&format!("controls = \"{}\"\n", style.name()));
	}
	text
}

/// `settings` with what a settings file's `text` says laid over it. A key it does not know, a
/// value it cannot read, a comment and a blank line are all skipped, so a half-written or newer
/// file never stops the gallery from opening.
pub fn read_over(mut settings: Settings, text: &str) -> Settings {
	for line in text.lines() {
		let line = line.trim();
		let Some((key, value)) = line.split_once('=') else {
			continue;
		};
		let (key, value) = (key.trim(), value.trim());
		let word = value.trim_matches('"');
		match key {
			"menu_bar" => settings.menu_bar = value.parse().unwrap_or(settings.menu_bar),
			"title_bar" => settings.title_bar = value.parse().unwrap_or(settings.title_bar),
			"commands" => {
				settings.commands = CommandsRow::from_name(word).unwrap_or(settings.commands);
			}
			"mnemonics" => {
				settings.mnemonics = MnemonicMode::from_name(word).unwrap_or(settings.mnemonics);
			}
			"controls" => settings.controls = ControlsStyle::from_name(word).or(settings.controls),
			_ => {}
		}
	}
	settings.keep_a_row(false);
	settings
}

/// The saved settings laid over the defaults; the defaults when there is no file.
pub fn load() -> Settings {
	let saved = settings_path().and_then(|path| std::fs::read_to_string(path).ok());
	match saved {
		Some(text) => read_over(Settings::default(), &text),
		None => Settings::default(),
	}
}

/// Writes `settings` to the settings file, making its folder. A failure is only reported on
/// stderr: the gallery works the same without a saved file.
pub fn save(settings: &Settings) {
	let Some(path) = settings_path() else {
		return;
	};
	if let Some(folder) = path.parent()
		&& let Err(error) = std::fs::create_dir_all(folder)
	{
		eprintln!("lintel-gallery: cannot save settings: {error}");
		return;
	}
	if let Err(error) = std::fs::write(&path, render(settings)) {
		eprintln!("lintel-gallery: cannot save settings: {error}");
	}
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
			menu_bar: false,
			title_bar: true,
			commands: CommandsRow::Hidden,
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
	fn the_settings_file_round_trips_and_a_flag_wins_over_it() {
		let settings = Settings {
			menu_bar: false,
			title_bar: true,
			commands: CommandsRow::Classic,
			mnemonics: MnemonicMode::Always,
			controls: Some(ControlsStyle::MacOs),
			..Settings::default()
		};
		let text = render(&settings);
		assert_eq!(read_over(Settings::default(), &text), settings);
		let Ok(Command::Run(options)) = parse_over(
			read_over(Settings::default(), &text),
			["--menu-bar".to_string(), "on".to_string()],
		) else {
			panic!("parses");
		};
		assert!(options.settings.menu_bar, "the flag wins");
		assert_eq!(
			options.settings.commands,
			CommandsRow::Classic,
			"the file stays"
		);
	}

	#[test]
	fn a_damaged_settings_file_is_read_as_far_as_it_goes() {
		let text = "# nothing\nmenu_bar = maybe\ncommands = \"sideways\"\nwho = 1\ntitle_bar = false\n[table]\n";
		let read = read_over(Settings::default(), text);
		assert!(read.menu_bar, "an unreadable value keeps the default");
		assert_eq!(read.commands, CommandsRow::Ribbon);
		assert!(!read.title_bar);
	}

	#[test]
	fn one_of_the_menu_bar_and_the_title_bar_always_shows() {
		let mut both_off = Settings {
			menu_bar: false,
			title_bar: false,
			..Settings::default()
		};
		both_off.keep_a_row(true);
		assert!(
			both_off.menu_bar && !both_off.title_bar,
			"hiding the title bar keeps the menu bar"
		);
		let mut other = Settings {
			menu_bar: false,
			title_bar: false,
			..Settings::default()
		};
		other.keep_a_row(false);
		assert!(
			other.title_bar && !other.menu_bar,
			"hiding the menu bar keeps the title bar"
		);
	}

	#[test]
	fn version_and_help_stop_early() {
		assert_eq!(parsed(&["--version"]), Ok(Command::Version));
		assert_eq!(parsed(&["--help"]), Ok(Command::Help));
	}
}
