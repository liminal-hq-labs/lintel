// `cargo xtask check-i18n`: the three message catalogue checks.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Mirrors the Studio's `check:i18n`:
//!
//! 1. No string literal is passed to `UiText::data`: a literal is copy, and copy lives in the
//!    catalogue. A line with `// check-i18n: allow` is exempt (tests of `UiText::data` itself).
//! 2. The catalogues agree: every entry of `en-CA` has a `# translator:` comment, plurals are
//!    complete, other locales hold no key `en-CA` lacks and use no token it lacks, and the
//!    generated pseudo-locales (`en-XA`, `ar-XB`) keep every key and `{token}`.
//! 3. Every message is used: its `msg::NAME` constant appears in the sources.

#[path = "../../crates/lintel-i18n/shared/catalogue.rs"]
mod catalogue;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use catalogue::Entry;

const SOURCE: &str = "en-CA";
const SKIPPED_DIRECTORIES: [&str; 4] = ["target", ".git", "xtask", "node_modules"];

/// Runs the check on the repository holding this tool, or on `--root <dir>`.
pub fn run(args: &[String]) -> ExitCode {
	let root = match args {
		[flag, dir] if flag == "--root" => PathBuf::from(dir),
		[] => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."),
		_ => {
			eprintln!("usage: cargo xtask check-i18n [--root <dir>]");
			return ExitCode::from(2);
		}
	};
	let report = check(&root);
	if report.problems.is_empty() {
		println!(
			"No literals passed to UiText::data, {} messages in {} catalogues, all used.",
			report.messages, report.catalogues
		);
		ExitCode::SUCCESS
	} else {
		eprintln!("The message catalogue (messages/*.toml) and the sources disagree:");
		for problem in &report.problems {
			eprintln!("  {problem}");
		}
		ExitCode::FAILURE
	}
}

pub struct Report {
	pub problems: Vec<String>,
	pub messages: usize,
	pub catalogues: usize,
}

/// All three checks over the tree at `root`.
pub fn check(root: &Path) -> Report {
	let mut problems = Vec::new();
	let sources = rust_sources(root);

	for (path, text) in &sources {
		problems.extend(literal_problems(&relative(root, path), text));
	}

	let (catalogues, load_problems) = load_catalogues(&root.join("messages"));
	problems.extend(load_problems);
	let mut messages = 0;
	if let Some(source) = catalogues
		.iter()
		.find(|(tag, _)| tag == SOURCE)
		.map(|(_, e)| e)
	{
		messages = base_keys(source).len();
		problems.extend(parity_problems(source, &catalogues));
		problems.extend(unused_problems(source, &sources));
	} else {
		problems.push(format!(
			"messages/{SOURCE}.toml, the source catalogue, does not exist"
		));
	}
	Report {
		problems,
		messages,
		catalogues: catalogues.len() + 2,
	}
}

fn relative(root: &Path, path: &Path) -> String {
	path.strip_prefix(root)
		.unwrap_or(path)
		.display()
		.to_string()
}

fn rust_sources(root: &Path) -> Vec<(PathBuf, String)> {
	fn walk(directory: &Path, out: &mut Vec<(PathBuf, String)>) {
		let Ok(entries) = fs::read_dir(directory) else {
			return;
		};
		let mut paths: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
		paths.sort();
		for path in paths {
			let name = path
				.file_name()
				.and_then(|n| n.to_str())
				.unwrap_or_default();
			if path.is_dir() {
				if !SKIPPED_DIRECTORIES.contains(&name) {
					walk(&path, out);
				}
			} else if path.extension().is_some_and(|ext| ext == "rs")
				&& let Ok(text) = fs::read_to_string(&path)
			{
				out.push((path, text));
			}
		}
	}
	let mut out = Vec::new();
	walk(root, &mut out);
	out
}

// Check 1: literals passed to `UiText::data`.

const DATA_CALL: &str = "UiText::data(";
const ALLOW_MARKER: &str = "check-i18n: allow";

fn literal_problems(file: &str, text: &str) -> Vec<String> {
	let mut problems = Vec::new();
	let lines: Vec<&str> = text.lines().collect();
	for (index, line) in lines.iter().enumerate() {
		let trimmed = line.trim_start();
		if trimmed.starts_with("//") || line.contains(ALLOW_MARKER) {
			continue;
		}
		let mut from = 0;
		while let Some(found) = line[from..].find(DATA_CALL) {
			let after = from + found + DATA_CALL.len();
			// The argument may start on the next line, as rustfmt breaks long calls.
			let mut argument = line[after..].trim_start().to_string();
			if argument.is_empty() {
				argument = lines
					.get(index + 1)
					.map(|next| next.trim_start().to_string())
					.unwrap_or_default();
			}
			if starts_with_literal(&argument) {
				problems.push(format!(
					"{file}:{}  a string literal passed to UiText::data should come from the catalogue with t()",
					index + 1
				));
			}
			from = after;
		}
	}
	problems
}

fn starts_with_literal(argument: &str) -> bool {
	let argument = argument.strip_prefix('&').unwrap_or(argument);
	argument.starts_with('"')
		|| argument.starts_with("r\"")
		|| argument.starts_with("r#")
		|| argument.starts_with("String::from(\"")
}

// Check 2: the catalogues agree.

type Loaded = Vec<(String, Vec<Entry>)>;

fn load_catalogues(directory: &Path) -> (Loaded, Vec<String>) {
	let mut problems = Vec::new();
	let mut loaded = Vec::new();
	let mut paths: Vec<PathBuf> = fs::read_dir(directory)
		.map(|entries| entries.filter_map(Result::ok).map(|e| e.path()).collect())
		.unwrap_or_default();
	paths.sort();
	for path in paths
		.into_iter()
		.filter(|p| p.extension().is_some_and(|e| e == "toml"))
	{
		let tag = path
			.file_stem()
			.and_then(|s| s.to_str())
			.unwrap_or_default()
			.to_string();
		let name = format!("messages/{tag}.toml");
		if tag == "en-XA" || tag == "ar-XB" {
			problems.push(format!(
				"{name} is generated from {SOURCE}.toml; delete the file"
			));
			continue;
		}
		match fs::read_to_string(&path)
			.map_err(|e| e.to_string())
			.and_then(|t| catalogue::parse(&t))
		{
			Ok(entries) => loaded.push((tag, entries)),
			Err(why) => problems.push(format!("{name}: {why}")),
		}
	}
	(loaded, problems)
}

/// The plain keys and the bases of plural keys.
fn base_keys(entries: &[Entry]) -> BTreeSet<String> {
	entries
		.iter()
		.map(|e| catalogue::plural_split(&e.key).0.to_string())
		.collect()
}

fn tokens_of(entries: &[Entry], base: &str) -> BTreeSet<String> {
	entries
		.iter()
		.filter(|e| catalogue::plural_split(&e.key).0 == base)
		.flat_map(|e| catalogue::token_names(&e.value).unwrap_or_default())
		.collect()
}

fn parity_problems(source: &[Entry], catalogues: &Loaded) -> Vec<String> {
	let mut problems = Vec::new();
	let name = format!("messages/{SOURCE}.toml");
	for entry in source {
		if entry.translator.as_deref().is_none_or(str::is_empty) {
			problems.push(format!(
				"{name}:{}  {} has no `# translator:` comment",
				entry.line, entry.key
			));
		}
		let (base, form) = catalogue::plural_split(&entry.key);
		if form.is_some() && source.iter().any(|e| e.key == base) {
			problems.push(format!(
				"{name}:{}  {base} is both a message and plural forms",
				entry.line
			));
		}
	}
	for base in base_keys(source) {
		let forms: BTreeSet<&str> = source
			.iter()
			.filter_map(|e| match catalogue::plural_split(&e.key) {
				(b, Some(form)) if b == base => Some(form),
				_ => None,
			})
			.collect();
		if !forms.is_empty() && !(forms.contains("one") && forms.contains("other")) {
			problems.push(format!(
				"{name}  {base} needs both a .one and an .other form"
			));
		}
	}

	for (tag, entries) in catalogues.iter().filter(|(tag, _)| tag != SOURCE) {
		let file = format!("messages/{tag}.toml");
		for entry in entries {
			let (base, form) = catalogue::plural_split(&entry.key);
			let in_source = base_keys(source).contains(base);
			if !in_source {
				problems.push(format!(
					"{file}:{}  {} is not in {SOURCE}.toml",
					entry.line, entry.key
				));
				continue;
			}
			let source_is_plural = source
				.iter()
				.any(|e| catalogue::plural_split(&e.key) == (base, Some("other")));
			if form.is_some() != source_is_plural {
				problems.push(format!(
					"{file}:{}  {} is plural in only one of {SOURCE}.toml and this file",
					entry.line, entry.key
				));
			}
			let allowed = tokens_of(source, base);
			for token in catalogue::token_names(&entry.value).unwrap_or_default() {
				if !allowed.contains(&token) {
					problems.push(format!(
						"{file}:{}  {} uses {{{token}}}, which {SOURCE}.toml does not",
						entry.line, entry.key
					));
				}
			}
		}
		for base in base_keys(entries) {
			let plural = entries
				.iter()
				.any(|e| catalogue::plural_split(&e.key) == (base.as_str(), Some("other")));
			let has_forms = entries
				.iter()
				.any(|e| matches!(catalogue::plural_split(&e.key), (b, Some(_)) if b == base));
			if has_forms && !plural {
				problems.push(format!("{file}  {base} has plural forms but no .other"));
			}
		}
	}

	let transforms = catalogue::PSEUDO_LOCALES;
	for (tag, transform) in transforms {
		for entry in source {
			let made = transform(&entry.value);
			let before = catalogue::token_names(&entry.value).unwrap_or_default();
			match catalogue::token_names(&made) {
				Ok(after) if after == before => {}
				_ => problems.push(format!(
					"{tag}  {} does not keep its tokens: {made:?}",
					entry.key
				)),
			}
		}
	}
	problems
}

// Check 3: unused messages.

fn unused_problems(source: &[Entry], sources: &[(PathBuf, String)]) -> Vec<String> {
	let code: String = sources
		.iter()
		.flat_map(|(_, text)| text.lines())
		.filter(|line| !line.trim_start().starts_with("//"))
		.collect::<Vec<_>>()
		.join("\n");
	let mut problems = Vec::new();
	for base in base_keys(source) {
		let needle = format!("msg::{}", catalogue::const_name(&base));
		let used = code.match_indices(&needle).any(|(at, _)| {
			let next = code[at + needle.len()..].chars().next();
			!next.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
		});
		if !used {
			problems.push(format!(
				"{base} is never used (expected `{needle}` in the sources)"
			));
		}
	}
	problems
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A throw-away repository tree under the temporary directory.
	struct Fixture(PathBuf);

	impl Fixture {
		fn new(name: &str, files: &[(&str, &str)]) -> Self {
			let root =
				std::env::temp_dir().join(format!("lintel-xtask-{}-{name}", std::process::id()));
			let _ = fs::remove_dir_all(&root);
			for (path, text) in files {
				let full = root.join(path);
				fs::create_dir_all(full.parent().expect("a parent")).expect("a directory");
				fs::write(full, text).expect("a file");
			}
			Self(root)
		}
	}

	impl Drop for Fixture {
		fn drop(&mut self) {
			let _ = fs::remove_dir_all(&self.0);
		}
	}

	const EN: &str = "# translator: A button.\n\"common.ok\" = \"OK\"\n\n# translator: Hi. {name} is a name.\n\"greeting\" = \"Hello, {name}.\"\n\n# translator: Count.\n\"files.count.one\" = \"{count} file\"\n\n# translator: Count.\n\"files.count.other\" = \"{count} files\"\n";
	const USES: &str = "fn f() { let _ = (msg::COMMON_OK, msg::GREETING, msg::FILES_COUNT); }\n";

	fn problems(fixture: &Fixture) -> Vec<String> {
		check(&fixture.0).problems
	}

	#[test]
	fn a_clean_tree_passes() {
		let fixture = Fixture::new(
			"clean",
			&[
				("messages/en-CA.toml", EN),
				("crates/app/src/lib.rs", USES),
				(
					"crates/app/src/data.rs",
					"fn g(p: &str) { let _ = UiText::data(p); let _ = UiText::data(\"x\"); // check-i18n: allow\n}\n",
				),
			],
		);
		assert_eq!(problems(&fixture), Vec::<String>::new());
	}

	#[test]
	fn a_literal_passed_to_ui_text_data_fails() {
		let fixture = Fixture::new(
			"literal",
			&[
				("messages/en-CA.toml", EN),
				("crates/app/src/lib.rs", USES),
				(
					"crates/app/src/bad.rs",
					"fn g() {\n\tlet _ = UiText::data(\"Save changes\");\n}\n",
				),
			],
		);
		let found = problems(&fixture);
		assert_eq!(found.len(), 1, "{found:?}");
		assert!(found[0].contains("bad.rs:2"), "{found:?}");
	}

	#[test]
	fn a_literal_on_the_next_line_and_a_raw_literal_fail() {
		let fixture = Fixture::new(
			"wrapped",
			&[
				("messages/en-CA.toml", EN),
				("crates/app/src/lib.rs", USES),
				(
					"crates/app/src/bad.rs",
					"fn g() {\n\tlet _ = UiText::data(\n\t\t\"Save\",\n\t);\n\tlet _ = UiText::data(r#\"Raw\"#);\n\tlet _ = UiText::data(String::from(\"S\"));\n}\n",
				),
			],
		);
		assert_eq!(problems(&fixture).len(), 3);
	}

	#[test]
	fn an_unused_message_fails() {
		let fixture = Fixture::new(
			"unused",
			&[
				("messages/en-CA.toml", EN),
				(
					"crates/app/src/lib.rs",
					"fn f() { let _ = msg::COMMON_OK; }\n",
				),
			],
		);
		let found = problems(&fixture);
		assert_eq!(found.len(), 2, "{found:?}");
		assert!(
			found
				.iter()
				.any(|p| p.starts_with("files.count is never used"))
		);
	}

	#[test]
	fn a_missing_translator_comment_fails() {
		let fixture = Fixture::new(
			"comment",
			&[
				("messages/en-CA.toml", "\"common.ok\" = \"OK\"\n"),
				(
					"crates/app/src/lib.rs",
					"fn f() { let _ = msg::COMMON_OK; }\n",
				),
			],
		);
		assert!(problems(&fixture)[0].contains("no `# translator:` comment"));
	}

	#[test]
	fn another_locale_may_not_add_keys_or_tokens() {
		let fixture = Fixture::new(
			"drift",
			&[
				("messages/en-CA.toml", EN),
				(
					"messages/fr.toml",
					"\"common.ok\" = \"D'accord {extra}\"\n\"stray.key\" = \"x\"\n",
				),
				("crates/app/src/lib.rs", USES),
			],
		);
		let found = problems(&fixture);
		assert_eq!(found.len(), 2, "{found:?}");
		assert!(found.iter().any(|p| p.contains("{extra}")));
		assert!(found.iter().any(|p| p.contains("stray.key is not in")));
	}

	#[test]
	fn a_catalogue_that_does_not_parse_fails() {
		let fixture = Fixture::new(
			"parse",
			&[("messages/en-CA.toml", "common.ok = \"OK\"\n[table]\n")],
		);
		assert!(
			problems(&fixture)
				.iter()
				.any(|p| p.contains("en-CA.toml: line 1"))
		);
	}

	#[test]
	fn the_real_repository_passes() {
		let report = check(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."));
		assert_eq!(report.problems, Vec::<String>::new());
	}
}
