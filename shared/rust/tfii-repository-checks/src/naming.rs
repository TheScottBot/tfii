//! Datum 0.5 for Rust item and binding names: none of the forbidden names, and
//! no single letter item names. Clippy's `disallowed_names` and
//! `min_ident_chars` cover parameters and bindings; this covers what they do
//! not, such as functions, types and modules.

use crate::rust_source_lexer::{identifier_words, mask_comments_and_literals};
use crate::violation::Violation;

pub const RULE_NAME: &str = "forbidden name";

#[must_use]
pub fn check_rust_source(
    relative_path: &str,
    source: &str,
    forbidden_names: &[&str],
) -> Vec<Violation> {
    let masked = mask_comments_and_literals(source);
    let mut violations = Vec::new();
    for (line_index, line) in masked.lines().enumerate() {
        let words: Vec<&str> = identifier_words(line)
            .into_iter()
            .map(|(_, word)| word)
            .collect();
        for (word_index, word) in words.iter().enumerate() {
            if !NAME_INTRODUCING_KEYWORDS.contains(word) {
                continue;
            }
            let mut name_index = word_index + 1;
            if words.get(name_index) == Some(&"mut") {
                name_index += 1;
            }
            let Some(name) = words.get(name_index) else {
                continue;
            };
            let lowered = name.to_lowercase();
            let is_forbidden = forbidden_names.contains(&lowered.as_str());
            let is_single_letter = name.chars().count() == 1 && *name != "_";
            if is_forbidden || is_single_letter {
                violations.push(Violation {
                    path: relative_path.to_owned(),
                    line_number: line_index + 1,
                    rule: RULE_NAME,
                    detail: format!("{name} breaks datum 0.5; choose a descriptive name"),
                });
            }
        }
    }
    violations
}

/// Keywords whose next word is the name being introduced.
const NAME_INTRODUCING_KEYWORDS: &[&str] = &[
    "fn", "struct", "enum", "union", "mod", "trait", "type", "const", "static", "let",
];

#[cfg(test)]
mod tests {
    use super::check_rust_source;

    const FORBIDDEN: &[&str] = &["run", "data", "helper"];

    #[test]
    fn a_function_named_run_is_reported() {
        let found = check_rust_source("src/lib.rs", "pub fn run() {}\n", FORBIDDEN);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line_number, 1);
    }

    #[test]
    fn forbidden_type_and_module_names_are_reported_whatever_their_case() {
        let source = "struct Data;\nmod helper {}\n";
        let found = check_rust_source("src/lib.rs", source, FORBIDDEN);
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn a_single_letter_item_name_is_reported() {
        let found = check_rust_source("src/lib.rs", "fn f() {}\n", FORBIDDEN);
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn longer_names_containing_a_forbidden_word_are_accepted() {
        let source = "fn run_all_checks() {}\nlet data_path = 1;\n";
        assert_eq!(
            check_rust_source("src/lib.rs", source, FORBIDDEN),
            Vec::<crate::violation::Violation>::new()
        );
    }

    #[test]
    fn names_inside_comments_and_strings_are_ignored() {
        let source = "// fn run() is not code\nlet text = \"fn data\";\n";
        assert_eq!(
            check_rust_source("src/lib.rs", source, FORBIDDEN),
            Vec::<crate::violation::Violation>::new()
        );
    }
}
