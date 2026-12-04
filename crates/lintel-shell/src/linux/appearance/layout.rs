// The desktop's window button layout and title bar actions, in the names core's appearance uses.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The desktop's window button layout and title bar actions.
//!
//! GNOME, Cinnamon and MATE keep a `button-layout` string and three action names in gsettings (and
//! GNOME's reach the portal); KDE keeps letters and command names in `kwinrc`; Xfce keeps a letter
//! layout and a double-click action in xfconf. Each is turned into core's
//! [`ButtonLayoutSetting`] and [`TitlebarActionSetting`], whose names the chrome widgets read.

use lintel_core::appearance::{ButtonLayoutSetting, TitlebarActionSetting};

use super::parse::ini_value;

/// KWin's default buttons when `kwinrc` names none: the window menu and pin on the left, help,
/// minimise, maximise and close on the right.
pub const KDE_DEFAULT_LEFT: &str = "MS";
/// See [`KDE_DEFAULT_LEFT`].
pub const KDE_DEFAULT_RIGHT: &str = "HIAX";

/// The actions of a stock GNOME: double click maximises, middle click lowers, right click opens the
/// window menu.
pub fn default_actions() -> TitlebarActionSetting {
	TitlebarActionSetting {
		double_click: "toggle-maximize".into(),
		middle_click: "lower".into(),
		right_click: "menu".into(),
	}
}

/// A GNOME-style `button-layout` such as `appmenu:minimize,maximize,close`. GNOME writes the window
/// menu as `icon` and MATE as `menu`; the chrome knows it as `menu`.
pub fn gnome_layout(value: &str) -> ButtonLayoutSetting {
	ButtonLayoutSetting::Gnome(swap_icon(value))
}

/// Rewrites the `icon` token to `menu`, whichever side of the colon it is on.
fn swap_icon(text: &str) -> String {
	let side = |side: &str| {
		side.split(',')
			.map(|token| {
				if token.trim() == "icon" {
					"menu"
				} else {
					token.trim()
				}
			})
			.collect::<Vec<_>>()
			.join(",")
	};
	match text.split_once(':') {
		Some((start, end)) => format!("{}:{}", side(start), side(end)),
		None => side(text),
	}
}

/// KWin's `ButtonsOnLeft` and `ButtonsOnRight`, with KWin's defaults for one that is absent.
pub fn kde_layout(kwinrc: &str) -> ButtonLayoutSetting {
	let decoration = |key| ini_value(kwinrc, "org.kde.kdecoration2", key);
	ButtonLayoutSetting::Kde {
		left: decoration("ButtonsOnLeft").unwrap_or_else(|| KDE_DEFAULT_LEFT.to_string()),
		right: decoration("ButtonsOnRight").unwrap_or_else(|| KDE_DEFAULT_RIGHT.to_string()),
	}
}

/// xfwm4's `button_layout` such as `O|HMC` as a GNOME-style one: `O` is the window menu, `H`
/// minimise, `M` maximise and `C` close; the bar marks where the title sits. Other letters (stick,
/// shade, the title `T`) have no button here and are dropped.
pub fn xfce_layout(value: &str) -> ButtonLayoutSetting {
	let side = |letters: &str| {
		letters
			.chars()
			.filter_map(|letter| match letter {
				'O' => Some("menu"),
				'H' => Some("minimize"),
				'M' => Some("maximize"),
				'C' => Some("close"),
				_ => None,
			})
			.collect::<Vec<_>>()
			.join(",")
	};
	let (start, end) = value.trim().split_once('|').unwrap_or((value.trim(), ""));
	ButtonLayoutSetting::Gnome(format!("{}:{}", side(start), side(end)))
}

/// GNOME-family action names, from optional values (a missing one keeps the stock action).
pub fn gnome_actions(
	double_click: Option<&str>,
	middle_click: Option<&str>,
	right_click: Option<&str>,
) -> TitlebarActionSetting {
	let stock = default_actions();
	TitlebarActionSetting {
		double_click: double_click.map_or(stock.double_click, |name| name.trim().to_string()),
		middle_click: middle_click.map_or(stock.middle_click, |name| name.trim().to_string()),
		right_click: right_click.map_or(stock.right_click, |name| name.trim().to_string()),
	}
}

/// KWin's command names as the names the chrome reads.
fn kde_command(value: &str) -> &'static str {
	match value.trim() {
		"Maximize" => "toggle-maximize",
		"Maximize (horizontal only)" => "toggle-maximize-horizontally",
		"Maximize (vertical only)" => "toggle-maximize-vertically",
		"Minimize" => "minimize",
		"Shade" => "toggle-shade",
		"Close" => "close",
		"OnAllDesktops" => "toggle-all-desktops",
		"Lower" => "lower",
		"Toggle raise and lower" => "toggle-raise-lower",
		"Raise" => "raise",
		"Operations menu" => "menu",
		_ => "none",
	}
}

/// KWin's title bar actions from `kwinrc`: `TitlebarDoubleClickCommand`, then the middle and right
/// button commands of the active title bar. An absent key keeps KWin's own default.
pub fn kde_actions(kwinrc: &str) -> TitlebarActionSetting {
	let windows = |key| ini_value(kwinrc, "Windows", key);
	TitlebarActionSetting {
		// KWin's defaults: maximise, "Toggle raise and lower" for the middle button, the operations
		// menu for the right one.
		double_click: kde_command(
			&windows("TitlebarDoubleClickCommand").unwrap_or("Maximize".into()),
		)
		.into(),
		middle_click: kde_command(
			&windows("CommandActiveTitlebar2").unwrap_or("Toggle raise and lower".into()),
		)
		.into(),
		right_click: kde_command(
			&windows("CommandActiveTitlebar3").unwrap_or("Operations menu".into()),
		)
		.into(),
	}
}

/// xfwm4's `double_click_action`; the other two gestures keep the stock actions.
pub fn xfce_actions(double_click: Option<&str>) -> TitlebarActionSetting {
	let stock = default_actions();
	let name = match double_click.map(str::trim) {
		None => return stock,
		Some("maximize") => "toggle-maximize",
		Some("shade") => "toggle-shade",
		Some("hide") => "minimize",
		Some("fill") => "fill",
		Some("above") => "toggle-above",
		Some(_) => "none",
	};
	TitlebarActionSetting {
		double_click: name.into(),
		..stock
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_gnome_layout_keeps_its_sides_and_renames_the_icon() {
		assert_eq!(
			gnome_layout("appmenu:minimize,maximize,close"),
			ButtonLayoutSetting::Gnome("appmenu:minimize,maximize,close".into())
		);
		assert_eq!(
			gnome_layout("close,minimize,maximize:icon"),
			ButtonLayoutSetting::Gnome("close,minimize,maximize:menu".into())
		);
		assert_eq!(
			gnome_layout("menu:minimize,maximize,close"),
			ButtonLayoutSetting::Gnome("menu:minimize,maximize,close".into())
		);
	}

	#[test]
	fn kde_letters_come_from_kwinrc_with_kwins_defaults() {
		let text = "[org.kde.kdecoration2]\nButtonsOnLeft=MS\nButtonsOnRight=IAX\n";
		assert_eq!(
			kde_layout(text),
			ButtonLayoutSetting::Kde {
				left: "MS".into(),
				right: "IAX".into()
			}
		);
		assert_eq!(
			kde_layout(""),
			ButtonLayoutSetting::Kde {
				left: KDE_DEFAULT_LEFT.into(),
				right: KDE_DEFAULT_RIGHT.into()
			}
		);
	}

	#[test]
	fn an_xfce_layout_becomes_a_gnome_one() {
		assert_eq!(
			xfce_layout("O|HMC"),
			ButtonLayoutSetting::Gnome("menu:minimize,maximize,close".into())
		);
		assert_eq!(
			xfce_layout("CMH|O"),
			ButtonLayoutSetting::Gnome("close,maximize,minimize:menu".into())
		);
		// Title, stick and shade have no button in the chrome; no bar puts everything at the start.
		assert_eq!(
			xfce_layout("OTSHMC"),
			ButtonLayoutSetting::Gnome("menu,minimize,maximize,close:".into())
		);
	}

	#[test]
	fn gnome_actions_fill_the_gaps_with_the_stock_ones() {
		let actions = gnome_actions(Some("minimize"), None, Some("none"));
		assert_eq!(actions.double_click, "minimize");
		assert_eq!(actions.middle_click, "lower");
		assert_eq!(actions.right_click, "none");
	}

	#[test]
	fn kde_commands_become_chrome_names() {
		let text = "[Windows]\nTitlebarDoubleClickCommand=Shade\nCommandActiveTitlebar3=Nothing\nCommandActiveTitlebar2=Minimize\n";
		let actions = kde_actions(text);
		assert_eq!(actions.double_click, "toggle-shade");
		assert_eq!(actions.middle_click, "minimize");
		assert_eq!(actions.right_click, "none");
		let stock = kde_actions("");
		assert_eq!(stock.double_click, "toggle-maximize");
		assert_eq!(stock.middle_click, "toggle-raise-lower");
		assert_eq!(stock.right_click, "menu");
	}

	#[test]
	fn xfce_double_click_names_map() {
		assert_eq!(
			xfce_actions(Some("maximize")).double_click,
			"toggle-maximize"
		);
		assert_eq!(xfce_actions(Some("hide")).double_click, "minimize");
		assert_eq!(xfce_actions(Some("none")).double_click, "none");
		assert_eq!(xfce_actions(None), default_actions());
	}
}
