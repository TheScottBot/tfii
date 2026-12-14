//! Provider supplied text made safe for a terminal (section 12). A title,
//! a context line or a reason holding escape sequences could otherwise move
//! the cursor, clear the screen, retitle the window or worse, so the human
//! output passes every value through [`printable`]. The machine output keeps
//! text exactly and escapes instead every character [`is_terminal_hazard`]
//! names.
//!
//! Which characters go is not decided here: the rule is the shared one in
//! `shared/rust/tfii-displayable-text`, which the panels and the macOS
//! provider's blank title test use too, so a title reads the same wherever
//! it is shown.

/// Whether `character` may be removed from untrusted text before it reaches
/// a terminal: a control character (C0, which holds escape, bell, backspace,
/// carriage return, tab and line feed; DEL; and C1, which holds the eight bit
/// control sequence introducer), one of the shared disguising characters, a
/// joiner or a variation selector. Joiners, selectors and a recommended
/// subdivision flag's tags are kept by [`printable`] where they join or
/// apply to a character, but the machine output escapes them all, since an
/// escape reads back as the same character.
#[must_use]
pub fn is_terminal_hazard(character: char) -> bool {
    tfii_displayable_text::may_be_removed(character)
}

/// `text` as the shared rule shows it (`tfii_displayable_text::displayable`).
/// Each hazard is removed rather than replaced, as section 12 asks, and every
/// other character is kept, so text in any script reads as the provider
/// wrote it. Line feeds and tabs go too, because the human output gives each
/// value its own line and separates fields with tabs. Joiners stay only
/// between two visible characters that are not ASCII, so a family emoji and
/// a Persian word keep theirs.
#[must_use]
pub fn printable(text: &str) -> String {
    tfii_displayable_text::displayable(text)
}

#[cfg(test)]
mod tests {
    use super::printable;

    #[test]
    fn every_c0_c1_and_delete_character_is_stripped_and_nothing_else_below_u_00a0() {
        for code_point in 0_u32..=0xA0 {
            let character = char::from_u32(code_point).expect("a scalar value");
            let shown = printable(&format!("a{character}b"));
            let is_terminal_control = code_point < 0x20 || (0x7F..=0x9F).contains(&code_point);
            if is_terminal_control {
                assert_eq!(shown, "ab", "U+{code_point:04X} is stripped");
            } else {
                assert_eq!(
                    shown,
                    format!("a{character}b"),
                    "U+{code_point:04X} is kept"
                );
            }
        }
    }

    #[test]
    fn bidirectional_zero_width_byte_order_and_separator_characters_are_stripped() {
        let hazards = [
            0x061C, 0x200B, 0x200C, 0x200D, 0x200E, 0x200F, 0x2028, 0x2029, 0x202A, 0x202B, 0x202C,
            0x202D, 0x202E, 0x2060, 0x2061, 0x2062, 0x2063, 0x2064, 0x2066, 0x2067, 0x2068, 0x2069,
            0xFEFF,
        ];
        for code_point in hazards {
            let character = char::from_u32(code_point).expect("a scalar value");
            assert_eq!(
                printable(&format!("gnp{character}.exe")),
                "gnp.exe",
                "U+{code_point:04X} is stripped"
            );
        }
    }

    #[test]
    fn ordinary_text_in_any_script_is_kept_as_it_is() {
        let ordinary = "Café ☕ שלום 日本語 🙂 tab-31 / Actions";
        assert_eq!(printable(ordinary), ordinary);
    }

    #[test]
    fn an_escape_sequence_loses_its_escape_so_the_terminal_shows_it_as_text() {
        assert_eq!(printable("\u{1b}[2JTitle\u{7}"), "[2JTitle");
    }

    #[test]
    fn a_family_emoji_keeps_its_joiners_and_a_joiner_beside_ascii_goes() {
        let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
        assert_eq!(printable(family), family);
        assert_eq!(printable("a\u{200d}b\u{200c}c"), "abc");
    }

    #[test]
    fn tag_characters_go_except_in_a_recommended_subdivision_flag() {
        let scotland = "\u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}";
        assert_eq!(printable(scotland), scotland);
        assert_eq!(printable("Plan\u{e0068}\u{e0069}\u{e007f}"), "Plan");
    }
}
