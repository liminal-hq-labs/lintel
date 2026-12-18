//! The semantic colour roles, grouped as the design system groups them.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use crate::colour::Rgba;

/// Defines a struct of colour roles, each read from the token (or slot) named beside it.
macro_rules! roles {
	($(#[$meta:meta])* $name:ident { $($(#[$field_meta:meta])* $field:ident = $key:literal,)+ }) => {
		$(#[$meta])*
		#[derive(Clone, Debug, PartialEq, Eq)]
		pub struct $name {
			$($(#[$field_meta])* pub $field: Rgba,)+
		}

		impl $name {
			/// The token (or slot) name of every role in this group, in field order.
			pub const KEYS: &'static [&'static str] = &[$($key),+];

			/// The field name of every role in this group, in field order: the name an override
			/// uses (`surface.app`).
			pub const FIELDS: &'static [&'static str] = &[$(stringify!($field)),+];

			/// The colour of the role called `field`, one of [`FIELDS`](Self::FIELDS).
			pub fn get(&self, field: &str) -> Option<Rgba> {
				match field {
					$(stringify!($field) => Some(self.$field),)+
					_ => None,
				}
			}

			/// Sets the colour of the role called `field`; false when there is no such role.
			pub fn set(&mut self, field: &str, colour: Rgba) -> bool {
				match field {
					$(stringify!($field) => self.$field = colour,)+
					_ => return false,
				}
				true
			}

			pub(crate) fn build<E>(
				mut get: impl FnMut(&str) -> Result<Rgba, E>,
			) -> Result<Self, E> {
				Ok(Self { $($field: get($key)?,)+ })
			}

			/// Every role as `(name, colour)`, in field order.
			pub fn entries(&self) -> Vec<(&'static str, Rgba)> {
				vec![$(($key, self.$field),)+]
			}
		}
	};
}

roles! {
	/// Backgrounds, from the page down to the highest raised layer.
	Surfaces {
		/// The window's ground.
		app = "bg-app",
		/// Sidebars and the title bar.
		sidebar = "bg-sidebar",
		/// Panels.
		panel = "bg-panel",
		/// Glass headers and menus (translucent).
		glass = "bg-glass",
		/// Cards (translucent: paint over `app`).
		card = "bg-card",
		/// A hovered card (translucent).
		card_hover = "bg-card-hover",
		/// The deepest well.
		deep = "bg-deep",
		/// The faintest wash (translucent).
		faint = "bg-faint",
		/// A hovered row (translucent).
		hover = "bg-hover",
		/// A strongly hovered or pressed row (translucent).
		hover_strong = "bg-hover-strong",
		/// Text fields.
		input = "bg-input",
		/// Dialogs and menus.
		modal = "bg-modal",
		/// Tooltips.
		tooltip = "bg-tooltip",
		/// Code blocks.
		code = "bg-code",
		/// A raised layer.
		raised = "bg-raised",
		/// A higher raised layer.
		raised_high = "bg-raised-high",
		/// The highest raised layer.
		raised_max = "bg-raised-max",
		/// The window chrome.
		chrome = "surface-chrome",
		/// A scrim over content (translucent).
		overlay = "surface-overlay",
	}
}

roles! {
	/// Text colours.
	TextColours {
		/// The brightest text: headings and emphasis.
		bright = "text-bright",
		/// Body text.
		primary = "text-primary",
		/// Supporting text.
		secondary = "text-secondary",
		/// Hints and disabled text.
		muted = "text-muted",
		/// Navigation labels.
		nav = "text-nav",
		/// Soft text.
		soft = "text-soft",
		/// Text on an accent fill.
		inverse = "text-inverse",
		/// Links.
		link = "link",
	}
}

roles! {
	/// Borders and outlines.
	Borders {
		/// The faintest hairline.
		subtle = "border-subtle",
		/// Cards.
		card = "border-card",
		/// The ordinary border.
		default = "border-default",
		/// A strong border.
		strong = "border-strong",
		/// A focused control's border.
		focus = "border-focus",
	}
}

roles! {
	/// The accent, interactive and focus colours, and the brand palette.
	Accents {
		/// The accent: primary buttons, selection, active tabs.
		accent = "accent",
		/// Interactive elements that are not the primary action.
		interactive = "interactive",
		/// The 2 px focus ring.
		focus_ring = "focus-ring",
		/// Brand orange.
		brand_orange = "brand-orange",
		/// Brand pink.
		brand_pink = "brand-pink",
		/// Brand purple.
		brand_purple = "brand-purple",
		/// Brand cyan.
		brand_cyan = "brand-cyan",
		/// Brand blue.
		brand_blue = "brand-blue",
		/// Brand green.
		brand_green = "brand-green",
		/// Brand amber.
		brand_amber = "brand-amber",
		/// Brand gold.
		brand_gold = "brand-gold",
	}
}

roles! {
	/// Status colours, for text and for the full-hue part of a badge.
	Status {
		/// Success.
		success = "colour-success",
		/// Warning.
		warning = "colour-warning",
		/// Error.
		error = "colour-error",
		/// Information.
		info = "colour-info",
	}
}

roles! {
	/// Syntax colours for code blocks.
	Syntax {
		/// Plain code.
		text = "syntax-text",
		/// Keywords.
		keyword = "syntax-keyword",
		/// Strings.
		string = "syntax-string",
		/// Numbers.
		number = "syntax-number",
		/// Comments.
		comment = "syntax-comment",
	}
}

roles! {
	/// The window chrome's colour slots: the `--lic-*` list, without the prefix.
	Chrome {
		/// The title bar.
		bg_chrome = "bg-chrome",
		/// The title bar when the window is not focused.
		bg_chrome_unfocused = "bg-chrome-unfocused",
		/// Raised chrome surfaces.
		bg_raised = "bg-raised",
		/// Menus.
		bg_menu = "bg-menu",
		/// The shell behind the panes.
		bg_shell = "bg-shell",
		/// The settings pane.
		bg_settings_pane = "bg-settings-pane",
		/// The settings navigation.
		bg_settings_nav = "bg-settings-nav",
		/// Primary text in the chrome.
		text_primary = "text-primary",
		/// Secondary text in the chrome.
		text_secondary = "text-secondary",
		/// Muted text in the chrome.
		text_muted = "text-muted",
		/// Hairlines in the chrome.
		border_subtle = "border-subtle",
		/// The accent.
		accent = "accent",
		/// The accent as a 10% wash.
		accent_soft = "accent-soft",
		/// Text on the accent.
		accent_contrast = "accent-contrast",
		/// Danger fills.
		danger = "danger",
		/// Text on danger fills.
		danger_fg = "danger-fg",
		/// The focus ring.
		focus_ring = "focus-ring",
		/// The focus ring on an accent fill.
		focus_ring_on_accent = "focus-ring-on-accent",
		/// Title bar control buttons.
		control_bg = "control-bg",
		/// A hovered title bar control button.
		control_bg_hover = "control-bg-hover",
		/// The close button's hover fill.
		window_close_hover_bg = "window-close-hover-bg",
		/// The close button's hover glyph.
		window_close_hover_fg = "window-close-hover-fg",
		/// The scrim behind dialogs.
		scrim = "scrim",
		/// Field backgrounds.
		field_bg = "field-bg",
		/// A switch that is off.
		switch_off = "switch-off",
		/// A switch's thumb.
		switch_thumb = "switch-thumb",
	}
}

roles! {
	/// The editor's syntax colours.
	Editor {
		/// Keywords.
		keyword = "keyword",
		/// Functions.
		function = "function",
		/// Strings.
		string = "string",
		/// Numbers.
		number = "number",
		/// Atoms.
		atom = "atom",
		/// Comments.
		comment = "comment",
		/// Definitions.
		definition = "definition",
		/// Properties.
		property = "property",
		/// Punctuation.
		punct = "punct",
		/// Errors.
		error = "error",
	}
}
