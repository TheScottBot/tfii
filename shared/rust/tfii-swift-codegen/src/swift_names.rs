//! Swift spellings of schema names, literals and descriptions.

use std::fmt::Write as _;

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

/// The words of a wire name, which may join them with underscores, dots or
/// hyphens, such as `display_name` or `things.list`.
fn words(wire_name: &str) -> impl Iterator<Item = &str> {
    wire_name
        .split(['_', '.', '-'])
        .filter(|word| !word.is_empty())
}

fn capitalised(word: &str) -> String {
    let mut characters = word.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

/// `display_name` becomes `displayName`, as an argument label, where Swift
/// accepts a keyword without backticks and warns when one is escaped.
#[must_use]
pub fn argument_label(wire_name: &str) -> String {
    let mut joined = String::new();
    for (index, word) in words(wire_name).enumerate() {
        if index == 0 {
            joined.push_str(&word.to_lowercase());
        } else {
            joined.push_str(&capitalised(word));
        }
    }
    joined
}

/// `display_name` becomes `displayName`, ready to use as a name, with a
/// keyword escaped.
#[must_use]
pub fn member_name(wire_name: &str) -> String {
    let label = argument_label(wire_name);
    if SWIFT_KEYWORDS.contains(&label.as_str()) {
        format!("`{label}`")
    } else {
        label
    }
}

/// `not_focusable` becomes `NotFocusable`, for a nested type's name.
#[must_use]
pub fn type_name(wire_name: &str) -> String {
    words(wire_name).map(capitalised).collect()
}

/// A Swift string literal. Wire names in the schema are plain text, so only a
/// backslash and a quotation mark need escaping.
#[must_use]
pub fn string_literal(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// An integer literal with its digits grouped in threes, as Swift allows.
#[must_use]
pub fn integer_literal(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let grouped: Vec<String> = digits
        .as_bytes()
        .rchunks(3)
        .rev()
        .map(|group| String::from_utf8_lossy(group).into_owned())
        .collect();
    let sign = if value < 0 { "-" } else { "" };
    format!("{sign}{}", grouped.join("_"))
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
    let mut lines: Vec<String> = Vec::new();
    let mut current_line = String::new();
    for word in description.split_whitespace() {
        if !current_line.is_empty() && current_line.len() + 1 + word.len() > DOCUMENTATION_WIDTH {
            lines.push(std::mem::take(&mut current_line));
        }
        if !current_line.is_empty() {
            current_line.push(' ');
        }
        current_line.push_str(word);
    }
    if !current_line.is_empty() {
        lines.push(current_line);
    }
    let mut written = String::new();
    for line in lines {
        let _ = writeln!(written, "{indent}/// {line}");
    }
    written
}

#[cfg(test)]
mod tests {
    use super::{documentation, integer_literal, member_name, type_name};

    #[test]
    fn wire_names_become_swift_names() {
        assert_eq!(member_name("display_name"), "displayName");
        assert_eq!(member_name("things.list"), "thingsList");
        assert_eq!(member_name("protocol"), "`protocol`");
        assert_eq!(type_name("not_focusable"), "NotFocusable");
    }

    #[test]
    fn integers_are_grouped_in_threes() {
        assert_eq!(integer_literal(5), "5");
        assert_eq!(integer_literal(-1_000_000), "-1_000_000");
        assert_eq!(
            integer_literal(9_007_199_254_740_991),
            "9_007_199_254_740_991"
        );
    }

    #[test]
    fn long_descriptions_are_wrapped() {
        let long = "word ".repeat(40);
        let wrapped = documentation(Some(&long), "  ");
        assert!(wrapped.lines().count() > 1);
        assert!(wrapped.lines().all(|line| line.len() <= 100));
    }
}
