// The actions the gallery registers for the drive interface.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The gallery's drive actions (feature `drive`): `gallery.page` reads the current page and
//! `gallery.show` shows another, as a click on the page list would. They exist so the drive
//! interface's actions are exercised end to end by an app in this repository.

use lintel_drive::{DriveActions, schema::Schema};
use serde_json::{Value, json};

use crate::app::{Gallery, Msg};
use crate::pages::Page;

/// The gallery's registry.
pub fn actions() -> DriveActions<Gallery> {
	let names: Vec<&str> = Page::EVERY.iter().map(|page| page.name()).collect();
	let show = json!({
		"type": "object",
		"required": ["page"],
		"properties": {"page": {"type": "string", "enum": names, "description": "The page's name."}},
	});
	let mut actions = DriveActions::new();
	actions
		.query(
			"gallery.page",
			"The page the gallery shows, and every page's name.",
			Schema::empty_object(),
			|gallery: &Gallery, _: Value| {
				Ok(json!({
					"page": gallery.page.name(),
					"pages": Page::EVERY.iter().map(|page| page.name()).collect::<Vec<_>>(),
				}))
			},
		)
		.command(
			"gallery.show",
			"Show a page, as choosing it in the page list does.",
			Schema::parse(&show.to_string()).expect("a valid schema"),
			|params: Value| {
				let name = params["page"].as_str().unwrap_or_default();
				Page::from_name(name)
					.map(Msg::Show)
					.ok_or_else(|| format!("no page called {name:?}"))
			},
		);
	actions
}
