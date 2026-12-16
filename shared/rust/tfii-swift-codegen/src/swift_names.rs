//! Swift spellings of schema names, literals and descriptions.

use std::fmt::Write as _;

use tfii_rust_codegen::schema_reading::{lower_camel_name, wrapped_lines};
// The spellings Swift shares with C#, under the names this generator uses.
pub use tfii_rust_codegen::schema_reading::{
    grouped_integer_literal as integer_literal, lower_camel_name as argument_label,
    quoted_literal as string_literal, upper_camel_name as type_name,
};

/// Swift words that need backticks to be used as a name.
const SWIFT_KEYWORDS: &[&str] = &[
    "Any",
    "Self",
    "Type",
    "as",
    "associatedtype",
    "break",
    "case",
    "catch",
    "class",
    "continue",
    "default",
    "defer",
    "deinit",
    "do",
    "else",
    "enum",
    "extension",
    "fallthrough",
    "false",
    "fileprivate",
    "for",
    "func",
    "guard",
    "if",
    "import",
    "in",
    "init",
    "inout",
    "internal",
    "is",
    "let",
    "nil",
    "open",
    "operator",
    "private",
    "protocol",
    "public",
    "repeat",
    "rethrows",
    "return",
    "self",
    "static",
    "struct",
    "subscript",
    "super",
    "switch",
    "throw",
    "throws",
    "true",
    "try",
    "typealias",
    "var",
    "where",
    "while",
];

/// `display_name` becomes `displayName`, ready to use as a name, with a
/// keyword escaped.
#[must_use]
pub fn member_name(wire_name: &str) -> String {
    let label = lower_camel_name(wire_name);
    if SWIFT_KEYWORDS.contains(&label.as_str()) {
        format!("`{label}`")
    } else {
        label
    }
}

/// The widest documentation line, short of the formatter's 100 columns once
/// indented inside a type.
const DOCUMENTATION_WIDTH: usize = 90;

/// A schema description as Swift documentation comment lines, each ending in
/// a line break, indented by `indent`. The formatter does not wrap comments,
/// so they are wrapped here.
#[must_use]
pub fn documentation(description: Option<&str>, indent: &str) -> String {
    let Some(description) = description else {
        return String::new();
    };
    let lines = wrapped_lines(description, DOCUMENTATION_WIDTH);
    let mut written = String::new();
    for line in lines {
        let _ = writeln!(written, "{indent}/// {line}");
    }
    written
}

#[cfg(test)]
mod tests {
    use super::{documentation, member_name, type_name};

    #[test]
    fn wire_names_become_swift_names() {
        assert_eq!(member_name("display_name"), "displayName");
        assert_eq!(member_name("things.list"), "thingsList");
        assert_eq!(member_name("protocol"), "`protocol`");
        assert_eq!(type_name("not_focusable"), "NotFocusable");
    }

    #[test]
    fn long_descriptions_are_wrapped() {
        let long = "word ".repeat(40);
        let wrapped = documentation(Some(&long), "  ");
        assert!(wrapped.lines().count() > 1);
        assert!(wrapped.lines().all(|line| line.len() <= 100));
    }
}
