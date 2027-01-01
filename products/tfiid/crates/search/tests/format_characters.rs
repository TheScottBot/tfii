//! WE4, WF22: matching ignores the invisible format characters, Unicode
//! category Cf, on both sides, and the results keep them as reported.

mod common;

use common::{EDGE, FIREFOX, NOTES, search_ids, thing};
use tfiid_search::{IndexInput, IndexedThing, SearchIndex};

/// The zero width space, non joiner and joiner, the direction mark, isolate
/// and override, the soft hyphen and the byte order mark.
const INVISIBLE: [char; 8] = [
    '\u{200b}', '\u{200c}', '\u{200d}', '\u{200f}', '\u{2068}', '\u{202e}', '\u{ad}', '\u{feff}',
];

fn index_of(things: Vec<IndexedThing>) -> SearchIndex {
    SearchIndex::build(IndexInput {
        things,
        ..IndexInput::default()
    })
    .expect("well formed")
}

#[test]
fn an_invisible_character_in_any_matched_field_is_ignored() {
    for invisible in INVISIBLE {
        let broken = |text: &str| {
            let (start, rest) = text.split_at(3);
            format!("{invisible}{start}{invisible}{rest}")
        };
        let title = broken("quarterly");
        let index = index_of(vec![
            thing("t:title", &title, "browser.tab", FIREFOX).build(),
            thing("t:alias", "one", "browser.tab", FIREFOX)
                .alias(&broken("workbench"))
                .build(),
            thing("t:metadata", "two", "browser.tab", FIREFOX)
                .metadata("branch", &broken("hotfix"), true)
                .build(),
        ]);
        for (query, expected) in [
            ("quarterly", "t:title"),
            ("workbench", "t:alias"),
            ("hotfix", "t:metadata"),
        ] {
            assert_eq!(search_ids(&index, query, 10), [expected], "{invisible:?}");
        }
        let found = common::search(&index, "quarterly", 10, tfiid_search::RecencyMode::Off);
        assert_eq!(found[0].thing.details.title.as_str(), title);
    }
}

#[test]
fn an_invisible_character_in_the_query_is_ignored() {
    let index = index_of(vec![
        thing("t:notes", "Shopping list", "window", NOTES).build(),
        thing("t:edge", "Mail", "window", EDGE).build(),
    ]);
    for invisible in INVISIBLE {
        for (query, expected) in [
            (format!("sh{invisible}opping"), vec!["t:notes"]),
            (format!("app:no{invisible}tes"), vec!["t:notes"]),
            (
                format!("app{invisible}:\"ed{invisible}ge\""),
                vec!["t:edge"],
            ),
            // Nothing that can be seen was typed: no term, so everything.
            (invisible.to_string(), vec!["t:edge", "t:notes"]),
        ] {
            assert_eq!(search_ids(&index, &query, 10), expected, "{query:?}");
        }
    }
}

#[test]
fn an_app_filter_ignores_an_invisible_character_in_the_applications_name() {
    let hidden = common::FixtureApplication {
        display_name: "Micro\u{200b}soft Edge",
        ..EDGE
    };
    let index = index_of(vec![thing("t:edge", "Mail", "window", hidden).build()]);
    for query in ["app:\"Microsoft Edge\"", "microsoft"] {
        assert_eq!(search_ids(&index, query, 10), ["t:edge"], "{query:?}");
    }
}
