//! What is known of a character by itself, whatever font draws it.

/// Characters that belong to the cluster before them, so they stay in the
/// font of the character they modify when it has them: combining marks,
/// joiners, variation selectors, emoji modifiers and tags. Without them a
/// font that lacks an accent would split a letter from it.
pub(crate) fn continues_cluster(character: char) -> bool {
    matches!(
        u32::from(character),
        0x0300..=0x036f
            | 0x0483..=0x0489
            | 0x0591..=0x05c7
            | 0x0610..=0x061a
            | 0x064b..=0x065f
            | 0x0670
            | 0x06d6..=0x06ed
            | 0x1ab0..=0x1aff
            | 0x1dc0..=0x1dff
            | 0x200c..=0x200d
            | 0x20d0..=0x20ff
            | 0xfe00..=0xfe0f
            | 0xfe20..=0xfe2f
            | 0x1_f3fb..=0x1_f3ff
            | 0xe_0020..=0xe_007f
            | 0xe_0100..=0xe_01ef
    )
}

/// Spaces between words stay in the font around them, so a run of CJK or
/// Arabic is shaped as one run rather than word by word.
pub(crate) fn is_space_between_words(character: char) -> bool {
    matches!(character, ' ' | '\u{a0}' | '\u{3000}')
}

/// Whether anything is seen of the character: it is not a space, a control,
/// or one of those Unicode calls ignorable by default, such as marks of
/// direction and joining, fillers and tags, or a sign whose glyph is blank
/// until it is shaped with the letters around it.
pub(crate) fn is_seen(character: char) -> bool {
    !(character.is_whitespace()
        || character.is_control()
        || matches!(
            u32::from(character),
            0xad | 0x034f
                | 0x061c
                | 0x115f..=0x1160
                | 0x17b4..=0x17b5
                | 0x180b..=0x180f
                | 0x200b..=0x200f
                | 0x202a..=0x202e
                | 0x2060..=0x206f
                // The braille pattern with no dots.
                | 0x2800
                | 0x3164
                | 0xfe00..=0xfe0f
                | 0xfeff
                | 0xffa0
                | 0xfff0..=0xfff8
                // The viramas of Masaram Gondi and Gunjala Gondi.
                | 0x1_1d45
                | 0x1_1d97
                | 0x1_bca0..=0x1_bca3
                | 0x1_d173..=0x1_d17a
                | 0xe_0000..=0xe_0fff
        ))
}
