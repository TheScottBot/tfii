//! C# for objects and for choices between objects. Every object refuses keys
//! it does not declare and keys written twice, and a choice reads into
//! exactly one alternative, never into a record of optionals (the failure
//! behind finding WF9).

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::Value;
use tfii_rust_codegen::schema_reading::{
    ObjectProperties, PropertyField, PropertyKind, ReadChoice, Selection, SpelledObject,
    property_kind, read_choice,
};

use crate::csharp_names::{documentation, local_name, pascal_name, string_literal};
use crate::shapes::{FieldType, Shapes};

/// Member names a record already has, or the generated code gives it, which
/// a field or an alternative must not take.
const RESERVED_MEMBER_NAMES: &[&str] = &[
    "Clone",
    "Deconstruct",
    "Equals",
    "EqualityContract",
    "FieldNames",
    "Finalize",
    "FromJson",
    "GetHashCode",
    "GetType",
    "MemberwiseClone",
    "PrintMembers",
    "ReadAlternative",
    "ToString",
    "WriteJson",
];

/// One property of an object that holds a value, as opposed to a constant.
struct Field {
    wire_name: String,
    property_name: String,
    local_name: String,
    holds: FieldType,
    required: bool,
    description: Option<String>,
}

/// An object's properties as `tfii-rust-codegen` reads them, with each
/// field's C# spelling, in the same order.
struct ObjectShape<'schema> {
    properties: ObjectProperties<'schema>,
    fields: Vec<Field>,
}

/// A field's C# spelling.
fn csharp_field(property_field: &PropertyField) -> Result<Field, String> {
    Ok(Field {
        wire_name: property_field.wire_name.clone(),
        property_name: pascal_name(&property_field.wire_name),
        local_name: local_name(&property_field.wire_name),
        holds: property_type(property_field.property, &property_field.path)?,
        required: property_field.required,
        description: property_field.description.clone(),
    })
}

impl<'schema> From<SpelledObject<'schema, Field>> for ObjectShape<'schema> {
    fn from(spelled: SpelledObject<'schema, Field>) -> Self {
        Self {
            properties: spelled.properties,
            fields: spelled.fields,
        }
    }
}

impl ObjectShape<'_> {
    /// Refuses names that C# would reject or read as something else: a
    /// property named as its record (CS0542), one a record already has, and
    /// one named as a type another of its fields holds, which would hide
    /// that type from the record's reader.
    fn check_names(&self, record_name: &str, shapes: &Shapes, path: &str) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        // A property hides a type of the same name only inside its record,
        // whose reader names the types of its own fields.
        let used_types: BTreeSet<String> = self
            .fields
            .iter()
            .map(|field| shapes.csharp_type(&field.holds))
            .collect();
        for field in &self.fields {
            let name = field.property_name.as_str();
            let refusal = if name == record_name {
                Some("is named as its record")
            } else if RESERVED_MEMBER_NAMES.contains(&name) {
                Some("takes a name every record already has")
            } else if !is_identifier(name) {
                Some("is not a C# identifier")
            } else if !seen.insert(name) {
                Some("has the C# name of another field")
            } else if used_types.contains(name) && shapes.csharp_type(&field.holds) != name {
                Some("is named as a type its record reads, which it would hide")
            } else {
                None
            };
            if let Some(refusal) = refusal {
                return Err(format!(
                    "{path}/properties/{}: the C# property {name} {refusal}",
                    field.wire_name
                ));
            }
        }
        Ok(())
    }

    /// The declared C# type of a field: nullable when the field is optional.
    fn declared_type(field: &Field, shapes: &Shapes) -> String {
        let csharp_type = shapes.csharp_type(&field.holds);
        if field.required {
            csharp_type
        } else {
            format!("{csharp_type}?")
        }
    }

    /// The positional parameters of the record, optional ones defaulting to
    /// null, each on its own line.
    fn parameters(&self, shapes: &Shapes, indent: &str) -> String {
        let parameters: Vec<String> = self
            .fields
            .iter()
            .map(|field| {
                let default = if field.required { "" } else { " = null" };
                format!(
                    "{indent}    {} {}{default}",
                    Self::declared_type(field, shapes),
                    field.property_name
                )
            })
            .collect();
        format!("(\n{})", parameters.join(",\n"))
    }

    /// Parameter documentation for the fields the schema describes.
    fn parameter_documentation(&self, indent: &str) -> String {
        let mut written = String::new();
        for field in &self.fields {
            if let Some(description) = &field.description {
                let summary = documentation(Some(description), "");
                let text: Vec<&str> = summary
                    .lines()
                    .filter_map(|line| line.strip_prefix("/// "))
                    .filter(|line| {
                        !line.starts_with("<summary>") && !line.starts_with("</summary>")
                    })
                    .collect();
                let _ = writeln!(
                    written,
                    "{indent}/// <param name=\"{}\">{}</param>",
                    field.property_name,
                    text.join(" ")
                );
            }
        }
        written
    }

    /// The field name list every reader passes to `ReadObject`.
    fn field_names_declaration(&self, indent: &str) -> String {
        let names: Vec<String> = self
            .properties
            .key_names()
            .into_iter()
            .map(string_literal)
            .collect();
        format!(
            "{indent}private static readonly string[] FieldNames = [{}];\n",
            names.join(", ")
        )
    }

    /// The statements of a reader: the members read, the constants checked
    /// but `skipped_constant` (a choice's discriminator, already read), each
    /// field read into a local, then the record built from them.
    fn reader_body(
        &self,
        record_name: &str,
        error_type: &str,
        skipped_constant: Option<&str>,
        shapes: &Shapes,
        indent: &str,
    ) -> String {
        let error_literal = string_literal(error_type);
        let checked_constants: Vec<&(String, String)> = self
            .properties
            .constants
            .iter()
            .filter(|(wire_name, _)| Some(wire_name.as_str()) != skipped_constant)
            .collect();
        let mut written = String::new();
        if checked_constants.is_empty() && self.fields.is_empty() {
            let _ = writeln!(
                written,
                "{indent}_ = ProtocolJson.ReadObject(element, {error_literal}, FieldNames);"
            );
            let _ = writeln!(written, "{indent}return new {record_name}();");
            return written;
        }
        let _ = writeln!(
            written,
            "{indent}Dictionary<string, JsonElement> members = ProtocolJson.ReadObject(element, {error_literal}, FieldNames);"
        );
        for (wire_name, value) in checked_constants {
            let _ = writeln!(
                written,
                "{indent}ProtocolJson.CheckConstant(members, {}, {}, {error_literal});",
                string_literal(wire_name),
                string_literal(value)
            );
        }
        for field in &self.fields {
            let declared = Self::declared_type(field, shapes);
            let wire_literal = string_literal(&field.wire_name);
            if field.required {
                let reader = shapes.reader(
                    &field.holds,
                    &format!("ProtocolJson.Required(members, {wire_literal}, {error_literal})"),
                    error_type,
                );
                let _ = writeln!(
                    written,
                    "{indent}{declared} {} = {reader};",
                    field.local_name
                );
            } else {
                let element_name = format!("{}Element", field.local_name);
                let reader = shapes.reader(&field.holds, &element_name, error_type);
                let _ = writeln!(
                    written,
                    "{indent}{declared} {} = ProtocolJson.Optional(members, {wire_literal}) is JsonElement {element_name}\n{indent}    ? {reader}\n{indent}    : null;",
                    field.local_name
                );
            }
        }
        let arguments: Vec<&str> = self
            .fields
            .iter()
            .map(|field| field.local_name.as_str())
            .collect();
        let _ = writeln!(
            written,
            "{indent}return new {record_name}({});",
            arguments.join(", ")
        );
        written
    }

    /// The statements of a writer: every constant, then every field, with an
    /// optional field left out when it is null.
    fn writer_body(&self, shapes: &Shapes, indent: &str) -> String {
        let mut written = format!(
            "{indent}ArgumentNullException.ThrowIfNull(writer);\n{indent}writer.WriteStartObject();\n"
        );
        for (wire_name, value) in &self.properties.constants {
            let _ = writeln!(
                written,
                "{indent}writer.WriteString({}, {});",
                string_literal(wire_name),
                string_literal(value)
            );
        }
        for field in &self.fields {
            let wire_literal = string_literal(&field.wire_name);
            if field.required {
                let _ = writeln!(written, "{indent}writer.WritePropertyName({wire_literal});");
                let _ = writeln!(
                    written,
                    "{indent}{}",
                    shapes.writer(&field.holds, &format!("this.{}", field.property_name))
                );
            } else {
                let present_name = format!("{}Present", field.local_name);
                let _ = write!(
                    written,
                    "{indent}if (this.{} is {{ }} {present_name})\n{indent}{{\n{indent}    writer.WritePropertyName({wire_literal});\n{indent}    {}\n{indent}}}\n\n",
                    field.property_name,
                    shapes.writer(&field.holds, &present_name)
                );
            }
        }
        let _ = writeln!(written, "{indent}writer.WriteEndObject();");
        written
    }
}

/// True for a name C# accepts as an identifier as written here: a letter,
/// then letters and digits.
fn is_identifier(name: &str) -> bool {
    let mut characters = name.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && characters.all(|character| character.is_ascii_alphanumeric())
}

/// A property's type.
fn property_type(property: &Value, path: &str) -> Result<FieldType, String> {
    Ok(match property_kind(property, path)? {
        PropertyKind::Definition(name) => FieldType::Definition(name.to_owned()),
        PropertyKind::InlineBoolean => FieldType::InlineBoolean,
    })
}

/// An object definition as a sealed positional record with a strict reader
/// and a writer.
pub fn object(
    name: &str,
    definition: &Value,
    path: &str,
    shapes: &Shapes,
) -> Result<String, String> {
    let shape = ObjectShape::from(SpelledObject::read(definition, path, csharp_field)?);
    shape.check_names(name, shapes, path)?;
    let mut written = shape.parameter_documentation("");
    if shape.fields.is_empty() {
        let _ = writeln!(written, "public sealed record {name}");
    } else {
        let _ = writeln!(
            written,
            "public sealed record {name}{}",
            shape.parameters(shapes, "")
        );
    }
    written.push_str("{\n");
    written.push_str(&shape.field_names_declaration("    "));
    let _ = write!(
        written,
        "\n    public static {name} FromJson(JsonElement element)\n    {{\n"
    );
    written.push_str(&shape.reader_body(name, name, None, shapes, "        "));
    written.push_str("    }\n\n    public void WriteJson(Utf8JsonWriter writer)\n    {\n");
    written.push_str(&shape.writer_body(shapes, "        "));
    written.push_str("    }\n}\n");
    Ok(written)
}

/// One alternative of a choice, as a nested sealed record.
struct Alternative<'schema> {
    record_name: String,
    shape: ObjectShape<'schema>,
    /// The discriminator's value, or for a choice without one, the key only
    /// this alternative has.
    selector: String,
}

/// A `oneOf` of objects as an abstract record with one nested sealed record
/// per alternative. Only the nested records derive from it: its constructor
/// is private.
pub fn choice(
    name: &str,
    alternatives: &[Value],
    path: &str,
    shapes: &Shapes,
) -> Result<String, String> {
    let ReadChoice {
        selection,
        cases: read_cases,
    } = read_choice(alternatives, path, csharp_field)?;
    // A nested record hides a definition of the same name only inside the
    // choice, so it is refused only when the choice's own fields use one.
    let used_types: BTreeSet<String> = read_cases
        .iter()
        .flat_map(|(_, spelled)| spelled.fields.iter())
        .map(|field| shapes.csharp_type(&field.holds))
        .collect();
    let mut cases = Vec::new();
    for (index, (choice_case, spelled)) in read_cases.into_iter().enumerate() {
        let shape = ObjectShape::from(spelled);
        let alternative_path = format!("{path}/oneOf/{index}");
        let record_name = pascal_name(&choice_case.wire_case_name);
        let refusal = if record_name == name {
            Some("is named as its choice")
        } else if used_types.contains(&record_name) {
            Some("is named as a definition its choice uses, which it would hide")
        } else if RESERVED_MEMBER_NAMES.contains(&record_name.as_str()) {
            Some("takes a name every record already has")
        } else if !is_identifier(&record_name) {
            Some("is not a C# identifier")
        } else {
            None
        };
        if let Some(refusal) = refusal {
            return Err(format!(
                "{alternative_path}: the C# record {record_name} {refusal}"
            ));
        }
        shape.check_names(&record_name, shapes, &alternative_path)?;
        cases.push(Alternative {
            record_name,
            shape,
            selector: choice_case.selector,
        });
    }
    let record_names: BTreeSet<&str> = cases.iter().map(|case| case.record_name.as_str()).collect();
    if record_names.len() != cases.len() {
        return Err(format!(
            "{path}: two alternatives would share one record name"
        ));
    }
    Ok(choice_source(name, &cases, &selection, shapes))
}

fn choice_source(
    name: &str,
    cases: &[Alternative],
    selection: &Selection,
    shapes: &Shapes,
) -> String {
    let name_literal = string_literal(name);
    let mut written = format!(
        "public abstract record {name}\n{{\n    private {name}()\n    {{\n    }}\n\n    public static {name} FromJson(JsonElement element)\n    {{\n"
    );
    match selection {
        Selection::Discriminator(discriminator) => {
            let _ = writeln!(
                written,
                "        return ProtocolJson.ReadDiscriminator(element, {}, {name_literal}) switch\n        {{",
                string_literal(discriminator)
            );
            for case in cases {
                let _ = writeln!(
                    written,
                    "            {} => {}.ReadAlternative(element),",
                    string_literal(&case.selector),
                    case.record_name
                );
            }
            let _ = writeln!(
                written,
                "            _ => throw ProtocolJson.UnknownAlternative({name_literal}),\n        }};"
            );
        }
        Selection::PresentKey => {
            let _ = writeln!(
                written,
                "        HashSet<string> presentNames = ProtocolJson.PresentNames(element, {name_literal});"
            );
            for case in cases {
                let _ = write!(
                    written,
                    "        if (presentNames.Contains({}))\n        {{\n            return {}.ReadAlternative(element);\n        }}\n\n",
                    string_literal(&case.selector),
                    case.record_name
                );
            }
            let _ = writeln!(
                written,
                "        throw ProtocolJson.UnknownAlternative({name_literal});"
            );
        }
    }
    written.push_str("    }\n\n    public abstract void WriteJson(Utf8JsonWriter writer);\n");
    let discriminator = selection.discriminator();
    for case in cases {
        let record_name = &case.record_name;
        written.push('\n');
        written.push_str(&case.shape.parameter_documentation("    "));
        if case.shape.fields.is_empty() {
            let _ = writeln!(written, "    public sealed record {record_name} : {name}");
        } else {
            let _ = writeln!(
                written,
                "    public sealed record {record_name}{} : {name}",
                case.shape.parameters(shapes, "    ")
            );
        }
        written.push_str("    {\n");
        written.push_str(&case.shape.field_names_declaration("        "));
        let _ = write!(
            written,
            "\n        internal static {record_name} ReadAlternative(JsonElement element)\n        {{\n"
        );
        written.push_str(&case.shape.reader_body(
            record_name,
            name,
            discriminator,
            shapes,
            "            ",
        ));
        written.push_str(
            "        }\n\n        public override void WriteJson(Utf8JsonWriter writer)\n        {\n",
        );
        written.push_str(&case.shape.writer_body(shapes, "            "));
        written.push_str("        }\n    }\n");
    }
    written.push_str("}\n");
    written
}
