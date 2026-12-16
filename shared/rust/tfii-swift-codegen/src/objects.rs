//! Swift for objects and for choices between objects. Every object refuses
//! keys it does not declare, and a choice decodes into exactly one alternative,
//! never into a struct of optionals (the quicktype failure behind finding WF9).

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::Value;
use tfii_rust_codegen::schema_reading::{
    PropertyField, PropertyKind, ReadChoice, Selection, SpelledObject, property_kind, read_choice,
};

use crate::scalars::CONFORMANCES;
use crate::swift_names::{argument_label, documentation, member_name, string_literal, type_name};

/// One property of an object that holds a value, as opposed to a constant.
struct Field {
    swift_name: String,
    label: String,
    swift_type: String,
    required: bool,
    description: Option<String>,
}

impl Field {
    fn declared_type(&self) -> String {
        if self.required {
            self.swift_type.clone()
        } else {
            format!("{}?", self.swift_type)
        }
    }
}

/// An object's properties as `tfii-rust-codegen` reads them, with each
/// field's Swift spelling, in the same order.
type ObjectShape<'schema> = SpelledObject<'schema, Field>;

/// A field's Swift spelling.
fn swift_field(property_field: &PropertyField) -> Result<Field, String> {
    Ok(Field {
        swift_name: member_name(&property_field.wire_name),
        label: argument_label(&property_field.wire_name),
        swift_type: property_type(property_field.property, &property_field.path)?,
        required: property_field.required,
        description: property_field.description.clone(),
    })
}

/// A property's Swift type.
fn property_type(property: &Value, path: &str) -> Result<String, String> {
    Ok(match property_kind(property, path)? {
        PropertyKind::Definition(name) => name.to_owned(),
        PropertyKind::InlineBoolean => "Bool".to_owned(),
    })
}

/// The nested coding key enum for `key_names`.
fn key_enum(enum_name: &str, key_names: &[&str]) -> String {
    let mut written = format!("  private enum {enum_name}: String, CodingKey, CaseIterable {{\n");
    for wire_name in key_names {
        let _ = writeln!(
            written,
            "    case {} = {}",
            member_name(wire_name),
            string_literal(wire_name)
        );
    }
    written.push_str("  }\n");
    written
}

/// Statements that decode one object's keys: refuse unknown keys, check
/// constants, then decode each field with `assignment_prefix` before it
/// (`self.` in a struct, `let ` in an enum case).
fn decode_statements(
    shape: &ObjectShape,
    keys_name: &str,
    skipped_constant: Option<&str>,
    assignment_prefix: &str,
    indent: &str,
) -> String {
    let mut written = String::new();
    if shape.properties.key_names().is_empty() {
        let _ = writeln!(
            written,
            "{indent}try refuseUnknownKeys(in: decoder, allowedNames: [])"
        );
        return written;
    }
    let _ = writeln!(
        written,
        "{indent}try refuseUnknownKeys(in: decoder, allowed: {keys_name}.self)"
    );
    let checked_constants: Vec<&(String, String)> = shape
        .properties
        .constants
        .iter()
        .filter(|(wire_name, _)| Some(wire_name.as_str()) != skipped_constant)
        .collect();
    if checked_constants.is_empty() && shape.fields.is_empty() {
        return written;
    }
    let _ = writeln!(
        written,
        "{indent}let container = try decoder.container(keyedBy: {keys_name}.self)"
    );
    for (wire_name, value) in checked_constants {
        let _ = writeln!(
            written,
            "{indent}try checkConstant(in: container, key: .{}, expected: {})",
            member_name(wire_name),
            string_literal(value)
        );
    }
    for field in &shape.fields {
        let decode_method = if field.required {
            "decode"
        } else {
            "decodeIfPresent"
        };
        let _ = writeln!(
            written,
            "{indent}{assignment_prefix}{name} = try container.{decode_method}({swift_type}.self, forKey: .{name})",
            name = field.swift_name,
            swift_type = field.swift_type,
        );
    }
    written
}

/// Statements that encode one object: every constant, then every field, with
/// optional fields omitted when nil. `value_prefix` reaches a field's value.
fn encode_statements(
    shape: &ObjectShape,
    keys_name: &str,
    value_prefix: &str,
    indent: &str,
) -> String {
    if shape.properties.key_names().is_empty() {
        // An empty object is still an object on the wire.
        return format!("{indent}_ = encoder.container(keyedBy: ProtocolCodingKey.self)\n");
    }
    let mut written =
        format!("{indent}var container = encoder.container(keyedBy: {keys_name}.self)\n");
    for (wire_name, value) in &shape.properties.constants {
        let _ = writeln!(
            written,
            "{indent}try container.encode({}, forKey: .{})",
            string_literal(value),
            member_name(wire_name)
        );
    }
    for field in &shape.fields {
        let encode_method = if field.required {
            "encode"
        } else {
            "encodeIfPresent"
        };
        let _ = writeln!(
            written,
            "{indent}try container.{encode_method}({value_prefix}{name}, forKey: .{name})",
            name = field.swift_name,
        );
    }
    written
}

/// An object definition as a struct with a memberwise initialiser and strict
/// coding.
pub fn object(name: &str, definition: &Value, path: &str) -> Result<String, String> {
    let shape = ObjectShape::read(definition, path, swift_field)?;
    let mut written = format!("public struct {name}: {CONFORMANCES} {{\n");
    for field in &shape.fields {
        written.push_str(&documentation(field.description.as_deref(), "  "));
        let _ = writeln!(
            written,
            "  public let {}: {}",
            field.swift_name,
            field.declared_type()
        );
    }
    let parameters: Vec<String> = shape
        .fields
        .iter()
        .map(|field| {
            let default = if field.required { "" } else { " = nil" };
            format!("{}: {}{default}", field.swift_name, field.declared_type())
        })
        .collect();
    let _ = writeln!(written, "\n  public init({}) {{", parameters.join(", "));
    for field in &shape.fields {
        let _ = writeln!(written, "    self.{0} = {0}", field.swift_name);
    }
    written.push_str("  }\n\n");
    if !shape.properties.key_names().is_empty() {
        written.push_str(&key_enum("CodingKeys", &shape.properties.key_names()));
        written.push('\n');
    }
    written.push_str("  public init(from decoder: any Decoder) throws {\n");
    written.push_str(&decode_statements(
        &shape,
        "CodingKeys",
        None,
        "self.",
        "    ",
    ));
    written.push_str("  }\n\n  public func encode(to encoder: any Encoder) throws {\n");
    written.push_str(&encode_statements(&shape, "CodingKeys", "", "    "));
    written.push_str("  }\n}\n");
    Ok(written)
}

/// One alternative of a choice, as an enum case.
struct Alternative<'schema> {
    case_name: String,
    keys_name: String,
    shape: ObjectShape<'schema>,
    /// The discriminator's value, or for a choice without one, the key only
    /// this alternative has.
    selector: String,
}

impl Alternative<'_> {
    fn declaration(&self) -> String {
        if self.shape.fields.is_empty() {
            return format!("  case {}\n", self.case_name);
        }
        let associated: Vec<String> = self
            .shape
            .fields
            .iter()
            .map(|field| format!("{}: {}", field.label, field.declared_type()))
            .collect();
        format!("  case {}({})\n", self.case_name, associated.join(", "))
    }

    fn construction(&self) -> String {
        if self.shape.fields.is_empty() {
            return format!(".{}", self.case_name);
        }
        let arguments: Vec<String> = self
            .shape
            .fields
            .iter()
            .map(|field| format!("{}: {}", field.label, field.swift_name))
            .collect();
        format!(".{}({})", self.case_name, arguments.join(", "))
    }

    fn pattern(&self) -> String {
        if self.shape.fields.is_empty() {
            return format!(".{}", self.case_name);
        }
        let bindings: Vec<String> = self
            .shape
            .fields
            .iter()
            .map(|field| format!("let {}", field.swift_name))
            .collect();
        format!(".{}({})", self.case_name, bindings.join(", "))
    }

    fn decode_body(&self, discriminator: Option<&str>, indent: &str) -> String {
        let mut written =
            decode_statements(&self.shape, &self.keys_name, discriminator, "let ", indent);
        let _ = writeln!(written, "{indent}self = {}", self.construction());
        written
    }
}

/// A `oneOf` of objects as an enum with associated values.
pub fn choice(name: &str, alternatives: &[Value], path: &str) -> Result<String, String> {
    let ReadChoice {
        selection,
        cases: read_cases,
    } = read_choice(alternatives, path, swift_field)?;
    let cases: Vec<Alternative> = read_cases
        .into_iter()
        .map(|(choice_case, shape)| Alternative {
            case_name: member_name(&choice_case.wire_case_name),
            keys_name: format!("{}Keys", type_name(&choice_case.wire_case_name)),
            shape,
            selector: choice_case.selector,
        })
        .collect();
    let case_names: BTreeSet<&str> = cases.iter().map(|case| case.case_name.as_str()).collect();
    if case_names.len() != cases.len() {
        return Err(format!(
            "{path}: two alternatives would share one case name"
        ));
    }
    Ok(choice_source(name, &cases, &selection))
}

fn choice_source(name: &str, cases: &[Alternative], selection: &Selection) -> String {
    let mut written = format!("public enum {name}: {CONFORMANCES} {{\n");
    for case in cases {
        written.push_str(&case.declaration());
    }
    written.push('\n');
    for case in cases {
        written.push_str(&key_enum(
            &case.keys_name,
            &case.shape.properties.key_names(),
        ));
        written.push('\n');
    }
    written.push_str("  public init(from decoder: any Decoder) throws {\n");
    match selection {
        Selection::Discriminator(discriminator) => {
            let _ = writeln!(
                written,
                "    switch try decodeDiscriminator(from: decoder, key: {}, in: {}) {{",
                string_literal(discriminator),
                string_literal(name)
            );
            for case in cases {
                let _ = writeln!(written, "    case {}:", string_literal(&case.selector));
                written.push_str(&case.decode_body(Some(discriminator), "      "));
            }
            let _ = writeln!(
                written,
                "    default:\n      throw unknownAlternative(in: decoder, typeName: {})\n    }}",
                string_literal(name)
            );
        }
        Selection::PresentKey => {
            written.push_str("    let presentNames = try presentKeyNames(in: decoder)\n    ");
            for case in cases {
                let _ = writeln!(
                    written,
                    "if presentNames.contains({}) {{",
                    string_literal(&case.selector)
                );
                written.push_str(&case.decode_body(None, "      "));
                written.push_str("    } else ");
            }
            let _ = writeln!(
                written,
                "{{\n      throw unknownAlternative(in: decoder, typeName: {})\n    }}",
                string_literal(name)
            );
        }
    }
    written.push_str(
        "  }\n\n  public func encode(to encoder: any Encoder) throws {\n    switch self {\n",
    );
    for case in cases {
        let _ = writeln!(written, "    case {}:", case.pattern());
        written.push_str(&encode_statements(
            &case.shape,
            &case.keys_name,
            "",
            "      ",
        ));
    }
    written.push_str("    }\n  }\n}\n");
    written
}
