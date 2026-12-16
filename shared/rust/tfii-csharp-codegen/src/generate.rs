//! Turns a checked schema into the finished C# source.

use std::fmt::Write as _;

use serde_json::Value;
use tfii_rust_codegen::schema_reading::{
    DefinitionShape, ProtocolConstants, definition_shape, protocol_constants,
};

use crate::csharp_names::{documentation, integer_literal, string_literal};
use crate::objects::{choice, object};
use crate::prelude::{CSHARP_OPENING, CSHARP_PRELUDE};
use crate::scalars::{bounded_integer, bounded_list, bounded_string, enumeration, nullable};
use crate::shapes::{Shape, Shapes};

/// The generated C# for `schema`, which must already pass
/// `tfii_rust_codegen::schema_rules::check`, ready to commit as it is.
/// Definitions are written in name order, so the output never depends on how
/// the JSON map iterates.
///
/// # Errors
///
/// When the schema holds a shape or a name this generator does not support.
pub fn generate_csharp(schema: &Value) -> Result<String, String> {
    let definitions = schema
        .get("$defs")
        .and_then(Value::as_object)
        .ok_or("the schema has no $defs")?;
    let shapes = Shapes::read(definitions);
    let mut generated = CSHARP_OPENING.to_owned();
    generated.push_str(CSHARP_PRELUDE);
    let mut names: Vec<&String> = definitions.keys().collect();
    names.sort_unstable();
    for name in names {
        let definition = &definitions[name];
        let source = definition_source(name, definition, &shapes)?;
        if source.is_empty() {
            continue;
        }
        generated.push('\n');
        generated.push_str(&documentation(
            definition.get("description").and_then(Value::as_str),
            "",
        ));
        generated.push_str(&source);
    }
    generated.push('\n');
    generated.push_str(&constants(&protocol_constants(schema, definitions)?));
    Ok(generated)
}

/// One definition's C#, chosen by its shape. A boolean definition has none:
/// it is `bool` wherever it is used.
fn definition_source(name: &str, definition: &Value, shapes: &Shapes) -> Result<String, String> {
    let path = format!("$defs/{name}");
    Ok(match definition_shape(definition, &path)? {
        DefinitionShape::Enumeration(raw_values) => enumeration_source(name, &raw_values, &path)?,
        DefinitionShape::Nullable(wrapped_type) => match shapes.shape(wrapped_type) {
            Some(
                Shape::Object
                | Shape::Choice
                | Shape::BoundedString
                | Shape::BoundedInteger
                | Shape::BoundedList,
            ) => nullable(name, wrapped_type),
            _ => {
                return Err(format!(
                    "{path}: only a reference to a record may also be null"
                ));
            }
        },
        DefinitionShape::Choice(alternatives) => choice(name, alternatives, &path, shapes)?,
        DefinitionShape::Object => object(name, definition, &path, shapes)?,
        DefinitionShape::BoundedString(bounds) => bounded_string(name, bounds),
        DefinitionShape::BoundedInteger(bounds) => bounded_integer(name, bounds),
        DefinitionShape::BoundedList(list_bounds) => bounded_list(name, list_bounds, shapes),
        DefinitionShape::Boolean => String::new(),
    })
}

/// An enumeration, refused when two wire values would share one C# member,
/// or a wire value gives no C# name.
fn enumeration_source(name: &str, raw_values: &[&str], path: &str) -> Result<String, String> {
    let members: Vec<String> = raw_values
        .iter()
        .map(|raw_value| crate::csharp_names::pascal_name(raw_value))
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    for member in &members {
        let starts_with_letter = member
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic());
        if !starts_with_letter
            || !member
                .chars()
                .all(|character| character.is_ascii_alphanumeric())
        {
            return Err(format!("{path}: the value {member} gives no C# name"));
        }
        if !seen.insert(member.as_str()) {
            return Err(format!(
                "{path}: two values would share the C# member {member}"
            ));
        }
    }
    Ok(enumeration(name, raw_values))
}

/// The protocol version, the message limit and the method names, as C#
/// constants, as `tfii-rust-codegen` writes them for Rust.
fn constants(constants: &ProtocolConstants) -> String {
    let version_arguments = constants.version_arguments(|version_part| {
        format!(
            "new {}({})",
            version_part.part_type,
            integer_literal(version_part.value)
        )
    });
    let mut written = format!(
        "/// <summary>The protocol's fixed values, as tfii-rust-codegen writes them for Rust.</summary>
public static class ProtocolConstants
{{
    /// <summary>The protocol version this build speaks.</summary>
    public static readonly ProtocolVersion ProtocolVersion = new({});

    /// <summary>The largest message in bytes, checked before parsing.</summary>
    public const int MaximumMessageBytes = {};
",
        version_arguments,
        integer_literal(constants.max_message_bytes),
    );
    for (constant_name, description, method_names) in [
        (
            "RequestMethods",
            "Every request method.",
            &constants.request_methods,
        ),
        (
            "NotificationMethods",
            "Every notification method.",
            &constants.notification_methods,
        ),
    ] {
        let literals: Vec<String> = method_names
            .iter()
            .map(|method_name| string_literal(method_name))
            .collect();
        let _ = write!(
            written,
            "\n    /// <summary>{description}</summary>\n    public static readonly IReadOnlyList<string> {constant_name} = [{}];\n",
            literals.join(", ")
        );
    }
    written.push_str("}\n");
    written
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use tfii_rust_codegen::generator_testing::{self, without_whitespace};

    use super::generate_csharp;

    /// The schema every generator's tests share, with what only C# covers:
    /// a list of bounded strings, a described field and an optional
    /// enumeration.
    fn small_schema() -> Value {
        let mut schema = generator_testing::small_schema();
        schema["$defs"]["Names"] =
            json!({"type": "array", "maxItems": 3, "items": {"$ref": "#/$defs/Name"}});
        let holder_properties = &mut schema["$defs"]["Holder"]["properties"];
        holder_properties["display_name"]["description"] = json!("What people see.");
        holder_properties["reason"] = json!({"$ref": "#/$defs/Reason"});
        schema
    }

    fn assert_contains_all(expected_fragments: &[&str]) {
        let generated = generate_csharp(&small_schema()).expect("the small schema generates");
        generator_testing::assert_contains_all(&generated, expected_fragments);
    }

    fn refusal_for(change: impl FnOnce(&mut Value)) -> String {
        let mut schema = small_schema();
        change(&mut schema);
        generate_csharp(&schema).expect_err("the changed schema is refused")
    }

    #[test]
    fn the_file_is_marked_generated_and_switches_nullable_annotations_on() {
        let generated = generate_csharp(&small_schema()).expect("the small schema generates");
        assert!(
            generated.starts_with("// <auto-generated>\n"),
            "{generated}"
        );
        assert!(generated.contains("\n#nullable enable\n"));
        assert!(generated.contains("\nnamespace Tfii.Protocol;\n"));
    }

    #[test]
    fn an_object_becomes_a_positional_record_with_a_closed_reader() {
        assert_contains_all(&[
            r#"/// <param name="DisplayName">What people see.</param>"#,
            "public sealed record Holder(Name DisplayName, ProtocolVersion Protocol, bool? Enabled = null, Note? Note = null, Reason? Reason = null)",
            r#"private static readonly string[] FieldNames = ["display_name", "protocol", "enabled", "note", "reason"];"#,
            r#"Dictionary<string, JsonElement> members = ProtocolJson.ReadObject(element, "Holder", FieldNames);"#,
            r#"Name displayNameValue = Name.FromJson(ProtocolJson.Required(members, "display_name", "Holder"));"#,
            r#"bool? enabledValue = ProtocolJson.Optional(members, "enabled") is JsonElement enabledValueElement ? ProtocolJson.ReadBoolean(enabledValueElement, "Holder") : null;"#,
            r#"Reason? reasonValue = ProtocolJson.Optional(members, "reason") is JsonElement reasonValueElement ? ReasonWire.FromJson(reasonValueElement) : null;"#,
            "return new Holder(displayNameValue, protocolValue, enabledValue, noteValue, reasonValue);",
        ]);
    }

    #[test]
    fn an_object_writes_its_fields_and_leaves_out_optional_ones_that_are_null() {
        assert_contains_all(&[
            r#"writer.WritePropertyName("display_name"); this.DisplayName.WriteJson(writer);"#,
            r#"if (this.Note is { } noteValuePresent) { writer.WritePropertyName("note"); noteValuePresent.WriteJson(writer); }"#,
            r#"if (this.Enabled is { } enabledValuePresent) { writer.WritePropertyName("enabled"); writer.WriteBooleanValue(enabledValuePresent); }"#,
        ]);
    }

    #[test]
    fn an_object_without_properties_still_refuses_every_key() {
        assert_contains_all(&[
            "public sealed record Empty {",
            "private static readonly string[] FieldNames = [];",
            r#"_ = ProtocolJson.ReadObject(element, "Empty", FieldNames); return new Empty();"#,
        ]);
    }

    #[test]
    fn a_choice_with_a_constant_discriminator_becomes_nested_records() {
        assert_contains_all(&[
            "public abstract record Status { private Status() { }",
            r#"return ProtocolJson.ReadDiscriminator(element, "state", "Status") switch {"#,
            r#""not_healthy" => NotHealthy.ReadAlternative(element),"#,
            r#"_ => throw ProtocolJson.UnknownAlternative("Status"),"#,
            "public sealed record Healthy : Status",
            "public sealed record NotHealthy(Reason Reason, Note? Detail = null) : Status",
            r#"Reason reasonValue = ReasonWire.FromJson(ProtocolJson.Required(members, "reason", "Status"));"#,
            r#"writer.WriteString("state", "not_healthy");"#,
            "public override void WriteJson(Utf8JsonWriter writer)",
        ]);
        let generated = without_whitespace(&generate_csharp(&small_schema()).expect("generates"));
        assert!(
            !generated.contains(r#"CheckConstant(members,"state""#),
            "the discriminator is read once, by the choice: {generated}"
        );
    }

    #[test]
    fn a_constant_shared_by_every_alternative_is_checked_and_written_exactly() {
        assert_contains_all(&[
            "public sealed record ThingsList(RequestId Id, Flags Params) : Request",
            r#"ProtocolJson.CheckConstant(members, "jsonrpc", "2.0", "Request");"#,
            r#"writer.WriteString("jsonrpc", "2.0");"#,
            "Flags paramsValue = Flags.FromJson(",
        ]);
    }

    #[test]
    fn a_choice_without_a_discriminator_is_read_by_the_key_only_one_alternative_has() {
        assert_contains_all(&[
            "public abstract record Response",
            r#"HashSet<string> presentNames = ProtocolJson.PresentNames(element, "Response");"#,
            r#"if (presentNames.Contains("result")) { return Success.ReadAlternative(element); }"#,
            r#"if (presentNames.Contains("error")) { return Failure.ReadAlternative(element); }"#,
            "public sealed record Failure(NullableRequestId Id, Status Error) : Response",
        ]);
    }

    #[test]
    fn a_reference_or_null_becomes_a_nullable_wrapper_that_writes_null() {
        assert_contains_all(&[
            "public sealed record NullableRequestId(RequestId? Value)",
            "element.ValueKind == JsonValueKind.Null ? null : RequestId.FromJson(element)",
            "writer.WriteNullValue();",
        ]);
    }

    #[test]
    fn a_bounded_string_counts_scalars_on_reading_and_on_construction() {
        assert_contains_all(&[
            "/// <summary> /// A name. /// </summary>",
            "public sealed record Name",
            "public const int MinimumLength = 1;",
            "public const int MaximumLength = 64;",
            r#"ProtocolJson.CheckLength(value, MinimumLength, MaximumLength, "Name");"#,
            r#"return new Name(ProtocolJson.ReadString(element, "Name"));"#,
            "Rune.DecodeFromUtf16",
        ]);
    }

    #[test]
    fn a_string_without_a_minimum_length_may_be_empty() {
        assert_contains_all(&["public const int MinimumLength = 0;"]);
    }

    #[test]
    fn a_bounded_integer_checks_its_range_on_reading_and_on_construction() {
        assert_contains_all(&[
            "public sealed record Offset",
            "public const long Minimum = -5;",
            "public const long Maximum = 5;",
            "public const long Maximum = 9_007_199_254_740_991;",
            r#"ProtocolJson.CheckRange(value, Minimum, Maximum, "Offset");"#,
            r#"return new Offset(ProtocolJson.ReadInteger(element, "Offset"));"#,
        ]);
    }

    #[test]
    fn a_bounded_list_checks_its_count_before_reading_its_elements_and_compares_them() {
        assert_contains_all(&[
            "public sealed record Flags",
            "public const int MaximumCount = 2;",
            "public Flags(IEnumerable<bool> elements)",
            r#"ProtocolJson.CheckCount(copied.Length, MaximumCount, "Flags");"#,
            r#"ProtocolJson.ReadList(element, MaximumCount, "Flags", each => ProtocolJson.ReadBoolean(each, "Flag"))"#,
            "writer.WriteBooleanValue(each);",
            r#"ProtocolJson.ReadList(element, MaximumCount, "Names", each => Name.FromJson(each))"#,
            "public bool Equals(Names? other) { return other is not null && elements.SequenceEqual(other.elements); }",
            "int elementCount = element.GetArrayLength(); CheckCount(elementCount, maximumCount, typeName);",
        ]);
    }

    #[test]
    fn a_boolean_definition_is_bool_and_gets_no_type_of_its_own() {
        let generated = generate_csharp(&small_schema()).expect("generates");
        assert!(!generated.contains("record Flag\n"), "{generated}");
        assert!(!generated.contains("FlagWire"), "{generated}");
    }

    #[test]
    fn an_enumeration_writes_its_exact_wire_values() {
        assert_contains_all(&[
            "public enum Reason { PermissionMissing, Other, }",
            "public static class ReasonWire",
            r#"Reason.PermissionMissing => "permission_missing","#,
            r#""permission_missing" => Reason.PermissionMissing,"#,
            r#"_ => throw new ProtocolBoundException("Reason", "is not one of its values"),"#,
        ]);
    }

    #[test]
    fn the_version_limit_and_method_names_become_constants() {
        assert_contains_all(&[
            "public static readonly ProtocolVersion ProtocolVersion = new(new VersionNumber(2), new VersionNumber(7));",
            "public const int MaximumMessageBytes = 1_024;",
            r#"public static readonly IReadOnlyList<string> RequestMethods = ["things.list", "things.get"];"#,
            r#"public static readonly IReadOnlyList<string> NotificationMethods = ["second", "third"];"#,
        ]);
    }

    #[test]
    fn generating_twice_gives_the_same_source() {
        assert_eq!(
            generate_csharp(&small_schema()),
            generate_csharp(&small_schema())
        );
    }

    #[test]
    fn a_protocol_version_outside_its_bounds_is_refused() {
        let refusal = refusal_for(|schema| {
            schema["x-tfii-protocol-version"]["major"] = json!(70_000);
        });
        assert!(refusal.contains("VersionNumber"), "{refusal}");
    }

    #[test]
    fn an_inline_string_property_is_refused_rather_than_generated_unbounded() {
        let refusal = refusal_for(|schema| {
            schema["$defs"]["Holder"]["properties"]["inline"] =
                json!({"type": "string", "maxLength": 4});
        });
        assert!(
            refusal.contains("$defs/Holder/properties/inline"),
            "{refusal}"
        );
    }

    #[test]
    fn a_choice_with_two_possible_discriminators_is_refused() {
        let refusal = refusal_for(|schema| {
            schema["$defs"]["Notification"]["oneOf"]
                .as_array_mut()
                .expect("an array")
                .truncate(1);
        });
        assert!(
            refusal.contains("$defs/Notification: cannot tell"),
            "{refusal}"
        );
    }

    #[test]
    fn a_property_named_as_its_record_is_refused() {
        let refusal = refusal_for(|schema| {
            schema["$defs"]["Holder"]["properties"]["holder"] = json!({"$ref": "#/$defs/Note"});
        });
        assert!(refusal.contains("is named as its record"), "{refusal}");
    }

    #[test]
    fn a_property_that_would_hide_another_definition_is_refused() {
        let refusal = refusal_for(|schema| {
            schema["$defs"]["Holder"]["properties"]["name"] = json!({"$ref": "#/$defs/Note"});
        });
        assert!(refusal.contains("which it would hide"), "{refusal}");
    }

    #[test]
    fn a_property_a_record_already_has_is_refused() {
        let refusal = refusal_for(|schema| {
            schema["$defs"]["Holder"]["properties"]["equals"] = json!({"$ref": "#/$defs/Note"});
        });
        assert!(refusal.contains("already has"), "{refusal}");
    }

    #[test]
    fn an_alternative_named_as_a_definition_is_refused() {
        let refusal = refusal_for(|schema| {
            schema["$defs"]["Status"]["oneOf"][0]["properties"]["state"] =
                json!({"const": "reason"});
        });
        assert!(refusal.contains("$defs/Status/oneOf/0"), "{refusal}");
    }

    #[test]
    fn an_enumeration_value_with_no_csharp_name_is_refused() {
        let refusal = refusal_for(|schema| {
            schema["$defs"]["Reason"] = json!({"enum": ["2.0"]});
        });
        assert!(refusal.contains("gives no C# name"), "{refusal}");
    }

    #[test]
    fn a_nullable_enumeration_is_refused() {
        let refusal = refusal_for(|schema| {
            schema["$defs"]["NullableRequestId"] =
                json!({"oneOf": [{"$ref": "#/$defs/Reason"}, {"type": "null"}]});
        });
        assert!(
            refusal.contains("only a reference to a record"),
            "{refusal}"
        );
    }

    #[test]
    fn the_committed_schema_generates() {
        let committed = include_str!("../../../protocol/tfii-protocol.schema.json");
        let schema: Value = serde_json::from_str(committed).expect("the schema is JSON");
        let generated = generate_csharp(&schema).expect("the committed schema generates");
        assert!(generated.contains("public abstract record Request\n"));
        assert!(generated.contains("public const int MaximumMessageBytes = 4_194_304;"));
        assert!(generated.contains("public sealed record ProcessId\n"));
    }
}
