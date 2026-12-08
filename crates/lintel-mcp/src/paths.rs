// Which folders the server may launch from and write into.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The allowed roots. A binary is launched only from under [`launch_roots`]; screenshots, shot
//! folders and recorded scripts are written only under [`write_roots`]. Paths are resolved
//! (symbolic links followed) before the check, so a link cannot lead out.

use std::path::{Component, Path, PathBuf};

fn home() -> Option<PathBuf> {
	std::env::var_os("HOME")
		.filter(|value| !value.is_empty())
		.map(PathBuf::from)
}

fn split(variable: &str) -> Option<Vec<PathBuf>> {
	let value = std::env::var_os(variable).filter(|value| !value.is_empty())?;
	Some(std::env::split_paths(&value).collect())
}

/// Where a launched binary may live: `LINTEL_MCP_ROOTS` (a path list), else `~/source`.
pub fn launch_roots() -> Vec<PathBuf> {
	split("LINTEL_MCP_ROOTS").unwrap_or_else(|| {
		home()
			.map(|home| vec![home.join("source")])
			.unwrap_or_default()
	})
}

/// Where files may be written: the launch roots, the temporary folder and `LINTEL_MCP_OUT`
/// (a path list, default `~/Documents/Liminal HQ`).
pub fn write_roots() -> Vec<PathBuf> {
	let mut roots = launch_roots();
	roots.push(std::env::temp_dir());
	roots.extend(split("LINTEL_MCP_OUT").unwrap_or_else(|| {
		home()
			.map(|home| vec![home.join("Documents").join("Liminal HQ")])
			.unwrap_or_default()
	}));
	roots
}

fn under(path: &Path, roots: &[PathBuf]) -> bool {
	roots
		.iter()
		.filter_map(|root| root.canonicalize().ok())
		.any(|root| path.starts_with(root))
}

/// Resolves an existing file and checks it is under one of `roots`.
///
/// # Errors
///
/// A sentence for the agent: the file is missing or outside the roots.
pub fn resolve_existing(path: &str, roots: &[PathBuf]) -> Result<PathBuf, String> {
	let real = Path::new(path)
		.canonicalize()
		.map_err(|error| format!("{path}: {error}"))?;
	if under(&real, roots) {
		Ok(real)
	} else {
		Err(format!(
			"{} is outside the allowed roots ({}); set LINTEL_MCP_ROOTS to allow it",
			real.display(),
			list(roots)
		))
	}
}

/// Resolves a path that may not exist yet (its nearest existing ancestor is resolved) and checks
/// it is under one of `roots`. `..` is refused in the part that does not exist yet.
///
/// # Errors
///
/// A sentence for the agent.
pub fn resolve_for_write(path: &str, roots: &[PathBuf]) -> Result<PathBuf, String> {
	let path = Path::new(path);
	if !path.is_absolute() {
		return Err(format!("{}: a path to write is absolute", path.display()));
	}
	let mut rest: Vec<&std::ffi::OsStr> = Vec::new();
	let mut here = path;
	let base = loop {
		if let Ok(real) = here.canonicalize() {
			break real;
		}
		let (Some(parent), Some(name)) = (here.parent(), here.file_name()) else {
			return Err(format!("{}: no such folder", path.display()));
		};
		rest.push(name);
		here = parent;
	};
	if path
		.components()
		.any(|part| matches!(part, Component::ParentDir))
	{
		return Err(format!("{}: `..` is not allowed", path.display()));
	}
	let mut real = base;
	for name in rest.into_iter().rev() {
		real.push(name);
	}
	if under(&real, roots) {
		Ok(real)
	} else {
		Err(format!(
			"{} is outside the allowed write roots ({}); set LINTEL_MCP_OUT to allow it",
			real.display(),
			list(roots)
		))
	}
}

fn list(roots: &[PathBuf]) -> String {
	roots
		.iter()
		.map(|root| root.display().to_string())
		.collect::<Vec<_>>()
		.join(", ")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_path_outside_the_roots_is_refused_and_one_inside_is_not() {
		let root = std::env::temp_dir().join(format!("lintel-mcp-paths-{}", std::process::id()));
		std::fs::create_dir_all(root.join("a")).expect("folder");
		std::fs::write(root.join("a").join("tool"), "x").expect("file");
		let roots = vec![root.clone()];
		assert!(
			resolve_existing(&root.join("a").join("tool").display().to_string(), &roots).is_ok()
		);
		assert!(resolve_existing("/bin/sh", &roots).is_err());
		let new = root.join("shots").join("one.png");
		assert!(resolve_for_write(&new.display().to_string(), &roots).is_ok());
		assert!(resolve_for_write("/etc/passwd", &roots).is_err());
		let sneaky = format!("{}/shots/../../x.png", root.display());
		assert!(resolve_for_write(&sneaky, &roots).is_err());
		let _ = std::fs::remove_dir_all(root);
	}
}
