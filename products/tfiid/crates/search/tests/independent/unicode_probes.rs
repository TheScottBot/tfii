//! Non ASCII titles and queries, against section 7 (fuzzy, partial, ignoring
//! case as the crate root says) and WR13's spirit that a query must not find
//! an unrelated Thing.

use crate::common::{FixtureApplication, search_ids, thing};
use tfiid_search::{IndexInput, SearchIndex};

const QUIET: FixtureApplication = FixtureApplication {
    display_name: "Qu",
    bundle_identifier: "org.fixture.qu",
    provider: "qu",
};

fn index_of(titles: &[(&str, &str)]) -> SearchIndex {
    let things = titles
        .iter()
        .map(|(id, title)| thing(id, title, "probe.kind", QUIET).build())
        .collect();
    SearchIndex::build(IndexInput {
        things,
        ..IndexInput::default()
    })
    .expect("well formed")
}

#[test]
fn non_ascii_titles_are_found_by_their_own_text() {
    let index = index_of(&[
        ("t:cafe", "Café Müller"),
        ("t:tokyo", "東京タワー"),
        ("t:hebrew", "שלום עולם"),
        ("t:arabic", "مرحبا بالعالم"),
        ("t:rocket", "🚀 Launch plan"),
        ("t:family", "👨\u{200d}👩\u{200d}👧 photos"),
    ]);
    for (query, expected) in [
        ("café", "t:cafe"),
        ("müller", "t:cafe"),
        ("東京", "t:tokyo"),
        ("שלום", "t:hebrew"),
        ("بالعالم", "t:arabic"),
        ("🚀", "t:rocket"),
        ("👨\u{200d}👩\u{200d}👧", "t:family"),
    ] {
        assert_eq!(search_ids(&index, query, 10), [expected], "{query:?}");
    }
}

/// The crate root says terms match ignoring case; that must hold for letters
/// outside ASCII too, as `app:` filters already fold them.
#[test]
fn non_ascii_letters_match_ignoring_case() {
    let index = index_of(&[("t:cafe", "Café Müller"), ("t:greek", "Αθήνα notes")]);
    for (query, expected) in [
        ("CAFÉ", "t:cafe"),
        ("MÜLLER", "t:cafe"),
        ("αθήνα", "t:greek"),
    ] {
        assert_eq!(search_ids(&index, query, 10), [expected], "{query:?}");
    }
}

/// A non ASCII term must match whole characters: `é` is the bytes C3 A9, and
/// `ã©` holds C3 then A9 in order, but no `é`.
#[test]
fn a_non_ascii_term_never_matches_scattered_bytes_of_other_characters() {
    let index = index_of(&[("t:split", "ã©"), ("t:wide", "東a京")]);
    assert_eq!(search_ids(&index, "é", 10), Vec::<String>::new());
    assert_eq!(search_ids(&index, "棟", 10), Vec::<String>::new());
}

/// Canonically equivalent text should find the same Thing: a title written
/// with a combining acute accent and a query with the precomposed letter.
#[test]
#[ignore = "suggestion, not required by section 7: normalise titles and terms to one canonical form"]
fn canonically_equivalent_forms_find_each_other() {
    let index = index_of(&[("t:decomposed", "Cafe\u{301} menu")]);
    assert_eq!(search_ids(&index, "café", 10), ["t:decomposed"]);
}
