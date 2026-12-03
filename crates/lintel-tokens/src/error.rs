//! The errors the token loader reports.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use std::fmt;

/// Why a theme could not be loaded or resolved.
#[derive(Debug)]
pub enum TokenError {
	/// A source file is not the JSON it should be.
	Json {
		/// Which file.
		file: &'static str,
		/// What the parser said.
		message: String,
	},
	/// A token, or a reference to one, has no definition.
	Missing {
		/// The token name.
		name: String,
	},
	/// A chain of `{reference}` values leads back to itself or runs too deep.
	ReferenceLoop {
		/// The token where the chain was cut off.
		name: String,
	},
	/// A value is not a colour, a length, a shadow or a duration.
	BadValue {
		/// The token name, or the role.
		name: String,
		/// The text that could not be read.
		value: String,
	},
	/// A theme id that is not one of the shipped themes.
	UnknownTheme {
		/// The id asked for.
		id: String,
	},
}

impl fmt::Display for TokenError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			TokenError::Json { file, message } => write!(f, "{file} is not valid: {message}"),
			TokenError::Missing { name } => write!(f, "token `{name}` is not defined"),
			TokenError::ReferenceLoop { name } => {
				write!(f, "token `{name}` refers to itself or nests too deeply")
			}
			TokenError::BadValue { name, value } => {
				write!(
					f,
					"token `{name}` has a value that cannot be read: `{value}`"
				)
			}
			TokenError::UnknownTheme { id } => write!(f, "`{id}` is not a Lintel theme"),
		}
	}
}

impl std::error::Error for TokenError {}
