//! Colours: parsing, compositing, mixing and contrast.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use std::fmt;

/// An sRGB colour with straight (non-premultiplied) alpha, eight bits a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgba {
	/// Red.
	pub r: u8,
	/// Green.
	pub g: u8,
	/// Blue.
	pub b: u8,
	/// Alpha: 0 is clear, 255 is solid.
	pub a: u8,
}

impl Rgba {
	/// Clear black, what CSS calls `transparent`.
	pub const TRANSPARENT: Rgba = Rgba::new(0, 0, 0, 0);

	/// A colour from its four channels.
	pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Rgba {
		Rgba { r, g, b, a }
	}

	/// A solid colour.
	pub const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
		Rgba { r, g, b, a: 255 }
	}

	/// Reads `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb(r, g, b)`, `rgba(r, g, b, a)` and `transparent`.
	pub fn parse(text: &str) -> Option<Rgba> {
		let text = text.trim();
		if text == "transparent" {
			return Some(Rgba::TRANSPARENT);
		}
		if let Some(hex) = text.strip_prefix('#') {
			if !hex.is_ascii() {
				return None;
			}
			let pair = |index: usize| u8::from_str_radix(hex.get(index..index + 2)?, 16).ok();
			return match hex.len() {
				3 => {
					let nibble = |index: usize| {
						u8::from_str_radix(hex.get(index..index + 1)?, 16)
							.ok()
							.map(|value| value * 17)
					};
					Some(Rgba::rgb(nibble(0)?, nibble(1)?, nibble(2)?))
				}
				6 => Some(Rgba::rgb(pair(0)?, pair(2)?, pair(4)?)),
				8 => Some(Rgba::new(pair(0)?, pair(2)?, pair(4)?, pair(6)?)),
				_ => None,
			};
		}
		let inner = text
			.strip_prefix("rgba(")
			.or_else(|| text.strip_prefix("rgb("))?
			.strip_suffix(')')?;
		let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
		if parts.len() != 3 && parts.len() != 4 {
			return None;
		}
		let channel = |part: &str| {
			let value = part.parse::<f32>().ok()?;
			(0.0..=255.0).contains(&value).then(|| value.round() as u8)
		};
		let alpha = match parts.get(3) {
			Some(part) => {
				let value = part.parse::<f32>().ok()?;
				if !(0.0..=1.0).contains(&value) {
					return None;
				}
				(value * 255.0).round() as u8
			}
			None => 255,
		};
		Some(Rgba::new(
			channel(parts[0])?,
			channel(parts[1])?,
			channel(parts[2])?,
			alpha,
		))
	}

	/// This colour painted over `backdrop`. The result is solid when the backdrop is.
	pub fn over(self, backdrop: Rgba) -> Rgba {
		let alpha = f32::from(self.a) / 255.0;
		let backdrop_alpha = f32::from(backdrop.a) / 255.0;
		let out_alpha = alpha + backdrop_alpha * (1.0 - alpha);
		if out_alpha <= 0.0 {
			return Rgba::TRANSPARENT;
		}
		let blend = |top: u8, bottom: u8| {
			let value = (f32::from(top) * alpha
				+ f32::from(bottom) * backdrop_alpha * (1.0 - alpha))
				/ out_alpha;
			value.round().clamp(0.0, 255.0) as u8
		};
		Rgba::new(
			blend(self.r, backdrop.r),
			blend(self.g, backdrop.g),
			blend(self.b, backdrop.b),
			(out_alpha * 255.0).round() as u8,
		)
	}

	/// `color-mix(in srgb, self percent%, other)`: premultiplied interpolation, as CSS does it.
	pub fn mix(self, percent: f32, other: Rgba) -> Rgba {
		let share = (percent / 100.0).clamp(0.0, 1.0);
		let alpha_self = f32::from(self.a) / 255.0;
		let alpha_other = f32::from(other.a) / 255.0;
		let alpha = alpha_self * share + alpha_other * (1.0 - share);
		if alpha <= 0.0 {
			return Rgba::TRANSPARENT;
		}
		let channel = |first: u8, second: u8| {
			let value = (f32::from(first) * alpha_self * share
				+ f32::from(second) * alpha_other * (1.0 - share))
				/ alpha;
			value.round().clamp(0.0, 255.0) as u8
		};
		Rgba::new(
			channel(self.r, other.r),
			channel(self.g, other.g),
			channel(self.b, other.b),
			(alpha * 255.0).round() as u8,
		)
	}

	/// The same colour with its alpha multiplied by `opacity` (0 to 1).
	pub fn with_opacity(self, opacity: f32) -> Rgba {
		let alpha = (f32::from(self.a) * opacity.clamp(0.0, 1.0)).round() as u8;
		Rgba { a: alpha, ..self }
	}

	/// Relative luminance as WCAG 2 defines it, ignoring alpha.
	pub fn luminance(self) -> f64 {
		let linear = |channel: u8| {
			let value = f64::from(channel) / 255.0;
			if value <= 0.04045 {
				value / 12.92
			} else {
				((value + 0.055) / 1.055).powf(2.4)
			}
		};
		0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
	}

	/// The channels as `[r, g, b, a]`.
	pub const fn to_array(self) -> [u8; 4] {
		[self.r, self.g, self.b, self.a]
	}

	/// `#rrggbb` when solid, `#rrggbbaa` otherwise.
	pub fn to_hex(self) -> String {
		if self.a == 255 {
			format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
		} else {
			format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
		}
	}
}

impl fmt::Display for Rgba {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.to_hex())
	}
}

/// The WCAG 2 contrast ratio of two colours, from 1 to 21. Both are taken as solid: paint a
/// translucent colour [`over`](Rgba::over) its backdrop first.
pub fn contrast(first: Rgba, second: Rgba) -> f64 {
	let (high, low) = {
		let (a, b) = (first.luminance(), second.luminance());
		if a >= b { (a, b) } else { (b, a) }
	};
	(high + 0.05) / (low + 0.05)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn reads_every_form() {
		assert_eq!(Rgba::parse("#ffaa40"), Some(Rgba::rgb(255, 170, 64)));
		assert_eq!(Rgba::parse("#fa4"), Some(Rgba::rgb(255, 170, 68)));
		assert_eq!(Rgba::parse("#ffaa4080"), Some(Rgba::new(255, 170, 64, 128)));
		assert_eq!(
			Rgba::parse("rgba(20, 20, 25, 0.55)"),
			Some(Rgba::new(20, 20, 25, 140))
		);
		assert_eq!(Rgba::parse("rgb(1, 2, 3)"), Some(Rgba::rgb(1, 2, 3)));
		assert_eq!(Rgba::parse("transparent"), Some(Rgba::TRANSPARENT));
	}

	#[test]
	fn refuses_nonsense() {
		for text in [
			"",
			"#12",
			"#gggggg",
			"rgba(1, 2, 3)x",
			"rgba(300, 0, 0, 1)",
			"red",
			"#é12345",
		] {
			assert_eq!(Rgba::parse(text), None, "{text}");
		}
	}

	#[test]
	fn black_on_white_is_twenty_one() {
		let ratio = contrast(Rgba::rgb(0, 0, 0), Rgba::rgb(255, 255, 255));
		assert!((ratio - 21.0).abs() < 1e-9);
	}

	#[test]
	fn mixing_with_transparent_keeps_the_hue() {
		let mixed = Rgba::rgb(200, 100, 0).mix(12.0, Rgba::TRANSPARENT);
		assert_eq!((mixed.r, mixed.g, mixed.b), (200, 100, 0));
		assert_eq!(mixed.a, 31);
	}

	#[test]
	fn painting_over_a_solid_backdrop_is_solid() {
		let result = Rgba::new(255, 255, 255, 128).over(Rgba::rgb(0, 0, 0));
		assert_eq!(result.a, 255);
		assert!((127..=129).contains(&result.r));
	}
}
