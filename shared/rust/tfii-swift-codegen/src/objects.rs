//! Swift for objects and for choices between objects. Every object refuses
//! keys it does not declare, and a choice decodes into exactly one alternative,
//! never into a struct of optionals (the quicktype failure behind finding WF9).

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::Value;

use crate::scalars::CONFORMANCES;
use crate::swift_names::{argument_label, documentation, member_name, string_literal, type_name};

/// One property of an object that holds a value, as opposed to a constant.
struct Field {
    wire_name: String,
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

/// An object's properties: constants, whose value the schema fixes, and
/// fields. Required fields come first, in the schema's `required` order, then
/// optional ones by name, so the order never depends on how the JSON map
/// iterates.
struct ObjectShape {
    constants: Vec<(String, String)>,
    fields: Vec<Field>,
}

impl ObjectShape {
    fn read(node: &Value, path: &str) -> Result<Self, String> {
        let properties = node
            .get("properties")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let required: Vec<&str> = node
            .get("required")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |names| {
                names.iter().filter_map(Value::as_str).collect()
            });
        let mut ordered_names: Vec<&str> = required.clone();
        let mut optional_names: Vec<&str> = properties
            .keys()
            .map(String::as_str)
            .filter(|name| !required.contains(name))
            .collect();
        optional_names.sort_unstable();
        ordered_names.extend(optional_names);
        let mut shape = Self {
            constants: Vec::new(),
            fields: Vec::new(),
        };
        for wire_name in ordered_names {
            let property_path = format!("{path}/properties/{wire_name}");
            let property = properties
                .get(wire_name)
                .ok_or(format!("{property_path}: required but not declared"))?;
            if let Some(constant) = property.get("const") {
                let constant = constant.as_str().ok_or(format!(
                    "{property_path}: only string constants are supported"
                ))?;
                shape
                    .constants
                    .push((wire_name.to_owned(), constant.to_owned()));
                continue;
            }
            let swift_type = property_type(property, &property_path)?;
            shape.fields.push(Field {
                wire_name: wire_name.to_owned(),
                swift_name: member_name(wire_name),
                label: argument_label(wire_name),
                swift_type,
                required: required.contains(&wire_name),
                description: property
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            });
        }
        Ok(shape)
    }

    fn constant(&self, wire_name: &str) -> Option<&str> {
        self.constants
            .iter()
            .find(|(constant_name, _)| constant_name == wire_name)
            .map(|(_, value)| value.as_str())
    }

    /// The key enum's cases: every constant and field the object may hold.
    fn key_names(&self) -> Vec<&str> {
        self.constants
            .iter()
            .map(|(wire_name, _)| wire_name.as_str())
            .chain(self.fields.iter().map(|field| field.wire_name.as_str()))
            .collect()
    }
}

/// A property's Swift type. Bounded strings, integers and arrays must be
/// named definitions, so their bounds have one generated type to live in.
fn property_type(property: &Value, path: &str) -> Result<String, String> {
    if let Some(reference) = property.get("$ref").and_then(Value::as_str) {
        return reference
            .strip_prefix("#/$defs/")
            .map(str::to_owned)
            .ok_or(format!("{path}: only references into $defs are supported"));
    }
    match property.get("type").and_then(Value::as_str) {
        Some("boolean") => Ok("Bool".to_owned()),
        _ => Err(format!(
            "{path}: a property must be a $ref, a boolean or a constant; make it a definition in $defs"
        )),
    }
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
    if shape.key_names().is_empty() {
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
    if shape.key_names().is_empty() {
        // An empty object is still an object on the wire.
        return format!("{indent}_ = encoder.container(keyedBy: ProtocolCodingKey.self)\n");
    }
    let mut written =
        format!("{indent}var container = encoder.container(keyedBy: {keys_name}.self)\n");
    for (wire_name, value) in &shape.constants {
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
    let shape = ObjectShape::read(definition, path)?;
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
    if !shape.key_names().is_empty() {
        written.push_str(&key_enum("CodingKeys", &shape.key_names()));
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
struct Alternative {
    case_name: String,
    keys_name: String,
    shape: ObjectShape,
    /// The discriminator's value, or for a choice without one, the key only
    /// this alternative has.
    selector: String,
}

impl Alternative {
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

/// How a choice tells its alternatives apart.
enum Selection {
    /// A constant property every alternative has, with a different value in
    /// each, such as `method` or `state`.
    Discriminator(String),
    /// A required key only one alternative has, such as `result` or `error`
    /// in a response.
    PresentKey,
}

/// The constant properties every alternative has with a distinct value in
/// each. Exactly one is the discriminator; a constant with the same value in
/// every alternative, such as `jsonrpc`, is a fixed field instead. With a
/// single alternative every constant qualifies, so the choice is refused
/// rather than guessed.
fn discriminator_of(shapes: &[ObjectShape], path: &str) -> Result<Option<String>, String> {
    let Some(first) = shapes.first() else {
        return Ok(None);
    };
    let candidates: Vec<&str> = first
        .constants
        .iter()
        .map(|(wire_name, _)| wire_name.as_str())
        .filter(|wire_name| {
            let values: Vec<Option<&str>> = shapes
                .iter()
                .map(|shape| shape.constant(wire_name))
                .collect();
            let distinct: BTreeSet<Option<&str>> = values.iter().copied().collect();
            values.iter().all(Option::is_some) && distinct.len() == shapes.len()
        })
        .collect();
    match candidates.as_slice() {
        [] => Ok(None),
        [only] => Ok(Some((*only).to_owned())),
        several => Err(format!(
            "{path}: cannot tell which constant discriminates the alternatives: {}",
            several.join(", ")
        )),
    }
}

/// A `oneOf` of objects as an enum with associated values.
pub fn choice(name: &str, alternatives: &[Value], path: &str) -> Result<String, String> {
    let shapes = alternatives
        .iter()
        .enumerate()
        .map(|(index, alternative)| {
            ObjectShape::read(alternative, &format!("{path}/oneOf/{index}"))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let selection =
        discriminator_of(&shapes, path)?.map_or(Selection::PresentKey, Selection::Discriminator);
    let mut cases = Vec::new();
    for (index, (alternative, shape)) in alternatives.iter().zip(shapes).enumerate() {
        let alternative_path = format!("{path}/oneOf/{index}");
        let (wire_case_name, selector) = match &selection {
            Selection::Discriminator(discriminator) => {
                let value = shape.constant(discriminator).unwrap_or_default().to_owned();
                (value.clone(), value)
            }
            Selection::PresentKey => {
                let title = alternative.get("title").and_then(Value::as_str).ok_or(format!(
                    "{alternative_path}: an alternative of a choice without a discriminator needs a title to name it"
                ))?;
                (title.to_owned(), String::new())
            }
        };
        cases.push(Alternative {
            case_name: member_name(&wire_case_name),
            keys_name: format!("{}Keys", type_name(&wire_case_name)),
            shape,
            selector,
        });
    }
    if matches!(selection, Selection::PresentKey) {
        let shapes: Vec<&ObjectShape> = cases.iter().map(|case| &case.shape).collect();
        let selectors = (0..cases.len())
            .map(|index| unique_required_key_of(&shapes, index))
            .collect::<Option<Vec<_>>>()
            .ok_or(format!(
                "{path}: a choice without a discriminator needs, in each alternative, a required key no other alternative has"
            ))?;
        for (case, selector) in cases.iter_mut().zip(selectors) {
            case.selector = selector;
        }
    }
    let case_names: BTreeSet<&str> = cases.iter().map(|case| case.case_name.as_str()).collect();
    if case_names.len() != cases.len() {
        return Err(format!(
            "{path}: two alternatives would share one case name"
        ));
    }
    Ok(choice_source(name, &cases, &selection))
}

/// A required field that no other alternative declares at all.
fn unique_required_key_of(shapes: &[&ObjectShape], index: usize) -> Option<String> {
    let own = shapes.get(index)?;
    own.fields
        .iter()
        .filter(|field| field.required)
        .map(|field| field.wire_name.as_str())
        .find(|wire_name| {
            shapes.iter().enumerate().all(|(other_index, other)| {
                other_index == index || !other.key_names().contains(wire_name)
            })
        })
        .map(str::to_owned)
}

fn choice_source(name: &str, cases: &[Alternative], selection: &Selection) -> String {
    let mut written = format!("public enum {name}: {CONFORMANCES} {{\n");
    for case in cases {
        written.push_str(&case.declaration());
    }
    written.push('\n');
    for case in cases {
        written.push_str(&key_enum(&case.keys_name, &case.shape.key_names()));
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
