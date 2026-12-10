//! Section 3: `unsafe`, and allowing the `unsafe_code` lint, appear only under
//! the allowlisted platform paths.

use crate::rust_source_lexer::{identifier_words, mask_comments_and_literals};
use crate::violation::Violation;

pub const RULE_NAME: &str = "unsafe outside the allowlist";

/// Reports every use of `unsafe` or `allow(unsafe_code)` in one Rust source
/// file whose path is not under an allowed prefix.
#[must_use]
pub fn check_rust_source(
    relative_path: &str,
    source: &str,
    allowed_prefixes: &[&str],
) -> Vec<Violation> {
    if allowed_prefixes
        .iter()
        .any(|prefix| relative_path.starts_with(prefix))
    {
        return Vec::new();
    }
    let masked = mask_comments_and_literals(source);
    let mut violations = Vec::new();
    for (line_index, line) in masked.lines().enumerate() {
        let compact: String = line
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        let uses_keyword = identifier_words(line)
            .iter()
            .any(|(_, word)| *word == "unsafe");
        let allows_lint = compact.contains("allow(unsafe_code");
        if uses_keyword || allows_lint {
            violations.push(Violation {
                path: relative_path.to_owned(),
                line_number: line_index + 1,
                rule: RULE_NAME,
                detail: "only the platform paths in repository_rules.rs may use unsafe".to_owned(),
            });
        }
    }
    violations
}

#[cfg(test)]
mod tests {
    use super::check_rust_source;

    const ALLOWED: &[&str] = &["products/provider-macos-windows/"];

    #[test]
    fn unsafe_block_in_the_registry_is_reported_with_its_line() {
        let planted = "fn read() {\n    unsafe { core::hint::unreachable_unchecked() }\n}\n";
        let found = check_rust_source(
            "products/tfiid/crates/registry/src/lib.rs",
            planted,
            ALLOWED,
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line_number, 2);
    }

    #[test]
    fn allowing_the_unsafe_code_lint_outside_the_allowlist_is_reported() {
        let planted = "#![allow(unsafe_code)]\n";
        let found = check_rust_source("products/tfii-cli/src/main.rs", planted, ALLOWED);
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn unsafe_under_an_allowed_prefix_is_accepted() {
        let source = "fn call() { unsafe { do_it() } }\n";
        let found = check_rust_source(
            "products/provider-macos-windows/src/main.rs",
            source,
            ALLOWED,
        );
        assert_eq!(found, Vec::<crate::violation::Violation>::new());
    }

    #[test]
    fn the_word_in_comments_strings_and_longer_identifiers_is_ignored() {
        let source = "// unsafe is discussed here\nlet text = \"unsafe\";\nlet unsafe_count = 0;\n";
        let found = check_rust_source("products/tfii-cli/src/main.rs", source, ALLOWED);
        assert_eq!(found, Vec::<crate::violation::Violation>::new());
    }
}
