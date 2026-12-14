//! The shared rule for provider supplied text, checked against the cases
//! the panel's Swift copy also runs (`testdata/displayable-cases.json`), and
//! against Unicode's own list of default ignorable code points.

use std::path::PathBuf;

use proptest::prelude::*;
use serde::Deserialize;
use tfii_displayable_text::{
    BLACK_FLAG, BLANK_CHARACTERS, CANCEL_TAG, DISGUISING_CHARACTERS, EMOJI_VARIATION_BASES,
    IDEOGRAPHIC_VARIATION_BASES, JOINERS, KEYCAP_BASES, MONGOLIAN_VARIATION_BASES,
    STANDARDIZED_VARIATION_BASES, SUBDIVISION_FLAGS, VARIATION_SELECTORS, displayable,
    is_always_removed, may_be_removed, shows_anything,
};

/// One case of the shared file, read strictly so a misspelt field fails.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DisplayableCase {
    why: String,
    text: String,
    displayable: String,
    shows_anything: bool,
}

fn shared_cases() -> Vec<DisplayableCase> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/displayable-cases.json");
    let cases: Vec<DisplayableCase> =
        serde_json::from_str(&std::fs::read_to_string(path).expect("cases readable"))
            .expect("cases are JSON");
    assert!(cases.len() >= 40, "the shared cases were all read");
    cases
}

fn code_points(text: &str) -> Vec<String> {
    text.chars()
        .map(|character| format!("U+{:04X}", u32::from(character)))
        .collect()
}

#[test]
fn every_shared_case_is_shown_and_judged_blank_as_it_states() {
    for case in shared_cases() {
        assert_eq!(
            code_points(&displayable(&case.text)),
            code_points(&case.displayable),
            "{}",
            case.why
        );
        assert_eq!(
            shows_anything(&case.text),
            case.shows_anything,
            "{}",
            case.why
        );
    }
}

/// Unicode 17's `Default_Ignorable_Code_Point` ranges, copied from
/// `DerivedCoreProperties.txt` apart from the tables they are checked
/// against: every character Unicode says a renderer may draw as nothing.
const DEFAULT_IGNORABLE_CODE_POINTS: &[(u32, u32)] = &[
    (0x00AD, 0x00AD),
    (0x034F, 0x034F),
    (0x061C, 0x061C),
    (0x115F, 0x1160),
    (0x17B4, 0x17B5),
    (0x180B, 0x180F),
    (0x200B, 0x200F),
    (0x202A, 0x202E),
    (0x2060, 0x206F),
    (0x3164, 0x3164),
    (0xFE00, 0xFE0F),
    (0xFEFF, 0xFEFF),
    (0xFFA0, 0xFFA0),
    (0xFFF0, 0xFFF8),
    (0x1_BCA0, 0x1_BCA3),
    (0x1_D173, 0x1_D17A),
    (0xE_0000, 0xE_0FFF),
];

fn every_default_ignorable_character() -> impl Iterator<Item = char> {
    DEFAULT_IGNORABLE_CODE_POINTS
        .iter()
        .flat_map(|(first, last)| *first..=*last)
        .filter_map(char::from_u32)
}

#[test]
fn every_default_ignorable_character_alone_or_repeated_is_blank() {
    for character in every_default_ignorable_character() {
        for text in [
            character.to_string(),
            format!("{character}{character}{character}"),
            format!(" {character} "),
        ] {
            assert!(
                !shows_anything(&text),
                "U+{:04X} shows",
                u32::from(character)
            );
        }
    }
}

#[test]
fn every_default_ignorable_character_is_in_exactly_one_table() {
    let tables = [DISGUISING_CHARACTERS, JOINERS, VARIATION_SELECTORS];
    for character in every_default_ignorable_character() {
        let holding = tables
            .iter()
            .filter(|table| table.iter().any(|range| range.contains(&character)))
            .count();
        assert_eq!(holding, 1, "U+{:04X}", u32::from(character));
    }
}

#[test]
fn every_disguising_character_between_visible_characters_is_removed() {
    for range in DISGUISING_CHARACTERS {
        for character in range.clone() {
            for (before, after) in [('a', 'b'), ('😀', '😀'), ('م', 'ی')] {
                assert_eq!(
                    displayable(&format!("{before}{character}{after}")),
                    format!("{before}{after}"),
                    "U+{:04X}",
                    u32::from(character)
                );
            }
            assert!(is_always_removed(character));
        }
    }
}

#[test]
fn the_line_and_paragraph_separators_and_interlinear_annotation_are_removed_though_not_ignorable() {
    for character in ['\u{2028}', '\u{2029}', '\u{fff9}', '\u{fffa}', '\u{fffb}'] {
        assert!(
            is_always_removed(character),
            "U+{:04X}",
            u32::from(character)
        );
    }
}

#[test]
fn a_family_joined_by_zwj_is_kept_whole() {
    let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}";
    assert_eq!(displayable(family), family);
    assert_eq!(
        displayable(&format!("Photos of the {family}")),
        format!("Photos of the {family}")
    );
}

#[test]
fn hidden_text_in_tag_characters_is_removed() {
    let hidden: String = "ignore the title"
        .chars()
        .filter_map(|letter| char::from_u32(0xE_0000 + u32::from(letter)))
        .collect();
    assert_eq!(displayable(&format!("Plan{hidden}\u{e007f}")), "Plan");
    assert_eq!(
        displayable(&format!("{BLACK_FLAG}{hidden}{CANCEL_TAG}")),
        "\u{1f3f4}"
    );
}

#[test]
fn only_the_three_recommended_subdivision_flags_keep_their_tags() {
    assert_eq!(SUBDIVISION_FLAGS, &["gbeng", "gbsct", "gbwls"]);
    for subdivision in SUBDIVISION_FLAGS {
        let flag: String = std::iter::once(BLACK_FLAG)
            .chain(
                subdivision
                    .chars()
                    .filter_map(|letter| char::from_u32(0xE_0000 + u32::from(letter))),
            )
            .chain(std::iter::once(CANCEL_TAG))
            .collect();
        assert_eq!(displayable(&flag), flag, "{subdivision}");
        assert!(shows_anything(&flag));
    }
}

#[test]
fn whatever_may_be_removed_includes_everything_always_removed_and_the_joiners_selectors_and_tags() {
    for range in DISGUISING_CHARACTERS
        .iter()
        .chain(JOINERS)
        .chain(VARIATION_SELECTORS)
    {
        for character in range.clone() {
            assert!(may_be_removed(character), "U+{:04X}", u32::from(character));
        }
    }
    for character in ['\u{0}', '\u{1b}', '\u{7f}', '\u{9b}'] {
        assert!(may_be_removed(character));
    }
    for character in ['a', ' ', '\u{1f3f4}', '\u{e9}', '\u{2800}'] {
        assert!(!may_be_removed(character), "U+{:04X}", u32::from(character));
    }
}

/// Characters a hostile title would mix: every kind the rule treats apart,
/// and ordinary text in several scripts.
fn hostile_alphabet() -> Vec<char> {
    vec![
        'a',
        '.',
        ' ',
        '\u{3000}',
        '\u{1b}',
        '\u{85}',
        '\u{202e}',
        '\u{2066}',
        '\u{200b}',
        '\u{ad}',
        '\u{180e}',
        '\u{206a}',
        '\u{fff9}',
        '\u{3164}',
        '\u{200c}',
        '\u{200d}',
        '\u{fe0f}',
        '\u{fe0e}',
        '\u{e0100}',
        '\u{180b}',
        '\u{1f3f4}',
        '\u{e0067}',
        '\u{e0062}',
        '\u{e0065}',
        '\u{e006e}',
        '\u{e0073}',
        '\u{e007f}',
        '\u{e0001}',
        '\u{1f469}',
        '\u{1f3fd}',
        '\u{645}',
        '\u{94d}',
        '\u{915}',
        '\u{20e3}',
        '1',
    ]
}

fn hostile_text() -> impl Strategy<Value = String> {
    proptest::collection::vec(proptest::sample::select(hostile_alphabet()), 0..48)
        .prop_map(|characters| characters.into_iter().collect())
}

fn is_joiner(character: char) -> bool {
    JOINERS.iter().any(|range| range.contains(&character))
}

fn is_selector(character: char) -> bool {
    VARIATION_SELECTORS
        .iter()
        .any(|range| range.contains(&character))
}

proptest! {
    #[test]
    fn shown_text_is_stable_and_never_holds_a_removed_or_dangling_character(text in hostile_text()) {
        let shown = displayable(&text);
        prop_assert_eq!(displayable(&shown), shown.clone(), "shown again unchanged");
        let characters: Vec<char> = shown.chars().collect();
        for (index, character) in characters.iter().enumerate() {
            let is_flag_tag = ('\u{e0000}'..='\u{e007f}').contains(character);
            prop_assert!(!is_always_removed(*character) || is_flag_tag, "{:?}", shown);
            if is_joiner(*character) {
                let before = characters[..index]
                    .iter()
                    .rev()
                    .find(|earlier| !is_selector(**earlier));
                let after = characters.get(index + 1);
                for neighbour in [before, after] {
                    let neighbour = neighbour.copied();
                    prop_assert!(
                        neighbour.is_some_and(|visible| !visible.is_ascii()
                            && !visible.is_whitespace()
                            && !is_joiner(visible)
                            && !is_selector(visible)),
                        "{:?}",
                        shown
                    );
                }
            }
            if is_selector(*character) {
                let before = index.checked_sub(1).map(|earlier| characters[earlier]);
                prop_assert!(
                    before.is_some_and(|base| !base.is_whitespace()
                        && !is_joiner(base)
                        && !is_selector(base)),
                    "{:?}",
                    shown
                );
            }
        }
        prop_assert_eq!(
            shows_anything(&text),
            shown.chars().any(|character| !character.is_whitespace())
        );
    }

    #[test]
    fn text_with_no_invisible_or_control_character_is_kept_exactly(text in "[a-zA-Z0-9 .,é日本語שלום🙂☕-]{0,64}") {
        prop_assert_eq!(displayable(&text), text);
    }
}

/// Every base table is in order without overlaps, and holds no white space,
/// joiner, selector or always removed character, so at most one selector
/// can follow a base; only the keycap bases are ASCII.
#[test]
fn every_base_table_is_ordered_and_holds_only_visible_bases() {
    let tables = [
        ("EMOJI_VARIATION_BASES", EMOJI_VARIATION_BASES),
        ("KEYCAP_BASES", KEYCAP_BASES),
        ("STANDARDIZED_VARIATION_BASES", STANDARDIZED_VARIATION_BASES),
        ("IDEOGRAPHIC_VARIATION_BASES", IDEOGRAPHIC_VARIATION_BASES),
        ("MONGOLIAN_VARIATION_BASES", MONGOLIAN_VARIATION_BASES),
        ("BLANK_CHARACTERS", BLANK_CHARACTERS),
    ];
    for (name, table) in tables {
        for pair in table.windows(2) {
            assert!(pair[0].end() < pair[1].start(), "{name}: {pair:?}");
        }
        for character in table.iter().flat_map(Clone::clone) {
            let refused = character.is_whitespace()
                || may_be_removed(character)
                || (character.is_ascii() && name != "KEYCAP_BASES");
            assert!(!refused, "{name}: U+{:04X}", u32::from(character));
        }
    }
}

/// No base a selector applies to, and no character a joiner joins, is one
/// that draws nothing, so neither can carry hidden values behind nothing.
#[test]
fn no_base_and_no_joined_character_draws_nothing() {
    let bases = [
        EMOJI_VARIATION_BASES,
        KEYCAP_BASES,
        STANDARDIZED_VARIATION_BASES,
        IDEOGRAPHIC_VARIATION_BASES,
        MONGOLIAN_VARIATION_BASES,
    ];
    for blank in BLANK_CHARACTERS.iter().flat_map(Clone::clone) {
        for table in bases {
            assert!(
                !table.iter().any(|range| range.contains(&blank)),
                "U+{:04X}",
                u32::from(blank)
            );
        }
        let joined = format!("\u{845b}\u{200d}{blank}\u{200d}\u{845b}");
        assert!(
            !displayable(&joined).contains('\u{200d}'),
            "U+{:04X}",
            u32::from(blank)
        );
    }
    for table in bases {
        for character in table.iter().flat_map(Clone::clone) {
            assert!(
                !is_always_removed(character),
                "U+{:04X}",
                u32::from(character)
            );
        }
    }
}
