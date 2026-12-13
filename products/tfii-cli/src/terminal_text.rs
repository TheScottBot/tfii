//! Provider supplied text made safe for a terminal (section 12). A title,
//! a context line or a reason holding escape sequences could otherwise move
//! the cursor, clear the screen, retitle the window or worse, so the human
//! output passes every value through [`printable`]. The machine output keeps
//! text exactly and escapes control characters instead.

/// Characters that are not control characters but still make text read as
/// something it is not, as inclusive ranges of code points: the Arabic
/// letter mark; the zero width space, non joiner and joiner and the left to
/// right and right to left marks; the line and paragraph separators; the
/// bidirectional embeddings and overrides; the word joiner, the invisible
/// operators and the bidirectional isolates; and the byte order mark. A
/// right to left override makes `gnp.exe` read as `exe.png`, and a zero
/// width character makes two different titles look the same. One table, so
/// the tray and the panels can adopt the same set.
pub const DISGUISING_CHARACTERS: &[(u32, u32)] = &[
    (0x061C, 0x061C),
    (0x200B, 0x200F),
    (0x2028, 0x202E),
    (0x2060, 0x2069),
    (0xFEFF, 0xFEFF),
];

/// Whether `character` must never reach a terminal from untrusted text: a
/// control character (C0, which holds escape, bell, backspace, carriage
/// return, tab and line feed; DEL; and C1, which holds the eight bit control
/// sequence introducer), or one of [`DISGUISING_CHARACTERS`].
#[must_use]
pub fn is_terminal_hazard(character: char) -> bool {
    let code_point = u32::from(character);
    character.is_control()
        || DISGUISING_CHARACTERS
            .iter()
            .any(|(first, last)| (*first..=*last).contains(&code_point))
}

/// `text` without its terminal hazards (see [`is_terminal_hazard`]). Each is
/// removed rather than replaced, as section 12 asks, and every other
/// character is kept, so text in any script reads as the provider wrote it.
/// Line feeds and tabs go too, because the human output gives each value its
/// own line and separates fields with tabs. Joiners go with the rest, so an
/// emoji sequence joined by one shows as its parts.
#[must_use]
pub fn printable(text: &str) -> String {
    text.chars()
        .filter(|character| !is_terminal_hazard(*character))
        .collect()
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
}
