//! WE4 tests first: a ranking table of queries against the fixture registry,
//! including section 7's `StopBath` table (all six rows in the first ten
//! results), and the D2 constraint that every Thing whose own title matches
//! ranks above every Thing that matches only through a parent's title.

mod common;

use common::fixture_ids as ids;
use common::{
    FIREFOX, FixtureApplication, fixture_index, fixture_registry, result_ids, search, search_ids,
    thing,
};
use proptest::prelude::*;
use tfiid_search::{IndexInput, RecencyMode, SearchIndex};

fn position_of(results: &[String], id: &str) -> Option<usize> {
    results.iter().position(|result_id| result_id == id)
}

/// Section 7's table: each row's title and the context line it must carry.
const STOPBATH_TABLE: [(&str, &str, &str); 6] = [
    (ids::STOPBATH_PROJECT, "StopBath", "GoLand · Project"),
    (
        ids::ACTIONS_TAB,
        "StopBath / Actions",
        "Firefox · Browser tab",
    ),
    (ids::SPEC_TAB, "SPEC.md", "GoLand · StopBath · Editor tab"),
    (ids::STOPBATH_SESSION, "stopbath", "Terminal · Session"),
    (
        ids::DOCUMENTATION_TAB,
        "StopBath documentation",
        "Edge · Browser tab",
    ),
    (
        ids::ISSUES_TAB,
        "StopBath / Milestones",
        "Firefox · Browser tab 2 of 3 · left: Releases · right: Changelog",
    ),
];

#[test]
fn all_six_rows_of_the_stopbath_table_are_in_the_first_ten_results_with_their_context() {
    let results = search(&fixture_index(), "stopbath", 10, RecencyMode::Off);
    for (id, title, context) in STOPBATH_TABLE {
        let found = results
            .iter()
            .find(|result| result.thing.id.as_str() == id)
            .unwrap_or_else(|| panic!("{title} is missing from {:?}", result_ids(&results)));
        assert_eq!(found.thing.details.title.as_str(), title);
        assert_eq!(found.context.as_str(), context, "context of {title}");
    }
}

#[test]
fn own_title_matches_rank_above_parent_only_matches_for_stopbath() {
    let results = search_ids(&fixture_index(), "stopbath", 200);
    let own_title_matches = [
        ids::STOPBATH_PROJECT,
        ids::ACTIONS_TAB,
        ids::STOPBATH_SESSION,
        ids::DOCUMENTATION_TAB,
        ids::CHEMISTRY_TAB,
    ];
    let parent_only_matches = [ids::SPEC_TAB, ids::MAIN_TAB];
    for own in own_title_matches {
        for parent_only in parent_only_matches {
            let own_position = position_of(&results, own).expect("own match found");
            let parent_position =
                position_of(&results, parent_only).expect("parent only match found");
            assert!(
                own_position < parent_position,
                "{own} at {own_position} must rank above {parent_only} at {parent_position}"
            );
        }
    }
}

/// The ranking table: a query, the id that must come first (if any), ids that
/// must be present, and ids that must be absent.
struct RankingRow {
    query: &'static str,
    first: Option<&'static str>,
    present: &'static [&'static str],
    absent: &'static [&'static str],
}

const RANKING_TABLE: &[RankingRow] = &[
    RankingRow {
        query: "spec stopbath",
        first: Some(ids::SPEC_TAB),
        present: &[],
        absent: &[ids::MAIN_TAB, ids::STOPBATH_SESSION],
    },
    RankingRow {
        query: "actions",
        first: Some(ids::ACTIONS_TAB),
        present: &[],
        absent: &[],
    },
    RankingRow {
        query: "deploys",
        first: Some(ids::PIPELINE_TAB),
        present: &[],
        absent: &[],
    },
    RankingRow {
        query: "github stopbath",
        first: Some(ids::ACTIONS_TAB),
        present: &[ids::PULL_REQUESTS_TAB],
        absent: &[ids::STOPBATH_SESSION],
    },
    RankingRow {
        query: "darkroom",
        first: Some(ids::CHEMISTRY_TAB),
        present: &[],
        absent: &[],
    },
    RankingRow {
        query: "inbox",
        first: Some(ids::INBOX_TAB),
        present: &[ids::FIREFOX_WINDOW],
        absent: &[ids::GENERIC_FIREFOX_WINDOW],
    },
    RankingRow {
        query: "kind:browser.tab stopbath",
        first: Some(ids::ACTIONS_TAB),
        present: &[ids::DOCUMENTATION_TAB, ids::PULL_REQUESTS_TAB],
        absent: &[ids::STOPBATH_PROJECT, ids::SPEC_TAB, ids::STOPBATH_SESSION],
    },
    RankingRow {
        query: "kind:jetbrains stopbath",
        first: Some(ids::STOPBATH_PROJECT),
        present: &[ids::SPEC_TAB, ids::MAIN_TAB],
        absent: &[ids::ACTIONS_TAB, ids::PHOTON_PROJECT],
    },
    RankingRow {
        query: "kind:jetbrains.editor_tab stopbath",
        first: None,
        present: &[ids::SPEC_TAB, ids::MAIN_TAB],
        absent: &[ids::STOPBATH_PROJECT],
    },
    RankingRow {
        query: "app:edge stopbath",
        first: Some(ids::DOCUMENTATION_TAB),
        present: &[],
        absent: &[ids::ACTIONS_TAB],
    },
    RankingRow {
        query: "app:com.apple.Terminal",
        first: None,
        present: &[ids::STOPBATH_SESSION, ids::ZSH_SESSION],
        absent: &[ids::STOPBATH_PROJECT],
    },
    RankingRow {
        query: "provider:terminal",
        first: None,
        present: &[ids::STOPBATH_SESSION, ids::ZSH_SESSION],
        absent: &[ids::NOTES_WINDOW],
    },
    RankingRow {
        query: "\"stop bath\"",
        first: Some(ids::CHEMISTRY_TAB),
        present: &[],
        absent: &[ids::STOPBATH_SESSION],
    },
    RankingRow {
        query: "zqxj",
        first: None,
        present: &[],
        absent: &[ids::STOPBATH_PROJECT],
    },
];

#[test]
fn every_row_of_the_ranking_table_holds() {
    let index = fixture_index();
    for row in RANKING_TABLE {
        let results = search_ids(&index, row.query, 200);
        if let Some(first) = row.first {
            assert_eq!(
                results.first().map(String::as_str),
                Some(first),
                "first for {:?} in {results:?}",
                row.query
            );
        }
        for present in row.present {
            assert!(
                results.iter().any(|id| id == present),
                "{present} missing for {:?} in {results:?}",
                row.query
            );
        }
        for absent in row.absent {
            assert!(
                !results.iter().any(|id| id == absent),
                "{absent} present for {:?} in {results:?}",
                row.query
            );
        }
    }
}

#[test]
fn a_query_matching_nothing_returns_no_results_and_no_suggestions() {
    assert_eq!(
        search_ids(&fixture_index(), "zqxj", 200),
        Vec::<String>::new()
    );
}

#[test]
fn an_application_name_matches_every_thing_of_that_application() {
    let results = search_ids(&fixture_index(), "goland", 200);
    let mut sorted_results = results.clone();
    sorted_results.sort();
    let mut expected = vec![
        ids::STOPBATH_PROJECT.to_owned(),
        ids::SPEC_TAB.to_owned(),
        ids::MAIN_TAB.to_owned(),
        ids::PHOTON_PROJECT.to_owned(),
        ids::SERVER_TAB.to_owned(),
    ];
    expected.sort();
    assert_eq!(sorted_results, expected);
}

#[test]
fn results_never_exceed_the_limit() {
    let index = fixture_index();
    assert_eq!(search_ids(&index, "stopbath", 2).len(), 2);
    assert_eq!(search_ids(&index, "", 3).len(), 3);
    assert_eq!(search_ids(&index, "", 200).len(), index.len() - 1);
}

#[test]
fn the_order_does_not_depend_on_the_order_things_were_supplied() {
    let forwards = fixture_index();
    let mut reversed_input = fixture_registry();
    reversed_input.things.reverse();
    let reversed = SearchIndex::build(reversed_input).expect("well formed");
    for query in ["stopbath", "", "go", "s", "kind:browser.tab", "app:firefox"] {
        assert_eq!(
            search_ids(&forwards, query, 200),
            search_ids(&reversed, query, 200),
            "order for {query:?}"
        );
    }
}

#[test]
fn equally_matching_things_are_ordered_by_the_documented_tie_breaks() {
    let input = IndexInput {
        things: vec![
            thing("tie:3", "Notes b", "macos.window", FIREFOX).build(),
            thing("tie:1", "notes", "macos.window", FIREFOX).build(),
            thing("tie:2", "Notes", "macos.window", FIREFOX).build(),
            thing("tie:0", "Notes b", "macos.window", FIREFOX).build(),
        ],
        ..IndexInput::default()
    };
    let index = SearchIndex::build(input).expect("well formed");
    // Shorter titles first, then titles compared without case, then ids.
    assert_eq!(
        search_ids(&index, "", 10),
        ["tie:1", "tie:2", "tie:0", "tie:3"]
    );
}

/// Letters that never appear in the generated needle, so a title made of
/// them can only match through a parent.
const NON_MATCHING_LETTERS: &str = "[k-z]{1,12}";

/// An application whose display name holds none of the needle's letters, so
/// no Thing in the property test matches through its application.
const TORUS: FixtureApplication = FixtureApplication {
    display_name: "Torus",
    bundle_identifier: "org.fixture.torus",
    provider: "torus",
};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// For random registries: a Thing whose own title holds the needle ranks
    /// above every Thing that matches only through a parent's title.
    #[test]
    fn own_title_matches_always_outrank_parent_only_matches(
        needle in "[a-j]{3,8}",
        own_prefixes in prop::collection::vec("[a-j ]{0,6}", 1..12),
        child_titles in prop::collection::vec(NON_MATCHING_LETTERS, 1..12),
        recency_enabled in any::<bool>(),
    ) {
        let mut things = Vec::new();
        let mut own_ids = Vec::new();
        for (position, prefix) in own_prefixes.iter().enumerate() {
            let id = format!("own:{position}");
            things.push(
                thing(&id, &format!("{prefix}{needle}"), "jetbrains.project", TORUS)
                    .recency(u32::try_from(position).expect("small")).build(),
            );
            own_ids.push(id);
        }
        let mut child_ids = Vec::new();
        for (position, title) in child_titles.iter().enumerate() {
            let id = format!("child:{position}");
            let parent = format!("own:{}", position % own_prefixes.len());
            things.push(
                thing(&id, title, "jetbrains.editor_tab", TORUS)
                    .parent(&parent)
                    .recency(0)
                    .build(),
            );
            child_ids.push(id);
        }
        let index = SearchIndex::build(IndexInput { things, ..IndexInput::default() })
            .expect("well formed");
        let recency = if recency_enabled { RecencyMode::On } else { RecencyMode::Off };
        let results = result_ids(&search(&index, &needle, 200, recency));
        let last_own = own_ids.iter().filter_map(|id| position_of(&results, id)).max();
        let first_child = child_ids.iter().filter_map(|id| position_of(&results, id)).min();
        prop_assert_eq!(
            own_ids.iter().filter(|id| position_of(&results, id).is_some()).count(),
            own_ids.len()
        );
        if let (Some(last_own), Some(first_child)) = (last_own, first_child) {
            prop_assert!(last_own < first_child, "{:?}", results);
        }
    }
}
