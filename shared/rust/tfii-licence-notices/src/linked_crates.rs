//! Which crates end up in a program, read from `cargo tree`. It resolves the
//! features as the build of the same packages does, which `cargo metadata`
//! does not.

use std::collections::BTreeSet;

/// A crate from a registry, by the name and version that `cargo tree` prints.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LinkedCrate {
    pub name: String,
    pub version: String,
}

/// The arguments of the `cargo tree` whose output `parse_cargo_tree` reads.
#[must_use]
pub fn cargo_tree_arguments(target: &str, packages: &[&str]) -> Vec<String> {
    let mut arguments: Vec<String> = [
        "tree",
        "--locked",
        "--edges",
        "normal",
        "--prefix",
        "depth",
        "--no-dedupe",
        "--format",
        " {p}",
        "--target",
        target,
    ]
    .map(str::to_owned)
    .to_vec();
    for package in packages {
        arguments.extend(["--package".to_owned(), (*package).to_owned()]);
    }
    arguments
}

/// Every crate of the tree but procedural macros and what only they use: those
/// run in the compiler, and none of their code is in the program.
///
/// # Errors
///
/// Returns the first line that is not a depth, a name and a version.
pub fn parse_cargo_tree(tree: &str) -> Result<BTreeSet<LinkedCrate>, String> {
    let mut linked_crates = BTreeSet::new();
    let mut depth_of_macro: Option<usize> = None;
    for line in tree.lines().filter(|line| !line.trim().is_empty()) {
        let unexpected = || format!("cargo tree printed a line that is not expected: {line}");
        let (depth, package) = line.split_once(' ').ok_or_else(unexpected)?;
        let depth: usize = depth.parse().map_err(|_| unexpected())?;
        if depth_of_macro.is_some_and(|macro_depth| depth > macro_depth) {
            continue;
        }
        depth_of_macro = None;
        if package.contains(" (proc-macro)") {
            depth_of_macro = Some(depth);
            continue;
        }
        let mut words = package.split(' ');
        let (Some(name), Some(version)) = (words.next(), words.next()) else {
            return Err(unexpected());
        };
        let version = version.strip_prefix('v').ok_or_else(unexpected)?;
        linked_crates.insert(LinkedCrate {
            name: name.to_owned(),
            version: version.to_owned(),
        });
    }
    if linked_crates.is_empty() {
        return Err("cargo tree named no crate".to_owned());
    }
    Ok(linked_crates)
}

#[cfg(test)]
mod tests {
    use super::{LinkedCrate, cargo_tree_arguments, parse_cargo_tree};

    fn names(tree: &str) -> Vec<String> {
        parse_cargo_tree(tree)
            .expect("the tree is right")
            .into_iter()
            .map(|LinkedCrate { name, version }| format!("{name} {version}"))
            .collect()
    }

    #[test]
    fn a_macro_and_what_only_it_uses_are_left_out() {
        let tree = "0 tfiid v0.3.0 (/a folder/tfiid)\n\
                    1 serde v1.0.2\n\
                    2 serde_derive v1.0.2 (proc-macro)\n\
                    3 syn v3.0.0\n\
                    4 unicode-ident v1.0.0\n\
                    2 serde_core v1.0.2\n\
                    \n\
                    0 tfii-cli v0.3.0 (/a folder/tfii-cli)\n\
                    1 itoa v1.0.0\n";
        assert_eq!(
            names(tree),
            [
                "itoa 1.0.0",
                "serde 1.0.2",
                "serde_core 1.0.2",
                "tfii-cli 0.3.0",
                "tfiid 0.3.0"
            ]
        );
    }

    #[test]
    fn a_crate_both_a_macro_and_the_program_use_is_kept() {
        let tree = "0 tfiid v0.3.0 (/tfiid)\n\
                    1 derive v1.0.0 (proc-macro)\n\
                    2 memchr v2.0.0\n\
                    1 memchr v2.0.0\n";
        assert_eq!(names(tree), ["memchr 2.0.0", "tfiid 0.3.0"]);
    }

    #[test]
    fn two_versions_of_a_crate_are_both_kept() {
        let tree = "0 tfiid v0.3.0 (/tfiid)\n1 png v0.1.0\n1 png v0.2.0\n";
        assert_eq!(names(tree), ["png 0.1.0", "png 0.2.0", "tfiid 0.3.0"]);
    }

    #[test]
    fn anything_else_is_an_error() {
        for tree in ["", "tfiid v0.3.0", "0 tfiid", "0 tfiid 0.3.0", "x y vz"] {
            assert!(parse_cargo_tree(tree).is_err(), "{tree}");
        }
    }

    #[test]
    fn packages_built_together_are_asked_about_together() {
        let arguments = cargo_tree_arguments("aarch64-apple-darwin", &["one", "two"]);
        assert!(arguments.ends_with(&["--package", "one", "--package", "two"].map(str::to_owned)));
    }
}
