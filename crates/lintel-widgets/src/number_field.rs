// The number field: a text field that commits numbers.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The number field: a text field that commits numbers.
//!
//! The app owns the number. The field shows it in a draft text field, so what is typed stays put
//! while the field has the focus, and sends `on_commit(f64)` for each way the number can change:
//! Enter, the focus leaving after an edit, a step from a key, the wheel or a stepper, and an
//! assistive technology's set-value request. Every committed number is clamped to the range,
//! snapped to the step if asked, and rounded to the decimals.
//!
//! - **Keys:** Up and Down step; Shift with them, and Page Up and Page Down, step by the big step
//!   (ten steps unless set); Home and End go to the minimum and maximum when the field has them,
//!   and move the caret otherwise; Enter commits; Escape drops what was typed.
//! - **Wheel:** steps only while the field has the focus, one step a notch (up is more).
//! - **Steppers:** two 16 px buttons stacked at the end of the field (the start in a right to left
//!   locale), named "Increase {label}" and "Decrease {label}"; they are not Tab stops.
//! - **Text:** ASCII digits with `.` as the decimal separator in every locale; `,` is accepted too
//!   (see [`parse`]). Text that does not parse goes back to the last number and sends nothing.

use std::rc::Rc;

use lintel_core::element::Element;
use lintel_i18n::{UiText, msg, t};

use crate::text_field::{Numeric, NumericKey, NumericReply, SpinValue, TextField};

/// How many steps a big step is, unless `big_step` says otherwise.
const BIG_STEPS: f64 = 10.0;

/// Reads a number from what was typed: optional sign, ASCII digits and at most one decimal
/// separator, either `.` or `,`, with spaces around allowed. Anything else (grouping, letters,
/// an empty field, a lone sign) is not a number.
pub fn parse(text: &str) -> Option<f64> {
	let text = text.trim();
	let (sign, digits) = match text.as_bytes().first()? {
		b'-' => (-1.0, &text[1..]),
		b'+' => (1.0, &text[1..]),
		_ => (1.0, text),
	};
	let mut separators = 0;
	let mut numerals = 0;
	for character in digits.chars() {
		match character {
			'0'..='9' => numerals += 1,
			'.' | ',' => separators += 1,
			_ => return None,
		}
	}
	if numerals == 0 || separators > 1 {
		return None;
	}
	let value: f64 = digits.replace(',', ".").parse().ok()?;
	Some(sign * value)
}

/// Rounds away the noise a sum of steps leaves (0.1 + 0.2), without picking places.
fn clean(value: f64) -> f64 {
	let rounded = (value * 1e9).round() / 1e9;
	if rounded == 0.0 { 0.0 } else { rounded }
}

/// What a number field is made of, apart from the message it sends.
#[derive(Copy, Clone, Debug, PartialEq)]
struct Rules {
	value: f64,
	min: Option<f64>,
	max: Option<f64>,
	step: f64,
	big_step: Option<f64>,
	decimals: Option<u8>,
	snap: bool,
}

impl Rules {
	/// The number as the field shows it: rounded to the decimals, or as short as it can be.
	fn show(&self, value: f64) -> String {
		match self.decimals {
			Some(places) => format!("{:.*}", usize::from(places), value),
			None => format!("{}", clean(value)),
		}
	}

	/// Clamps, snaps and rounds: what a committed number becomes.
	fn settle(&self, value: f64) -> f64 {
		let mut value = if value.is_finite() { value } else { self.value };
		value = self.clamp(value);
		if self.snap && self.step > 0.0 {
			let origin = self.min.unwrap_or(0.0);
			value = origin + ((value - origin) / self.step).round() * self.step;
			value = self.clamp(value);
		}
		match self.decimals {
			Some(places) => {
				let scale = 10_f64.powi(i32::from(places));
				(value * scale).round() / scale
			}
			None => clean(value),
		}
	}

	fn clamp(&self, value: f64) -> f64 {
		let value = self.min.map_or(value, |min| value.max(min));
		self.max.map_or(value, |max| value.min(max))
	}

	/// The number one step (or a big step) from `from`.
	fn stepped(&self, from: f64, up: bool, big: bool) -> f64 {
		let step = self.step.abs();
		if big {
			let jump = self.big_step.map_or(step * BIG_STEPS, f64::abs);
			return if up { from + jump } else { from - jump };
		}
		if self.snap && step > 0.0 {
			// Walk the grid: the next grid point beyond `from`, so a number between two goes to
			// the near one first.
			let origin = self.min.unwrap_or(0.0);
			let n = clean((from - origin) / step);
			let next = if up { n.floor() + 1.0 } else { n.ceil() - 1.0 };
			return origin + next * step;
		}
		if up { from + step } else { from - step }
	}
}

/// A number the app owns, edited as text.
pub struct NumberField<Msg> {
	label: UiText,
	rules: Rules,
	unit: Option<UiText>,
	hint: Option<UiText>,
	error: Option<UiText>,
	steppers: bool,
	on_commit: Option<Rc<dyn Fn(f64) -> Msg>>,
}

impl<Msg: Clone + 'static> NumberField<Msg> {
	/// A field named `label` (what the number is) holding `value`.
	pub fn new(label: UiText, value: f64) -> NumberField<Msg> {
		NumberField {
			label,
			rules: Rules {
				value,
				min: None,
				max: None,
				step: 1.0,
				big_step: None,
				decimals: None,
				snap: false,
			},
			unit: None,
			hint: None,
			error: None,
			steppers: true,
			on_commit: None,
		}
	}

	/// The least and most the number can be.
	pub fn range(mut self, min: f64, max: f64) -> NumberField<Msg> {
		self.rules.min = Some(min);
		self.rules.max = Some(max);
		self
	}

	/// How far an arrow key, a wheel notch or a stepper moves the number (1 by default).
	pub fn step(mut self, step: f64) -> NumberField<Msg> {
		self.rules.step = step;
		self
	}

	/// How far Shift with an arrow key, Page Up and Page Down move it (ten steps by default).
	pub fn big_step(mut self, step: f64) -> NumberField<Msg> {
		self.rules.big_step = Some(step);
		self
	}

	/// How many decimal places the number is shown with and rounded to.
	pub fn decimals(mut self, places: u8) -> NumberField<Msg> {
		self.rules.decimals = Some(places);
		self
	}

	/// Whether a committed number is moved to the nearest `min + n × step` (from 0 without a
	/// minimum).
	pub fn snap(mut self, to_step: bool) -> NumberField<Msg> {
		self.rules.snap = to_step;
		self
	}

	/// The unit, drawn inside the end of the field and read after the number.
	pub fn unit(mut self, unit: UiText) -> NumberField<Msg> {
		self.unit = Some(unit);
		self
	}

	/// Guidance drawn muted under the field.
	pub fn hint(mut self, hint: UiText) -> NumberField<Msg> {
		self.hint = Some(hint);
		self
	}

	/// What is wrong with the number, drawn in the error tone under the field.
	pub fn error(mut self, error: UiText) -> NumberField<Msg> {
		self.error = Some(error);
		self
	}

	/// Whether the two steppers show (they do by default).
	pub fn steppers(mut self, show: bool) -> NumberField<Msg> {
		self.steppers = show;
		self
	}

	/// What the app receives when the number is committed.
	pub fn on_commit(mut self, message: impl Fn(f64) -> Msg + 'static) -> NumberField<Msg> {
		self.on_commit = Some(Rc::new(message));
		self
	}
}

impl<Msg: Clone + 'static> From<NumberField<Msg>> for Element<Msg> {
	fn from(field: NumberField<Msg>) -> Self {
		let NumberField {
			label,
			rules,
			unit,
			hint,
			error,
			steppers,
			on_commit,
		} = field;
		let increase = t(msg::NUMBER_FIELD_INCREASE).arg("label", &label);
		let decrease = t(msg::NUMBER_FIELD_DECREASE).arg("label", &label);
		let spin = SpinValue {
			value: rules.value,
			min: rules.min,
			max: rules.max,
			step: rules.step,
		};
		let act = move |key: NumericKey, text: &str| -> NumericReply<Msg> {
			let commit = |value: f64| match &on_commit {
				Some(on_commit) => NumericReply::Send(on_commit(rules.settle(value))),
				None => NumericReply::Restore,
			};
			match key {
				NumericKey::Step { up, big } => {
					let from = parse(text).map_or(rules.value, |typed| rules.clamp(typed));
					commit(rules.stepped(from, up, big))
				}
				NumericKey::Min => rules.min.map_or(NumericReply::Ignore, commit),
				NumericKey::Max => rules.max.map_or(NumericReply::Ignore, commit),
				NumericKey::Commit => parse(text).map_or(NumericReply::Restore, commit),
			}
		};
		let mut field = TextField::new(label, rules.show(rules.value))
			.draft(true)
			.spin(spin)
			.numeric(Numeric {
				act: Rc::new(act),
				steppers,
				increase,
				decrease,
			});
		if let Some(unit) = unit {
			field = field.suffix(unit);
		}
		if let Some(hint) = hint {
			field = field.hint(hint);
		}
		if let Some(error) = error {
			field = field.error(error);
		}
		field.into()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn rules() -> Rules {
		Rules {
			value: 300.0,
			min: Some(50.0),
			max: Some(1200.0),
			step: 50.0,
			big_step: None,
			decimals: None,
			snap: false,
		}
	}

	#[test]
	fn text_is_read_as_a_number() {
		assert_eq!(parse("300"), Some(300.0));
		assert_eq!(parse(" 3 "), Some(3.0));
		assert_eq!(parse("12,5"), Some(12.5));
		assert_eq!(parse("12.5"), Some(12.5));
		assert_eq!(parse("-0.5"), Some(-0.5));
		assert_eq!(parse("+7"), Some(7.0));
		assert_eq!(parse(".5"), Some(0.5));
		assert_eq!(parse("5."), Some(5.0));
	}

	#[test]
	fn text_that_is_not_a_number_is_refused() {
		for text in [
			"", " ", "abc", "-", ".", "1.2.3", "1,2,3", "1,234.5", "1e3", "12 mm", "١٢",
		] {
			assert_eq!(parse(text), None, "{text:?}");
		}
	}

	#[test]
	fn settling_clamps_snaps_and_rounds() {
		let mut rules = rules();
		assert_eq!(rules.settle(5000.0), 1200.0);
		assert_eq!(rules.settle(10.0), 50.0);
		assert_eq!(rules.settle(333.0), 333.0);
		rules.snap = true;
		assert_eq!(rules.settle(333.0), 350.0);
		assert_eq!(rules.settle(1190.0), 1200.0);
		rules.snap = false;
		rules.min = None;
		rules.decimals = Some(1);
		assert_eq!(rules.settle(12.349), 12.3);
		assert_eq!(rules.settle(12.35), 12.4);
	}

	#[test]
	fn steps_walk_the_grid_when_snapping() {
		let mut rules = rules();
		rules.snap = true;
		assert_eq!(rules.stepped(333.0, true, false), 350.0);
		assert_eq!(rules.stepped(333.0, false, false), 300.0);
		assert_eq!(rules.stepped(350.0, true, false), 400.0);
		assert_eq!(rules.stepped(350.0, false, false), 300.0);
	}

	#[test]
	fn a_big_step_is_ten_steps_unless_set() {
		let mut rules = rules();
		assert_eq!(rules.stepped(300.0, true, true), 800.0);
		rules.big_step = Some(100.0);
		assert_eq!(rules.stepped(300.0, false, true), 200.0);
	}

	#[test]
	fn shown_numbers_have_no_float_noise() {
		let mut rules = rules();
		assert_eq!(rules.show(0.1 + 0.2), "0.3");
		assert_eq!(rules.show(300.0), "300");
		rules.decimals = Some(1);
		assert_eq!(rules.show(25.4), "25.4");
		assert_eq!(rules.show(25.0), "25.0");
	}
}
