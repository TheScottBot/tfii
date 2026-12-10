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

/// The generated files in the repository. Empty until WE2 adds the first
/// generator; this check's unit tests prove it against planted content.
pub const GENERATED_FILES: &[GeneratedFile] = &[];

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

#[cfg(test)]
mod tests {
    use super::compare;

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
    fn identical_content_is_accepted() {
        assert!(compare("generated.rs", "same\n", "same\n").is_none());
    }
}
