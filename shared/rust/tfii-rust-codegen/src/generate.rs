//! Turns a checked schema into Rust source, unformatted.

use std::fmt::Write as _;

use serde_json::Value;

use crate::schema_rules::{MAX_MESSAGE_BYTES_KEY, PROTOCOL_VERSION_KEY};

/// The generated Rust for `schema`, which must already pass
/// `schema_rules::check`.
///
/// # Errors
///
/// When `typify` cannot read the schema or generate from it.
pub fn generate_rust(schema: &Value) -> Result<String, String> {
    let definitions = schema
        .get("$defs")
        .and_then(Value::as_object)
        .ok_or("the schema has no $defs")?;
    let mut settings = typify::TypeSpaceSettings::default();
    let mut bounded_aliases = String::new();
    for (name, definition) in definitions {
        if let Some(bounded_type) = bounded_type_for(definition) {
            let description = definition
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("A bounded value from the schema.");
            let _ = writeln!(
                bounded_aliases,
                "/// {description}\npub type {name} = {bounded_type};"
            );
            settings.with_replacement(name, bounded_type, std::iter::empty());
        }
    }
    let root: schemars::schema::RootSchema = serde_json::from_value(schema.clone())
        .map_err(|read_error| format!("typify cannot read the schema: {read_error}"))?;
    let mut type_space = typify::TypeSpace::new(&settings);
    type_space.add_root_schema(root).map_err(|typify_error| {
        format!("typify cannot generate from the schema: {typify_error}")
    })?;
    let types = type_space
        .to_stream()
        .map_err(|typify_error| format!("typify cannot write the types: {typify_error}"))?;
    let mut generated = types.to_string();
    generated.push_str(&bounded_aliases);
    generated.push_str(&constants(schema, definitions)?);
    Ok(generated)
}

/// The bounded type standing in for an integer or array definition.
fn bounded_type_for(definition: &Value) -> Option<String> {
    match definition.get("type").and_then(Value::as_str)? {
        "integer" => {
            let minimum = definition.get("minimum")?.as_i64()?;
            let maximum = definition.get("maximum")?.as_i64()?;
            Some(format!(
                "crate::bounded::BoundedInteger<{}, {}>",
                const_argument(minimum),
                const_argument(maximum)
            ))
        }
        "array" => {
            let item_reference = definition.get("items")?.get("$ref")?.as_str()?;
            let item_type = item_reference.rsplit('/').next()?;
            let max_items = definition.get("maxItems")?.as_u64()?;
            Some(format!(
                "crate::bounded::BoundedVec<{item_type}, {max_items}>"
            ))
        }
        _ => None,
    }
}

/// An integer as Rust source: digits grouped in threes, and a negative value
/// in braces, which Rust requires for a const generic argument.
fn const_argument(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('_');
        }
        grouped.push(digit);
    }
    if value < 0 {
        format!("{{ -{grouped} }}")
    } else {
        grouped
    }
}

/// The protocol version, the message limit and the method names, as Rust
/// constants, so the codec reads them from the schema.
fn constants(
    schema: &Value,
    definitions: &serde_json::Map<String, Value>,
) -> Result<String, String> {
    let version = schema
        .get(PROTOCOL_VERSION_KEY)
        .ok_or("no protocol version")?;
    let version_part = |part: &str| {
        version
            .get(part)
            .and_then(Value::as_i64)
            .ok_or(format!("no {part} version"))
    };
    let max_message_bytes = schema
        .get(MAX_MESSAGE_BYTES_KEY)
        .and_then(Value::as_i64)
        .ok_or("no message limit")?;
    let mut written = String::new();
    let _ = write!(
        written,
        "/// The protocol version this build speaks.\n\
         pub const PROTOCOL_VERSION: ProtocolVersion = ProtocolVersion {{ \
         major: crate::bounded::BoundedInteger::new_const({major}), \
         minor: crate::bounded::BoundedInteger::new_const({minor}) }};\n\
         /// The largest message in bytes, checked before parsing.\n\
         pub const MAX_MESSAGE_BYTES: usize = {max_message_bytes};\n",
        major = version_part("major")?,
        minor = version_part("minor")?,
        max_message_bytes = const_argument(max_message_bytes),
    );
    for (definition_name, constant_name, description) in [
        ("Request", "REQUEST_METHODS", "Every request method."),
        (
            "Notification",
            "NOTIFICATION_METHODS",
            "Every notification method.",
        ),
    ] {
        let alternatives = definitions
            .get(definition_name)
            .and_then(|definition| definition.get("oneOf"))
            .and_then(Value::as_array)
            .ok_or(format!("{definition_name} is not a oneOf"))?;
        let method_names = alternatives
            .iter()
            .map(|alternative| {
                alternative
                    .pointer("/properties/method/const")
                    .and_then(Value::as_str)
                    .map(|method| format!("{method:?}"))
                    .ok_or(format!(
                        "a {definition_name} alternative has no constant method"
                    ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let _ = writeln!(
            written,
            "/// {description}\npub const {constant_name}: &[&str] = &[{}];",
            method_names.join(", ")
        );
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::generate_rust;

    fn small_schema() -> serde_json::Value {
        json!({
            "x-tfii-protocol-version": {"major": 2, "minor": 7},
            "x-tfii-max-message-bytes": 1024,
            "$defs": {
                "VersionNumber": {"type": "integer", "minimum": 0, "maximum": 65535},
                "Offset": {"type": "integer", "minimum": -5, "maximum": 5},
                "Flag": {"type": "boolean"},
                "Flags": {"type": "array", "maxItems": 2, "items": {"$ref": "#/$defs/Flag"}},
                "ProtocolVersion": {
                    "type": "object", "additionalProperties": false, "required": ["major", "minor"],
                    "properties": {"major": {"$ref": "#/$defs/VersionNumber"}, "minor": {"$ref": "#/$defs/VersionNumber"}},
                },
                "Request": {"oneOf": [{
                    "type": "object", "additionalProperties": false, "required": ["method", "params"],
                    "properties": {"method": {"const": "first"}, "params": {"$ref": "#/$defs/Flags"}},
                }]},
                "Notification": {"oneOf": [{
                    "type": "object", "additionalProperties": false, "required": ["method", "params"],
                    "properties": {"method": {"const": "second"}, "params": {"$ref": "#/$defs/Offset"}},
                }]},
            },
        })
    }

    fn generated_without_spaces() -> String {
        let generated = generate_rust(&small_schema()).expect("the small schema generates");
        generated
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect()
    }

    #[test]
    fn integer_and_array_definitions_become_bounded_types_with_the_schema_limits() {
        let generated = generated_without_spaces();
        assert!(
            generated.contains("crate::bounded::BoundedInteger<{-5},5>"),
            "{generated}"
        );
        assert!(
            generated.contains("crate::bounded::BoundedInteger<0,65_535>"),
            "{generated}"
        );
        assert!(
            generated.contains("crate::bounded::BoundedVec<Flag,2>"),
            "{generated}"
        );
    }

    #[test]
    fn every_bounded_definition_is_named_by_a_type_alias() {
        let generated = generated_without_spaces();
        assert!(
            generated.contains("pubtypeFlags=crate::bounded::BoundedVec<Flag,2>;"),
            "{generated}"
        );
        assert!(
            generated.contains("pubtypeOffset=crate::bounded::BoundedInteger<{-5},5>;"),
            "{generated}"
        );
    }

    #[test]
    fn the_version_limit_and_method_names_become_constants() {
        let generated = generated_without_spaces();
        assert!(
            generated.contains("pubconstMAX_MESSAGE_BYTES:usize=1_024;"),
            "{generated}"
        );
        assert!(
            generated.contains("crate::bounded::BoundedInteger::new_const(2)"),
            "{generated}"
        );
        assert!(
            generated.contains("crate::bounded::BoundedInteger::new_const(7)"),
            "{generated}"
        );
        assert!(
            generated.contains(r#"pubconstREQUEST_METHODS:&[&str]=&["first"];"#),
            "{generated}"
        );
        assert!(
            generated.contains(r#"pubconstNOTIFICATION_METHODS:&[&str]=&["second"];"#),
            "{generated}"
        );
    }
}
