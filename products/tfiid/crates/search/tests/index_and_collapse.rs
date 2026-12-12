//! WE4: the WD7 collapse, the faults an index refuses, and a refused query
//! reaching the caller through search.

mod common;

use common::fixture_ids as ids;
use common::{
    FIREFOX, NOTES, WINDOW_PROVIDER, fixture_index, search, search_ids, search_params, thing,
};
use tfii_protocol::generated::ThingId;
use tfiid_search::index::MAX_PARENT_DEPTH;
use tfiid_search::{
    CollapsedAssociation, IndexInput, IndexRefusal, QueryRefusal, RecencyMode, SearchIndex,
    ThingProblem,
};

fn thing_id(text: &str) -> ThingId {
    ThingId::try_from(text).expect("fits")
}

fn association(generic: &str, richer: &str) -> CollapsedAssociation {
    CollapsedAssociation {
        generic: thing_id(generic),
        richer: thing_id(richer),
    }
}

#[test]
fn a_collapsed_generic_window_is_never_a_result_of_its_own() {
    let index = fixture_index();
    for query in ["inbox", "mozilla", "", "kind:macos.window", "app:firefox"] {
        assert!(
            !search_ids(&index, query, 200)
                .iter()
                .any(|id| id == ids::GENERIC_FIREFOX_WINDOW),
            "{query:?}"
        );
    }
}

#[test]
fn the_generic_windows_title_finds_the_richer_window_it_was_collapsed_into() {
    let results = search_ids(&fixture_index(), "mozilla", 200);
    assert_eq!(
        results.first().map(String::as_str),
        Some(ids::FIREFOX_WINDOW)
    );
}

#[test]
fn a_blank_richer_window_is_named_in_its_tabs_context_by_the_generic_windows_title() {
    let results = search(&fixture_index(), "pull requests", 1, RecencyMode::Off);
    assert_eq!(
        results.first().map(|result| result.context.to_string()),
        Some("Firefox · Inbox, Mozilla Firefox · Browser tab".to_owned())
    );
}

#[test]
fn without_the_association_the_generic_window_is_an_ordinary_result() {
    let mut input = common::fixture_registry();
    input.collapsed.clear();
    let index = SearchIndex::build(input).expect("well formed");
    assert!(
        search_ids(&index, "mozilla", 200)
            .iter()
            .any(|id| id == ids::GENERIC_FIREFOX_WINDOW)
    );
}

fn two_things() -> Vec<tfiid_search::IndexedThing> {
    vec![
        thing("a:1", "One", "browser.window", FIREFOX).build(),
        thing("a:2", "Two", "macos.window", FIREFOX)
            .provider(WINDOW_PROVIDER)
            .build(),
    ]
}

/// A chain of Things whose deepest has `ancestor_count` ancestors.
fn chain_with_ancestors(ancestor_count: usize) -> IndexInput {
    IndexInput {
        things: (0..=ancestor_count)
            .map(|depth| {
                let builder = thing(&format!("d:{depth}"), "Deep", "browser.tab", FIREFOX);
                if depth == 0 {
                    builder.build()
                } else {
                    builder.parent(&format!("d:{}", depth - 1)).build()
                }
            })
            .collect(),
        ..IndexInput::default()
    }
}

/// Three windows with the given associations among them.
fn three_windows_associated(collapsed: Vec<CollapsedAssociation>) -> IndexInput {
    IndexInput {
        things: vec![
            thing("a:1", "One", "browser.window", FIREFOX).build(),
            thing("a:2", "Two", "macos.window", FIREFOX).build(),
            thing("a:3", "Three", "macos.window", FIREFOX).build(),
        ],
        collapsed,
        ..IndexInput::default()
    }
}

fn refusal_for(input: IndexInput) -> IndexRefusal {
    SearchIndex::build(input).expect_err("the input is refused")
}

#[test]
fn two_things_with_one_id_are_refused() {
    let duplicate = IndexInput {
        things: vec![
            thing("a:1", "One", "browser.tab", FIREFOX).build(),
            thing("a:1", "Again", "browser.tab", FIREFOX).build(),
        ],
        ..IndexInput::default()
    };
    assert_eq!(
        refusal_for(duplicate),
        IndexRefusal::DuplicateThingId {
            thing: thing_id("a:1")
        }
    );
}

/// A cycle of `length` Things, each the parent of the next.
fn cycle_of(length: usize) -> IndexInput {
    IndexInput {
        things: (0..length)
            .map(|position| {
                thing(&format!("c:{position}"), "Loop", "browser.tab", FIREFOX)
                    .parent(&format!("c:{}", (position + 1) % length))
                    .build()
            })
            .collect(),
        ..IndexInput::default()
    }
}

#[test]
fn a_cycle_within_the_depth_bound_is_refused_and_one_past_it_is_cut_and_reported() {
    // Each Thing on a cycle of length n has n - 1 ancestors before itself.
    assert!(matches!(
        refusal_for(cycle_of(MAX_PARENT_DEPTH)),
        IndexRefusal::ParentCycle { .. }
    ));
    for length in [MAX_PARENT_DEPTH + 1, MAX_PARENT_DEPTH + 2] {
        let index = SearchIndex::build(cycle_of(length))
            .unwrap_or_else(|refusal| panic!("a cycle of {length} is cut, not refused: {refusal}"));
        let expected: Vec<ThingProblem> = (0..length)
            .map(|position| ThingProblem::ParentChainCut {
                thing: thing_id(&format!("c:{position}")),
            })
            .collect();
        assert_eq!(
            index.thing_problems(),
            expected.as_slice(),
            "length {length}"
        );
        assert_eq!(search_ids(&index, "loop", 200).len(), length);
    }
}

#[test]
fn a_parent_cycle_is_refused() {
    let cycle = IndexInput {
        things: vec![
            thing("a:1", "One", "browser.tab", FIREFOX)
                .parent("a:2")
                .build(),
            thing("a:2", "Two", "browser.tab", FIREFOX)
                .parent("a:1")
                .build(),
        ],
        ..IndexInput::default()
    };
    assert!(matches!(
        refusal_for(cycle),
        IndexRefusal::ParentCycle { .. }
    ));
}

#[test]
fn an_overly_deep_chain_of_parents_is_cut_and_reported() {
    let deepest = format!("d:{}", MAX_PARENT_DEPTH + 1);
    let mut input = chain_with_ancestors(MAX_PARENT_DEPTH + 1);
    input.things[0].thing.details.title =
        tfii_protocol::generated::Title::try_from("Rootmost").expect("fits");
    let index = SearchIndex::build(input).expect("a deep chain never refuses the whole index");
    assert_eq!(
        index.thing_problems(),
        [ThingProblem::ParentChainCut {
            thing: thing_id(&deepest)
        }]
    );
    let found = search_ids(&index, "rootmost", 200);
    assert!(found.contains(&"d:1".to_owned()), "{found:?}");
    assert!(
        !found.contains(&deepest),
        "the cut chain no longer reaches the root: {found:?}"
    );
}

#[test]
fn two_generics_collapsed_into_one_richer_thing_are_refused() {
    let input =
        three_windows_associated(vec![association("a:2", "a:1"), association("a:3", "a:1")]);
    assert!(matches!(
        refusal_for(input),
        IndexRefusal::AmbiguousAssociation { .. }
    ));
}

#[test]
fn every_field_of_a_collapsed_generic_finds_the_richer_thing() {
    let input = IndexInput {
        things: vec![
            thing("a:1", "", "browser.window", FIREFOX).build(),
            thing("a:2", "Window title", "macos.window", NOTES)
                .provider(WINDOW_PROVIDER)
                .alias("mailbox")
                .metadata("space", "Workspace Seven", true)
                .metadata("secret", "hiddenvalue", false)
                .build(),
        ],
        collapsed: vec![association("a:2", "a:1")],
        ..IndexInput::default()
    };
    let index = SearchIndex::build(input).expect("well formed");
    for query in ["window title", "mailbox", "seven", "notes"] {
        assert_eq!(search_ids(&index, query, 10), ["a:1"], "{query:?}");
    }
    assert_eq!(search_ids(&index, "hiddenvalue", 10), Vec::<String>::new());
}

#[test]
fn the_richer_thing_takes_the_more_recent_rank_of_the_pair() {
    let input = IndexInput {
        things: vec![
            thing("a:1", "Report", "browser.window", FIREFOX).build(),
            thing("a:2", "Other", "macos.window", FIREFOX)
                .provider(WINDOW_PROVIDER)
                .recency(0)
                .build(),
            thing("a:3", "Report", "browser.window", FIREFOX)
                .recency(1)
                .build(),
        ],
        collapsed: vec![association("a:2", "a:1")],
        ..IndexInput::default()
    };
    let index = SearchIndex::build(input).expect("well formed");
    assert_eq!(
        common::result_ids(&search(&index, "report", 10, RecencyMode::On)),
        ["a:1", "a:3"]
    );
}

#[test]
fn refusals_and_problems_have_distinct_categories() {
    let id = thing_id("a:1");
    let refusals = [
        IndexRefusal::DuplicateThingId { thing: id.clone() },
        IndexRefusal::ParentCycle { thing: id.clone() },
        IndexRefusal::AssociationNamesUnknownThing { thing: id.clone() },
        IndexRefusal::AmbiguousAssociation { thing: id.clone() },
        IndexRefusal::TooManyThings,
        IndexRefusal::ContextLineTooLong { thing: id.clone() },
    ];
    let problems = [ThingProblem::ParentChainCut { thing: id }];
    let mut categories: Vec<&str> = refusals
        .iter()
        .map(IndexRefusal::category)
        .chain(problems.iter().map(ThingProblem::category))
        .collect();
    assert!(categories.iter().all(|category| !category.is_empty()));
    categories.sort_unstable();
    categories.dedup();
    assert_eq!(categories.len(), refusals.len() + problems.len());
    assert!(
        problems
            .iter()
            .all(|problem| !problem.to_string().is_empty())
    );
}

#[test]
fn an_unknown_or_ambiguous_association_is_refused() {
    let unknown = IndexInput {
        things: two_things(),
        collapsed: vec![association("a:2", "a:9")],
        ..IndexInput::default()
    };
    assert_eq!(
        refusal_for(unknown),
        IndexRefusal::AssociationNamesUnknownThing {
            thing: thing_id("a:9")
        }
    );

    let itself = IndexInput {
        things: two_things(),
        collapsed: vec![association("a:1", "a:1")],
        ..IndexInput::default()
    };
    assert!(matches!(
        refusal_for(itself),
        IndexRefusal::AmbiguousAssociation { .. }
    ));

    let twice =
        three_windows_associated(vec![association("a:2", "a:1"), association("a:2", "a:3")]);
    assert!(matches!(
        refusal_for(twice),
        IndexRefusal::AmbiguousAssociation { .. }
    ));

    let chained =
        three_windows_associated(vec![association("a:2", "a:1"), association("a:3", "a:2")]);
    assert!(matches!(
        refusal_for(chained),
        IndexRefusal::AmbiguousAssociation { .. }
    ));
}

#[test]
fn a_chain_exactly_at_the_depth_bound_is_accepted() {
    let at_bound = chain_with_ancestors(MAX_PARENT_DEPTH);
    assert!(SearchIndex::build(at_bound).is_ok());
}

#[test]
fn every_refusal_explains_itself() {
    let refusal = IndexRefusal::DuplicateThingId {
        thing: thing_id("a:1"),
    };
    assert!(refusal.to_string().contains("a:1"));
}

#[test]
fn a_refused_query_reaches_the_caller_through_search() {
    let index = fixture_index();
    assert_eq!(
        index
            .search(&search_params("https://example.org", 10), RecencyMode::Off)
            .err(),
        Some(QueryRefusal::UnknownFilterField {
            field: "https".to_owned()
        })
    );
}

#[test]
fn an_empty_index_returns_no_results() {
    let index = SearchIndex::build(IndexInput::default()).expect("empty is fine");
    assert!(index.is_empty());
    assert_eq!(search_ids(&index, "", 200), Vec::<String>::new());
    assert_eq!(search_ids(&index, "stopbath", 200), Vec::<String>::new());
}
