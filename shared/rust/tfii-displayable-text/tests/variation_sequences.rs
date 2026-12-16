//! The variation selector rule against Unicode's own data, the files
//! vendored in `data/`: the committed tables are exactly what those files
//! generate, and a selector stays after a base exactly when they register
//! the pair, ASCII apart.

#[path = "../examples/generate_variation_sequences/generator.rs"]
mod generator;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use tfii_displayable_text::{
    BLANK_CHARACTERS, EMOJI_VARIATION_BASES, IDEOGRAPHIC_VARIATION_SEQUENCES, KEYCAP_BASES,
    STANDARDIZED_VARIATION_SEQUENCES, VARIATION_SELECTORS, displayable, may_be_removed,
};

fn crate_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

/// Reads a file of the crate with its line endings made LF, since a Windows
/// checkout may turn them into CRLF.
fn read(relative: &str) -> String {
    std::fs::read_to_string(crate_path(relative))
        .expect("a vendored file is readable")
        .replace("\r\n", "\n")
}

struct Files {
    emoji: String,
    standardized: String,
    ideographic: String,
}

fn files() -> Files {
    Files {
        emoji: read("data/emoji-variation-sequences.txt"),
        standardized: read("data/StandardizedVariants.txt"),
        ideographic: read("data/IVD_Sequences.txt"),
    }
}

/// Every (base, selector) pair the three files register, read with the
/// generator's own line reader, which refuses any line it cannot read.
fn registered(files: &Files) -> BTreeSet<(char, char)> {
    [&files.emoji, &files.standardized, &files.ideographic]
        .into_iter()
        .flat_map(|file| generator::sequences(file).expect("a vendored file is read"))
        .collect()
}

fn code(character: char) -> String {
    format!("U+{:04X}", u32::from(character))
}

#[test]
fn the_committed_tables_are_what_the_vendored_files_generate() {
    let files = files();
    let expected = generator::generated_source(&generator::UnicodeFiles {
        emoji: &files.emoji,
        standardized: &files.standardized,
        ideographic: &files.ideographic,
    })
    .expect("the vendored files generate tables");
    let committed = read("src/variation_sequences.rs");
    let first_difference = committed
        .lines()
        .zip(expected.lines())
        .position(|(committed_line, expected_line)| committed_line != expected_line);
    assert!(
        committed == expected,
        "src/variation_sequences.rs differs from what data/ generates (first at line {}); \
         regenerate it with cargo run --quiet --package tfii-displayable-text --example \
         generate_variation_sequences",
        first_difference.map_or_else(
            || committed.lines().count().min(expected.lines().count()) + 1,
            |index| index + 1
        )
    );
}

/// The files hold what this rule expects of them, so the generator read
/// every sequence: hundreds of emoji, over a thousand standardized and tens
/// of thousands of ideographic.
#[test]
fn every_vendored_file_is_read_whole() {
    let files = files();
    let count = |file: &str| generator::sequences(file).expect("read").len();
    assert_eq!(count(&files.emoji), 742);
    assert_eq!(count(&files.standardized), 1353);
    assert_eq!(count(&files.ideographic), 29_642);
}

/// Shown with a selector right after it and a space after that, so no
/// keycap follows.
fn keeps(base: char, selector: char) -> bool {
    displayable(&format!("{base}{selector} ")) == format!("{base}{selector} ")
}

/// Every pair the files register keeps its selector, but on ASCII; every
/// other selector after a registered base goes.
#[test]
fn every_selector_after_a_registered_base_stays_exactly_when_the_pair_is_registered() {
    let registered = registered(&files());
    let bases: BTreeSet<char> = registered.iter().map(|(base, _)| *base).collect();
    let selectors: Vec<char> = VARIATION_SELECTORS.iter().flat_map(Clone::clone).collect();
    let mut wrong = Vec::new();
    for &base in &bases {
        for &selector in &selectors {
            let expected = registered.contains(&(base, selector)) && !base.is_ascii();
            if keeps(base, selector) != expected {
                wrong.push(format!("{} {}", code(base), code(selector)));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// No character that is not a registered base keeps a selector of any of
/// the four kinds, over the whole of Unicode.
#[test]
fn no_selector_stays_after_a_character_no_sequence_is_registered_for() {
    let registered = registered(&files());
    let bases: BTreeSet<char> = registered.iter().map(|(base, _)| *base).collect();
    let selectors = ['\u{fe0e}', '\u{fe0f}', '\u{fe00}', '\u{180b}', '\u{e0100}'];
    let mut wrong = Vec::new();
    for character in (0..=0x10_FFFF).filter_map(char::from_u32) {
        if bases.contains(&character) {
            continue;
        }
        for selector in selectors {
            if keeps(character, selector) {
                wrong.push(format!("{} {}", code(character), code(selector)));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// The ASCII bases Unicode registers are the keycap bases, with both
/// presentation selectors, and the digit zero's slashed form. Only U+FE0F
/// before U+20E3 stays on them: anything else would let a digit carry a
/// hidden choice.
#[test]
fn ascii_keeps_only_a_keycaps_emoji_selector() {
    let registered = registered(&files());
    let ascii: BTreeSet<(char, char)> = registered
        .iter()
        .copied()
        .filter(|(base, _)| base.is_ascii())
        .collect();
    let keycap_bases: BTreeSet<char> = KEYCAP_BASES.iter().flat_map(Clone::clone).collect();
    let mut expected: BTreeSet<(char, char)> = keycap_bases
        .iter()
        .flat_map(|base| [(*base, '\u{fe0e}'), (*base, '\u{fe0f}')])
        .collect();
    expected.insert(('0', '\u{fe00}'));
    assert_eq!(ascii, expected);
    for (base, selector) in ascii {
        let keycap = format!("{base}{selector}\u{20e3}");
        let kept_in_a_keycap = displayable(&keycap) == keycap;
        assert_eq!(kept_in_a_keycap, selector == '\u{fe0f}', "{}", code(base));
        assert!(!keeps(base, selector), "{} {}", code(base), code(selector));
    }
}

/// No registered base is white space, a character the rule may remove, or
/// one that draws nothing, so no selector rides behind nothing and at most
/// one follows each base.
#[test]
fn every_registered_base_is_a_visible_character() {
    let registered = registered(&files());
    let mut refused = Vec::new();
    for (base, _) in registered {
        let blank = BLANK_CHARACTERS.iter().any(|range| range.contains(&base));
        if base.is_whitespace() || may_be_removed(base) || blank {
            refused.push(code(base));
        }
    }
    refused.dedup();
    assert_eq!(refused, Vec::<String>::new());
}

/// The tables are in order, which their binary searches need: the emoji
/// ranges apart, the standardized pairs and the ideographic runs strictly
/// increasing, no run reaching the next.
#[test]
fn every_table_is_in_order() {
    for pair in EMOJI_VARIATION_BASES.windows(2) {
        assert!(pair[0].end() < pair[1].start(), "{pair:?}");
    }
    for pair in STANDARDIZED_VARIATION_SEQUENCES.windows(2) {
        assert!(pair[0] < pair[1], "{pair:?}");
    }
    for pair in IDEOGRAPHIC_VARIATION_SEQUENCES.windows(2) {
        let shift = generator::BASE_RUN_BITS + generator::SELECTOR_COUNT_BITS;
        let first_end = (pair[0] >> shift) + (pair[0] >> generator::SELECTOR_COUNT_BITS & 0x3f) + 1;
        assert!(
            first_end <= pair[1] >> shift,
            "{:08x} {:08x}",
            pair[0],
            pair[1]
        );
    }
}

/// A joiner beside a character that draws nothing joins nothing.
#[test]
fn no_joiner_joins_a_character_that_draws_nothing() {
    for blank in BLANK_CHARACTERS.iter().flat_map(Clone::clone) {
        let joined = format!("\u{845b}\u{200d}{blank}\u{200d}\u{845b}");
        assert!(
            !displayable(&joined).contains('\u{200d}'),
            "{}",
            code(blank)
        );
    }
}
