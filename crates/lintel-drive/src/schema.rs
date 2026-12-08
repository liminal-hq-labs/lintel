// The small JSON Schema subset that describes an action's parameters.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The JSON Schema subset an app-registered action describes its parameters with.
//!
//! Schemas are hand-written strings, checked when the action is registered ([`Schema::parse`]),
//! and arguments are checked against them ([`Schema::validate`]) before the action's function
//! runs. The subset is `type` (`object`, `string`, `integer`, `number`, `boolean`, `array`),
//! `enum`, `required`, `properties`, `items`, `minimum`, `maximum`, `maxLength` and the notes
//! `description`, `title` and `default`. An unknown keyword is a registration error, so a typo
//! never turns into a check that silently does nothing. An object that lists `properties` accepts
//! no others.

use serde_json::{Map, Value};

/// The keywords the subset accepts.
const KEYWORDS: &[&str] = &[
	"type",
	"enum",
	"required",
	"properties",
	"items",
	"minimum",
	"maximum",
	"maxLength",
	"description",
	"title",
	"default",
];

/// A parsed schema.
#[derive(Clone, Debug, PartialEq)]
pub struct Schema(Value);

impl Schema {
	/// Parses and checks a schema written as JSON text.
	///
	/// # Errors
	///
	/// A sentence naming the path of the first thing outside the subset.
	pub fn parse(text: &str) -> Result<Schema, String> {
		let value: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
		check_schema(&value, "$")?;
		Ok(Schema(value))
	}

	/// A schema that accepts an object with no properties.
	pub fn empty_object() -> Schema {
		Schema(serde_json::json!({"type": "object", "properties": {}}))
	}

	/// The schema as JSON, for `actions`.
	pub fn as_value(&self) -> &Value {
		&self.0
	}

	/// Checks `value` against the schema.
	///
	/// # Errors
	///
	/// A sentence that starts with the path of the first mismatch, such as
	/// `$.screen: "x" is not one of "start", "appearance"`.
	pub fn validate(&self, value: &Value) -> Result<(), String> {
		validate(&self.0, value, "$")
	}
}

fn check_schema(schema: &Value, path: &str) -> Result<(), String> {
	let object = schema
		.as_object()
		.ok_or_else(|| format!("{path}: a schema is an object"))?;
	for key in object.keys() {
		if !KEYWORDS.contains(&key.as_str()) {
			return Err(format!("{path}: {key:?} is not in the supported subset"));
		}
	}
	match object.get("type").and_then(Value::as_str) {
		Some("object" | "string" | "integer" | "number" | "boolean" | "array") => {}
		Some(other) => return Err(format!("{path}: type {other:?} is not supported")),
		None => return Err(format!("{path}: a schema needs a string \"type\"")),
	}
	if let Some(properties) = object.get("properties") {
		let properties = properties
			.as_object()
			.ok_or_else(|| format!("{path}.properties: an object"))?;
		for (name, schema) in properties {
			check_schema(schema, &format!("{path}.{name}"))?;
		}
	}
	if let Some(required) = object.get("required") {
		let names = required
			.as_array()
			.ok_or_else(|| format!("{path}.required: an array of names"))?;
		let properties = object.get("properties").and_then(Value::as_object);
		for name in names {
			let name = name
				.as_str()
				.ok_or_else(|| format!("{path}.required: names are strings"))?;
			if !properties.is_some_and(|properties| properties.contains_key(name)) {
				return Err(format!("{path}.required: {name:?} is not a property"));
			}
		}
	}
	if let Some(items) = object.get("items") {
		check_schema(items, &format!("{path}[]"))?;
	}
	if let Some(values) = object.get("enum")
		&& values.as_array().is_none_or(Vec::is_empty)
	{
		return Err(format!("{path}.enum: a non-empty array"));
	}
	for key in ["minimum", "maximum", "maxLength"] {
		if let Some(value) = object.get(key)
			&& !value.is_number()
		{
			return Err(format!("{path}.{key}: a number"));
		}
	}
	Ok(())
}

fn validate(schema: &Value, value: &Value, path: &str) -> Result<(), String> {
	let object: &Map<String, Value> = schema.as_object().ok_or("the schema is not an object")?;
	let kind = object.get("type").and_then(Value::as_str).unwrap_or("");
	let fits = match kind {
		"object" => value.is_object(),
		"string" => value.is_string(),
		"integer" => value.is_i64() || value.is_u64(),
		"number" => value.is_number(),
		"boolean" => value.is_boolean(),
		"array" => value.is_array(),
		_ => false,
	};
	if !fits {
		return Err(format!("{path}: expected {kind}, got {}", describe(value)));
	}
	if let Some(allowed) = object.get("enum").and_then(Value::as_array)
		&& !allowed.contains(value)
	{
		let list: Vec<String> = allowed.iter().map(Value::to_string).collect();
		return Err(format!("{path}: {value} is not one of {}", list.join(", ")));
	}
	if let Some(number) = value.as_f64() {
		if let Some(minimum) = object.get("minimum").and_then(Value::as_f64)
			&& number < minimum
		{
			return Err(format!("{path}: {number} is below the minimum {minimum}"));
		}
		if let Some(maximum) = object.get("maximum").and_then(Value::as_f64)
			&& number > maximum
		{
			return Err(format!("{path}: {number} is above the maximum {maximum}"));
		}
	}
	if let (Some(text), Some(most)) = (
		value.as_str(),
		object.get("maxLength").and_then(Value::as_u64),
	) && text.chars().count() as u64 > most
	{
		return Err(format!("{path}: longer than {most} characters"));
	}
	if let (Some(map), Some(properties)) = (
		value.as_object(),
		object.get("properties").and_then(Value::as_object),
	) {
		if let Some(required) = object.get("required").and_then(Value::as_array) {
			for name in required.iter().filter_map(Value::as_str) {
				if !map.contains_key(name) {
					return Err(format!("{path}: {name:?} is required"));
				}
			}
		}
		for (name, inner) in map {
			let Some(schema) = properties.get(name) else {
				let known: Vec<&str> = properties.keys().map(String::as_str).collect();
				return Err(format!(
					"{path}.{name}: unknown property (known: {})",
					known.join(", ")
				));
			};
			validate(schema, inner, &format!("{path}.{name}"))?;
		}
	}
	if let (Some(list), Some(items)) = (value.as_array(), object.get("items")) {
		for (index, inner) in list.iter().enumerate() {
			validate(items, inner, &format!("{path}[{index}]"))?;
		}
	}
	Ok(())
}

fn describe(value: &Value) -> &'static str {
	match value {
		Value::Null => "null",
		Value::Bool(_) => "a boolean",
		Value::Number(_) => "a number",
		Value::String(_) => "a string",
		Value::Array(_) => "an array",
		Value::Object(_) => "an object",
	}
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	fn go() -> Schema {
		Schema::parse(
			r#"{"type":"object","required":["screen"],"properties":{
				"screen":{"type":"string","enum":["start","build"]},
				"n":{"type":"integer","minimum":1,"maximum":9},
				"note":{"type":"string","maxLength":4}}}"#,
		)
		.expect("a schema")
	}

	#[test]
	fn a_matching_value_passes() {
		assert!(go().validate(&json!({"screen": "start", "n": 3})).is_ok());
	}

	#[test]
	fn each_mismatch_names_its_path() {
		let schema = go();
		for (value, part) in [
			(json!({}), "\"screen\" is required"),
			(json!({"screen": "x"}), "$.screen: \"x\" is not one of"),
			(json!({"screen": 1}), "$.screen: expected string"),
			(json!({"screen": "start", "n": 0}), "below the minimum"),
			(json!({"screen": "start", "n": 10}), "above the maximum"),
			(json!({"screen": "start", "n": 1.5}), "expected integer"),
			(
				json!({"screen": "start", "note": "toolong"}),
				"longer than 4",
			),
			(json!({"screen": "start", "x": 1}), "$.x: unknown property"),
			(json!([]), "expected object"),
		] {
			let error = schema.validate(&value).expect_err("rejected");
			assert!(error.contains(part), "{error} should contain {part}");
		}
	}

	#[test]
	fn a_keyword_outside_the_subset_is_refused_at_registration() {
		for text in [
			r#"{"type":"object","oneOf":[]}"#,
			r#"{"type":"object","properties":{"a":{"type":"date"}}}"#,
			r#"{"properties":{}}"#,
			r#"{"type":"object","required":["a"],"properties":{}}"#,
			"not json",
		] {
			assert!(Schema::parse(text).is_err(), "{text}");
		}
	}
}
