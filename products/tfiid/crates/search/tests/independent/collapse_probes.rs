//! WD7 collapse and association faults, against WD7, section 4 and the
//! crate root's account of collapsed associations.

use crate::common::{FIREFOX, WINDOW_PROVIDER, search, search_ids, thing};
use tfii_protocol::generated::ThingId;
use tfiid_search::{
    CollapsedAssociation, IndexInput, IndexRefusal, IndexedThing, RecencyMode, SearchIndex,
};

pub fn association(generic: &str, richer: &str) -> CollapsedAssociation {
    CollapsedAssociation {
        generic: ThingId::try_from(generic).expect("fits"),
        richer: ThingId::try_from(richer).expect("fits"),
    }
}

fn generic_window(id: &str, title: &str) -> IndexedThing {
    thing(id, title, "macos.window", FIREFOX)
        .provider(WINDOW_PROVIDER)
        .build()
}

fn browser_window_with_tab() -> Vec<IndexedThing> {
    vec![
        thing("bridge:window", "", "browser.window", FIREFOX).build(),
        thing("bridge:tab", "Pull requests", "browser.tab", FIREFOX)
            .parent("bridge:window")
            .build(),
    ]
}

/// The first result for `query` in an index of a browser window and its tab,
/// with `generic` collapsed into the browser window.
fn first_found_collapsing(generic: IndexedThing, query: &str) -> Option<String> {
    let mut things = browser_window_with_tab();
    things.push(generic);
    let index = SearchIndex::build(IndexInput {
        things,
        collapsed: vec![association("windows:generic", "bridge:window")],
        ..IndexInput::default()
    })
    .expect("well formed");
    search_ids(&index, query, 200).into_iter().next()
}

#[test]
fn the_generic_window_is_never_a_result_under_any_filter_or_limit() {
    let mut things = browser_window_with_tab();
    things.push(generic_window("windows:generic", "Inbox, Mozilla Firefox"));
    let index = SearchIndex::build(IndexInput {
        things,
        collapsed: vec![association("windows:generic", "bridge:window")],
        ..IndexInput::default()
    })
    .expect("well formed");
    for query in [
        "",
        "inbox",
        "\"Inbox, Mozilla Firefox\"",
        "kind:macos.window",
        "provider:macos-windows",
        "app:firefox inbox",
    ] {
        for limit in [1, 200] {
            assert!(
                !search_ids(&index, query, limit).contains(&"windows:generic".to_owned()),
                "{query:?} limit {limit}"
            );
        }
    }
}

/// The crate root says collapsing loses "nothing it could be found by". A
/// generic window given an alias by the registry's alias rules, or carrying
/// searchable metadata, must still lead to the richer window.
#[test]
fn an_alias_of_the_generic_window_still_finds_the_richer_window() {
    let generic = thing(
        "windows:generic",
        "Inbox, Mozilla Firefox",
        "macos.window",
        FIREFOX,
    )
    .provider(WINDOW_PROVIDER)
    .alias("mailbox")
    .build();
    assert_eq!(
        first_found_collapsing(generic, "mailbox"),
        Some("bridge:window".to_owned())
    );
}

#[test]
fn searchable_metadata_of_the_generic_window_still_finds_the_richer_window() {
    let generic = thing(
        "windows:generic",
        "Inbox, Mozilla Firefox",
        "macos.window",
        FIREFOX,
    )
    .provider(WINDOW_PROVIDER)
    .metadata("space", "Workspace Seven", true)
    .build();
    assert_eq!(
        first_found_collapsing(generic, "seven"),
        Some("bridge:window".to_owned())
    );
}

/// Two generic windows collapsed into one richer window: either refused as
/// ambiguous (section 4: associate only on an unambiguous match), or shown the
/// same way whatever order the Things arrive in.
#[test]
fn two_generics_collapsed_into_one_richer_window_are_refused_or_order_independent() {
    let build = |generic_first: &str, generic_second: &str| {
        let mut things = browser_window_with_tab();
        things.push(generic_window(
            generic_first,
            &format!("Title of {generic_first}"),
        ));
        things.push(generic_window(
            generic_second,
            &format!("Title of {generic_second}"),
        ));
        SearchIndex::build(IndexInput {
            things,
            collapsed: vec![
                association("windows:one", "bridge:window"),
                association("windows:two", "bridge:window"),
            ],
            ..IndexInput::default()
        })
    };
    match (
        build("windows:one", "windows:two"),
        build("windows:two", "windows:one"),
    ) {
        (Ok(first_index), Ok(second_index)) => {
            let context_of = |index: &SearchIndex| {
                search(index, "pull", 1, RecencyMode::Off)
                    .first()
                    .map(|result| result.context.to_string())
            };
            assert_eq!(context_of(&first_index), context_of(&second_index));
        }
        (Err(first_refusal), Err(second_refusal)) => {
            assert!(matches!(
                first_refusal,
                IndexRefusal::AmbiguousAssociation { .. }
            ));
            assert!(matches!(
                second_refusal,
                IndexRefusal::AmbiguousAssociation { .. }
            ));
        }
        (first, second) => panic!("inconsistent: {first:?} and {second:?}"),
    }
}

#[test]
fn a_chain_of_collapses_and_unknown_names_are_refused() {
    let mut things = browser_window_with_tab();
    things.push(generic_window("windows:generic", "Generic"));
    let chained = SearchIndex::build(IndexInput {
        things: things.clone(),
        collapsed: vec![
            association("windows:generic", "bridge:window"),
            association("bridge:window", "bridge:tab"),
        ],
        ..IndexInput::default()
    });
    assert!(matches!(
        chained,
        Err(IndexRefusal::AmbiguousAssociation { .. })
    ));
    let unknown = SearchIndex::build(IndexInput {
        things,
        collapsed: vec![association("windows:missing", "bridge:window")],
        ..IndexInput::default()
    });
    assert!(matches!(
        unknown,
        Err(IndexRefusal::AssociationNamesUnknownThing { .. })
    ));
}

#[test]
fn a_richer_window_with_its_own_title_keeps_it_in_its_tabs_context() {
    let things = vec![
        thing("bridge:window", "Work", "browser.window", FIREFOX).build(),
        thing("bridge:tab", "Pull requests", "browser.tab", FIREFOX)
            .parent("bridge:window")
            .build(),
        generic_window("windows:generic", "Inbox, Mozilla Firefox"),
    ];
    let index = SearchIndex::build(IndexInput {
        things,
        collapsed: vec![association("windows:generic", "bridge:window")],
        ..IndexInput::default()
    })
    .expect("well formed");
    let results = search(&index, "pull", 1, RecencyMode::Off);
    assert_eq!(results[0].context.as_str(), "Firefox · Work · Tab");
    assert_eq!(
        search_ids(&index, "mozilla", 200),
        ["bridge:window", "bridge:tab"]
    );
}
