//! Datum 0.5 for Rust item and binding names: none of the forbidden names, and
//! no single letter item names. Clippy's `disallowed_names` and
//! `min_ident_chars` cover parameters and bindings; this covers what they do
//! not, such as functions, types and modules.

use crate::rust_source_lexer::{identifier_words, mask_comments_and_literals};
use crate::violation::Violation;

pub const RULE_NAME: &str = "forbidden name";

/// The eslint configuration's list of forbidden names, which must name
/// exactly the forbidden names, in the same order, since eslint cannot read
/// them from here.
#[must_use]
pub fn check_eslint_name_list(
    relative_path: &str,
    configuration: &str,
    forbidden_names: &[&str],
) -> Vec<Violation> {
    let report = |detail: String| {
        vec![Violation {
            path: relative_path.to_owned(),
            line_number: 0,
            rule: RULE_NAME,
            detail,
        }]
    };
    let Some(list_start) = configuration.find(ESLINT_LIST_OPENING) else {
        return report(format!(
            "no `{ESLINT_LIST_OPENING}` list of the forbidden names"
        ));
    };
    let after_opening = &configuration[list_start + ESLINT_LIST_OPENING.len()..];
    let Some(list_end) = after_opening.find(']') else {
        return report("the forbidden names list is not closed".to_owned());
    };
    let listed: Vec<&str> = after_opening[..list_end]
        .split(',')
        .map(|entry| entry.trim().trim_matches('"'))
        .filter(|entry| !entry.is_empty())
        .collect();
    if listed == forbidden_names {
        Vec::new()
    } else {
        report(format!(
            "eslint forbids {listed:?} but FORBIDDEN_NAMES is {forbidden_names:?}; change both together"
        ))
    }
}

/// How the eslint configuration opens its list of forbidden names.
const ESLINT_LIST_OPENING: &str = "const forbiddenNames = [";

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
    use super::check_eslint_name_list;

    const ESLINT_FORBIDDEN: &[&str] = &["data", "item"];

    fn configuration(list: &str) -> String {
        format!("import x from \"y\";\n\nconst forbiddenNames = [{list}];\n\nexport default 1;\n")
    }

    #[test]
    fn an_eslint_list_naming_exactly_the_forbidden_names_is_accepted() {
        let text = configuration("\n  \"data\",\n  \"item\",\n");
        assert_eq!(
            check_eslint_name_list("eslint.config.mjs", &text, ESLINT_FORBIDDEN),
            Vec::new()
        );
    }

    #[test]
    fn an_eslint_list_missing_a_name_or_naming_another_is_reported() {
        for list in [
            "\"data\"",
            "\"data\", \"item\", \"thing\"",
            "\"item\", \"data\"",
        ] {
            let found =
                check_eslint_name_list("eslint.config.mjs", &configuration(list), ESLINT_FORBIDDEN);
            assert_eq!(found.len(), 1, "{list}");
            assert_eq!(found[0].path, "eslint.config.mjs");
        }
    }

    #[test]
    fn an_eslint_configuration_without_the_list_is_reported() {
        let found =
            check_eslint_name_list("eslint.config.mjs", "export default 1;\n", ESLINT_FORBIDDEN);
        assert_eq!(found.len(), 1);
    }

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
