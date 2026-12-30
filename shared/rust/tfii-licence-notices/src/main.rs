//! Prints the licences of every crate linked into the programs of a release.
//!
//! Run from the repository root, with a target and then each set of packages
//! that one `cargo build` builds, its names divided by spaces:
//!     tfii-licence-notices aarch64-apple-darwin "tfiid tfii-cli" tfii-drawn-panel-ffi
//! It fails, naming each, for a crate whose licence text is not known.

use std::collections::BTreeSet;
use std::process::{Command, ExitCode};

use tfii_licence_notices::linked_crates::{cargo_tree_arguments, parse_cargo_tree};
use tfii_licence_notices::notices::{gather_notices, write_document};
use tfii_licence_notices::reviewed_texts::REVIEWED_TEXTS;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let Some((target, package_sets)) = arguments
        .split_first()
        .filter(|(_, package_sets)| !package_sets.is_empty())
    else {
        eprintln!("usage: tfii-licence-notices TARGET PACKAGES...");
        return ExitCode::from(2);
    };
    match document_for(target, package_sets) {
        Ok(document) => {
            print!("{document}");
            ExitCode::SUCCESS
        }
        Err(failure) => {
            for line in failure.lines() {
                eprintln!("tfii-licence-notices: {line}");
            }
            ExitCode::FAILURE
        }
    }
}

fn document_for(target: &str, package_sets: &[String]) -> Result<String, String> {
    let mut linked_crates = BTreeSet::new();
    for package_set in package_sets {
        let packages: Vec<&str> = package_set.split_whitespace().collect();
        let tree = cargo_output(&cargo_tree_arguments(target, &packages))?;
        linked_crates.extend(parse_cargo_tree(&tree)?);
    }
    let metadata = cargo_output(
        &[
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--filter-platform",
            target,
        ]
        .map(str::to_owned),
    )?;
    let metadata = serde_json::from_str(&metadata)
        .map_err(|parse_error| format!("cargo metadata output is not JSON: {parse_error}"))?;
    let notices = gather_notices(&linked_crates, &metadata, REVIEWED_TEXTS)?;
    Ok(write_document(&notices))
}

fn cargo_output(arguments: &[String]) -> Result<String, String> {
    let subcommand = arguments.first().map_or("", String::as_str);
    let cargo_result = Command::new("cargo")
        .args(arguments)
        .output()
        .map_err(|launch_error| format!("cannot start cargo: {launch_error}"))?;
    if !cargo_result.status.success() {
        return Err(format!(
            "cargo {subcommand} failed: {}",
            String::from_utf8_lossy(&cargo_result.stderr)
        ));
    }
    String::from_utf8(cargo_result.stdout)
        .map_err(|_| format!("cargo {subcommand} printed text that is not UTF-8"))
}
