//! `cargo xtask check-tokens`: the vendored design tokens match their recorded provenance.
//!
//! (c) Copyright 2026 Liminal HQ, Scott Morris
//! SPDX-License-Identifier: Apache-2.0 OR MIT

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The repository root, from this crate's manifest folder.
fn root() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR"))
		.parent()
		.map(Path::to_path_buf)
		.unwrap_or_default()
}

/// Runs the check and reports to the terminal.
pub fn run(args: &[String]) -> ExitCode {
	match check(args) {
		Ok(()) => ExitCode::SUCCESS,
		Err(message) => {
			eprintln!("check-tokens: {message}");
			ExitCode::FAILURE
		}
	}
}

/// Runs the check. `--against <path>` also compares the vendored file with the source it came from.
pub fn check(args: &[String]) -> Result<(), String> {
	let mut against: Option<&str> = None;
	let mut rest = args.iter();
	while let Some(arg) = rest.next() {
		match arg.as_str() {
			"--against" => {
				against = Some(rest.next().ok_or("--against needs a path")?.as_str());
			}
			other => return Err(format!("unknown argument `{other}`")),
		}
	}

	let themes = root().join("themes");
	let provenance = read(&themes.join("PROVENANCE.md"))?;
	let recorded = field(&provenance, "**SHA-256:**", 64)
		.ok_or("themes/PROVENANCE.md has no `**SHA-256:**` line with a 64-digit hash")?;
	field(&provenance, "**Source commit:**", 40)
		.ok_or("themes/PROVENANCE.md has no `**Source commit:**` line with a 40-digit commit")?;
	if !provenance.contains("**Source path:**") {
		return Err("themes/PROVENANCE.md has no `**Source path:**` line".to_string());
	}

	let vendored = fs::read(themes.join("tokens.json"))
		.map_err(|error| format!("cannot read themes/tokens.json: {error}"))?;
	let actual = sha256_hex(&vendored);
	if actual != recorded {
		return Err(format!(
			"themes/tokens.json has SHA-256 {actual}, but themes/PROVENANCE.md records {recorded}"
		));
	}
	println!("themes/tokens.json matches PROVENANCE.md ({actual})");

	if let Some(path) = against {
		let source = fs::read(path).map_err(|error| format!("cannot read `{path}`: {error}"))?;
		let source_hash = sha256_hex(&source);
		if source_hash != actual {
			return Err(format!(
				"`{path}` has SHA-256 {source_hash}; the vendored copy has {actual}: refresh it (see PROVENANCE.md)"
			));
		}
		println!("themes/tokens.json is byte-identical to {path}");
	}
	Ok(())
}

fn read(path: &Path) -> Result<String, String> {
	fs::read_to_string(path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

/// The backticked lowercase hex value after `label` on its line, when it has `digits` digits.
fn field(text: &str, label: &str, digits: usize) -> Option<String> {
	let line = text.lines().find(|line| line.contains(label))?;
	let after = line.split(label).nth(1)?;
	let value = after.split('`').nth(1)?;
	let valid = value.len() == digits
		&& value
			.bytes()
			.all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
	valid.then(|| value.to_string())
}

const K: [u32; 64] = [
	0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
	0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
	0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
	0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
	0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
	0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
	0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
	0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 as lowercase hex. Written out here so the task needs no dependencies.
fn sha256_hex(data: &[u8]) -> String {
	let mut state: [u32; 8] = [
		0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
		0x5be0cd19,
	];
	let mut message = data.to_vec();
	message.push(0x80);
	while message.len() % 64 != 56 {
		message.push(0);
	}
	message.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
	for block in message.as_chunks::<64>().0 {
		let mut words = [0u32; 64];
		for (index, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
			words[index] = u32::from_be_bytes(*chunk);
		}
		for index in 16..64 {
			let s0 = words[index - 15].rotate_right(7)
				^ words[index - 15].rotate_right(18)
				^ (words[index - 15] >> 3);
			let s1 = words[index - 2].rotate_right(17)
				^ words[index - 2].rotate_right(19)
				^ (words[index - 2] >> 10);
			words[index] = words[index - 16]
				.wrapping_add(s0)
				.wrapping_add(words[index - 7])
				.wrapping_add(s1);
		}
		let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
		for index in 0..64 {
			let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
			let choose = (e & f) ^ (!e & g);
			let temp1 = h
				.wrapping_add(s1)
				.wrapping_add(choose)
				.wrapping_add(K[index])
				.wrapping_add(words[index]);
			let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
			let majority = (a & b) ^ (a & c) ^ (b & c);
			let temp2 = s0.wrapping_add(majority);
			h = g;
			g = f;
			f = e;
			e = d.wrapping_add(temp1);
			d = c;
			c = b;
			b = a;
			a = temp1.wrapping_add(temp2);
		}
		for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
			*slot = slot.wrapping_add(value);
		}
	}
	state.iter().map(|word| format!("{word:08x}")).collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn sha256_known_vectors() {
		assert_eq!(
			sha256_hex(b""),
			"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
		);
		assert_eq!(
			sha256_hex(b"abc"),
			"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
		);
		// Two blocks: the padding spills over.
		assert_eq!(
			sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
			"248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
		);
	}

	#[test]
	fn reads_a_provenance_field() {
		let text =
			"- **SHA-256:** `abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789`\n";
		assert_eq!(
			field(text, "**SHA-256:**", 64).as_deref(),
			Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789")
		);
		assert_eq!(field(text, "**SHA-256:**", 40), None);
		assert_eq!(field(text, "**Source commit:**", 40), None);
	}

	#[test]
	fn the_vendored_file_matches_its_provenance() {
		check(&[]).expect("the vendored tokens match PROVENANCE.md");
	}
}
