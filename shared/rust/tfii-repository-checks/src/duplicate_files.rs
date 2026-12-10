//! Datum Module B: no file appears twice with the same name and the same
//! content. What more than one product needs lives once, in `shared/`.

use std::collections::HashMap;

use crate::violation::Violation;

pub const RULE_NAME: &str = "duplicate file";

/// Takes every tracked file as its relative path and bytes.
#[must_use]
pub fn find_duplicates(files: &[(String, Vec<u8>)], exempt_file_names: &[&str]) -> Vec<Violation> {
    let mut first_path_by_name_and_content: HashMap<(&str, &[u8]), &str> = HashMap::new();
    let mut violations = Vec::new();
    for (relative_path, contents) in files {
        let file_name = relative_path.rsplit('/').next().unwrap_or(relative_path);
        // An empty file carries no content to duplicate.
        if contents.is_empty() || exempt_file_names.contains(&file_name) {
            continue;
        }
        match first_path_by_name_and_content.get(&(file_name, contents.as_slice())) {
            Some(first_path) => violations.push(Violation {
                path: relative_path.clone(),
                line_number: 0,
                rule: RULE_NAME,
                detail: format!("same name and content as {first_path}; keep one copy in shared/"),
            }),
            None => {
                first_path_by_name_and_content
                    .insert((file_name, contents.as_slice()), relative_path);
            }
        }
    }
    violations
}

#[cfg(test)]
mod tests {
    use super::find_duplicates;

    fn file(path: &str, contents: &str) -> (String, Vec<u8>) {
        (path.to_owned(), contents.as_bytes().to_vec())
    }

    #[test]
    fn same_name_and_content_in_two_products_is_reported() {
        let files = vec![
            file("products/tfiid/codec.rs", "shared logic"),
            file("products/tfii-cli/codec.rs", "shared logic"),
        ];
        assert_eq!(find_duplicates(&files, &[]).len(), 1);
    }

    #[test]
    fn same_name_with_different_content_is_accepted() {
        let files = vec![
            file("products/tfiid/README.md", "daemon"),
            file("products/tfii-cli/README.md", "cli"),
        ];
        assert_eq!(
            find_duplicates(&files, &[]),
            Vec::<crate::violation::Violation>::new()
        );
    }

    #[test]
    fn exempt_names_and_empty_files_are_accepted() {
        let files = vec![
            file("one/LICENSE", "same"),
            file("two/LICENSE", "same"),
            file("one/.keep", ""),
            file("two/.keep", ""),
        ];
        assert_eq!(
            find_duplicates(&files, &["LICENSE"]),
            Vec::<crate::violation::Violation>::new()
        );
    }
}
