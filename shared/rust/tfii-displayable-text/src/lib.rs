//! The one rule for text a provider or the daemon supplies, before anything
//! shows it: the command line's human output (section 12), the panels' rows
//! and tray menu (section 13), and the macOS provider's test of whether a
//! title is blank (section 9). Both panels call it through the C ABI of
//! `tfii-drawn-panel-ffi` (`tfii_displayable_text`), so no copy of it is
//! kept anywhere, and the crate, the macOS provider and the macOS panel all
//! run the cases in `testdata/displayable-cases.json`.
//!
//! Text is never refused, because a title is what a person searches for:
//! each character that could hide or disguise it is removed instead, as
//! section 12 asks. Four kinds are treated apart.
//!
//! - Control characters (Unicode's Cc: C0, which holds escape, DEL and C1)
//!   and [`DISGUISING_CHARACTERS`] are always removed.
//! - [`JOINERS`] are kept only between two visible characters that are not
//!   ASCII nor [`BLANK_CHARACTERS`], because a family emoji, a Persian word or an Indic half form
//!   needs one there and no script joins ASCII. One at either end of the
//!   text, beside white space or ASCII, or before another joiner or a
//!   selector, joins nothing and is removed, so a run of joiners keeps only
//!   its last. What is left is the residual risk: a joiner between two such
//!   characters is invisible, so two titles may still look alike, but it
//!   can neither reorder text nor hide any.
//! - [`VARIATION_SELECTORS`] are kept only directly after a base, one at
//!   most, and only when Unicode registers that base and selector as a
//!   variation sequence: U+FE0E and U+FE0F after a base of
//!   `emoji-variation-sequences.txt` ([`EMOJI_VARIATION_BASES`]); U+FE00 to
//!   U+FE0D and the Mongolian free variation selectors in a sequence of
//!   `StandardizedVariants.txt` ([`STANDARDIZED_VARIATION_SEQUENCES`]); and
//!   the ideographic variation selectors in a sequence of the Ideographic
//!   Variation Database ([`IDEOGRAPHIC_VARIATION_SEQUENCES`]). The tables
//!   are generated from those files, vendored unchanged in `data/` with
//!   their versions in its README. ASCII is the exception, since a selector
//!   on a letter or digit could carry a hidden choice in any title: Unicode
//!   registers text and emoji styles of the keycap bases and a slashed zero,
//!   but only U+FE0F on a keycap base ([`KEYCAP_BASES`]) is kept, and only
//!   when U+20E3 follows it to make the keycap. So no selector survives
//!   after a character it does not modify: ASCII (a keycap's U+FE0F apart),
//!   an emoji with no presentation sequence, an ideograph without that
//!   variant, the Braille blank, white space, a tag, another selector or a
//!   character that draws nothing. What is left is the residual risk: where
//!   a base has registered sequences, whether one is used, and which, can
//!   still be chosen freely, so such a character can carry a little: an
//!   emoji one of three choices, a standardized base one of two to four, and
//!   an ideograph one of up to 33, though most have two or three.
//! - Tag characters are in [`DISGUISING_CHARACTERS`], since they can spell
//!   a whole hidden text, except in the three subdivision flags Unicode
//!   recommends for general interchange ([`SUBDIVISION_FLAGS`]): the black
//!   flag, the tags of one of those names, and the cancel tag, exactly. Any
//!   other tag sequence, a valid subdivision included, leaves the black flag
//!   alone. Keeping every well formed flag sequence would let a title carry
//!   any lower case letters and digits hidden behind a black flag.
//!
//! A text shows anything when what is left after the rule holds a character
//! that is neither white space nor one of the letters and symbols that draw
//! nothing ([`BLANK_CHARACTERS`], [`shows_anything`]).
#![forbid(unsafe_code)]

use std::ops::RangeInclusive;

mod variation_sequences;

pub use variation_sequences::{
    EMOJI_VARIATION_BASES, IDEOGRAPHIC_VARIATION_SEQUENCES, STANDARDIZED_VARIATION_SEQUENCES,
};

/// Characters removed wherever they stand, as inclusive ranges: every
/// default ignorable code point of Unicode 17 except the [`JOINERS`] and
/// [`VARIATION_SELECTORS`], plus the separators, interlinear annotation
/// characters and Egyptian hieroglyph format controls, which draw nothing
/// yet are not default ignorable. In order: the soft hyphen; the combining
/// grapheme joiner; the Arabic letter mark; the Hangul choseong and jungseong
/// fillers; the Khmer inherent vowels; the Mongolian vowel separator; the
/// zero width space; the left to right and right to left marks; the line
/// and paragraph separators and the bidirectional embeddings and overrides;
/// the word joiner, the invisible operators, the bidirectional isolates and
/// the deprecated format characters; the Hangul filler; the byte order mark;
/// the half width Hangul filler; the unassigned specials and the
/// interlinear annotation characters; the Egyptian hieroglyph format
/// controls; the shorthand format controls; the musical formatting
/// controls; and the tags block with the unassigned rest of plane 14
/// around the variation selectors supplement. The Khitan small script
/// filler, a mark that draws nothing, is removed with the Hangul fillers.
///
/// A right to left override makes `gnp.exe` read as `exe.png`, a zero width
/// character makes two titles look the same, a line separator breaks a one
/// line label, and tag characters can carry a whole hidden text. The visible
/// format characters that prefix a number, such as U+0600, are kept, and so
/// is the Braille blank U+2800, a Braille character in its own right.
pub const DISGUISING_CHARACTERS: &[RangeInclusive<char>] = &[
    '\u{ad}'..='\u{ad}',
    '\u{34f}'..='\u{34f}',
    '\u{61c}'..='\u{61c}',
    '\u{115f}'..='\u{1160}',
    '\u{17b4}'..='\u{17b5}',
    '\u{180e}'..='\u{180e}',
    '\u{200b}'..='\u{200b}',
    '\u{200e}'..='\u{200f}',
    '\u{2028}'..='\u{202e}',
    '\u{2060}'..='\u{206f}',
    '\u{3164}'..='\u{3164}',
    '\u{feff}'..='\u{feff}',
    '\u{ffa0}'..='\u{ffa0}',
    '\u{fff0}'..='\u{fffb}',
    '\u{13430}'..='\u{1343f}',
    '\u{16fe4}'..='\u{16fe4}',
    '\u{1bca0}'..='\u{1bca3}',
    '\u{1d173}'..='\u{1d17a}',
    '\u{e0000}'..='\u{e00ff}',
    '\u{e01f0}'..='\u{e0fff}',
];

/// The zero width non joiner and joiner, kept only between two visible
/// characters that are not ASCII.
pub const JOINERS: &[RangeInclusive<char>] = &['\u{200c}'..='\u{200c}', '\u{200d}'..='\u{200d}'];

/// The Mongolian free variation selectors, the variation selectors and the
/// variation selectors supplement, kept only directly after the visible
/// character each modifies.
pub const VARIATION_SELECTORS: &[RangeInclusive<char>] = &[
    '\u{180b}'..='\u{180d}',
    '\u{180f}'..='\u{180f}',
    '\u{fe00}'..='\u{fe0f}',
    '\u{e0100}'..='\u{e01ef}',
];

/// The keycap bases, the only ASCII characters a selector applies to, and
/// then only U+FE0F with the combining enclosing keycap U+20E3 after it, as
/// in the keycap sequence `1`, U+FE0F, U+20E3. They are the ASCII bases of
/// `emoji-variation-sequences.txt`, as `tests/variation_sequences.rs`
/// checks.
pub const KEYCAP_BASES: &[RangeInclusive<char>] = &[
    '\u{23}'..='\u{23}',
    '\u{2a}'..='\u{2a}',
    '\u{30}'..='\u{39}',
];

/// Letters and symbols that draw nothing, so a text of only them and white
/// space is blank ([`shows_anything`]): the Egyptian hieroglyph full and
/// half blanks and the musical null notehead. They are kept rather than
/// removed, unlike the Hangul fillers and the Khitan filler, because each is
/// a character in its own right (a blank in a hieroglyph quadrat, a rest in
/// a score) and none reorders or hides text. No selector applies to them and
/// no joiner joins them, so nothing can ride behind one.
pub const BLANK_CHARACTERS: &[RangeInclusive<char>] = &[
    // The Egyptian hieroglyph full and half blanks.
    '\u{13441}'..='\u{13442}',
    // The musical null notehead.
    '\u{1d159}'..='\u{1d159}',
];

/// The combining enclosing keycap, which a keycap base's U+FE0F must be
/// followed by.
const ENCLOSING_KEYCAP: char = '\u{20e3}';

/// The waving black flag, the base of every subdivision flag.
pub const BLACK_FLAG: char = '\u{1f3f4}';

/// The cancel tag, which ends a subdivision flag's tags.
pub const CANCEL_TAG: char = '\u{e007f}';

/// The subdivisions whose flags keep their tags: England, Scotland and
/// Wales, the only subdivision flags Unicode recommends for general
/// interchange. Each letter is written as the tag character at its ASCII
/// value plus U+E0000.
pub const SUBDIVISION_FLAGS: &[&str] = &["gbeng", "gbsct", "gbwls"];

fn is_in(ranges: &[RangeInclusive<char>], character: char) -> bool {
    ranges.iter().any(|range| range.contains(&character))
}

/// Whether `character` is removed wherever it stands: a control character
/// or one of [`DISGUISING_CHARACTERS`]. The tags of a recommended
/// subdivision flag are the one exception, kept by [`displayable`] only
/// after a black flag.
#[must_use]
pub fn is_always_removed(character: char) -> bool {
    character.is_control() || is_in(DISGUISING_CHARACTERS, character)
}

/// Whether [`displayable`] may remove `character` in some text: one always
/// removed, a joiner or a variation selector. The command line's machine
/// output escapes each of these rather than write it raw, so it is as safe
/// on a terminal as the human output while keeping the text exactly.
#[must_use]
pub fn may_be_removed(character: char) -> bool {
    is_always_removed(character)
        || is_in(JOINERS, character)
        || is_in(VARIATION_SELECTORS, character)
}

fn is_joiner(character: char) -> bool {
    is_in(JOINERS, character)
}

fn is_variation_selector(character: char) -> bool {
    is_in(VARIATION_SELECTORS, character)
}

/// A character a joiner may join, if not ASCII: anything left by the first
/// pass that is neither white space, a joiner nor a selector.
fn is_visible_base(character: char) -> bool {
    !character.is_whitespace() && !is_joiner(character) && !is_variation_selector(character)
}

/// Whether `character` is in `ranges`, which are in order and apart.
fn is_in_ordered(ranges: &[RangeInclusive<char>], character: char) -> bool {
    ranges
        .binary_search_by(|range| {
            if *range.end() < character {
                std::cmp::Ordering::Less
            } else if *range.start() > character {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// How [`IDEOGRAPHIC_VARIATION_SEQUENCES`] packs an entry: the first base
/// above `BASES_SHIFT`, the bases less one in the 6 bits above
/// `SELECTORS_BITS`, and the selectors less one in the lowest 5.
const BASES_SHIFT: u32 = 11;
const SELECTORS_BITS: u32 = 5;
const RUN_MASK: u32 = (1 << (BASES_SHIFT - SELECTORS_BITS)) - 1;
const SELECTORS_MASK: u32 = (1 << SELECTORS_BITS) - 1;
const FIRST_IDEOGRAPHIC_SELECTOR: u32 = 0xE_0100;

/// Whether the Ideographic Variation Database registers `base` followed by
/// `selector`, an ideographic variation selector.
fn is_registered_ideographic_sequence(base: char, selector: char) -> bool {
    let base = u32::from(base);
    let Some(selector_index) = u32::from(selector).checked_sub(FIRST_IDEOGRAPHIC_SELECTOR) else {
        return false;
    };
    let following =
        IDEOGRAPHIC_VARIATION_SEQUENCES.partition_point(|entry| entry >> BASES_SHIFT <= base);
    following
        .checked_sub(1)
        .map(|index| IDEOGRAPHIC_VARIATION_SEQUENCES[index])
        .is_some_and(|entry| {
            let first_base = entry >> BASES_SHIFT;
            let bases = (entry >> SELECTORS_BITS & RUN_MASK) + 1;
            let selectors = (entry & SELECTORS_MASK) + 1;
            base - first_base < bases && selector_index < selectors
        })
}

/// Whether `selector` applies to `base`, with `after` the character that
/// follows it (see the crate documentation): the two make a variation
/// sequence Unicode registers, or a keycap base's U+FE0F is followed by
/// U+20E3. No table holds white space, a joiner, a selector or a character
/// that draws nothing, so at most one selector follows each base.
fn selector_applies(selector: char, base: char, after: Option<char>) -> bool {
    match selector {
        '\u{fe0e}' => is_in_ordered(EMOJI_VARIATION_BASES, base),
        '\u{fe0f}' => {
            is_in_ordered(EMOJI_VARIATION_BASES, base)
                || (is_in(KEYCAP_BASES, base) && after == Some(ENCLOSING_KEYCAP))
        }
        '\u{fe00}'..='\u{fe0d}' | '\u{180b}'..='\u{180d}' | '\u{180f}' => {
            STANDARDIZED_VARIATION_SEQUENCES
                .binary_search(&(base, selector))
                .is_ok()
        }
        '\u{e0100}'..='\u{e01ef}' => is_registered_ideographic_sequence(base, selector),
        _ => false,
    }
}

/// A character a joiner may join: a visible base that is neither ASCII nor
/// one that draws nothing.
fn is_joinable(character: char) -> bool {
    is_visible_base(character) && !character.is_ascii() && !is_in(BLANK_CHARACTERS, character)
}

/// How many characters from the start of `rest`, which begins with a black
/// flag, form one of the [`SUBDIVISION_FLAGS`] exactly, or `None`.
fn recommended_flag_length(rest: &[char]) -> Option<usize> {
    SUBDIVISION_FLAGS.iter().find_map(|subdivision| {
        let tags = subdivision
            .chars()
            .filter_map(|letter| char::from_u32(0xE_0000 + u32::from(letter)));
        let expected: Vec<char> = std::iter::once(BLACK_FLAG)
            .chain(tags)
            .chain(std::iter::once(CANCEL_TAG))
            .collect();
        rest.starts_with(&expected).then_some(expected.len())
    })
}

/// The characters of `text` without those always removed, keeping each
/// recommended subdivision flag whole.
fn without_always_removed(text: &str) -> Vec<char> {
    let characters: Vec<char> = text.chars().collect();
    let mut kept = Vec::with_capacity(characters.len());
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        if character == BLACK_FLAG
            && let Some(length) = recommended_flag_length(&characters[index..])
        {
            kept.extend_from_slice(&characters[index..index + length]);
            index += length;
            continue;
        }
        if !is_always_removed(character) {
            kept.push(character);
        }
        index += 1;
    }
    kept
}

/// `text` as it may be shown: every character always removed is gone,
/// joiners stay only between visible characters that are not ASCII, and a
/// variation selector only directly after a character it applies to (see
/// the crate documentation). Every other character is kept,
/// so text in any script reads as the provider wrote it. Line feeds and
/// tabs go with the other controls, since a one line label or a tab
/// separated listing would otherwise break.
#[must_use]
pub fn displayable(text: &str) -> String {
    // Joiners and selectors are judged by their neighbours once the always
    // removed are gone, so a hazard between a joiner and an emoji cannot
    // make the joiner look dangling, nor one hide a dangling joiner.
    let kept = without_always_removed(text);
    let mut shown = String::with_capacity(text.len());
    for (index, character) in kept.iter().copied().enumerate() {
        if is_joiner(character) {
            // The character before is the last one shown, past any selector
            // on it, so a joiner after a removed joiner or selector is judged
            // by the character they would have followed.
            let before = shown
                .chars()
                .rev()
                .find(|earlier| !is_variation_selector(*earlier));
            let after = kept.get(index + 1).copied();
            let joins_visible_characters =
                before.is_some_and(is_joinable) && after.is_some_and(is_joinable);
            if !joins_visible_characters {
                continue;
            }
        } else if is_variation_selector(character) {
            let applies = shown.chars().next_back().is_some_and(|base| {
                selector_applies(character, base, kept.get(index + 1).copied())
            });
            if !applies {
                continue;
            }
        }
        shown.push(character);
    }
    shown
}

/// Whether `text` shows anything once [`displayable`]: a character that is
/// neither white space nor one of [`BLANK_CHARACTERS`] is left. A title of
/// only white space, control, invisible and blank characters reads as blank.
#[must_use]
pub fn shows_anything(text: &str) -> bool {
    displayable(text)
        .chars()
        .any(|character| !character.is_whitespace() && !is_in(BLANK_CHARACTERS, character))
}
