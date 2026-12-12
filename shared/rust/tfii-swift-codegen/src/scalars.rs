//! Swift for definitions that hold a single value: bounded strings, integers
//! and lists, enumerations, booleans and nullable references.

use std::fmt::Write as _;

use serde_json::Value;

use crate::swift_names::{integer_literal, member_name, string_literal};

/// The conformances every generated type declares.
pub const CONFORMANCES: &str = "Sendable, Hashable, Codable";

/// The `init(from:)` and `encode(to:)` of a type wrapping one checked value.
/// It also closes the type.
fn single_value_coding(decode_call: &str, encoded_member: &str) -> String {
    format!(
        "  public init(from decoder: any Decoder) throws {{\n\
         \x20   {decode_call}\n\
         \x20 }}\n\n\
         \x20 public func encode(to encoder: any Encoder) throws {{\n\
         \x20   try encodeSingleValue({encoded_member}, to: encoder)\n\
         \x20 }}\n\
         }}\n"
    )
}

/// A string with `minLength` and `maxLength`, counted in Unicode scalars.
pub fn bounded_string(name: &str, definition: &Value) -> String {
    let minimum = definition
        .get("minLength")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let maximum = definition
        .get("maxLength")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let mut written = format!(
        "public struct {name}: {CONFORMANCES} {{\n\
         \x20 public static let minimumLength = {minimum}\n\
         \x20 public static let maximumLength = {maximum}\n\n\
         \x20 public let value: String\n\n\
         \x20 public init(_ value: String) throws(ProtocolBoundError) {{\n\
         \x20   try checkLength(of: value, minimum: Self.minimumLength, maximum: Self.maximumLength, in: {literal})\n\
         \x20   self.value = value\n\
         \x20 }}\n\n",
        minimum = integer_literal(minimum),
        maximum = integer_literal(maximum),
        literal = string_literal(name),
    );
    written.push_str(&single_value_coding(
        &format!(
            "self = try decodeBounded(from: decoder, as: String.self, validate: {name}.init(_:))"
        ),
        "value",
    ));
    written
}

/// An integer with `minimum` and `maximum`. The unchecked initialiser is
/// internal, for constants the generator has already checked.
pub fn bounded_integer(name: &str, minimum: i64, maximum: i64) -> String {
    let mut written = format!(
        "public struct {name}: {CONFORMANCES} {{\n\
         \x20 public static let minimum = {minimum}\n\
         \x20 public static let maximum = {maximum}\n\n\
         \x20 public let value: Int\n\n\
         \x20 public init(_ value: Int) throws(ProtocolBoundError) {{\n\
         \x20   try checkRange(of: value, minimum: Self.minimum, maximum: Self.maximum, in: {literal})\n\
         \x20   self.value = value\n\
         \x20 }}\n\n\
         \x20 init(uncheckedValue: Int) {{\n\
         \x20   self.value = uncheckedValue\n\
         \x20 }}\n\n",
        minimum = integer_literal(minimum),
        maximum = integer_literal(maximum),
        literal = string_literal(name),
    );
    written.push_str(&single_value_coding(
        &format!(
            "self = try decodeBounded(from: decoder, as: Int.self, validate: {name}.init(_:))"
        ),
        "value",
    ));
    written
}

/// An array with `maxItems`, whose elements are another definition.
pub fn bounded_list(name: &str, element_type: &str, maximum_count: i64) -> String {
    let mut written = format!(
        "public struct {name}: {CONFORMANCES} {{\n\
         \x20 public static let maximumCount = {maximum_count}\n\n\
         \x20 public let elements: [{element_type}]\n\n\
         \x20 public init(_ elements: [{element_type}]) throws(ProtocolBoundError) {{\n\
         \x20   try checkCount(of: elements, maximum: Self.maximumCount, in: {literal})\n\
         \x20   self.elements = elements\n\
         \x20 }}\n\n",
        maximum_count = integer_literal(maximum_count),
        literal = string_literal(name),
    );
    written.push_str(&single_value_coding(
        &format!(
            "self.elements = try decodeBoundedList(from: decoder, maximumCount: Self.maximumCount, in: {})",
            string_literal(name)
        ),
        "elements",
    ));
    written
}

/// An enumeration of strings, or a single constant, with each raw value
/// written out so it is exactly the schema's.
pub fn enumeration(name: &str, raw_values: &[&str]) -> String {
    let mut written = format!("public enum {name}: String, {CONFORMANCES}, CaseIterable {{\n");
    for raw_value in raw_values {
        let _ = writeln!(
            written,
            "  case {} = {}",
            member_name(raw_value),
            string_literal(raw_value)
        );
    }
    written.push_str("}\n");
    written
}

/// A reference that may also be null, such as the id of a failure response
/// to a line whose id could not be read. Null is written, never omitted.
pub fn nullable(name: &str, wrapped_type: &str) -> String {
    format!(
        "public struct {name}: {CONFORMANCES} {{\n\
         \x20 public let value: {wrapped_type}?\n\n\
         \x20 public init(_ value: {wrapped_type}?) {{\n\
         \x20   self.value = value\n\
         \x20 }}\n\n\
         \x20 public init(from decoder: any Decoder) throws {{\n\
         \x20   let container = try decoder.singleValueContainer()\n\
         \x20   self.value = container.decodeNil() ? nil : try container.decode({wrapped_type}.self)\n\
         \x20 }}\n\n\
         \x20 public func encode(to encoder: any Encoder) throws {{\n\
         \x20   var container = encoder.singleValueContainer()\n\
         \x20   if let value {{\n\
         \x20     try container.encode(value)\n\
         \x20   }} else {{\n\
         \x20     try container.encodeNil()\n\
         \x20   }}\n\
         \x20 }}\n\
         }}\n"
    )
}
