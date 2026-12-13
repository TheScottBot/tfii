//! The Things a query matches, unranked and unlimited, for a filtered
//! subscription (section 6, revision 22): exactly the Things a search for the
//! same query would return were its limit past every Thing.

mod common;

use std::collections::BTreeSet;

use common::fixture_ids as ids;
use common::{fixture_index, search_ids, synthetic_registry};
use tfiid_search::{SearchIndex, parse_query};

/// Below the search limit's largest value, so an unlimited search returns
/// every match.
const SYNTHETIC_THING_COUNT: usize = 180;

fn matching_ids(index: &SearchIndex, query: &str) -> BTreeSet<String> {
    let parsed = parse_query(query).expect("the query is accepted");
    index
        .matching_things(&parsed)
        .into_iter()
        .map(|id| id.to_string())
        .collect()
}

fn searched_ids(index: &SearchIndex, query: &str) -> BTreeSet<String> {
    search_ids(index, query, 200).into_iter().collect()
}

const QUERIES: [&str; 12] = [
    "",
    "stopbath",
    "stop bath",
    "inbox",
    "mozilla",
    "kind:browser",
    "kind:macos.window",
    "app:firefox",
    "app:Firefox kind:browser.tab",
    "provider:macos-windows",
    "pull requests",
    "nothing will ever match this text",
];

#[test]
fn the_things_a_query_matches_are_the_things_an_unlimited_search_returns() {
    let index = fixture_index();
    assert!(index.len() < 200, "the fixture fits one unlimited search");
    for query in QUERIES {
        assert_eq!(
            matching_ids(&index, query),
            searched_ids(&index, query),
            "{query:?}"
        );
    }
}

#[test]
fn the_same_holds_over_synthetic_registries() {
    for seed in 1..=8 {
        let index =
            SearchIndex::build(synthetic_registry(SYNTHETIC_THING_COUNT, seed)).expect("built");
        for query in QUERIES {
            assert_eq!(
                matching_ids(&index, query),
                searched_ids(&index, query),
                "seed {seed}, {query:?}"
            );
        }
    }
}

#[test]
fn a_collapsed_generic_window_never_matches_even_an_empty_query() {
    let index = fixture_index();
    assert!(!matching_ids(&index, "").contains(ids::GENERIC_FIREFOX_WINDOW));
}
