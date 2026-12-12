//! The commit message rules for trunk based work on `main` (T15): a
//! Conventional Commits title with a scope that is never left out, a blank
//! line, a body saying what changed, and no attribution line.
//!
//! The title is `type(scope): summary`, or `type(scope)!: summary` for a
//! breaking change. The type is one of [`COMMIT_TYPES`]. The scope is one
//! word of lower case ASCII letters, digits and hyphens, starting with a
//! letter, so scopes read alike in `git log` and name a part of the tree
//! rather than a sentence. The title holds at most [`TITLE_CHARACTER_LIMIT`]
//! characters, the width git's own tools and most terminals show unwrapped.
//! The body needs at least one letter or digit.
//!
//! A draft, the file the commit-msg hook is given, loses its comment lines
//! and everything from git's exact scissors line on, because git strips them
//! before recording. A recorded message is checked word for word, because
//! `git commit -m` and `git commit -F` keep such lines in the commit.
//!
//! Titles in the exact forms git writes for merges, reverts and reapplies are
//! spared the title and body rules, so no git operation is blocked. Autosquash
//! titles pass as drafts, so `git commit --fixup` works locally, but are
//! refused once recorded, so they never reach `main` unsquashed. No message
//! may carry an attribution line.

use crate::violation::Violation;

pub const COMMIT_TYPES: &[&str] = &[
    "feat", "fix", "docs", "test", "build", "ci", "chore", "refactor",
];

pub const TITLE_CHARACTER_LIMIT: usize = 72;

pub const EMPTY_RULE: &str = "empty commit message";
pub const TITLE_FORMAT_RULE: &str = "commit title format";
pub const TYPE_RULE: &str = "commit type";
pub const SCOPE_RULE: &str = "commit scope";
pub const SUMMARY_RULE: &str = "commit summary";
pub const TITLE_LENGTH_RULE: &str = "commit title length";
pub const BODY_SEPARATION_RULE: &str = "commit body separation";
pub const BODY_RULE: &str = "commit body";
pub const ATTRIBUTION_RULE: &str = "attribution line";
pub const AUTOSQUASH_RULE: &str = "autosquash title";

/// Where a message comes from, which decides what git has already removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageSource<'prefix> {
    /// A message file before git cleans it up, as the commit-msg hook sees
    /// it: lines starting with the comment prefix and everything from git's
    /// scissors line on are about to be dropped.
    Draft { comment_prefix: &'prefix str },
    /// A message already recorded in a commit, checked word for word, when
    /// the commit itself is not at hand: titles in git's forms are spared on
    /// their wording alone.
    Recorded,
    /// A message recorded in a commit with this many parents, checked word
    /// for word. A merge title is spared only on a merge commit, and a revert
    /// or reapply title only with git's body line.
    RecordedCommit { parent_count: usize },
}

/// Git's comment prefix when `core.commentChar` is not set.
pub const DEFAULT_COMMENT_PREFIX: &str = "#";

/// Git's scissors line is the comment prefix, a space, then `>8` between two
/// runs of this many hyphens, each run set off by a space.
const SCISSORS_HYPHEN_COUNT: usize = 24;

/// Merge titles git writes, each followed by one or more quoted names and
/// then optionally ` of SOURCE` and ` into BRANCH`.
pub const QUOTED_NAME_MERGE_OPENINGS: &[&str] = &[
    "Merge branch ",
    "Merge branches ",
    "Merge remote-tracking branch ",
    "Merge tag ",
    "Merge commit ",
];

/// The merge title of a pull request: this opening, a number, ` from ` and
/// the source branch.
pub const PULL_REQUEST_MERGE_OPENING: &str = "Merge pull request #";

/// Titles git writes around the quoted title of the commit undone or redone,
/// the quotation ending the title.
pub const QUOTED_TITLE_OPENINGS: &[&str] = &["Revert \"", "Reapply \""];

/// The body line git writes under a revert or reapply title, before the id.
pub const REVERT_BODY_OPENING: &str = "This reverts commit ";

/// Titles `git commit --fixup` and `--squash` write, meant to be squashed
/// away by `git rebase --autosquash` before the commit is shared.
pub const AUTOSQUASH_TITLE_OPENINGS: &[&str] = &["fixup! ", "squash! ", "amend! "];

/// Trailer keys starting with one of these credit co-authorship, and are
/// refused with or without a colon, whatever follows. Compared in lower case.
pub const CO_AUTHOR_KEY_OPENINGS: &[&str] = &["co-author", "coauthor"];

/// Verbs that credit whoever made something, as a trailer key joined to an
/// [`ATTRIBUTION_PREPOSITIONS`] entry by a hyphen, or in prose followed by
/// one. Compared in lower case.
pub const ATTRIBUTION_VERBS: &[&str] = &[
    "generated",
    "written",
    "made",
    "created",
    "authored",
    "built",
    "produced",
    "powered",
    "assisted",
    "helped",
    "suggested",
    "developed",
];

pub const ATTRIBUTION_PREPOSITIONS: &[&str] = &["by", "with", "using"];

/// A further attribution trailer key, refused when its value names an
/// assistant.
pub const HELP_TRAILER_KEY: &str = "with-help-from";

/// A trailer key with this opening declares assistance, and is refused
/// whatever its value.
pub const AI_TRAILER_KEY_OPENING: &str = "ai-";

/// Words allowed between an attribution verb's preposition and the name.
pub const ATTRIBUTION_FILLER_WORDS: &[&str] = &["the", "help", "of", "from", "a", "an"];

/// Phrases refused anywhere, in any case, with look alike hyphens folded.
pub const AI_PHRASES: &[&str] = &[
    "ai assistant",
    "ai-generated",
    "ai-assisted",
    "ai generated",
    "llm-generated",
    "llm-assisted",
];

/// Assistant products and vendors that name nothing else, matched as whole
/// words in any case. `GPT` followed by a digit or a hyphen, `Claude Code`,
/// `language model` and `large language model` count too.
pub const UNAMBIGUOUS_ASSISTANT_NAMES: &[&str] = &[
    "llm",
    "anthropic",
    "chatgpt",
    "openai",
    "copilot",
    "codex",
    "gemini",
    "llama",
    "grok",
    "mistral",
    "deepseek",
    "qwen",
    "windsurf",
    "aider",
];

/// Names that are also ordinary words or people's names. Each counts only
/// when followed by the end of the line, punctuation, a version number or one
/// of [`ASSISTANT_PRODUCT_WORDS`]. In prose it must also be written exactly
/// so, as a name; in an attribution trailer's value any case counts, since a
/// lower case name there cannot be a person's.
pub const AMBIGUOUS_ASSISTANT_NAMES: &[&str] = &[
    "Claude", "Cursor", "Opus", "Sonnet", "Haiku", "Bard", "Devin", "AI",
];

/// Words that, after an ambiguous name, make it an assistant. Compared in
/// lower case.
pub const ASSISTANT_PRODUCT_WORDS: &[&str] = &["code", "desktop", "assistant", "model", "agent"];

/// Assistant vendors' no reply addresses, refused anywhere in a message.
pub const ASSISTANT_VENDOR_ADDRESSES: &[&str] = &["noreply@anthropic.com", "noreply@openai.com"];

/// Characters drawn like a hyphen, read as one so a trailer key cannot hide
/// behind them.
const LOOK_ALIKE_HYPHENS: &[char] = &[
    '\u{2010}', '\u{2011}', '\u{2012}', '\u{2013}', '\u{2014}', '\u{2015}', '\u{2212}', '\u{fe58}',
    '\u{fe63}', '\u{ff0d}',
];

const ROBOT_EMOJI: char = '\u{1F916}';

/// Reports every rule a draft message breaks, with git's default comment
/// prefix. `source_label` names where the message came from and becomes each
/// violation's path; line numbers count every line of the message as given.
#[must_use]
pub fn check_message(source_label: &str, message: &str) -> Vec<Violation> {
    check_message_from(
        source_label,
        message,
        MessageSource::Draft {
            comment_prefix: DEFAULT_COMMENT_PREFIX,
        },
    )
}

/// Reports every rule a message from the given source breaks; see
/// [`MessageSource`].
#[must_use]
pub fn check_message_from(
    source_label: &str,
    message: &str,
    source: MessageSource<'_>,
) -> Vec<Violation> {
    let report = |line_number: usize, rule: &'static str, detail: String| Violation {
        path: source_label.to_owned(),
        line_number,
        rule,
        detail,
    };
    let kept_lines = lines_git_keeps(message, source);
    let Some(title_position) = kept_lines.iter().position(|line| !line.text.is_empty()) else {
        return vec![report(0, EMPTY_RULE, "the message has no title".to_owned())];
    };
    let title = &kept_lines[title_position];
    let following_lines = &kept_lines[title_position + 1..];
    let mut violations = Vec::new();
    let is_autosquash = AUTOSQUASH_TITLE_OPENINGS
        .iter()
        .any(|opening| title.text.starts_with(opening));
    if is_autosquash {
        if matches!(
            source,
            MessageSource::Recorded | MessageSource::RecordedCommit { .. }
        ) {
            violations.push(report(
                title.line_number,
                AUTOSQUASH_RULE,
                "squash this commit with git rebase --autosquash before pushing".to_owned(),
            ));
        }
    } else if !is_spared_git_title(title.text, following_lines, source) {
        for (rule, detail) in title_problems(title.text) {
            violations.push(report(title.line_number, rule, detail));
        }
        let has_body = following_lines.iter().any(|line| {
            line.text.chars().any(char::is_alphanumeric) && !is_attribution_line(line.text)
        });
        if !has_body {
            violations.push(report(
                title.line_number,
                BODY_RULE,
                "add a blank line and a few lines saying what changed".to_owned(),
            ));
        }
        if let Some(second_line) = following_lines.first()
            && !second_line.text.is_empty()
        {
            violations.push(report(
                second_line.line_number,
                BODY_SEPARATION_RULE,
                "leave the line after the title blank".to_owned(),
            ));
        }
    }
    for line in std::iter::once(title).chain(following_lines) {
        if is_attribution_line(line.text) {
            violations.push(report(
                line.line_number,
                ATTRIBUTION_RULE,
                "remove the line: commits carry no attribution".to_owned(),
            ));
        }
    }
    violations.sort_by_key(|violation| violation.line_number);
    violations
}

struct KeptLine<'message> {
    line_number: usize,
    text: &'message str,
}

/// The lines git records, each with its line number in the message as
/// given. Trailing whitespace is dropped because git's cleanup drops it.
fn lines_git_keeps<'message>(
    message: &'message str,
    source: MessageSource<'_>,
) -> Vec<KeptLine<'message>> {
    let numbered_lines = message.lines().enumerate();
    let kept: Vec<(usize, &str)> = match source {
        MessageSource::Recorded | MessageSource::RecordedCommit { .. } => numbered_lines.collect(),
        MessageSource::Draft { comment_prefix } => {
            let comment_prefix = if comment_prefix.is_empty() {
                DEFAULT_COMMENT_PREFIX
            } else {
                comment_prefix
            };
            let hyphens = "-".repeat(SCISSORS_HYPHEN_COUNT);
            let scissors_line = format!("{comment_prefix} {hyphens} >8 {hyphens}");
            numbered_lines
                .take_while(|(_, line)| *line != scissors_line)
                .filter(|(_, line)| !line.starts_with(comment_prefix))
                .collect()
        }
    };
    kept.into_iter()
        .map(|(line_index, line)| KeptLine {
            line_number: line_index + 1,
            text: line.trim_end(),
        })
        .collect()
}

/// A title in a form git writes is spared. With the commit at hand, a merge
/// title must sit on a merge commit, and a revert or reapply title must keep
/// the body line git writes with it, so a hand written look alike is not.
fn is_spared_git_title(
    title: &str,
    following_lines: &[KeptLine<'_>],
    source: MessageSource<'_>,
) -> bool {
    if !is_title_git_writes(title) {
        return false;
    }
    match source {
        MessageSource::Draft { .. } | MessageSource::Recorded => true,
        MessageSource::RecordedCommit { parent_count } if title.starts_with("Merge ") => {
            parent_count >= 2
        }
        MessageSource::RecordedCommit { .. } => following_lines
            .iter()
            .any(|line| is_revert_body_line(line.text)),
    }
}

/// `This reverts commit ID.`, with an abbreviated or full commit id.
fn is_revert_body_line(line: &str) -> bool {
    line.trim()
        .strip_prefix(REVERT_BODY_OPENING)
        .and_then(|commit_id_and_stop| commit_id_and_stop.strip_suffix('.'))
        .is_some_and(|commit_id| {
            (7..=64).contains(&commit_id.len())
                && commit_id
                    .chars()
                    .all(|character| character.is_ascii_hexdigit())
        })
}

/// Whether the title is in one of the exact forms git writes for a merge, a
/// revert or a reapply.
fn is_title_git_writes(title: &str) -> bool {
    if let Some(quoted_title_and_rest) = QUOTED_TITLE_OPENINGS
        .iter()
        .find_map(|opening| title.strip_prefix(opening))
    {
        return quoted_title_and_rest
            .strip_suffix('"')
            .is_some_and(|quoted_title| !quoted_title.is_empty());
    }
    if let Some(number_and_source) = title.strip_prefix(PULL_REQUEST_MERGE_OPENING) {
        return number_and_source
            .split_once(" from ")
            .is_some_and(|(number, source_branch)| {
                !number.is_empty()
                    && number.chars().all(|character| character.is_ascii_digit())
                    && is_single_word(source_branch)
            });
    }
    let Some(remainder) = QUOTED_NAME_MERGE_OPENINGS
        .iter()
        .find_map(|opening| title.strip_prefix(opening))
        .and_then(after_quoted_names)
    else {
        return false;
    };
    let remainder = match remainder.strip_prefix(" of ") {
        Some(source_and_rest) => {
            let source_length = source_and_rest
                .find(char::is_whitespace)
                .unwrap_or(source_and_rest.len());
            if source_length == 0 {
                return false;
            }
            &source_and_rest[source_length..]
        }
        None => remainder,
    };
    remainder.is_empty() || remainder.strip_prefix(" into ").is_some_and(is_single_word)
}

/// Consumes `'name'`, then any further `, 'name'` or ` and 'name'`, and
/// returns what follows.
fn after_quoted_names(text: &str) -> Option<&str> {
    let mut remainder = take_quoted_name(text)?;
    loop {
        let Some(next) = [", ", " and "]
            .iter()
            .find_map(|separator| remainder.strip_prefix(separator))
            .filter(|next| next.starts_with('\''))
        else {
            return Some(remainder);
        };
        remainder = take_quoted_name(next)?;
    }
}

fn take_quoted_name(text: &str) -> Option<&str> {
    let (name, rest) = text.strip_prefix('\'')?.split_once('\'')?;
    (!name.is_empty()).then_some(rest)
}

fn is_single_word(text: &str) -> bool {
    !text.is_empty() && !text.contains(char::is_whitespace)
}

fn title_problems(title: &str) -> Vec<(&'static str, String)> {
    const FORMAT_DETAIL: &str = "write the title as type(scope): summary";
    let Some((head, summary)) = title.split_once(':') else {
        return vec![(TITLE_FORMAT_RULE, FORMAT_DETAIL.to_owned())];
    };
    let head = head.strip_suffix('!').unwrap_or(head);
    let (commit_type, scope) = match head.split_once('(') {
        Some((commit_type, scope_and_parenthesis)) => {
            match scope_and_parenthesis.strip_suffix(')') {
                Some(scope) => (commit_type, Some(scope)),
                None => return vec![(TITLE_FORMAT_RULE, FORMAT_DETAIL.to_owned())],
            }
        }
        None => (head, None),
    };
    let mut problems = Vec::new();
    if !COMMIT_TYPES.contains(&commit_type) {
        problems.push((
            TYPE_RULE,
            format!(
                "`{commit_type}` is not a commit type; use one of {}",
                COMMIT_TYPES.join(", ")
            ),
        ));
    }
    match scope {
        None => problems.push((
            SCOPE_RULE,
            "the scope is required: type(scope): summary".to_owned(),
        )),
        Some(scope) if !is_valid_scope(scope) => problems.push((
            SCOPE_RULE,
            format!(
                "scope `{scope}` must be lower case letters, digits and hyphens, \
                 starting with a letter"
            ),
        )),
        Some(_) => {}
    }
    let summary_is_well_formed = summary
        .strip_prefix(' ')
        .and_then(|words| words.chars().next())
        .is_some_and(|first_character| !first_character.is_whitespace());
    if !summary_is_well_formed {
        problems.push((
            SUMMARY_RULE,
            "follow the colon with one space and a summary".to_owned(),
        ));
    }
    let title_length = title.chars().count();
    if title_length > TITLE_CHARACTER_LIMIT {
        problems.push((
            TITLE_LENGTH_RULE,
            format!(
                "the title has {title_length} characters; the limit is {TITLE_CHARACTER_LIMIT}"
            ),
        ));
    }
    problems
}

fn is_valid_scope(scope: &str) -> bool {
    scope
        .chars()
        .next()
        .is_some_and(|first_character| first_character.is_ascii_lowercase())
        && scope.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
}

/// Whether a line credits co-authorship or an assistant; README.md states
/// the rule. Look alike hyphens count as hyphens, and leading punctuation
/// such as a list marker or a comment sign hides nothing.
fn is_attribution_line(line: &str) -> bool {
    let folded: String = line
        .trim()
        .chars()
        .map(|character| {
            if LOOK_ALIKE_HYPHENS.contains(&character) {
                '-'
            } else {
                character
            }
        })
        .collect();
    let lowered = folded.to_lowercase();
    if lowered.contains(ROBOT_EMOJI)
        || ASSISTANT_VENDOR_ADDRESSES
            .iter()
            .any(|address| lowered.contains(address))
        || AI_PHRASES
            .iter()
            .any(|phrase| contains_as_words(&lowered, phrase))
    {
        return true;
    }
    let opening = folded.trim_start_matches(|character: char| !character.is_alphanumeric());
    let key_length = opening
        .find(|character: char| !(character.is_alphanumeric() || character == '-'))
        .unwrap_or(opening.len());
    let leading_key = opening[..key_length].to_lowercase();
    if CO_AUTHOR_KEY_OPENINGS
        .iter()
        .any(|key_opening| leading_key.starts_with(key_opening))
    {
        return true;
    }
    if let Some(trailer_value) = opening[key_length..].trim_start().strip_prefix(':') {
        if leading_key.starts_with(AI_TRAILER_KEY_OPENING) {
            return true;
        }
        if is_attribution_key(&leading_key) && names_an_assistant(&tokens(trailer_value)) {
            return true;
        }
    }
    credits_an_assistant_in_prose(&tokens(&folded))
}

/// A key such as `Co-developed-with` is an attribution key with `co-` in
/// front.
fn is_attribution_key(lowered_key: &str) -> bool {
    let lowered_key = lowered_key.strip_prefix("co-").unwrap_or(lowered_key);
    lowered_key == HELP_TRAILER_KEY
        || lowered_key
            .split_once('-')
            .is_some_and(|(verb, preposition)| {
                ATTRIBUTION_VERBS.contains(&verb) && ATTRIBUTION_PREPOSITIONS.contains(&preposition)
            })
}

/// Whether `phrase` occurs in `text` with no letter or digit joined to
/// either end.
fn contains_as_words(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(offset, _)| {
        let joined_before = text[..offset]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric);
        let joined_after = text[offset + phrase.len()..]
            .chars()
            .next()
            .is_some_and(char::is_alphanumeric);
        !joined_before && !joined_after
    })
}

/// A word and the characters between it and the next word.
struct Token<'line> {
    word: &'line str,
    separator: &'line str,
}

fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut found = Vec::new();
    let mut remainder = text.trim_start_matches(|character: char| !character.is_alphanumeric());
    while !remainder.is_empty() {
        let word_length = remainder
            .find(|character: char| !character.is_alphanumeric())
            .unwrap_or(remainder.len());
        let (word, after_word) = remainder.split_at(word_length);
        let separator_length = after_word
            .find(char::is_alphanumeric)
            .unwrap_or(after_word.len());
        let (separator, next) = after_word.split_at(separator_length);
        found.push(Token { word, separator });
        remainder = next;
    }
    found
}

/// An attribution verb, a preposition, optional filler, then a name.
fn credits_an_assistant_in_prose(line_tokens: &[Token<'_>]) -> bool {
    (0..line_tokens.len().saturating_sub(1)).any(|verb_index| {
        let verb = line_tokens[verb_index].word.to_lowercase();
        let preposition = line_tokens[verb_index + 1].word.to_lowercase();
        if !ATTRIBUTION_VERBS.contains(&verb.as_str())
            || !ATTRIBUTION_PREPOSITIONS.contains(&preposition.as_str())
        {
            return false;
        }
        let name_index = (verb_index + 2..line_tokens.len()).find(|&candidate| {
            !ATTRIBUTION_FILLER_WORDS.contains(&line_tokens[candidate].word.to_lowercase().as_str())
        });
        name_index.is_some_and(|name_index| {
            is_assistant_name_at(line_tokens, name_index, NameCase::AsWritten)
        })
    })
}

fn names_an_assistant(value_tokens: &[Token<'_>]) -> bool {
    (0..value_tokens.len())
        .any(|name_index| is_assistant_name_at(value_tokens, name_index, NameCase::Any))
}

/// Whether an ambiguous name must be written exactly as listed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NameCase {
    AsWritten,
    Any,
}

fn is_assistant_name_at(line_tokens: &[Token<'_>], name_index: usize, name_case: NameCase) -> bool {
    let token = &line_tokens[name_index];
    let lowered = token.word.to_lowercase();
    let next_word = line_tokens.get(name_index + 1).map(|next| next.word);
    let word_after_next = line_tokens.get(name_index + 2).map(|next| next.word);
    let is_word = |candidate: Option<&str>, expected: &str| {
        candidate.is_some_and(|word| word.eq_ignore_ascii_case(expected))
    };
    if (lowered == "language" && is_word(next_word, "model"))
        || (lowered == "large"
            && is_word(next_word, "language")
            && is_word(word_after_next, "model"))
    {
        return true;
    }
    if UNAMBIGUOUS_ASSISTANT_NAMES.contains(&lowered.as_str()) {
        return true;
    }
    if let Some(after_gpt) = lowered.strip_prefix("gpt") {
        let digit_follows = after_gpt.starts_with(|character: char| character.is_ascii_digit());
        let hyphen_follows = after_gpt.is_empty() && token.separator.starts_with('-');
        if digit_follows || hyphen_follows {
            return true;
        }
    }
    if lowered == "claude"
        && token.separator.trim().is_empty()
        && next_word.is_some_and(|word| word.eq_ignore_ascii_case("code"))
    {
        return true;
    }
    let is_ambiguous_name = match name_case {
        NameCase::AsWritten => AMBIGUOUS_ASSISTANT_NAMES.contains(&token.word),
        NameCase::Any => AMBIGUOUS_ASSISTANT_NAMES
            .iter()
            .any(|name| name.eq_ignore_ascii_case(token.word)),
    };
    if !is_ambiguous_name {
        return false;
    }
    let punctuation_follows = !token.separator.trim().is_empty();
    match next_word {
        None => true,
        Some(_) if punctuation_follows => true,
        Some(word) => {
            word.starts_with(|character: char| character.is_ascii_digit())
                || ASSISTANT_PRODUCT_WORDS.contains(&word.to_lowercase().as_str())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ATTRIBUTION_RULE, AUTOSQUASH_RULE, BODY_RULE, BODY_SEPARATION_RULE, COMMIT_TYPES,
        EMPTY_RULE, MessageSource, SCOPE_RULE, SUMMARY_RULE, TITLE_CHARACTER_LIMIT,
        TITLE_FORMAT_RULE, TITLE_LENGTH_RULE, TYPE_RULE, check_message, check_message_from,
    };

    const BODY: &str = "Adds the commit message check.\nIt reads a file or a range.\n";

    /// Each broken rule with its line number, in message order.
    fn rules_broken(message: &str) -> Vec<(&'static str, usize)> {
        check_message("COMMIT_EDITMSG", message)
            .into_iter()
            .map(|violation| (violation.rule, violation.line_number))
            .collect()
    }

    fn with_body(title: &str) -> String {
        format!("{title}\n\n{BODY}")
    }

    fn assert_accepted(message: &str) {
        assert_eq!(rules_broken(message), Vec::new(), "message:\n{message}");
    }

    #[test]
    fn a_scoped_title_with_a_body_is_accepted() {
        assert_accepted(&with_body("feat(search): rank parent titles lowest"));
    }

    #[test]
    fn every_listed_type_is_accepted() {
        for commit_type in COMMIT_TYPES {
            assert_accepted(&with_body(&format!("{commit_type}(tree): change it")));
        }
    }

    #[test]
    fn a_breaking_change_marker_is_accepted() {
        assert_accepted(&with_body("feat(protocol)!: drop the first version"));
    }

    #[test]
    fn a_scope_with_digits_and_hyphens_is_accepted() {
        assert_accepted(&with_body("docs(we2): record the bounds"));
        assert_accepted(&with_body("fix(tfii-panel): keep focus"));
    }

    #[test]
    fn violations_carry_the_source_label() {
        let violations = check_message("commit 1a2b3c4", "chore: tidy\n\nTidies.\n");
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].path, "commit 1a2b3c4");
    }

    #[test]
    fn a_title_without_a_colon_is_refused() {
        assert_eq!(
            rules_broken(&with_body("Update the search crate")),
            vec![(TITLE_FORMAT_RULE, 1)]
        );
    }

    #[test]
    fn an_unclosed_scope_is_refused() {
        assert_eq!(
            rules_broken(&with_body("fix(search: keep order")),
            vec![(TITLE_FORMAT_RULE, 1)]
        );
    }

    #[test]
    fn an_unknown_type_is_refused() {
        assert_eq!(
            rules_broken(&with_body("feature(search): rank")),
            vec![(TYPE_RULE, 1)]
        );
        assert_eq!(
            rules_broken(&with_body("perf(search): rank faster")),
            vec![(TYPE_RULE, 1)]
        );
    }

    #[test]
    fn a_capitalised_type_is_refused() {
        assert_eq!(
            rules_broken(&with_body("Feat(search): rank")),
            vec![(TYPE_RULE, 1)]
        );
    }

    #[test]
    fn a_missing_scope_is_refused() {
        assert_eq!(
            rules_broken(&with_body("feat: rank parent titles")),
            vec![(SCOPE_RULE, 1)]
        );
        assert_eq!(
            rules_broken(&with_body("feat!: rank parent titles")),
            vec![(SCOPE_RULE, 1)]
        );
    }

    #[test]
    fn an_empty_scope_is_refused() {
        assert_eq!(
            rules_broken(&with_body("feat(): rank")),
            vec![(SCOPE_RULE, 1)]
        );
    }

    #[test]
    fn a_scope_outside_its_character_set_is_refused() {
        for title in [
            "feat(Search): rank",
            "feat(tfii panel): rank",
            "feat(tfii_panel): rank",
            "feat(registry,search): rank",
            "feat(2search): rank",
            "feat(-search): rank",
            "feat(search\u{e9}): rank",
        ] {
            assert_eq!(
                rules_broken(&with_body(title)),
                vec![(SCOPE_RULE, 1)],
                "title: {title}"
            );
        }
    }

    #[test]
    fn a_summary_without_one_space_after_the_colon_is_refused() {
        for title in [
            "feat(search):rank",
            "feat(search):  rank",
            "feat(search): ",
            "feat(search):",
        ] {
            assert_eq!(
                rules_broken(&with_body(title)),
                vec![(SUMMARY_RULE, 1)],
                "title: {title}"
            );
        }
    }

    #[test]
    fn a_title_at_the_limit_is_accepted_and_one_over_is_refused() {
        let opening = "feat(search): ";
        let at_limit = format!(
            "{opening}{}",
            "a".repeat(TITLE_CHARACTER_LIMIT - opening.len())
        );
        assert_accepted(&with_body(&at_limit));
        let over_limit = format!("{at_limit}a");
        assert_eq!(
            rules_broken(&with_body(&over_limit)),
            vec![(TITLE_LENGTH_RULE, 1)]
        );
    }

    #[test]
    fn the_title_limit_counts_characters_not_bytes() {
        let opening = "docs(spec): ";
        let at_limit = format!(
            "{opening}{}",
            "\u{e9}".repeat(TITLE_CHARACTER_LIMIT - opening.len())
        );
        assert_accepted(&with_body(&at_limit));
    }

    #[test]
    fn a_missing_body_is_refused() {
        assert_eq!(rules_broken("feat(search): rank\n"), vec![(BODY_RULE, 1)]);
        assert_eq!(
            rules_broken("feat(search): rank\n\n\n"),
            vec![(BODY_RULE, 1)]
        );
        assert_eq!(rules_broken("feat(search): rank"), vec![(BODY_RULE, 1)]);
    }

    #[test]
    fn a_body_not_separated_from_the_title_is_refused() {
        assert_eq!(
            rules_broken("feat(search): rank\nRanks parents lowest.\n"),
            vec![(BODY_SEPARATION_RULE, 2)]
        );
    }

    #[test]
    fn comment_lines_are_ignored() {
        let message = "# Please enter the commit message.\n\
                       feat(search): rank\n\
                       # a comment between\n\
                       \n\
                       Ranks parents lowest.\n\
                       # Co-Authored-By: someone in a comment\n";
        assert_accepted(message);
    }

    #[test]
    fn a_body_of_comments_alone_is_missing() {
        assert_eq!(
            rules_broken("feat(search): rank\n\n# Changes to be committed:\n#\tsrc/lib.rs\n"),
            vec![(BODY_RULE, 1)]
        );
    }

    #[test]
    fn everything_below_the_scissors_line_is_ignored() {
        let hyphens = "-".repeat(24);
        let message = format!(
            "fix(search): keep order\n\nKeeps the order stable.\n\
             # {hyphens} >8 {hyphens}\n\
             diff with Co-Authored-By: inside it\n"
        );
        assert_accepted(&message);
    }

    #[test]
    fn leading_blank_lines_are_skipped_and_lines_are_counted_from_the_top() {
        assert_eq!(
            rules_broken("\n\nfeat: rank\nno gap\n"),
            vec![(SCOPE_RULE, 3), (BODY_SEPARATION_RULE, 4)]
        );
    }

    #[test]
    fn an_empty_message_is_refused() {
        assert_eq!(rules_broken(""), vec![(EMPTY_RULE, 0)]);
        assert_eq!(
            rules_broken("\n# only a comment\n\n"),
            vec![(EMPTY_RULE, 0)]
        );
    }

    #[test]
    fn a_co_authored_by_line_is_refused_in_any_case_and_indentation() {
        for trailer in [
            "Co-Authored-By: Claude <noreply@example.com>",
            "Co-authored-by: A Person <person@example.com>",
            "co-authored-by: a person",
            "CO-AUTHORED-BY: A PERSON",
            "   Co-Authored-By: indented",
            "\tco-Authored-by:tabbed",
        ] {
            let message = format!("feat(search): rank\n\nRanks parents lowest.\n\n{trailer}\n");
            assert_eq!(
                rules_broken(&message),
                vec![(ATTRIBUTION_RULE, 5)],
                "trailer: {trailer}"
            );
        }
    }

    #[test]
    fn other_assistant_attribution_lines_are_refused() {
        for line in [
            "Generated with [Claude Code](https://claude.com/claude-code)",
            "  generated with claude code",
            "\u{1F916} Generated with [Claude Code](https://claude.com/claude-code)",
            "\u{1F916}",
            "Generated by AI",
            "Assisted-by: Claude",
            "Reviewed-by: noreply@anthropic.com",
        ] {
            let message = format!("feat(search): rank\n\nRanks parents lowest.\n{line}\n");
            assert_eq!(
                rules_broken(&message),
                vec![(ATTRIBUTION_RULE, 4)],
                "line: {line}"
            );
        }
    }

    #[test]
    fn prose_resembling_attribution_is_accepted() {
        assert_accepted(&with_body("feat(hooks): refuse co-authored-by trailers"));
        assert_accepted(
            "build(protocol): regenerate the types\n\n\
             Regenerated with the schema generator.\n\
             Reviewed-by: A Person <person@example.com>\n\
             Paint drying is not a detail.\n",
        );
    }

    #[test]
    fn an_attribution_line_alone_is_no_body() {
        assert_eq!(
            rules_broken("feat(search): rank\n\nCo-Authored-By: Claude\n"),
            vec![(BODY_RULE, 1), (ATTRIBUTION_RULE, 3)]
        );
    }

    #[test]
    fn titles_git_writes_itself_are_accepted_without_a_body() {
        for message in [
            "Merge branch 'main' of github.com:example/tfii\n",
            "Merge pull request #4 from example/branch\n\nAdd things\n",
            "Revert \"feat(search): rank\"\n\nThis reverts commit 1a2b3c4.\n",
            "fixup! feat(search): rank\n",
            "squash! feat(search): rank\n",
            "amend! feat(search): rank\n",
            "Merge remote-tracking branch 'origin/a-branch-name-long-enough-to-pass-the-limit' into main\n",
        ] {
            assert_accepted(message);
        }
    }

    #[test]
    fn titles_git_writes_itself_still_refuse_attribution() {
        assert_eq!(
            rules_broken("Merge branch 'main'\n\nCo-Authored-By: Claude\n"),
            vec![(ATTRIBUTION_RULE, 3)]
        );
    }

    #[test]
    fn several_broken_rules_are_all_reported_in_line_order() {
        assert_eq!(
            rules_broken("Feat: rank\nCo-Authored-By: Claude\n"),
            vec![
                (TYPE_RULE, 1),
                (SCOPE_RULE, 1),
                (BODY_RULE, 1),
                (BODY_SEPARATION_RULE, 2),
                (ATTRIBUTION_RULE, 2),
            ]
        );
    }

    fn recorded_rules_broken(message: &str) -> Vec<(&'static str, usize)> {
        check_message_from(
            "commit 1a2b3c4",
            message,
            MessageSource::RecordedCommit { parent_count: 1 },
        )
        .into_iter()
        .map(|violation| (violation.rule, violation.line_number))
        .collect()
    }

    fn scissors_line(comment_prefix: &str) -> String {
        let hyphens = "-".repeat(24);
        format!("{comment_prefix} {hyphens} >8 {hyphens}")
    }

    #[test]
    fn a_recorded_message_keeps_its_comment_lines() {
        let message = "fix(search): keep order\n\nKeeps the order.\n\n# Co-Authored-By: Claude\n";
        assert_eq!(recorded_rules_broken(message), vec![(ATTRIBUTION_RULE, 5)]);
    }

    #[test]
    fn a_recorded_message_keeps_what_follows_a_scissors_line() {
        let message = format!(
            "fix(search): keep order\n\nKeeps the order.\n{}\nCo-Authored-By: Claude\n",
            scissors_line("#")
        );
        assert_eq!(recorded_rules_broken(&message), vec![(ATTRIBUTION_RULE, 5)]);
    }

    #[test]
    fn a_draft_honours_only_the_exact_scissors_line() {
        let two_hyphens = "-".repeat(2);
        for near_miss in [
            format!("# {two_hyphens} >8 {two_hyphens}"),
            "# - >8 -".to_owned(),
            format!("#{}", scissors_line("#")[1..].trim_start()),
            format!("{} trailing", scissors_line("#")),
        ] {
            let message = format!(
                "fix(search): keep order\n\nKeeps the order.\n{near_miss}\nCo-Authored-By: Claude\n"
            );
            assert_eq!(
                rules_broken(&message),
                vec![(ATTRIBUTION_RULE, 5)],
                "line: {near_miss}"
            );
        }
    }

    #[test]
    fn a_draft_honours_the_configured_comment_prefix() {
        let draft = MessageSource::Draft {
            comment_prefix: ";",
        };
        let message = format!(
            "fix(search): keep order\n; a comment\n\nKeeps the order.\n# kept as body\n{}\nCo-Authored-By: Claude\n",
            scissors_line(";")
        );
        assert_eq!(check_message_from("draft", &message, draft), Vec::new());
        let hash_scissors = format!(
            "fix(search): keep order\n\nKeeps the order.\n{}\nCo-Authored-By: Claude\n",
            scissors_line("#")
        );
        let rules: Vec<&str> = check_message_from("draft", &hash_scissors, draft)
            .into_iter()
            .map(|violation| violation.rule)
            .collect();
        assert_eq!(rules, vec![ATTRIBUTION_RULE]);
    }

    #[test]
    fn autosquash_titles_pass_a_draft_and_are_refused_once_recorded() {
        for title in [
            "fixup! feat(search): rank",
            "squash! feat(search): rank",
            "amend! feat(search): rank",
        ] {
            assert_eq!(rules_broken(&format!("{title}\n")), Vec::new());
            assert_eq!(
                recorded_rules_broken(&format!("{title}\n")),
                vec![(AUTOSQUASH_RULE, 1)]
            );
        }
    }

    #[test]
    fn only_the_exact_titles_git_writes_are_spared() {
        for title in [
            "Merge branch 'feature'",
            "Merge branch 'main' of github.com:example/tfii",
            "Merge branch 'feature' into main",
            "Merge branches 'one' and 'two'",
            "Merge remote-tracking branch 'origin/main'",
            "Merge tag 'v1'",
            "Merge commit '1a2b3c4'",
            "Merge pull request #12 from example/branch",
            "Revert \"feat(search): rank\"",
            "Reapply \"feat(search): rank\"",
        ] {
            assert_eq!(
                rules_broken(&format!("{title}\n")),
                Vec::new(),
                "title: {title}"
            );
        }
        for title in [
            "Merge whatever I like",
            "Merge branch feature",
            "Merge branch 'feature' and more words",
            "Merge pull request from example/branch",
            "Merge pull request #12 from",
            "Revert \"anything at all",
            "Revert \"one\" and more",
            "Reapply the ranking",
        ] {
            assert_ne!(
                rules_broken(&format!("{title}\n")),
                Vec::new(),
                "title: {title}"
            );
        }
    }

    #[test]
    fn trailers_are_read_as_git_reads_them() {
        for trailer in [
            "Co-authored-by : A Person",
            "Co-Authored-By\t: A Person",
            "Coauthored-by: A Person",
            "Co-author: A Person",
            "Assisted-By : Claude",
            "Generated-with: Claude Code",
            "Made-with: ChatGPT",
            "Written-by: Codex",
            "Assisted-by  : Copilot",
            "Co\u{2010}Authored\u{2011}By: Claude",
        ] {
            let message = format!("feat(search): rank\n\nRanks parents lowest.\n\n{trailer}\n");
            assert_eq!(
                rules_broken(&message),
                vec![(ATTRIBUTION_RULE, 5)],
                "trailer: {trailer}"
            );
        }
        for trailer in [
            "Signed-off-by: A Person <person@example.com>",
            "Reviewed-by: A Person",
        ] {
            let message = format!("feat(search): rank\n\nRanks parents lowest.\n\n{trailer}\n");
            assert_eq!(rules_broken(&message), Vec::new(), "trailer: {trailer}");
        }
    }

    #[test]
    fn an_attribution_phrase_naming_an_assistant_is_refused() {
        for line in [
            "Made with Claude Code",
            "Written by Claude",
            "Created with Cursor",
            "Authored by GPT-5",
            "Generated using Codex",
            "Generated with Sonnet",
            "- Built with Gemini",
        ] {
            let message = format!("feat(search): rank\n\nRanks parents lowest.\n{line}\n");
            assert_eq!(
                rules_broken(&message),
                vec![(ATTRIBUTION_RULE, 4)],
                "line: {line}"
            );
        }
    }

    #[test]
    fn a_sentence_that_only_mentions_an_assistant_is_accepted() {
        for line in [
            "The schema generated by the AI ranking stage is checked.",
            "This mentions Claude and Anthropic by name.",
            "Written by hand, the table lists every opus number.",
        ] {
            let message = format!("feat(search): rank\n\nRanks parents lowest.\n{line}\n");
            assert_eq!(rules_broken(&message), Vec::new(), "line: {line}");
        }
    }

    #[test]
    fn an_assistant_vendor_address_is_refused_anywhere() {
        let message =
            "feat(search): rank\n\nRanks parents lowest.\nMail to noreply@anthropic.com bounces.\n";
        assert_eq!(rules_broken(message), vec![(ATTRIBUTION_RULE, 4)]);
    }

    #[test]
    fn a_body_needs_a_letter_or_a_digit() {
        for body in ["\u{200b}", "...", "\u{a0}"] {
            let message = format!("feat(search): rank\n\n{body}\n");
            assert_eq!(
                rules_broken(&message),
                vec![(BODY_RULE, 1)],
                "body: {body:?}"
            );
        }
    }

    fn recorded_with_parents(message: &str, parent_count: usize) -> Vec<&'static str> {
        check_message_from(
            "commit 1a2b3c4",
            message,
            MessageSource::RecordedCommit { parent_count },
        )
        .into_iter()
        .map(|violation| violation.rule)
        .collect()
    }

    fn body_line_rules(line: &str) -> Vec<&'static str> {
        check_message(
            "draft",
            &format!("feat(search): rank\n\nRanks parents lowest.\n{line}\n"),
        )
        .into_iter()
        .map(|violation| violation.rule)
        .collect()
    }

    #[test]
    fn co_author_keys_are_refused_with_or_without_a_colon() {
        for line in [
            "Co-Authored-By Claude",
            "co-author A Person",
            "Co-authored: A Person",
            "Coauthored-by: A Person",
            "- Co-Authored-By: A Person",
        ] {
            assert_eq!(
                body_line_rules(line),
                vec![ATTRIBUTION_RULE],
                "line: {line}"
            );
        }
    }

    #[test]
    fn attribution_keys_are_refused_only_when_they_name_an_assistant() {
        for line in [
            "Assisted-by: Claude",
            "Generated-with: Claude Code",
            "Built-using: GPT-4",
            "Powered-by: openai",
            "With-help-from: ChatGPT",
            "AI-Assisted: yes",
            "ai-generated: no",
            "Helped-by: Copilot",
            "Suggested-by: Claude",
            "Helped-with : ChatGPT",
        ] {
            assert_eq!(
                body_line_rules(line),
                vec![ATTRIBUTION_RULE],
                "line: {line}"
            );
        }
        for line in [
            "Generated-by: schema generator v2",
            "Made-with: love",
            "Tested-with: cursor keys",
            "Written-by: claude the cat",
            "Helped-by: Devin Smith",
            "Suggested-by: A Person <person@example.com>",
        ] {
            assert_eq!(body_line_rules(line), Vec::<&str>::new(), "line: {line}");
        }
    }

    #[test]
    fn person_trailers_are_judged_only_by_the_vendor_address() {
        for line in [
            "Signed-off-by: Claude Dupont <claude@example.com>",
            "Reviewed-by: Devin Smith",
            "Reported-by: Cursor Jones",
            "Acked-by: A Person",
        ] {
            assert_eq!(body_line_rules(line), Vec::<&str>::new(), "line: {line}");
        }
        assert_eq!(
            body_line_rules("Reviewed-by: A Bot <noreply@anthropic.com>"),
            vec![ATTRIBUTION_RULE]
        );
    }

    #[test]
    fn prose_crediting_an_assistant_is_refused() {
        for line in [
            "This commit was generated by Claude.",
            "Generated with help from Claude",
            "Written with the help of ChatGPT",
            "Generated by an AI assistant",
            "Built with Claude 3 and patience",
            "Made with Cursor Desktop",
            "Produced using gpt-4o",
            "Assisted by Claude, then reviewed",
            "Everything here is AI-generated.",
            "Some ai generated text",
            "written by claude code",
        ] {
            assert_eq!(
                body_line_rules(line),
                vec![ATTRIBUTION_RULE],
                "line: {line}"
            );
        }
    }

    #[test]
    fn prose_using_an_ambiguous_word_otherwise_is_accepted() {
        for line in [
            "Built with cursor handling",
            "Built with AI ranking off",
            "Written by Opus Fixture tests",
            "Made by Haiku OS users",
            "The schema generated by the AI ranking stage is checked.",
            "Claude Debussy wrote the opening theme.",
            "Generated by the schema generator.",
        ] {
            assert_eq!(body_line_rules(line), Vec::<&str>::new(), "line: {line}");
        }
    }

    #[test]
    fn a_recorded_merge_title_needs_two_parents() {
        assert_ne!(
            recorded_with_parents("Merge branch 'feature'\n", 1),
            Vec::<&str>::new()
        );
        assert_eq!(
            recorded_with_parents("Merge branch 'feature'\n", 2),
            Vec::<&str>::new()
        );
        assert_eq!(
            recorded_with_parents("Merge pull request #3 from example/branch\n", 3),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn a_recorded_revert_needs_git_s_body_line() {
        for title in [
            "Revert \"feat(search): rank\"",
            "Reapply \"feat(search): rank\"",
        ] {
            assert_ne!(
                recorded_with_parents(&format!("{title}\n"), 1),
                Vec::<&str>::new()
            );
            assert_eq!(
                recorded_with_parents(
                    &format!("{title}\n\nThis reverts commit 1a2b3c4d5e6f.\n"),
                    1
                ),
                Vec::<&str>::new()
            );
            assert_ne!(
                recorded_with_parents(&format!("{title}\n\nThis reverts commit nothing.\n"), 1),
                Vec::<&str>::new()
            );
        }
    }

    #[test]
    fn trailer_values_match_ambiguous_names_in_any_case() {
        for line in [
            "Assisted-by: claude",
            "assisted-by: sonnet 4",
            "Co-developed-with: claude",
            "Developed-with: Opus",
            "Co-built-by: cursor.",
        ] {
            assert_eq!(
                body_line_rules(line),
                vec![ATTRIBUTION_RULE],
                "line: {line}"
            );
        }
        for line in ["Written-by: claude the cat", "Co-developed-by: Devin Smith"] {
            assert_eq!(body_line_rules(line), Vec::<&str>::new(), "line: {line}");
        }
    }

    #[test]
    fn a_language_model_is_an_assistant() {
        for line in [
            "Generated by an LLM",
            "Written by an LLM",
            "Developed with a large language model",
            "Made using the language model",
            "This text is LLM-generated.",
            "An llm-assisted rewrite",
            "Generated-with: an LLM",
        ] {
            assert_eq!(
                body_line_rules(line),
                vec![ATTRIBUTION_RULE],
                "line: {line}"
            );
        }
        assert_eq!(
            body_line_rules("The language model of the parser is documented."),
            Vec::<&str>::new()
        );
    }
}
