//! Datum 0.8 over every tracked text file: no en or em dash, no run of two or
//! more hyphens outside a table separator row or a command line flag, and
//! United Kingdom spelling in prose.

use crate::rust_source_lexer::comment_text;
use crate::violation::Violation;

pub const DASH_RULE: &str = "en or em dash";
pub const HYPHEN_RUN_RULE: &str = "hyphen run";
pub const SPELLING_RULE: &str = "United States spelling";

#[must_use]
pub fn scan_text_file(
    relative_path: &str,
    contents: &str,
    spellings: &[(&str, &str)],
) -> Vec<Violation> {
    let prose_kind = ProseKind::for_path(relative_path);
    // Rust comments are found by the lexer, so a string holding two slashes
    // is not mistaken for one.
    let rust_comment_lines: Vec<String> = match prose_kind {
        ProseKind::RustComments => comment_text(contents).lines().map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    let mut violations = Vec::new();
    let mut inside_fence = false;
    for (line_index, line) in contents.lines().enumerate() {
        let report = |rule: &'static str, detail: String| Violation {
            path: relative_path.to_owned(),
            line_number: line_index + 1,
            rule,
            detail,
        };
        if line.contains(['\u{2013}', '\u{2014}']) {
            violations.push(report(
                DASH_RULE,
                "use a comma, colon, semicolon or parentheses".to_owned(),
            ));
        }
        let code_ranges = match prose_kind {
            ProseKind::Markdown if inside_fence || line.trim_start().starts_with("```") => {
                let whole_line = 0..line.len();
                vec![whole_line]
            }
            ProseKind::Markdown => markdown_code_span_ranges(line),
            // A configuration or script line is code up to its comment.
            ProseKind::HashComments => {
                let comment_start = hash_comment_text(line)
                    .map_or(line.len(), |comment| line.len() - comment.len() - 1);
                let code_part = 0..comment_start;
                vec![code_part]
            }
            _ => Vec::new(),
        };
        for _ in hyphen_run_offsets(line, &code_ranges) {
            violations.push(report(
                HYPHEN_RUN_RULE,
                "a run of hyphens reads as a mangled dash".to_owned(),
            ));
        }
        let prose = match prose_kind {
            ProseKind::Markdown => {
                let trimmed = line.trim_start();
                if trimmed.starts_with("```") {
                    inside_fence = !inside_fence;
                    None
                } else if inside_fence || trimmed.starts_with('>') {
                    None
                } else {
                    Some(line)
                }
            }
            ProseKind::RustComments => rust_comment_lines.get(line_index).map(String::as_str),
            ProseKind::SlashComments => slash_comment_text(line),
            ProseKind::HashComments => hash_comment_text(line),
            ProseKind::NoProse => None,
        };
        let Some(prose) = prose else { continue };
        let own_words = remove_code_quotations_and_link_targets(prose);
        for word in own_words.split(|character: char| !character.is_alphabetic()) {
            if let Some((_, united_kingdom_form)) = spellings
                .iter()
                .find(|(united_states_form, _)| word.eq_ignore_ascii_case(united_states_form))
            {
                violations.push(report(
                    SPELLING_RULE,
                    format!("{word}: write {united_kingdom_form}"),
                ));
            }
        }
    }
    violations
}

/// Where a file's own prose lives, decided by its extension. Code itself is
/// exempt from spelling, because its names follow the interfaces it uses.
enum ProseKind {
    Markdown,
    RustComments,
    SlashComments,
    HashComments,
    NoProse,
}

impl ProseKind {
    fn for_path(relative_path: &str) -> Self {
        let extension = relative_path.rsplit(['/', '.']).next().unwrap_or("");
        match extension {
            "md" => Self::Markdown,
            "rs" => Self::RustComments,
            "swift" | "ts" | "js" | "mjs" | "cjs" | "cs" => Self::SlashComments,
            "toml" | "yml" | "yaml" | "sh" | "gitignore" => Self::HashComments,
            _ => Self::NoProse,
        }
    }
}

fn is_table_separator_row(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with('|') && trimmed.chars().all(|character| "|-: ".contains(character))
}

/// Byte ranges of the inline code spans in one line of Markdown.
fn markdown_code_span_ranges(line: &str) -> Vec<std::ops::Range<usize>> {
    let backtick_offsets: Vec<usize> = line
        .char_indices()
        .filter(|(_, character)| *character == '`')
        .map(|(offset, _)| offset)
        .collect();
    backtick_offsets
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[opening, closing]| *opening..*closing)
        .collect()
}

/// Byte offsets of every hyphen run breaching datum 0.8. A Markdown table
/// separator row and a command line flag token are its only exemptions. In
/// code, any two hyphen token counts as a flag token, including the bare end
/// of options marker and a flag pattern such as one with a named field.
fn hyphen_run_offsets(line: &str, code_ranges: &[std::ops::Range<usize>]) -> Vec<usize> {
    if is_table_separator_row(line) {
        return Vec::new();
    }
    let characters: Vec<(usize, char)> = line.char_indices().collect();
    let mut offsets = Vec::new();
    let mut position = 0;
    while position < characters.len() {
        if characters[position].1 != '-' {
            position += 1;
            continue;
        }
        let run_start = position;
        while position < characters.len() && characters[position].1 == '-' {
            position += 1;
        }
        let run_length = position - run_start;
        let starts_token = run_start == 0
            || characters[run_start - 1].1.is_whitespace()
            || "`\"'([=".contains(characters[run_start - 1].1);
        let followed_by_flag_name = characters
            .get(position)
            .is_some_and(|(_, character)| character.is_ascii_alphanumeric());
        let inside_code = code_ranges
            .iter()
            .any(|range| range.contains(&characters[run_start].0));
        let is_flag = run_length == 2 && starts_token && (followed_by_flag_name || inside_code);
        if run_length >= 2 && !is_flag {
            offsets.push(characters[run_start].0);
        }
    }
    offsets
}

/// The text after a `//` comment marker. A marker preceded by a colon is the
/// middle of a URL, not a comment.
fn slash_comment_text(line: &str) -> Option<&str> {
    let mut search_from = 0;
    while let Some(found) = line[search_from..].find("//") {
        let marker = search_from + found;
        if !line[..marker].ends_with(':') {
            return Some(&line[marker + 2..]);
        }
        search_from = marker + 2;
    }
    None
}

/// The text after a `#` that starts a line or follows whitespace.
fn hash_comment_text(line: &str) -> Option<&str> {
    line.char_indices()
        .find(|(offset, character)| {
            *character == '#' && (*offset == 0 || line[..*offset].ends_with(char::is_whitespace))
        })
        .map(|(offset, _)| &line[offset + 1..])
}

/// Removes code spans, quotations and Markdown link targets: they reproduce
/// someone else's text or a name, which keeps its own spelling.
fn remove_code_quotations_and_link_targets(prose: &str) -> String {
    let mut own_words = String::with_capacity(prose.len());
    let mut closing_marker: Option<char> = None;
    let mut previous = ' ';
    for character in prose.chars() {
        match closing_marker {
            Some(marker) if character == marker => closing_marker = None,
            Some(_) => {}
            None => match character {
                '`' | '"' => closing_marker = Some(character),
                '\u{201c}' => closing_marker = Some('\u{201d}'),
                '(' if previous == ']' => closing_marker = Some(')'),
                _ => own_words.push(character),
            },
        }
        previous = character;
    }
    own_words
}

#[cfg(test)]
mod tests {
    use super::{DASH_RULE, HYPHEN_RUN_RULE, SPELLING_RULE, scan_text_file};

    const SPELLINGS: &[(&str, &str)] = &[("color", "colour"), ("behavior", "behaviour")];

    fn rules_found(path: &str, contents: &str) -> Vec<&'static str> {
        scan_text_file(path, contents, SPELLINGS)
            .into_iter()
            .map(|violation| violation.rule)
            .collect()
    }

    #[test]
    fn an_en_dash_is_reported() {
        assert_eq!(
            rules_found("README.md", "one \u{2013} two\n"),
            vec![DASH_RULE]
        );
    }

    #[test]
    fn an_em_dash_in_a_comment_is_reported() {
        assert_eq!(
            rules_found("src/lib.rs", "// one \u{2014} two\n"),
            vec![DASH_RULE]
        );
    }

    // Hyphen runs in this file's test data are built from parts, so the scan
    // does not find the planted violations in its own source.
    fn hyphens(count: usize) -> String {
        "-".repeat(count)
    }

    #[test]
    fn double_and_triple_hyphens_in_prose_are_reported() {
        let contents = format!("one {} two\n{}\n", hyphens(2), hyphens(3));
        assert_eq!(
            rules_found("README.md", &contents),
            vec![HYPHEN_RUN_RULE, HYPHEN_RUN_RULE]
        );
    }

    #[test]
    fn table_separator_rows_and_flags_are_accepted() {
        let separator = format!("|{0}|:{0}:|", hyphens(3));
        let flags = format!("Run `cargo fmt {0}check` or {0}all-targets.", hyphens(2));
        let contents = format!("| a | b |\n{separator}\n{flags}\n");
        assert_eq!(rules_found("README.md", &contents), Vec::<&str>::new());
    }

    #[test]
    fn a_bare_end_of_options_marker_and_flag_patterns_in_markdown_code_are_accepted() {
        let contents = format!(
            "`cargo clippy {0} -D warnings` and `{0}<switch>=value`\n",
            hyphens(2)
        );
        assert_eq!(rules_found("README.md", &contents), Vec::<&str>::new());
    }

    #[test]
    fn an_end_of_options_marker_in_configuration_code_is_accepted_but_not_in_its_comments() {
        let command = format!(
            "      - run: cargo fuzz run decode_line {} -runs=1\n",
            hyphens(2)
        );
        assert_eq!(
            rules_found(".github/workflows/ci.yml", &command),
            Vec::<&str>::new()
        );
        let comment = format!("# one {} two\n", hyphens(2));
        assert_eq!(
            rules_found(".github/workflows/ci.yml", &comment),
            vec![HYPHEN_RUN_RULE]
        );
    }

    #[test]
    fn a_long_hyphen_run_in_markdown_code_is_still_reported() {
        let contents = format!("`+{}+`\n", hyphens(5));
        assert_eq!(rules_found("README.md", &contents), vec![HYPHEN_RUN_RULE]);
    }

    #[test]
    fn a_rust_string_that_looks_like_a_comment_is_not_prose() {
        assert_eq!(
            rules_found("src/lib.rs", "let text = \"// the color\";\n"),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn united_states_spelling_in_markdown_prose_is_reported() {
        let found = scan_text_file("README.md", "The Color is set.\n", SPELLINGS);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].rule, SPELLING_RULE);
        assert!(found[0].detail.contains("colour"));
    }

    #[test]
    fn united_states_spelling_in_a_rust_comment_is_reported_but_not_in_code() {
        assert_eq!(
            rules_found("src/lib.rs", "let color = 1; // the behavior\n"),
            vec![SPELLING_RULE]
        );
    }

    #[test]
    fn code_spans_fences_quotations_and_block_quotes_keep_their_original_spelling() {
        let contents = "Use `color` here.\n```\ncolor\n```\nApple writes \"color\".\n> behavior\n";
        assert_eq!(rules_found("README.md", contents), Vec::<&str>::new());
    }

    #[test]
    fn hash_comments_in_configuration_are_scanned_for_spelling() {
        assert_eq!(
            rules_found("Cargo.toml", "name = \"x\" # the color\n"),
            vec![SPELLING_RULE]
        );
    }

    #[test]
    fn urls_in_comments_are_not_mistaken_for_comment_markers() {
        assert_eq!(
            rules_found("src/lib.rs", "let link = \"https://example.com/color\";\n"),
            Vec::<&str>::new()
        );
    }
}
