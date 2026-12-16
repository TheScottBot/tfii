//! Section 3: no language writes protocol types by hand. Each generated file
//! is regenerated and compared with the committed copy, so a hand edit fails.

use crate::violation::Violation;

pub const RULE_NAME: &str = "generated file differs from its generator";

/// One generated file, and the command (run from the repository root) that
/// writes its expected content to standard output.
pub struct GeneratedFile {
    pub committed_path: &'static str,
    pub generator_command: &'static [&'static str],
}

/// The generated files in the repository.
pub const GENERATED_FILES: &[GeneratedFile] = &[
    // The registered variation sequences, from Unicode's vendored data (T29).
    GeneratedFile {
        committed_path: "shared/rust/tfii-displayable-text/src/variation_sequences.rs",
        generator_command: &[
            "cargo",
            "run",
            "--quiet",
            "--package",
            "tfii-displayable-text",
            "--example",
            "generate_variation_sequences",
        ],
    },
    GeneratedFile {
        committed_path: "shared/rust/tfii-protocol/src/generated.rs",
        generator_command: &["cargo", "run", "--quiet", "--package", "tfii-rust-codegen"],
    },
    // Its generator formats with swift format, so this check runs on macOS.
    GeneratedFile {
        committed_path: "products/tfii-panel/Sources/TfiiProtocol/Generated.swift",
        generator_command: &["cargo", "run", "--quiet", "--package", "tfii-swift-codegen"],
    },
    // The Windows panel's C#; its generator writes the finished layout and
    // runs no formatter, so this check needs no .NET and runs everywhere.
    GeneratedFile {
        committed_path: "products/tfii-panel-windows/src/Tfii.Protocol/Generated.cs",
        generator_command: &[
            "cargo",
            "run",
            "--quiet",
            "--package",
            "tfii-csharp-codegen",
        ],
    },
    // The browser extension's types, validators and bridge values; their
    // generator runs on Node.js with the packages pnpm installs.
    GeneratedFile {
        committed_path: "products/browser-bridge/extension/src/generated/protocol.ts",
        generator_command: &[
            "node",
            "products/browser-bridge/extension/scripts/generate.mjs",
            "protocol-types",
        ],
    },
    GeneratedFile {
        committed_path: "products/browser-bridge/extension/src/generated/protocol-validators.ts",
        generator_command: &[
            "node",
            "products/browser-bridge/extension/scripts/generate.mjs",
            "protocol-validators",
        ],
    },
    GeneratedFile {
        committed_path: "products/browser-bridge/extension/src/generated/bridge-values.ts",
        generator_command: &[
            "node",
            "products/browser-bridge/extension/scripts/generate.mjs",
            "bridge-values",
        ],
    },
];

/// What to report when a generator does not succeed: its path, and what it
/// wrote to standard error, which says why.
#[must_use]
pub fn generator_failure(committed_path: &str, standard_error: &[u8]) -> String {
    format!(
        "the generator for {committed_path} failed: {}",
        String::from_utf8_lossy(standard_error).trim_end()
    )
}

#[must_use]
pub fn compare(committed_path: &str, committed: &str, regenerated: &str) -> Option<Violation> {
    if committed == regenerated {
        return None;
    }
    let mut committed_lines = committed.lines();
    let mut regenerated_lines = regenerated.lines();
    let mut line_number = 1;
    // When every line matches, the files differ only in a final line break,
    // which is reported just past the last line.
    loop {
        match (committed_lines.next(), regenerated_lines.next()) {
            (None, None) => break,
            (committed_line, regenerated_line) if committed_line != regenerated_line => break,
            _ => line_number += 1,
        }
    }
    Some(Violation {
        path: committed_path.to_owned(),
        line_number,
        rule: RULE_NAME,
        detail: "regenerate it rather than editing it by hand".to_owned(),
    })
}

/// The duplicate code detector's configuration, from the repository root.
pub const DUPLICATE_CODE_CONFIGURATION: &str = ".jscpd.json";

/// Generated code repeats itself by design, so the duplicate code detector
/// must skip every generated file, and only those. Its configuration is JSON
/// that `jscpd` reads, so the list is checked here rather than shared.
#[must_use]
pub fn check_duplicate_code_exclusions(
    configuration: &serde_json::Value,
    generated_paths: &[&str],
) -> Vec<Violation> {
    // Glob patterns skip build output; a plain path names a single file.
    let skipped_files: Vec<&str> = configuration
        .get("ignore")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .filter(|pattern| !pattern.contains('*'))
        .collect();
    let report = |detail: String| Violation {
        path: DUPLICATE_CODE_CONFIGURATION.to_owned(),
        line_number: 0,
        rule: RULE_NAME,
        detail,
    };
    let unskipped = generated_paths
        .iter()
        .filter(|generated| !skipped_files.contains(generated))
        .map(|generated| report(format!("add the generated file {generated} to ignore")));
    let not_generated = skipped_files
        .iter()
        .filter(|skipped| !generated_paths.contains(skipped))
        .map(|skipped| {
            report(format!(
                "{skipped} is skipped but not generated; remove it from ignore"
            ))
        });
    unskipped.chain(not_generated).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{check_duplicate_code_exclusions, compare, generator_failure};

    #[test]
    fn a_generated_file_the_duplicate_detector_still_scans_is_reported() {
        let configuration = json!({"ignore": ["**/target/**"]});
        let found = check_duplicate_code_exclusions(&configuration, &["shared/generated.rs"]);
        assert_eq!(found.len(), 1);
        assert!(found[0].detail.contains("shared/generated.rs"));
    }

    #[test]
    fn a_skipped_file_that_is_not_generated_is_reported() {
        let configuration = json!({"ignore": ["**/target/**", "products/handwritten.rs"]});
        let found = check_duplicate_code_exclusions(&configuration, &[]);
        assert_eq!(found.len(), 1);
        assert!(found[0].detail.contains("products/handwritten.rs"));
    }

    #[test]
    fn exactly_the_generated_files_skipped_is_accepted() {
        let configuration = json!({"ignore": ["**/target/**", "shared/generated.rs"]});
        let found = check_duplicate_code_exclusions(&configuration, &["shared/generated.rs"]);
        assert_eq!(found, Vec::new());
    }

    #[test]
    fn a_hand_edit_to_a_generated_file_is_reported_at_the_first_differing_line() {
        let regenerated = "pub struct Thing {\n    pub title: String,\n}\n";
        let hand_edited = "pub struct Thing {\n    pub title: String,\n    pub extra: u8,\n}\n";
        let found = compare(
            "shared/rust/tfii-protocol/src/generated.rs",
            hand_edited,
            regenerated,
        );
        assert_eq!(found.map(|violation| violation.line_number), Some(3));
    }

    #[test]
    fn a_failed_generator_is_reported_with_what_it_said() {
        let reported = generator_failure(
            "products/x/generated.ts",
            b"Error: Cannot find package 'ajv'\n",
        );
        assert!(reported.contains("products/x/generated.ts"), "{reported}");
        assert!(reported.contains("Cannot find package 'ajv'"), "{reported}");
    }

    #[test]
    fn identical_content_is_accepted() {
        assert!(compare("generated.rs", "same\n", "same\n").is_none());
    }
}
