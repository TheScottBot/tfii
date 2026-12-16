//! Writes `src/variation_sequences.rs` from the Unicode files vendored in
//! `data/`: the variation sequences Unicode registers, as the tables the rule
//! reads. Shared by the example that prints the file and by the test that
//! fails when the committed file differs from what this writes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// The three vendored files, as text.
pub struct UnicodeFiles<'files> {
    /// `emoji-variation-sequences.txt`.
    pub emoji: &'files str,
    /// `StandardizedVariants.txt`.
    pub standardized: &'files str,
    /// `IVD_Sequences.txt`.
    pub ideographic: &'files str,
}

/// The first ideographic variation selector, VS17.
pub const FIRST_IDEOGRAPHIC_SELECTOR: u32 = 0xE_0100;

/// How many bits of a packed ideographic entry hold the number of selectors
/// less one, and the number of consecutive bases less one, above them.
pub const SELECTOR_COUNT_BITS: u32 = 5;
pub const BASE_RUN_BITS: u32 = 6;

/// Every variation sequence a file lists, as (base, selector) pairs in
/// order, each once. A line is a sequence of exactly two code points before
/// its first semicolon; comments and blank lines are skipped. A line that is
/// not one is an error, so a changed format fails rather than being misread.
///
/// # Errors
///
/// Returns the first line that is not a sequence of two code points.
pub fn sequences(file: &str) -> Result<BTreeSet<(char, char)>, String> {
    let mut pairs = BTreeSet::new();
    for line in file.lines() {
        let content = line.split('#').next().unwrap_or_default().trim();
        if content.is_empty() {
            continue;
        }
        let sequence = content.split(';').next().unwrap_or_default();
        let code_points: Vec<char> = sequence
            .split_whitespace()
            .map(|hex| u32::from_str_radix(hex, 16).ok().and_then(char::from_u32))
            .collect::<Option<_>>()
            .ok_or_else(|| format!("not a sequence of code points: {line}"))?;
        let [base, selector] = code_points[..] else {
            return Err(format!("not a sequence of two code points: {line}"));
        };
        pairs.insert((base, selector));
    }
    Ok(pairs)
}

fn character_literal(character: char) -> String {
    format!("'\\u{{{:x}}}'", u32::from(character))
}

/// Consecutive characters as inclusive ranges.
fn ranges(characters: &BTreeSet<char>) -> Vec<(char, char)> {
    let mut merged: Vec<(char, char)> = Vec::new();
    for &character in characters {
        match merged.last_mut() {
            Some((_, last)) if u32::from(*last) + 1 == u32::from(character) => *last = character,
            _ => merged.push((character, character)),
        }
    }
    merged
}

/// The emoji variation bases other than ASCII, checking that each takes
/// both presentation selectors and nothing else, and the ASCII bases, which
/// must be exactly the keycap bases.
fn emoji_bases(pairs: &BTreeSet<(char, char)>) -> Result<BTreeSet<char>, String> {
    let bases: BTreeSet<char> = pairs.iter().map(|(base, _)| *base).collect();
    for &base in &bases {
        for selector in ['\u{fe0e}', '\u{fe0f}'] {
            if !pairs.contains(&(base, selector)) {
                return Err(format!(
                    "U+{:04X} lacks one presentation selector",
                    u32::from(base)
                ));
            }
        }
    }
    if pairs.len() != bases.len() * 2 {
        return Err("an emoji variation sequence uses another selector".to_owned());
    }
    let ascii: String = bases.iter().filter(|base| base.is_ascii()).collect();
    if ascii != "#*0123456789" {
        return Err(format!(
            "the ASCII emoji bases are {ascii:?}, not the keycap bases"
        ));
    }
    Ok(bases.into_iter().filter(|base| !base.is_ascii()).collect())
}

/// The standardized variation sequences other than those on ASCII, checking
/// that each selector is U+FE00 to U+FE0D or a Mongolian free variation
/// selector, the ones the rule looks up in this table.
fn standardized(pairs: &BTreeSet<(char, char)>) -> Result<Vec<(char, char)>, String> {
    let mut kept = Vec::new();
    for &(base, selector) in pairs {
        if !matches!(selector, '\u{fe00}'..='\u{fe0d}' | '\u{180b}'..='\u{180d}' | '\u{180f}') {
            return Err(format!(
                "a standardized variant uses U+{:04X}",
                u32::from(selector)
            ));
        }
        if !base.is_ascii() {
            kept.push((base, selector));
        }
    }
    Ok(kept)
}

/// The ideographic variation sequences packed: each base's selectors must be
/// U+E0100 onwards without a gap, at most 32, and consecutive bases with as
/// many selectors share one entry, of at most 64 bases. An entry is the
/// first base shifted left by 11 bits, the bases less one in the next 6 and
/// the selectors less one in the lowest 5.
fn ideographic(pairs: &BTreeSet<(char, char)>) -> Result<Vec<u32>, String> {
    let mut selectors_by_base: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(base, selector) in pairs {
        let index = u32::from(selector)
            .checked_sub(FIRST_IDEOGRAPHIC_SELECTOR)
            .filter(|index| *index < 240)
            .ok_or_else(|| format!("an ideographic sequence uses U+{:04X}", u32::from(selector)))?;
        selectors_by_base
            .entry(u32::from(base))
            .or_default()
            .push(index);
    }
    let mut runs: Vec<(u32, u32, u32)> = Vec::new();
    for (base, indexes) in selectors_by_base {
        let count = u32::try_from(indexes.len()).map_err(|error| error.to_string())?;
        if indexes.iter().copied().ne(0..count) || count > 1 << SELECTOR_COUNT_BITS {
            return Err(format!(
                "U+{base:04X}'s selectors are not U+E0100 onwards, at most 32"
            ));
        }
        match runs.last_mut() {
            Some((first, bases, selectors))
                if *first + *bases == base
                    && *selectors == count
                    && *bases < 1 << BASE_RUN_BITS =>
            {
                *bases += 1;
            }
            _ => runs.push((base, 1, count)),
        }
    }
    Ok(runs
        .into_iter()
        .map(|(first, bases, selectors)| {
            first << (BASE_RUN_BITS + SELECTOR_COUNT_BITS)
                | (bases - 1) << SELECTOR_COUNT_BITS
                | (selectors - 1)
        })
        .collect())
}

const HEADER: &str = "\
//! The variation sequences Unicode registers, as the rule in `lib.rs` reads
//! them. Generated from the files in `data/` (see its README) by
//! `cargo run --quiet --package tfii-displayable-text --example generate_variation_sequences`,
//! and `tests/variation_sequences.rs` fails when this file differs from what
//! that writes, so do not edit it by hand.

use std::ops::RangeInclusive;
";

/// The whole of `src/variation_sequences.rs`, formatted as rustfmt leaves it.
///
/// # Errors
///
/// Returns why a file cannot be read as the tables expect.
pub fn generated_source(files: &UnicodeFiles<'_>) -> Result<String, String> {
    let emoji = emoji_bases(&sequences(files.emoji)?)?;
    let standardized = standardized(&sequences(files.standardized)?)?;
    let ideographic = ideographic(&sequences(files.ideographic)?)?;

    let mut source = String::from(HEADER);
    source.push_str(
        "
/// Characters U+FE0E and U+FE0F both apply to: the bases of every emoji
/// variation sequence in `emoji-variation-sequences.txt` but the keycap
/// bases (`KEYCAP_BASES` in `lib.rs`), as inclusive ranges.
pub const EMOJI_VARIATION_BASES: &[RangeInclusive<char>] = &[
",
    );
    for (first, last) in ranges(&emoji) {
        let _ = writeln!(
            source,
            "    {}..={},",
            character_literal(first),
            character_literal(last)
        );
    }
    source.push_str(
        "];

/// Every standardized variation sequence in `StandardizedVariants.txt` but
/// the one on an ASCII digit, as (base, selector) in order: U+FE00 to U+FE0D
/// and the Mongolian free variation selectors.
pub const STANDARDIZED_VARIATION_SEQUENCES: &[(char, char)] = &[
",
    );
    for (base, selector) in standardized {
        let _ = writeln!(
            source,
            "    ({}, {}),",
            character_literal(base),
            character_literal(selector)
        );
    }
    source.push_str(
        "];

/// Every ideographic variation sequence in `IVD_Sequences.txt`, packed: a
/// base's selectors run from U+E0100 without a gap, so each entry holds a
/// run of consecutive bases with as many selectors each, as the first base
/// shifted left by 11 bits, the number of bases less one in the next 6 bits
/// and the number of selectors less one in the lowest 5. In order of base.
#[allow(clippy::unreadable_literal)]
pub const IDEOGRAPHIC_VARIATION_SEQUENCES: &[u32] = &[
",
    );
    for line in ideographic.chunks(8) {
        let entries: Vec<String> = line.iter().map(|entry| format!("0x{entry:08x},")).collect();
        let _ = writeln!(source, "    {}", entries.join(" "));
    }
    source.push_str("];\n");
    Ok(source)
}
