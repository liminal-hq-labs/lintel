// The gallery app. For now it prints its version.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The gallery app: every widget, in every theme and locale. For now it prints its version.

/// The line the gallery prints.
fn version_line() -> String {
	format!("lintel-gallery {}", env!("CARGO_PKG_VERSION"))
}

fn main() {
	println!("{}", version_line());
}

#[cfg(test)]
mod tests {
	use super::version_line;

	#[test]
	fn version_line_names_the_app_and_its_version() {
		assert_eq!(
			version_line(),
			format!("lintel-gallery {}", env!("CARGO_PKG_VERSION"))
		);
	}
}
