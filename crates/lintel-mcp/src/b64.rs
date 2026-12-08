// Standard base64 decoding, for saving screenshots.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Decodes the standard alphabet with padding. The server only needs it to write a PNG that the
//! drive protocol sent as text.

/// Decodes `text`, or `None` when it holds a character outside the alphabet.
pub fn decode(text: &str) -> Option<Vec<u8>> {
	let mut out = Vec::with_capacity(text.len() / 4 * 3);
	let mut bits: u32 = 0;
	let mut count = 0;
	for byte in text.bytes() {
		let value = match byte {
			b'A'..=b'Z' => byte - b'A',
			b'a'..=b'z' => byte - b'a' + 26,
			b'0'..=b'9' => byte - b'0' + 52,
			b'+' => 62,
			b'/' => 63,
			b'=' => break,
			b'\n' | b'\r' | b' ' => continue,
			_ => return None,
		};
		bits = (bits << 6) | u32::from(value);
		count += 6;
		if count >= 8 {
			count -= 8;
			out.push((bits >> count) as u8);
			bits &= (1 << count) - 1;
		}
	}
	Some(out)
}

#[cfg(test)]
mod tests {
	use super::decode;

	#[test]
	fn decodes_with_and_without_padding() {
		assert_eq!(decode("TWFu").as_deref(), Some(&b"Man"[..]));
		assert_eq!(decode("TWE=").as_deref(), Some(&b"Ma"[..]));
		assert_eq!(decode("TQ==").as_deref(), Some(&b"M"[..]));
		assert_eq!(decode("T!").as_deref(), None);
	}
}
