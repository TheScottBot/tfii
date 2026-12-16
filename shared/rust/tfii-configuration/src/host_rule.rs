//! What a host rule may hold: labels joined by single dots, none empty,
//! none starting with a combining mark, the last not a number, each of
//! ASCII letters, digits, hyphens and underscores, or characters outside
//! ASCII that are not spaces, controls, invisible, or compatibility forms
//! the URL parser maps to punctuation or a dot. The schema's
//! `$defs/host_rule/pattern` states the same, and a test holds the two
//! together scalar by scalar.
//!
//! These are the browser URL parser's refusals that need no Unicode table.
//! A rule it still cannot read, such as one holding an unassigned
//! character or breaking the bidirectional rule, is accepted here; the
//! extension then treats that rule alone as matching nothing and reports
//! it.
//!
//! A rule is kept as written: matching, whatever its case and in Unicode or
//! punycode, is the browser extension's (`bridge-settings.ts`).

use crate::{HostRuleProblem, MAXIMUM_HOST_RULE_SCALARS};

/// Characters outside ASCII no rule may hold: the white space and controls
/// of Latin-1 and beyond, the soft hyphen, and the invisible characters the
/// theme format's visible text also refuses (`shared/theme/README.md`):
/// joiners, marks, fillers, variation selectors, the byte order mark, the
/// specials block and the tags and variation selectors supplement. Also
/// the compatibility forms the URL parser maps to ASCII punctuation or a
/// dot: the one, two and three dot leaders, the letterlike symbols, the
/// enclosed alphanumerics and their supplement, the enclosed CJK letters
/// and CJK compatibility block, the small form variants and the halfwidth
/// and fullwidth forms.
const FORBIDDEN_RANGES: &[(char, char)] = &[
    ('\u{7F}', '\u{A0}'),
    ('\u{AD}', '\u{AD}'),
    ('\u{34F}', '\u{34F}'),
    ('\u{61C}', '\u{61C}'),
    ('\u{115F}', '\u{1160}'),
    ('\u{1680}', '\u{1680}'),
    ('\u{17B4}', '\u{17B5}'),
    ('\u{180B}', '\u{180F}'),
    ('\u{2000}', '\u{200F}'),
    ('\u{2024}', '\u{2026}'),
    ('\u{2028}', '\u{202F}'),
    ('\u{205F}', '\u{206F}'),
    ('\u{2100}', '\u{214F}'),
    ('\u{2460}', '\u{24FF}'),
    ('\u{3000}', '\u{3000}'),
    ('\u{3164}', '\u{3164}'),
    ('\u{3200}', '\u{33FF}'),
    ('\u{FE00}', '\u{FE0F}'),
    ('\u{FE50}', '\u{FE6F}'),
    ('\u{FEFF}', '\u{FEFF}'),
    ('\u{FF00}', '\u{FFEF}'),
    ('\u{FFF0}', '\u{FFFF}'),
    ('\u{1F100}', '\u{1F1FF}'),
    ('\u{E0000}', '\u{E0FFF}'),
];

/// The combining marks no label may start with: the combining diacritical
/// marks and their extended and supplement blocks, the Cyrillic combining
/// marks, the combining marks for symbols and the combining half marks.
const LABEL_START_RANGES: &[(char, char)] = &[
    ('\u{300}', '\u{36F}'),
    ('\u{483}', '\u{489}'),
    ('\u{1AB0}', '\u{1AFF}'),
    ('\u{1DC0}', '\u{1DFF}'),
    ('\u{20D0}', '\u{20FF}'),
    ('\u{FE20}', '\u{FE2F}'),
];

fn is_within(character: char, ranges: &[(char, char)]) -> bool {
    ranges
        .iter()
        .any(|(first, last)| (*first..=*last).contains(&character))
}

/// Whether the URL parser reads the label as a number: decimal digits, or
/// `0x` followed by hexadecimal digits or nothing.
fn is_numeric(label: &str) -> bool {
    let hexadecimal = label
        .strip_prefix("0x")
        .or_else(|| label.strip_prefix("0X"));
    match hexadecimal {
        Some(digits) => digits.bytes().all(|digit| digit.is_ascii_hexdigit()),
        None => !label.is_empty() && label.bytes().all(|digit| digit.is_ascii_digit()),
    }
}

fn is_allowed_in_a_label(character: char) -> bool {
    if character.is_ascii() {
        return character.is_ascii_alphanumeric() || character == '-' || character == '_';
    }
    !is_within(character, FORBIDDEN_RANGES)
}

/// Why a host rule is refused, or `None` when it is accepted.
#[must_use]
pub fn host_rule_problem(rule: &str) -> Option<HostRuleProblem> {
    if rule.is_empty() {
        return Some(HostRuleProblem::Empty);
    }
    if rule.chars().count() > MAXIMUM_HOST_RULE_SCALARS {
        return Some(HostRuleProblem::TooLong);
    }
    if !rule
        .chars()
        .all(|character| character == '.' || is_allowed_in_a_label(character))
    {
        return Some(HostRuleProblem::ForbiddenCharacter);
    }
    if rule.split('.').any(str::is_empty) {
        return Some(HostRuleProblem::EmptyLabel);
    }
    if rule.split('.').any(|label| {
        label
            .chars()
            .next()
            .is_some_and(|first| is_within(first, LABEL_START_RANGES))
    }) {
        return Some(HostRuleProblem::MarkStartsLabel);
    }
    if rule.rsplit('.').next().is_some_and(is_numeric) {
        return Some(HostRuleProblem::NumericLastLabel);
    }
    None
}
