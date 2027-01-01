//! The invisible format characters matching ignores (section 7, WF22).
//!
//! A browser writes a zero width space into every one of its window titles,
//! and text copied from a page can carry one into a query. The person sees
//! neither, so the matcher sees neither. The Thing keeps its title as its
//! provider wrote it.

use std::ops::RangeInclusive;

/// Unicode general category Cf, as of Unicode 17.0, in order. Written out
/// because the standard library does not tell a character's category.
const FORMAT_CHARACTERS: &[RangeInclusive<char>] = &[
    '\u{ad}'..='\u{ad}',
    '\u{600}'..='\u{605}',
    '\u{61c}'..='\u{61c}',
    '\u{6dd}'..='\u{6dd}',
    '\u{70f}'..='\u{70f}',
    '\u{890}'..='\u{891}',
    '\u{8e2}'..='\u{8e2}',
    '\u{180e}'..='\u{180e}',
    '\u{200b}'..='\u{200f}',
    '\u{202a}'..='\u{202e}',
    '\u{2060}'..='\u{2064}',
    '\u{2066}'..='\u{206f}',
    '\u{feff}'..='\u{feff}',
    '\u{fff9}'..='\u{fffb}',
    '\u{110bd}'..='\u{110bd}',
    '\u{110cd}'..='\u{110cd}',
    '\u{13430}'..='\u{1343f}',
    '\u{1bca0}'..='\u{1bca3}',
    '\u{1d173}'..='\u{1d17a}',
    '\u{e0001}'..='\u{e0001}',
    '\u{e0020}'..='\u{e007f}',
];

/// Whether matching ignores the character.
pub(crate) fn is_format_character(character: char) -> bool {
    !character.is_ascii()
        && FORMAT_CHARACTERS
            .iter()
            .any(|range| range.contains(&character))
}

/// The matcher's view of a text: the text without its format characters.
pub(crate) fn without_format_characters(text: &str) -> String {
    text.chars()
        .filter(|character| !is_format_character(*character))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{FORMAT_CHARACTERS, without_format_characters};

    #[test]
    fn the_ranges_are_in_order_and_apart() {
        for pair in FORMAT_CHARACTERS.windows(2) {
            assert!(pair[0].end() < pair[1].start(), "{pair:?}");
        }
        // Unicode 17.0 has 170 characters of category Cf.
        let listed: usize = FORMAT_CHARACTERS
            .iter()
            .map(|range| range.clone().count())
            .sum();
        assert_eq!(listed, 170);
    }

    #[test]
    fn only_format_characters_are_left_out() {
        assert_eq!(
            without_format_characters("\u{feff}Mi\u{200b}cro\u{ad}soft\u{200f} Edge\u{2069}"),
            "Microsoft Edge"
        );
        // Letters, a combining mark, a variation selector and every space
        // are none of them category Cf.
        let kept = "Café e\u{301} ☎\u{fe0f} a\u{a0}b\u{2003}c\u{2028}d";
        assert_eq!(without_format_characters(kept), kept);
    }
}
