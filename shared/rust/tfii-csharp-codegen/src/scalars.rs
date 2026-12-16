//! C# for definitions that hold a single value: bounded strings, integers
//! and lists, enumerations and nullable references. A boolean definition
//! needs no type of its own: it is C#'s `bool` wherever it is referenced.

use std::fmt::Write as _;

use tfii_rust_codegen::schema_reading::{Bounds, ListBounds};

use crate::csharp_names::{integer_literal, pascal_name, string_literal};
use crate::shapes::{FieldType, Shapes};

/// A string with `minLength` and `maxLength`, counted in Unicode scalars.
/// The constructor checks the bound, so a value built in code is held to it
/// exactly as one read from the wire.
pub fn bounded_string(name: &str, bounds: Bounds) -> String {
    let Bounds { minimum, maximum } = bounds;
    let literal = string_literal(name);
    format!(
        "public sealed record {name}
{{
    public const int MinimumLength = {minimum};
    public const int MaximumLength = {maximum};

    public {name}(string value)
    {{
        ProtocolJson.CheckLength(value, MinimumLength, MaximumLength, {literal});
        Value = value;
    }}

    public string Value {{ get; }}

    public static {name} FromJson(JsonElement element)
    {{
        return new {name}(ProtocolJson.ReadString(element, {literal}));
    }}

    public void WriteJson(Utf8JsonWriter writer)
    {{
        ArgumentNullException.ThrowIfNull(writer);
        writer.WriteStringValue(Value);
    }}
}}
",
        minimum = integer_literal(minimum),
        maximum = integer_literal(maximum),
    )
}

/// An integer with `minimum` and `maximum`, held as a `long`, which every
/// bound in the schema fits.
pub fn bounded_integer(name: &str, bounds: Bounds) -> String {
    let Bounds { minimum, maximum } = bounds;
    let literal = string_literal(name);
    format!(
        "public sealed record {name}
{{
    public const long Minimum = {minimum};
    public const long Maximum = {maximum};

    public {name}(long value)
    {{
        ProtocolJson.CheckRange(value, Minimum, Maximum, {literal});
        Value = value;
    }}

    public long Value {{ get; }}

    public static {name} FromJson(JsonElement element)
    {{
        return new {name}(ProtocolJson.ReadInteger(element, {literal}));
    }}

    public void WriteJson(Utf8JsonWriter writer)
    {{
        ArgumentNullException.ThrowIfNull(writer);
        writer.WriteNumberValue(Value);
    }}
}}
",
        minimum = integer_literal(minimum),
        maximum = integer_literal(maximum),
    )
}

/// An array with `maxItems`, whose elements are another definition. Its
/// equality compares the elements, which a record's own equality would not.
pub fn bounded_list(name: &str, list_bounds: ListBounds, shapes: &Shapes) -> String {
    let ListBounds {
        element_type: element_definition,
        maximum_count,
    } = list_bounds;
    let element = FieldType::Definition(element_definition.to_owned());
    let element_type = shapes.csharp_type(&element);
    let literal = string_literal(name);
    let element_reader = shapes.reader(&element, "each", name);
    let element_writer = shapes.writer(&element, "each");
    format!(
        "public sealed record {name}
{{
    public const int MaximumCount = {maximum_count};

    private readonly {element_type}[] elements;

    public {name}(IEnumerable<{element_type}> elements)
    {{
        ArgumentNullException.ThrowIfNull(elements);
        {element_type}[] copied = elements.ToArray();
        ProtocolJson.CheckCount(copied.Length, MaximumCount, {literal});
        this.elements = copied;
        Elements = Array.AsReadOnly(copied);
    }}

    public IReadOnlyList<{element_type}> Elements {{ get; }}

    public static {name} FromJson(JsonElement element)
    {{
        return new {name}(ProtocolJson.ReadList(element, MaximumCount, {literal}, each => {element_reader}));
    }}

    public bool Equals({name}? other)
    {{
        return other is not null && elements.SequenceEqual(other.elements);
    }}

    public override int GetHashCode()
    {{
        return ProtocolJson.ListHashCode(elements);
    }}

    public void WriteJson(Utf8JsonWriter writer)
    {{
        ArgumentNullException.ThrowIfNull(writer);
        writer.WriteStartArray();
        foreach ({element_type} each in elements)
        {{
            {element_writer}
        }}

        writer.WriteEndArray();
    }}
}}
",
        maximum_count = integer_literal(maximum_count),
    )
}

/// An enumeration of strings, or a single constant, as a C# enumeration and
/// a `Wire` class holding each exact wire value, its reader and its writer.
pub fn enumeration(name: &str, raw_values: &[&str]) -> String {
    let literal = string_literal(name);
    let mut written = format!("public enum {name}\n{{\n");
    for raw_value in raw_values {
        let _ = writeln!(written, "    {},", pascal_name(raw_value));
    }
    let _ = write!(
        written,
        "}}

/// <summary>The wire values of <see cref=\"{name}\"/>, exactly as the schema writes them.</summary>
public static class {name}Wire
{{
    public static string WireValue(this {name} value)
    {{
        return value switch
        {{
"
    );
    for raw_value in raw_values {
        let _ = writeln!(
            written,
            "            {name}.{} => {},",
            pascal_name(raw_value),
            string_literal(raw_value)
        );
    }
    let _ = write!(
        written,
        "            _ => throw new ArgumentOutOfRangeException(nameof(value)),
        }};
    }}

    public static {name} FromJson(JsonElement element)
    {{
        return ProtocolJson.ReadString(element, {literal}) switch
        {{
"
    );
    for raw_value in raw_values {
        let _ = writeln!(
            written,
            "            {} => {name}.{},",
            string_literal(raw_value),
            pascal_name(raw_value)
        );
    }
    let _ = write!(
        written,
        "            _ => throw new ProtocolBoundException({literal}, \"is not one of its values\"),
        }};
    }}

    public static void WriteJson(this {name} value, Utf8JsonWriter writer)
    {{
        ArgumentNullException.ThrowIfNull(writer);
        writer.WriteStringValue(value.WireValue());
    }}
}}
"
    );
    written
}

/// A reference that may also be null, such as the id of a failure response
/// to a line whose id could not be read. Null is written, never omitted.
pub fn nullable(name: &str, wrapped_type: &str) -> String {
    format!(
        "public sealed record {name}({wrapped_type}? Value)
{{
    public static {name} FromJson(JsonElement element)
    {{
        return new {name}(element.ValueKind == JsonValueKind.Null ? null : {wrapped_type}.FromJson(element));
    }}

    public void WriteJson(Utf8JsonWriter writer)
    {{
        ArgumentNullException.ThrowIfNull(writer);
        if (Value is null)
        {{
            writer.WriteNullValue();
        }}
        else
        {{
            Value.WriteJson(writer);
        }}
    }}
}}
"
    )
}
