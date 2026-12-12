//! Turns a checked schema into Swift source, unformatted.

use std::fmt::Write as _;

use serde_json::{Map, Value};
use tfii_rust_codegen::schema_rules::{MAX_MESSAGE_BYTES_KEY, PROTOCOL_VERSION_KEY};

use crate::objects::{choice, object};
use crate::prelude::SWIFT_PRELUDE;
use crate::scalars::{bounded_integer, bounded_list, bounded_string, enumeration, nullable};
use crate::swift_names::{documentation, integer_literal, string_literal};

/// The generated Swift for `schema`, which must already pass
/// `tfii_rust_codegen::schema_rules::check`. Definitions are written in name
/// order, so the output never depends on how the JSON map iterates.
///
/// # Errors
///
/// When the schema holds a shape this generator does not support.
pub fn generate_swift(schema: &Value) -> Result<String, String> {
    let definitions = schema
        .get("$defs")
        .and_then(Value::as_object)
        .ok_or("the schema has no $defs")?;
    let mut generated = SWIFT_PRELUDE.to_owned();
    let mut names: Vec<&String> = definitions.keys().collect();
    names.sort_unstable();
    for name in names {
        let definition = &definitions[name];
        generated.push('\n');
        generated.push_str(&documentation(
            definition.get("description").and_then(Value::as_str),
            "",
        ));
        generated.push_str(&definition_source(name, definition)?);
    }
    generated.push('\n');
    generated.push_str(&constants(schema, definitions)?);
    Ok(generated)
}

/// One definition's Swift, chosen by its shape.
fn definition_source(name: &str, definition: &Value) -> Result<String, String> {
    let path = format!("$defs/{name}");
    if let Some(constant) = definition.get("const") {
        let constant = constant
            .as_str()
            .ok_or(format!("{path}: only string constants are supported"))?;
        return Ok(enumeration(name, &[constant]));
    }
    if let Some(values) = definition.get("enum").and_then(Value::as_array) {
        let raw_values = values
            .iter()
            .map(Value::as_str)
            .collect::<Option<Vec<_>>>()
            .ok_or(format!(
                "{path}: only enumerations of strings are supported"
            ))?;
        return Ok(enumeration(name, &raw_values));
    }
    if let Some(alternatives) = definition.get("oneOf").and_then(Value::as_array) {
        if let Some(wrapped_type) = nullable_reference(alternatives) {
            return Ok(nullable(name, wrapped_type));
        }
        return choice(name, alternatives, &path);
    }
    let limit = |key: &str| {
        definition
            .get(key)
            .and_then(Value::as_i64)
            .ok_or(format!("{path}: no {key}"))
    };
    match definition.get("type").and_then(Value::as_str) {
        Some("object") => object(name, definition, &path),
        Some("string") => Ok(bounded_string(name, definition)),
        Some("integer") => Ok(bounded_integer(name, limit("minimum")?, limit("maximum")?)),
        Some("array") => {
            let element_type = definition
                .pointer("/items/$ref")
                .and_then(Value::as_str)
                .and_then(|reference| reference.strip_prefix("#/$defs/"))
                .ok_or(format!("{path}: items must be a reference into $defs"))?;
            Ok(bounded_list(name, element_type, limit("maxItems")?))
        }
        Some("boolean") => Ok(format!("public typealias {name} = Bool\n")),
        _ => Err(format!("{path}: this shape is not supported")),
    }
}

/// The referenced type, when a choice is between one reference and null.
fn nullable_reference(alternatives: &[Value]) -> Option<&str> {
    let is_null =
        |alternative: &Value| alternative.get("type").and_then(Value::as_str) == Some("null");
    match alternatives {
        [first, second] if is_null(second) => first.get("$ref")?.as_str()?.strip_prefix("#/$defs/"),
        [first, second] if is_null(first) => second.get("$ref")?.as_str()?.strip_prefix("#/$defs/"),
        _ => None,
    }
}

/// The protocol version, the message limit and the method names, as Swift
/// constants, as `tfii-rust-codegen` writes them for Rust.
fn constants(schema: &Value, definitions: &Map<String, Value>) -> Result<String, String> {
    let mut version_arguments = Vec::new();
    for part in ["major", "minor"] {
        let value = schema
            .pointer(&format!("/{PROTOCOL_VERSION_KEY}/{part}"))
            .and_then(Value::as_i64)
            .ok_or(format!("no {part} version"))?;
        let part_type = definitions
            .get("ProtocolVersion")
            .and_then(|definition| definition.pointer(&format!("/properties/{part}/$ref")))
            .and_then(Value::as_str)
            .and_then(|reference| reference.strip_prefix("#/$defs/"))
            .ok_or(format!(
                "ProtocolVersion needs a {part} that refers to a definition"
            ))?;
        let part_definition = &definitions[part_type];
        let within = |key: &str, accepts: fn(i64, i64) -> bool| {
            part_definition
                .get(key)
                .and_then(Value::as_i64)
                .is_some_and(|limit| accepts(value, limit))
        };
        if !(within("minimum", |found, limit| found >= limit)
            && within("maximum", |found, limit| found <= limit))
        {
            return Err(format!(
                "the {part} protocol version {value} is outside the bounds of {part_type}"
            ));
        }
        version_arguments.push(format!("{part}: {part_type}(uncheckedValue: {value})"));
    }
    let max_message_bytes = schema
        .get(MAX_MESSAGE_BYTES_KEY)
        .and_then(Value::as_i64)
        .ok_or("no message limit")?;
    let mut written = format!(
        "/// The protocol version this build speaks.\n\
         public let protocolVersion = ProtocolVersion({})\n\n\
         /// The largest message in bytes, checked before parsing.\n\
         public let maximumMessageBytes = {}\n",
        version_arguments.join(", "),
        integer_literal(max_message_bytes),
    );
    for (definition_name, constant_name, description) in [
        ("Request", "requestMethods", "Every request method."),
        (
            "Notification",
            "notificationMethods",
            "Every notification method.",
        ),
    ] {
        let method_names = definitions
            .get(definition_name)
            .and_then(|definition| definition.get("oneOf"))
            .and_then(Value::as_array)
            .ok_or(format!("{definition_name} is not a oneOf"))?
            .iter()
            .map(|alternative| {
                alternative
                    .pointer("/properties/method/const")
                    .and_then(Value::as_str)
                    .map(string_literal)
                    .ok_or(format!(
                        "a {definition_name} alternative has no constant method"
                    ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let _ = write!(
            written,
            "\n/// {description}\npublic let {constant_name}: [String] = [{}]\n",
            method_names.join(", ")
        );
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::generate_swift;

    fn small_schema() -> Value {
        json!({
            "x-tfii-protocol-version": {"major": 2, "minor": 7},
            "x-tfii-max-message-bytes": 1024,
            "$defs": {
                "VersionNumber": {"type": "integer", "minimum": 0, "maximum": 65535},
                "RequestId": {"type": "integer", "minimum": 0, "maximum": 9_007_199_254_740_991_i64},
                "Offset": {"type": "integer", "minimum": -5, "maximum": 5},
                "Name": {"type": "string", "minLength": 1, "maxLength": 64, "description": "A name."},
                "Note": {"type": "string", "maxLength": 16},
                "Flag": {"type": "boolean"},
                "Flags": {"type": "array", "maxItems": 2, "items": {"$ref": "#/$defs/Flag"}},
                "Reason": {"enum": ["permission_missing", "other"]},
                "ProtocolVersion": {
                    "type": "object", "additionalProperties": false, "required": ["major", "minor"],
                    "properties": {"major": {"$ref": "#/$defs/VersionNumber"}, "minor": {"$ref": "#/$defs/VersionNumber"}},
                },
                "Holder": {
                    "type": "object", "additionalProperties": false, "required": ["display_name", "protocol"],
                    "properties": {
                        "display_name": {"$ref": "#/$defs/Name"},
                        "protocol": {"$ref": "#/$defs/ProtocolVersion"},
                        "note": {"$ref": "#/$defs/Note"},
                        "enabled": {"type": "boolean"},
                    },
                },
                "Empty": {"type": "object", "additionalProperties": false, "required": [], "properties": {}},
                "Status": {"oneOf": [
                    {"type": "object", "additionalProperties": false, "required": ["state"],
                     "properties": {"state": {"const": "healthy"}}},
                    {"type": "object", "additionalProperties": false, "required": ["state", "reason"],
                     "properties": {"state": {"const": "not_healthy"}, "reason": {"$ref": "#/$defs/Reason"}, "detail": {"$ref": "#/$defs/Note"}}},
                ]},
                "Request": {"oneOf": [
                    {"type": "object", "additionalProperties": false, "required": ["jsonrpc", "id", "method", "params"],
                     "properties": {"jsonrpc": {"const": "2.0"}, "id": {"$ref": "#/$defs/RequestId"}, "method": {"const": "things.list"}, "params": {"$ref": "#/$defs/Flags"}}},
                    {"type": "object", "additionalProperties": false, "required": ["jsonrpc", "id", "method", "params"],
                     "properties": {"jsonrpc": {"const": "2.0"}, "id": {"$ref": "#/$defs/RequestId"}, "method": {"const": "things.get"}, "params": {"$ref": "#/$defs/Empty"}}},
                ]},
                "Notification": {"oneOf": [
                    {"type": "object", "additionalProperties": false, "required": ["jsonrpc", "method", "params"],
                     "properties": {"jsonrpc": {"const": "2.0"}, "method": {"const": "second"}, "params": {"$ref": "#/$defs/Empty"}}},
                    {"type": "object", "additionalProperties": false, "required": ["jsonrpc", "method", "params"],
                     "properties": {"jsonrpc": {"const": "2.0"}, "method": {"const": "third"}, "params": {"$ref": "#/$defs/Empty"}}},
                ]},
                "NullableRequestId": {"oneOf": [{"$ref": "#/$defs/RequestId"}, {"type": "null"}]},
                "Response": {"oneOf": [
                    {"title": "Success", "type": "object", "additionalProperties": false, "required": ["jsonrpc", "id", "result"],
                     "properties": {"jsonrpc": {"const": "2.0"}, "id": {"$ref": "#/$defs/RequestId"}, "result": {"$ref": "#/$defs/Holder"}}},
                    {"title": "Failure", "type": "object", "additionalProperties": false, "required": ["jsonrpc", "id", "error"],
                     "properties": {"jsonrpc": {"const": "2.0"}, "id": {"$ref": "#/$defs/NullableRequestId"}, "error": {"$ref": "#/$defs/Status"}}},
                ]},
            },
        })
    }

    /// The generated source without whitespace, so the assertions do not
    /// depend on layout, which `swift format` decides.
    fn generated_without_spaces(schema: &Value) -> String {
        let generated = generate_swift(schema).expect("the small schema generates");
        generated
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect()
    }

    fn assert_contains_all(expected_fragments: &[&str]) {
        let generated = generated_without_spaces(&small_schema());
        for fragment in expected_fragments {
            let compact: String = fragment
                .chars()
                .filter(|character| !character.is_whitespace())
                .collect();
            assert!(
                generated.contains(&compact),
                "missing {fragment} in {generated}"
            );
        }
    }

    #[test]
    fn an_object_becomes_a_struct_that_refuses_unknown_keys() {
        assert_contains_all(&[
            "public struct Holder: Sendable, Hashable, Codable {",
            "public let displayName: Name",
            "public let `protocol`: ProtocolVersion",
            "public let enabled: Bool?",
            "public let note: Note?",
            "public init(displayName: Name, `protocol`: ProtocolVersion, enabled: Bool? = nil, note: Note? = nil)",
            r#"case displayName = "display_name""#,
            "try refuseUnknownKeys(in: decoder, allowed: CodingKeys.self)",
            "self.displayName = try container.decode(Name.self, forKey: .displayName)",
            "self.note = try container.decodeIfPresent(Note.self, forKey: .note)",
            "try container.encode(displayName, forKey: .displayName)",
            "try container.encodeIfPresent(note, forKey: .note)",
        ]);
    }

    #[test]
    fn an_object_without_properties_still_refuses_every_key() {
        assert_contains_all(&[
            "public struct Empty: Sendable, Hashable, Codable {",
            "try refuseUnknownKeys(in: decoder, allowedNames: [])",
        ]);
    }

    #[test]
    fn a_choice_with_a_constant_discriminator_becomes_an_enum_with_associated_values() {
        assert_contains_all(&[
            "public enum Status: Sendable, Hashable, Codable {",
            "case healthy",
            "case notHealthy(reason: Reason, detail: Note?)",
            r#"switch try decodeDiscriminator(from: decoder, key: "state", in: "Status") {"#,
            r#"case "not_healthy":"#,
            "try refuseUnknownKeys(in: decoder, allowed: NotHealthyKeys.self)",
            "self = .notHealthy(reason: reason, detail: detail)",
            r#"try container.encode("not_healthy", forKey: .state)"#,
        ]);
        let generated = generated_without_spaces(&small_schema());
        assert!(
            !generated.contains("Reason?"),
            "a required field of one alternative must not become optional: {generated}"
        );
    }

    #[test]
    fn a_constant_shared_by_every_alternative_is_checked_and_written_exactly() {
        assert_contains_all(&[
            "case thingsList(id: RequestId, params: Flags)",
            r#"try checkConstant(in: container, key: .jsonrpc, expected: "2.0")"#,
            r#"try container.encode("2.0", forKey: .jsonrpc)"#,
            r#"case "things.list":"#,
        ]);
    }

    #[test]
    fn a_choice_without_a_discriminator_is_decoded_by_the_key_only_one_alternative_has() {
        assert_contains_all(&[
            "public enum Response: Sendable, Hashable, Codable {",
            "case success(id: RequestId, result: Holder)",
            "case failure(id: NullableRequestId, error: Status)",
            "let presentNames = try presentKeyNames(in: decoder)",
            r#"if presentNames.contains("result") {"#,
            r#"} else if presentNames.contains("error") {"#,
        ]);
    }

    #[test]
    fn a_reference_or_null_becomes_a_nullable_wrapper() {
        assert_contains_all(&[
            "public struct NullableRequestId: Sendable, Hashable, Codable {",
            "public let value: RequestId?",
            "try container.encodeNil()",
        ]);
    }

    #[test]
    fn a_bounded_string_counts_unicode_scalars_on_decode_and_on_construction() {
        assert_contains_all(&[
            "/// A name.",
            "public struct Name: Sendable, Hashable, Codable {",
            "public static let minimumLength = 1",
            "public static let maximumLength = 64",
            "public init(_ value: String) throws(ProtocolBoundError) {",
            r#"try checkLength(of: value, minimum: Self.minimumLength, maximum: Self.maximumLength, in: "Name")"#,
            "self = try decodeBounded(from: decoder, as: String.self, validate: Name.init(_:))",
            "value.unicodeScalars.count",
        ]);
    }

    #[test]
    fn a_string_without_a_minimum_length_may_be_empty() {
        assert_contains_all(&["public static let minimumLength = 0"]);
    }

    #[test]
    fn a_bounded_integer_checks_its_range_on_decode_and_on_construction() {
        assert_contains_all(&[
            "public struct Offset: Sendable, Hashable, Codable {",
            "public static let minimum = -5",
            "public static let maximum = 5",
            "public static let maximum = 9_007_199_254_740_991",
            "public init(_ value: Int) throws(ProtocolBoundError) {",
            r#"try checkRange(of: value, minimum: Self.minimum, maximum: Self.maximum, in: "Offset")"#,
            "self = try decodeBounded(from: decoder, as: Int.self, validate: Offset.init(_:))",
        ]);
    }

    #[test]
    fn a_bounded_array_checks_its_count_before_decoding_its_elements() {
        assert_contains_all(&[
            "public typealias Flag = Bool",
            "public struct Flags: Sendable, Hashable, Codable {",
            "public static let maximumCount = 2",
            "public let elements: [Flag]",
            "public init(_ elements: [Flag]) throws(ProtocolBoundError) {",
            r#"try checkCount(of: elements, maximum: Self.maximumCount, in: "Flags")"#,
            r#"self.elements = try decodeBoundedList(from: decoder, maximumCount: Self.maximumCount, in: "Flags")"#,
            "if let elementCount = container.count, elementCount > maximumCount {",
        ]);
    }

    #[test]
    fn an_enumeration_writes_its_exact_raw_values() {
        assert_contains_all(&[
            "public enum Reason: String, Sendable, Hashable, Codable, CaseIterable {",
            r#"case permissionMissing = "permission_missing""#,
            r#"case other = "other""#,
        ]);
    }

    #[test]
    fn the_version_limit_and_method_names_become_constants() {
        assert_contains_all(&[
            "public let protocolVersion = ProtocolVersion(major: VersionNumber(uncheckedValue: 2), minor: VersionNumber(uncheckedValue: 7))",
            "public let maximumMessageBytes = 1_024",
            r#"public let requestMethods: [String] = ["things.list", "things.get"]"#,
            r#"public let notificationMethods: [String] = ["second", "third"]"#,
        ]);
    }

    #[test]
    fn generating_twice_gives_the_same_source() {
        assert_eq!(
            generate_swift(&small_schema()),
            generate_swift(&small_schema())
        );
    }

    #[test]
    fn a_protocol_version_outside_its_bounds_is_refused() {
        let mut schema = small_schema();
        schema["x-tfii-protocol-version"]["major"] = json!(70_000);
        let refusal = generate_swift(&schema).expect_err("70000 is over VersionNumber's maximum");
        assert!(refusal.contains("VersionNumber"), "{refusal}");
    }

    #[test]
    fn an_inline_string_property_is_refused_rather_than_generated_unbounded() {
        let mut schema = small_schema();
        schema["$defs"]["Holder"]["properties"]["inline"] =
            json!({"type": "string", "maxLength": 4});
        let refusal = generate_swift(&schema).expect_err("inline strings are not supported");
        assert!(
            refusal.contains("$defs/Holder/properties/inline"),
            "{refusal}"
        );
    }

    #[test]
    fn a_choice_with_two_possible_discriminators_is_refused() {
        let mut schema = small_schema();
        schema["$defs"]["Notification"]["oneOf"]
            .as_array_mut()
            .expect("an array")
            .truncate(1);
        let refusal = generate_swift(&schema).expect_err("jsonrpc and method both qualify");
        assert!(
            refusal.contains("$defs/Notification: cannot tell"),
            "{refusal}"
        );
    }

    #[test]
    fn the_committed_schema_generates() {
        let committed = include_str!("../../../protocol/tfii-protocol.schema.json");
        let schema: Value = serde_json::from_str(committed).expect("the schema is JSON");
        let generated = generate_swift(&schema).expect("the committed schema generates");
        assert!(generated.contains("public enum Request: Sendable, Hashable, Codable {"));
        assert!(generated.contains("public let maximumMessageBytes = 4_194_304"));
    }
}
