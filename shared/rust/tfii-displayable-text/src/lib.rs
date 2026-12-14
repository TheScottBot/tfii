//! The one rule for text a provider or the daemon supplies, before anything
//! shows it: the command line's human output (section 12), the panels' rows
//! and tray menu (section 13), and the macOS provider's test of whether a
//! title is blank (section 9). Swift's `ProviderText` in the macOS panel
//! holds a copy of the tables below, checked equal to this file by its tests,
//! and both run the cases in `testdata/displayable-cases.json`, so the two
//! cannot drift apart.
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
//! - [`VARIATION_SELECTORS`] are kept only directly after a character
//!   they apply to, and only one: U+FE0E and U+FE0F after an emoji
//!   ([`EMOJI_VARIATION_BASES`]) and U+FE0F after a keycap base
//!   ([`KEYCAP_BASES`]) when U+20E3 follows it; U+FE00 to U+FE0D after an ideograph or a character
//!   of the blocks that have standardized variants
//!   ([`STANDARDIZED_VARIATION_BASES`]); the ideographic variation selectors
//!   after an ideograph ([`IDEOGRAPHIC_VARIATION_BASES`]); and the Mongolian
//!   free variation selectors after a Mongolian letter
//!   ([`MONGOLIAN_VARIATION_BASES`]). So no selector survives after ASCII
//!   (a keycap's U+FE0F apart), the Braille blank, white space, a tag,
//!   another selector or a character that draws nothing. What is left is the residual risk: the one selector
//!   kept after a base it applies to can still be chosen freely. An emoji
//!   can carry one bit (text or emoji presentation), a character of a
//!   standardized block one of fourteen values, and an ideograph one of 254,
//!   about a byte per ideograph, since the bases are whole blocks and
//!   properties rather than the exact sequences Unicode lists. Vendoring
//!   `StandardizedVariants.txt`, `emoji-variation-sequences.txt` and the
//!   Ideographic Variation Database would narrow it to registered sequences.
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

/// Characters U+FE0E and U+FE0F apply to: every character with Unicode's
/// `Emoji` property except ASCII, the skin tone modifiers and the regional
/// indicators, which have no presentation sequences. Generated from Swift
/// 6.4.2's `Unicode.Scalar.Properties.isEmoji` (Unicode 17.0);
/// `SharedDisplayableTextTests` in the macOS panel checks it against the
/// Swift it runs on.
pub const EMOJI_VARIATION_BASES: &[RangeInclusive<char>] = &[
    '\u{a9}'..='\u{a9}',
    '\u{ae}'..='\u{ae}',
    '\u{203c}'..='\u{203c}',
    '\u{2049}'..='\u{2049}',
    '\u{2122}'..='\u{2122}',
    '\u{2139}'..='\u{2139}',
    '\u{2194}'..='\u{2199}',
    '\u{21a9}'..='\u{21aa}',
    '\u{231a}'..='\u{231b}',
    '\u{2328}'..='\u{2328}',
    '\u{23cf}'..='\u{23cf}',
    '\u{23e9}'..='\u{23f3}',
    '\u{23f8}'..='\u{23fa}',
    '\u{24c2}'..='\u{24c2}',
    '\u{25aa}'..='\u{25ab}',
    '\u{25b6}'..='\u{25b6}',
    '\u{25c0}'..='\u{25c0}',
    '\u{25fb}'..='\u{25fe}',
    '\u{2600}'..='\u{2604}',
    '\u{260e}'..='\u{260e}',
    '\u{2611}'..='\u{2611}',
    '\u{2614}'..='\u{2615}',
    '\u{2618}'..='\u{2618}',
    '\u{261d}'..='\u{261d}',
    '\u{2620}'..='\u{2620}',
    '\u{2622}'..='\u{2623}',
    '\u{2626}'..='\u{2626}',
    '\u{262a}'..='\u{262a}',
    '\u{262e}'..='\u{262f}',
    '\u{2638}'..='\u{263a}',
    '\u{2640}'..='\u{2640}',
    '\u{2642}'..='\u{2642}',
    '\u{2648}'..='\u{2653}',
    '\u{265f}'..='\u{2660}',
    '\u{2663}'..='\u{2663}',
    '\u{2665}'..='\u{2666}',
    '\u{2668}'..='\u{2668}',
    '\u{267b}'..='\u{267b}',
    '\u{267e}'..='\u{267f}',
    '\u{2692}'..='\u{2697}',
    '\u{2699}'..='\u{2699}',
    '\u{269b}'..='\u{269c}',
    '\u{26a0}'..='\u{26a1}',
    '\u{26a7}'..='\u{26a7}',
    '\u{26aa}'..='\u{26ab}',
    '\u{26b0}'..='\u{26b1}',
    '\u{26bd}'..='\u{26be}',
    '\u{26c4}'..='\u{26c5}',
    '\u{26c8}'..='\u{26c8}',
    '\u{26ce}'..='\u{26cf}',
    '\u{26d1}'..='\u{26d1}',
    '\u{26d3}'..='\u{26d4}',
    '\u{26e9}'..='\u{26ea}',
    '\u{26f0}'..='\u{26f5}',
    '\u{26f7}'..='\u{26fa}',
    '\u{26fd}'..='\u{26fd}',
    '\u{2702}'..='\u{2702}',
    '\u{2705}'..='\u{2705}',
    '\u{2708}'..='\u{270d}',
    '\u{270f}'..='\u{270f}',
    '\u{2712}'..='\u{2712}',
    '\u{2714}'..='\u{2714}',
    '\u{2716}'..='\u{2716}',
    '\u{271d}'..='\u{271d}',
    '\u{2721}'..='\u{2721}',
    '\u{2728}'..='\u{2728}',
    '\u{2733}'..='\u{2734}',
    '\u{2744}'..='\u{2744}',
    '\u{2747}'..='\u{2747}',
    '\u{274c}'..='\u{274c}',
    '\u{274e}'..='\u{274e}',
    '\u{2753}'..='\u{2755}',
    '\u{2757}'..='\u{2757}',
    '\u{2763}'..='\u{2764}',
    '\u{2795}'..='\u{2797}',
    '\u{27a1}'..='\u{27a1}',
    '\u{27b0}'..='\u{27b0}',
    '\u{27bf}'..='\u{27bf}',
    '\u{2934}'..='\u{2935}',
    '\u{2b05}'..='\u{2b07}',
    '\u{2b1b}'..='\u{2b1c}',
    '\u{2b50}'..='\u{2b50}',
    '\u{2b55}'..='\u{2b55}',
    '\u{3030}'..='\u{3030}',
    '\u{303d}'..='\u{303d}',
    '\u{3297}'..='\u{3297}',
    '\u{3299}'..='\u{3299}',
    '\u{1f004}'..='\u{1f004}',
    '\u{1f0cf}'..='\u{1f0cf}',
    '\u{1f170}'..='\u{1f171}',
    '\u{1f17e}'..='\u{1f17f}',
    '\u{1f18e}'..='\u{1f18e}',
    '\u{1f191}'..='\u{1f19a}',
    '\u{1f201}'..='\u{1f202}',
    '\u{1f21a}'..='\u{1f21a}',
    '\u{1f22f}'..='\u{1f22f}',
    '\u{1f232}'..='\u{1f23a}',
    '\u{1f250}'..='\u{1f251}',
    '\u{1f300}'..='\u{1f321}',
    '\u{1f324}'..='\u{1f393}',
    '\u{1f396}'..='\u{1f397}',
    '\u{1f399}'..='\u{1f39b}',
    '\u{1f39e}'..='\u{1f3f0}',
    '\u{1f3f3}'..='\u{1f3f5}',
    '\u{1f3f7}'..='\u{1f3fa}',
    '\u{1f400}'..='\u{1f4fd}',
    '\u{1f4ff}'..='\u{1f53d}',
    '\u{1f549}'..='\u{1f54e}',
    '\u{1f550}'..='\u{1f567}',
    '\u{1f56f}'..='\u{1f570}',
    '\u{1f573}'..='\u{1f57a}',
    '\u{1f587}'..='\u{1f587}',
    '\u{1f58a}'..='\u{1f58d}',
    '\u{1f590}'..='\u{1f590}',
    '\u{1f595}'..='\u{1f596}',
    '\u{1f5a4}'..='\u{1f5a5}',
    '\u{1f5a8}'..='\u{1f5a8}',
    '\u{1f5b1}'..='\u{1f5b2}',
    '\u{1f5bc}'..='\u{1f5bc}',
    '\u{1f5c2}'..='\u{1f5c4}',
    '\u{1f5d1}'..='\u{1f5d3}',
    '\u{1f5dc}'..='\u{1f5de}',
    '\u{1f5e1}'..='\u{1f5e1}',
    '\u{1f5e3}'..='\u{1f5e3}',
    '\u{1f5e8}'..='\u{1f5e8}',
    '\u{1f5ef}'..='\u{1f5ef}',
    '\u{1f5f3}'..='\u{1f5f3}',
    '\u{1f5fa}'..='\u{1f64f}',
    '\u{1f680}'..='\u{1f6c5}',
    '\u{1f6cb}'..='\u{1f6d2}',
    '\u{1f6d5}'..='\u{1f6d8}',
    '\u{1f6dc}'..='\u{1f6e5}',
    '\u{1f6e9}'..='\u{1f6e9}',
    '\u{1f6eb}'..='\u{1f6ec}',
    '\u{1f6f0}'..='\u{1f6f0}',
    '\u{1f6f3}'..='\u{1f6fc}',
    '\u{1f7e0}'..='\u{1f7eb}',
    '\u{1f7f0}'..='\u{1f7f0}',
    '\u{1f90c}'..='\u{1f93a}',
    '\u{1f93c}'..='\u{1f945}',
    '\u{1f947}'..='\u{1f9ff}',
    '\u{1fa70}'..='\u{1fa7c}',
    '\u{1fa80}'..='\u{1fa8a}',
    '\u{1fa8e}'..='\u{1fac6}',
    '\u{1fac8}'..='\u{1fac8}',
    '\u{1facd}'..='\u{1fadc}',
    '\u{1fadf}'..='\u{1faea}',
    '\u{1faef}'..='\u{1faf8}',
];

/// The keycap bases, the only ASCII characters a selector applies to, and
/// then only U+FE0F with the combining enclosing keycap U+20E3 after it, as
/// in the keycap sequence `1`, U+FE0F, U+20E3.
pub const KEYCAP_BASES: &[RangeInclusive<char>] = &[
    '\u{23}'..='\u{23}',
    '\u{2a}'..='\u{2a}',
    '\u{30}'..='\u{39}',
];

/// Characters U+FE00 to U+FE0D apply to besides the ideographs: the blocks
/// whose characters have standardized variants, being Myanmar and its two
/// extensions, the mathematical operators and their supplement, Phags-pa
/// and Manichaean, less their marks, unassigned code points and anything
/// else that is not a visible character. Generated from Swift 6.4.2's
/// general categories (Unicode 17.0) and checked as
/// [`EMOJI_VARIATION_BASES`] is. Whole blocks, so a variant Unicode does
/// not list is kept too; a variant outside them, such as an Egyptian
/// hieroglyph's rotation, is removed and the plain form shown.
pub const STANDARDIZED_VARIATION_BASES: &[RangeInclusive<char>] = &[
    '\u{1000}'..='\u{102a}',
    '\u{103f}'..='\u{1055}',
    '\u{105a}'..='\u{105d}',
    '\u{1061}'..='\u{1061}',
    '\u{1065}'..='\u{1066}',
    '\u{106e}'..='\u{1070}',
    '\u{1075}'..='\u{1081}',
    '\u{108e}'..='\u{108e}',
    '\u{1090}'..='\u{1099}',
    '\u{109e}'..='\u{109f}',
    '\u{2200}'..='\u{22ff}',
    '\u{2a00}'..='\u{2aff}',
    '\u{a840}'..='\u{a877}',
    '\u{a9e0}'..='\u{a9e4}',
    '\u{a9e6}'..='\u{a9fe}',
    '\u{aa60}'..='\u{aa7a}',
    '\u{aa7e}'..='\u{aa7f}',
    '\u{10ac0}'..='\u{10ae4}',
    '\u{10aeb}'..='\u{10af6}',
];

/// Characters the ideographic variation selectors, and U+FE00 to U+FE0D,
/// apply to: every character with Unicode's `Ideographic` property except
/// the Khitan filler, which is removed. Generated from Swift 6.4.2's
/// `Unicode.Scalar.Properties.isIdeographic` (Unicode 17.0), and checked as
/// [`EMOJI_VARIATION_BASES`] is.
pub const IDEOGRAPHIC_VARIATION_BASES: &[RangeInclusive<char>] = &[
    '\u{3006}'..='\u{3007}',
    '\u{3021}'..='\u{3029}',
    '\u{3038}'..='\u{303a}',
    '\u{3400}'..='\u{4dbf}',
    '\u{4e00}'..='\u{9fff}',
    '\u{f900}'..='\u{fa6d}',
    '\u{fa70}'..='\u{fad9}',
    '\u{16ff2}'..='\u{16ff6}',
    '\u{17000}'..='\u{18cd5}',
    '\u{18cff}'..='\u{18d1e}',
    '\u{18d80}'..='\u{18df2}',
    '\u{1b170}'..='\u{1b2fb}',
    '\u{20000}'..='\u{2a6df}',
    '\u{2a700}'..='\u{2b81d}',
    '\u{2b820}'..='\u{2cead}',
    '\u{2ceb0}'..='\u{2ebe0}',
    '\u{2ebf0}'..='\u{2ee5d}',
    '\u{2f800}'..='\u{2fa1d}',
    '\u{30000}'..='\u{3134a}',
    '\u{31350}'..='\u{33479}',
];

/// Characters the Mongolian free variation selectors apply to: the
/// Mongolian block's letters (general category Lo). Generated and checked
/// as [`EMOJI_VARIATION_BASES`] is.
pub const MONGOLIAN_VARIATION_BASES: &[RangeInclusive<char>] = &[
    '\u{1820}'..='\u{1842}',
    '\u{1844}'..='\u{1878}',
    '\u{1880}'..='\u{1884}',
    '\u{1887}'..='\u{18a8}',
    '\u{18aa}'..='\u{18aa}',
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

/// Whether `selector` applies to `base`, with `after` the character that
/// follows it (see the crate documentation). No base table holds white
/// space, a joiner, a selector or a character that draws nothing, so at most
/// one selector follows each base.
fn selector_applies(selector: char, base: char, after: Option<char>) -> bool {
    match selector {
        '\u{fe0e}' => is_in(EMOJI_VARIATION_BASES, base),
        '\u{fe0f}' => {
            is_in(EMOJI_VARIATION_BASES, base)
                || (is_in(KEYCAP_BASES, base) && after == Some(ENCLOSING_KEYCAP))
        }
        '\u{fe00}'..='\u{fe0d}' => {
            is_in(STANDARDIZED_VARIATION_BASES, base) || is_in(IDEOGRAPHIC_VARIATION_BASES, base)
        }
        '\u{e0100}'..='\u{e01ef}' => is_in(IDEOGRAPHIC_VARIATION_BASES, base),
        '\u{180b}'..='\u{180d}' | '\u{180f}' => is_in(MONGOLIAN_VARIATION_BASES, base),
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
