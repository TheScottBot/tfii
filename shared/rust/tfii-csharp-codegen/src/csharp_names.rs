//! C# spellings of schema names, literals and descriptions.

use std::fmt::Write as _;

use tfii_rust_codegen::schema_reading::{lower_camel_name, upper_camel_name, wrapped_lines};
// The spellings C# shares with Swift, under the names this generator uses.
pub use tfii_rust_codegen::schema_reading::{
    grouped_integer_literal as integer_literal, quoted_literal as string_literal,
};

/// `display_name` becomes `DisplayName`, for a type, a property or an
/// enumeration member, as C# names them. C# keywords are all lower case, so
/// no such name needs escaping.
#[must_use]
pub fn pascal_name(wire_name: &str) -> String {
    upper_camel_name(wire_name)
}

/// `display_name` becomes `displayNameValue`, for a local variable. The
/// suffix keeps a wire name that is a C# keyword, such as `params`, and the
/// reader's own locals, such as `members`, from ever being the local's name.
#[must_use]
pub fn local_name(wire_name: &str) -> String {
    let mut joined = lower_camel_name(wire_name);
    joined.push_str("Value");
    joined
}

/// The widest documentation line's text, short of 120 columns once indented
/// inside a nested type.
const DOCUMENTATION_WIDTH: usize = 90;

/// Text as it may stand inside an XML documentation comment.
fn xml_escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A schema description as a C# summary comment, each line ending in a line
/// break, indented by `indent`, wrapped here since no formatter runs.
#[must_use]
pub fn documentation(description: Option<&str>, indent: &str) -> String {
    let Some(description) = description else {
        return String::new();
    };
    let lines = wrapped_lines(&xml_escaped(description), DOCUMENTATION_WIDTH);
    let mut written = format!("{indent}/// <summary>\n");
    for line in lines {
        let _ = writeln!(written, "{indent}/// {line}");
    }
    let _ = writeln!(written, "{indent}/// </summary>");
    written
}

#[cfg(test)]
mod tests {
    use super::{documentation, local_name, pascal_name};

    #[test]
    fn wire_names_become_csharp_names() {
        assert_eq!(pascal_name("display_name"), "DisplayName");
        assert_eq!(pascal_name("things.list"), "ThingsList");
        assert_eq!(pascal_name("png_base64"), "PngBase64");
        assert_eq!(local_name("params"), "paramsValue");
        assert_eq!(local_name("filter_fields"), "filterFieldsValue");
    }

    #[test]
    fn descriptions_are_wrapped_and_escaped_for_xml() {
        let long = "word ".repeat(40);
        let wrapped = documentation(Some(&long), "    ");
        assert!(wrapped.lines().count() > 3);
        assert!(wrapped.lines().all(|line| line.len() <= 120));
        let escaped = documentation(Some("a < b & c > d"), "");
        assert!(escaped.contains("a &lt; b &amp; c &gt; d"), "{escaped}");
    }
}
