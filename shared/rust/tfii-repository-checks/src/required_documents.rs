//! Datum Part 2: the repository, `shared/` and every product directory carry
//! the documents that are always required.

use std::collections::BTreeSet;

use crate::violation::Violation;

pub const RULE_NAME: &str = "required document";

/// The documents the datum's Part 2 marks always.
pub const ALWAYS_REQUIRED: &[&str] = &[
    "docs/SPECIFICATION.md",
    "README.md",
    "TESTING.md",
    "IMPLEMENTATION_DEVIATIONS.md",
    "CHANGELOG.md",
    "LICENSE",
    "docs/evaluation/ACTUAL_CONTRACT_EVALUATION.md",
];

const PRODUCTS_PREFIX: &str = "products/";

/// Takes every tracked file's relative path. The products are found from the
/// paths, so a new one is checked from its first file.
#[must_use]
pub fn find_missing(relative_paths: &[String]) -> Vec<Violation> {
    let tracked: BTreeSet<&str> = relative_paths.iter().map(String::as_str).collect();
    let mut holder_prefixes = BTreeSet::from([String::new(), "shared/".to_owned()]);
    for relative_path in relative_paths {
        if let Some((product, _)) = relative_path
            .strip_prefix(PRODUCTS_PREFIX)
            .and_then(|within_products| within_products.split_once('/'))
        {
            holder_prefixes.insert(format!("{PRODUCTS_PREFIX}{product}/"));
        }
    }
    holder_prefixes
        .iter()
        .flat_map(|holder_prefix| {
            ALWAYS_REQUIRED
                .iter()
                .map(move |document| format!("{holder_prefix}{document}"))
        })
        .filter(|required_path| !tracked.contains(required_path.as_str()))
        .map(|required_path| Violation {
            path: required_path,
            line_number: 0,
            rule: RULE_NAME,
            detail: "is missing; the datum's Part 2 always requires it".to_owned(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{ALWAYS_REQUIRED, find_missing};

    fn complete_tree() -> Vec<String> {
        ["", "shared/", "products/tfiid/"]
            .iter()
            .flat_map(|holder_prefix| {
                ALWAYS_REQUIRED
                    .iter()
                    .map(move |document| format!("{holder_prefix}{document}"))
            })
            .collect()
    }

    fn missing_paths(relative_paths: &[String]) -> Vec<String> {
        find_missing(relative_paths)
            .into_iter()
            .map(|violation| violation.path)
            .collect()
    }

    #[test]
    fn a_complete_tree_is_accepted() {
        assert_eq!(missing_paths(&complete_tree()), Vec::<String>::new());
    }

    #[test]
    fn each_missing_document_is_named() {
        for removed in complete_tree() {
            // A product with one file left is still a product.
            let mut relative_paths = complete_tree();
            relative_paths.retain(|relative_path| *relative_path != removed);
            assert_eq!(missing_paths(&relative_paths), vec![removed]);
        }
    }

    #[test]
    fn a_new_product_needs_them_all_from_its_first_file() {
        let mut relative_paths = complete_tree();
        relative_paths.push("products/new-product/src/main.rs".to_owned());
        let expected: Vec<String> = ALWAYS_REQUIRED
            .iter()
            .map(|document| format!("products/new-product/{document}"))
            .collect();
        assert_eq!(missing_paths(&relative_paths), expected);
    }
}
