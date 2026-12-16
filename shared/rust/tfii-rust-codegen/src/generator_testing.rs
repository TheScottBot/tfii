//! What the tests of every generator share: a small schema holding one of
//! each shape, and assertions that ignore layout. Each generator's tests
//! extend the schema for the shapes only they cover.

use serde_json::Value;

/// A small schema with one definition of each shape a generator supports.
///
/// # Panics
///
/// Never: the schema is a committed file that parses.
#[must_use]
pub fn small_schema() -> Value {
    serde_json::from_str(include_str!("../testdata/small-schema.json"))
        .expect("the small schema is JSON")
}

/// `text` without whitespace, so assertions do not depend on line breaks
/// and indentation, which a formatter or a generator's layout decides.
#[must_use]
pub fn without_whitespace(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_whitespace())
        .collect()
}

/// Asserts that `generated` holds every fragment, whitespace aside.
///
/// # Panics
///
/// When a fragment is missing, naming it.
pub fn assert_contains_all(generated: &str, expected_fragments: &[&str]) {
    let compact_source = without_whitespace(generated);
    for fragment in expected_fragments {
        assert!(
            compact_source.contains(&without_whitespace(fragment)),
            "missing {fragment} in {compact_source}"
        );
    }
}
