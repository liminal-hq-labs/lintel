//! Spacing, radius, layout, type styles, shadows, blur and motion.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use crate::colour::Rgba;
use crate::error::TokenError;
use crate::source::{Group, LineHeight, MotionSettings, TypeSection};

/// Reads a length in `px`, `rem` or a bare `0`, as pixels.
pub(crate) fn parse_length(text: &str, rem: f32) -> Option<f32> {
	let text = text.trim();
	if let Some(number) = text.strip_suffix("px") {
		return number.trim().parse().ok();
	}
	if let Some(number) = text.strip_suffix("rem") {
		return number.trim().parse::<f32>().ok().map(|value| value * rem);
	}
	(text == "0").then_some(0.0)
}

fn bad(name: &str, value: &str) -> TokenError {
	TokenError::BadValue {
		name: name.to_string(),
		value: value.to_string(),
	}
}

fn lookup<'a>(group: &'a Group, name: &str) -> Result<&'a str, TokenError> {
	group
		.tokens
		.iter()
		.find(|token| token.name == name)
		.map(|token| token.value.as_str())
		.ok_or_else(|| TokenError::Missing {
			name: name.to_string(),
		})
}

/// Defines a struct of lengths in pixels, each read from the token named beside it.
macro_rules! lengths {
	($(#[$meta:meta])* $name:ident { $($(#[$field_meta:meta])* $field:ident = $key:literal,)+ }) => {
		$(#[$meta])*
		#[derive(Clone, Debug, PartialEq)]
		pub struct $name {
			$($(#[$field_meta])* pub $field: f32,)+
		}

		impl $name {
			/// The token name of every length in this group, in field order.
			pub const KEYS: &'static [&'static str] = &[$($key),+];

			pub(crate) fn build(group: &Group, rem: f32) -> Result<Self, TokenError> {
				Ok(Self { $($field: {
					let text = lookup(group, $key)?;
					parse_length(text, rem).ok_or_else(|| bad($key, text))?
				},)+ })
			}

			/// Every length as `(name, pixels)`, in field order.
			pub fn entries(&self) -> Vec<(&'static str, f32)> {
				vec![$(($key, self.$field),)+]
			}
		}
	};
}

lengths! {
	/// The 4 px spacing grid.
	Spacing {
		/// 4 px.
		s1 = "space-1",
		/// 8 px.
		s2 = "space-2",
		/// 12 px.
		s3 = "space-3",
		/// 16 px.
		s4 = "space-4",
		/// 20 px.
		s5 = "space-5",
		/// 24 px.
		s6 = "space-6",
		/// 32 px.
		s8 = "space-8",
		/// 40 px.
		s10 = "space-10",
		/// 48 px.
		s12 = "space-12",
		/// 56 px.
		s14 = "space-14",
		/// 96 px: the gap between page sections.
		section = "space-section",
	}
}

lengths! {
	/// Corner radii.
	Radius {
		/// 4 px: inputs and rows.
		sm = "radius-sm",
		/// 8 px.
		md = "radius-md",
		/// 12 px.
		lg = "radius-lg",
		/// 20 px.
		xl = "radius-xl",
		/// 24 px.
		xl2 = "radius-2xl",
		/// 16 px: cards.
		card = "radius-card",
		/// 16 px: the calm palette's cards.
		calm = "radius-calm",
		/// A full pill.
		pill = "radius-pill",
	}
}

lengths! {
	/// Fixed layout measures.
	Layout {
		/// The widest site container.
		container_max = "container-max",
		/// The widest content column.
		content_max = "content-max",
		/// The sidebar.
		sidebar_width = "sidebar-width",
		/// The top bar and title bar.
		topbar_height = "topbar-height",
		/// The status bar.
		statusbar_height = "statusbar-height",
	}
}

lengths! {
	/// The font size scale.
	FontSizes {
		/// 11 px.
		xs = "text-xs",
		/// 12 px.
		sm = "text-sm",
		/// 13 px: the base size.
		base = "text-base",
		/// 14 px.
		md = "text-md",
		/// 16 px.
		lg = "text-lg",
		/// 20 px.
		xl = "text-xl",
		/// 24 px.
		xl2 = "text-2xl",
		/// 30 px.
		xl3 = "text-3xl",
	}
}

lengths! {
	/// Backdrop blur radii.
	Blur {
		/// Glass headers and menus.
		glass = "blur-glass",
		/// Hero art.
		hero = "blur-hero",
		/// Ambient glows.
		ambient = "blur-ambient",
	}
}

/// One drop shadow or glow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
	/// Horizontal offset in pixels.
	pub offset_x: f32,
	/// Vertical offset in pixels.
	pub offset_y: f32,
	/// Blur radius in pixels.
	pub blur: f32,
	/// Spread in pixels.
	pub spread: f32,
	/// The shadow colour.
	pub colour: Rgba,
}

impl Shadow {
	/// Reads `offset-x offset-y blur [spread] colour`.
	pub fn parse(text: &str, rem: f32) -> Option<Shadow> {
		let split = text.find("rgb").or_else(|| text.find('#'))?;
		let lengths: Vec<f32> = text[..split]
			.split_whitespace()
			.map(|part| parse_length(part, rem))
			.collect::<Option<_>>()?;
		let colour = Rgba::parse(&text[split..])?;
		match lengths[..] {
			[offset_x, offset_y, blur] => Some(Shadow {
				offset_x,
				offset_y,
				blur,
				spread: 0.0,
				colour,
			}),
			[offset_x, offset_y, blur, spread] => Some(Shadow {
				offset_x,
				offset_y,
				blur,
				spread,
				colour,
			}),
			_ => None,
		}
	}
}

/// The shadow set.
#[derive(Clone, Debug, PartialEq)]
pub struct Shadows {
	/// Resting and hovered cards.
	pub card: Shadow,
	/// Panels and menus.
	pub panel: Shadow,
	/// Dialogs.
	pub modal: Shadow,
	/// A lifted element.
	pub lift: Shadow,
	/// Hero art.
	pub hero: Shadow,
	/// A soft accent glow.
	pub glow: Shadow,
	/// A strong accent glow.
	pub glow_strong: Shadow,
	/// The tagline's glow.
	pub tagline: Shadow,
}

impl Shadows {
	/// The token name of every shadow, in field order.
	pub const KEYS: &'static [&'static str] = &[
		"shadow-card",
		"shadow-panel",
		"shadow-modal",
		"shadow-lift",
		"shadow-hero",
		"shadow-glow",
		"shadow-glow-strong",
		"shadow-tagline",
	];

	pub(crate) fn build(group: &Group, rem: f32) -> Result<Self, TokenError> {
		let read = |key: &str| -> Result<Shadow, TokenError> {
			let text = lookup(group, key)?;
			Shadow::parse(text, rem).ok_or_else(|| bad(key, text))
		};
		Ok(Shadows {
			card: read("shadow-card")?,
			panel: read("shadow-panel")?,
			modal: read("shadow-modal")?,
			lift: read("shadow-lift")?,
			hero: read("shadow-hero")?,
			glow: read("shadow-glow")?,
			glow_strong: read("shadow-glow-strong")?,
			tagline: read("shadow-tagline")?,
		})
	}

	/// Every shadow as `(name, shadow)`, in field order.
	pub fn entries(&self) -> Vec<(&'static str, Shadow)> {
		let all = [
			self.card,
			self.panel,
			self.modal,
			self.lift,
			self.hero,
			self.glow,
			self.glow_strong,
			self.tagline,
		];
		Self::KEYS.iter().copied().zip(all).collect()
	}
}

/// The font families, as CSS family lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fonts {
	/// Space Grotesk, for headings.
	pub heading: String,
	/// Inter, for body text and the interface.
	pub body: String,
	/// JetBrains Mono, for code and logs.
	pub mono: String,
}

impl Fonts {
	pub(crate) fn build(section: &TypeSection) -> Result<Self, TokenError> {
		let family = |key: &str| {
			section
				.families
				.get(key)
				.cloned()
				.ok_or_else(|| TokenError::Missing {
					name: format!("font-{key}"),
				})
		};
		Ok(Fonts {
			heading: family("heading")?,
			body: family("body")?,
			mono: family("mono")?,
		})
	}
}

/// A named text style.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeStyle {
	/// The style's name, such as `ui-base`.
	pub name: String,
	/// The group it belongs to, such as `Body and UI`.
	pub group: String,
	/// The family key: `heading`, `body`, `mono`, `android` or `calm`.
	pub family: String,
	/// Size in pixels.
	pub size: f32,
	/// Line height as a multiple of the size.
	pub line_height: f32,
	/// Weight, 100 to 900.
	pub weight: u16,
	/// Letter spacing in em, when the style sets one.
	pub letter_spacing_em: Option<f32>,
}

pub(crate) fn build_type_styles(
	section: &TypeSection,
	rem: f32,
) -> Result<Vec<TypeStyle>, TokenError> {
	let mut styles = Vec::new();
	for group in &section.groups {
		for style in &group.styles {
			let size = parse_length(&style.font_size, rem)
				.ok_or_else(|| bad(&style.name, &style.font_size))?;
			let letter_spacing_em = match &style.letter_spacing {
				Some(text) => Some(
					text.strip_suffix("em")
						.and_then(|number| number.parse::<f32>().ok())
						.ok_or_else(|| bad(&style.name, text))?,
				),
				None => None,
			};
			let line_height = match &style.line_height {
				LineHeight::Ratio(ratio) => *ratio,
				LineHeight::Length(text) => {
					parse_length(text, rem).ok_or_else(|| bad(&style.name, text))? / size
				}
			};
			styles.push(TypeStyle {
				name: style.name.clone(),
				group: group.name.clone(),
				family: group.family.clone(),
				size,
				line_height,
				weight: style.font_weight,
				letter_spacing_em,
			});
		}
	}
	Ok(styles)
}

/// A cubic Bézier easing curve, as the CSS `cubic-bezier(x1, y1, x2, y2)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Easing(pub [f32; 4]);

/// Motion durations in milliseconds, and the curves.
///
/// Under reduced motion, use [`Motion::reduced`], whose durations are all zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
	/// Hovers and the chrome's transitions (120 ms).
	pub fast_ms: u32,
	/// Ordinary transitions (200 ms).
	pub base_ms: u32,
	/// Large moves such as panels and dialogs (320 ms).
	pub slow_ms: u32,
	/// Ease-out, for things entering or responding.
	pub ease_out: Easing,
	/// Ease-in-out, for things that move across the window.
	pub ease_in_out: Easing,
}

impl Motion {
	pub(crate) fn build(settings: &MotionSettings) -> Motion {
		Motion {
			fast_ms: settings.fast,
			base_ms: settings.base,
			slow_ms: settings.slow,
			ease_out: Easing(settings.ease_out),
			ease_in_out: Easing(settings.ease_in_out),
		}
	}

	/// The same curves with no duration, for when the user asks for reduced motion.
	pub fn reduced(self) -> Motion {
		Motion {
			fast_ms: 0,
			base_ms: 0,
			slow_ms: 0,
			..self
		}
	}
}

/// The window frame and title bar measures.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowMetrics {
	/// The corner radius on Linux, 0 when maximised (the OS rounds Windows 11 itself).
	pub radius: f32,
	/// The title bar's height.
	pub title_bar_height: f32,
	/// A title bar control button's side.
	pub control_size: f32,
	/// The gap between control buttons.
	pub control_gap: f32,
	/// The opacity of the controls when the window is not focused.
	pub unfocused_control_opacity: f32,
	/// The settings navigation's width.
	pub settings_nav_width: f32,
	/// The status bar's height.
	pub status_bar_height: f32,
	/// The menu shadow.
	pub shadow_menu: Shadow,
	/// The dialog shadow.
	pub shadow_dialog: Shadow,
}
