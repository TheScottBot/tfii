//! WE4 tests first: recency changes the order only when enabled (section 7).

mod common;

use common::{GOLAND, NOTES, fixture_registry, search, thing};
use tfiid_search::{IndexInput, RecencyMode, SearchIndex};

fn ids_of(index: &SearchIndex, query: &str, recency: RecencyMode) -> Vec<String> {
    common::result_ids(&search(index, query, 200, recency))
}

/// Three Things that match "report" equally, the last focused most recently.
fn equally_matching_input(recency_ranks: [Option<u32>; 3]) -> IndexInput {
    let mut things = Vec::new();
    for (position, rank) in recency_ranks.into_iter().enumerate() {
        let mut builder = thing(
            &format!("notes:{position}"),
            "Report",
            "macos.window",
            NOTES,
        );
        if let Some(rank) = rank {
            builder = builder.recency(rank);
        }
        things.push(builder.build());
    }
    IndexInput {
        things,
        ..IndexInput::default()
    }
}

#[test]
fn with_recency_off_focus_history_never_changes_the_order() {
    let never_focused = SearchIndex::build(equally_matching_input([None, None, None])).expect("ok");
    let focused =
        SearchIndex::build(equally_matching_input([Some(2), Some(1), Some(0)])).expect("ok");
    for query in ["report", "", "rep"] {
        assert_eq!(
            ids_of(&never_focused, query, RecencyMode::Off),
            ids_of(&focused, query, RecencyMode::Off),
            "order for {query:?}"
        );
    }
    assert_eq!(
        ids_of(&focused, "report", RecencyMode::Off),
        ["notes:0", "notes:1", "notes:2"]
    );
}

#[test]
fn with_recency_on_the_most_recently_focused_of_equal_matches_comes_first() {
    let focused =
        SearchIndex::build(equally_matching_input([Some(2), Some(1), Some(0)])).expect("ok");
    assert_eq!(
        ids_of(&focused, "report", RecencyMode::On),
        ["notes:2", "notes:1", "notes:0"]
    );
}

#[test]
fn with_recency_on_an_empty_query_lists_the_most_recent_first_and_unfocused_last() {
    let focused = SearchIndex::build(equally_matching_input([None, Some(1), Some(0)])).expect("ok");
    assert_eq!(
        ids_of(&focused, "", RecencyMode::On),
        ["notes:2", "notes:1", "notes:0"]
    );
}

#[test]
fn with_recency_on_a_recent_but_weaker_match_can_overtake_a_slightly_stronger_one() {
    let input = IndexInput {
        things: vec![
            thing("jb:1", "Reports", "jetbrains.project", GOLAND).build(),
            thing("jb:2", "Reports 2", "jetbrains.project", GOLAND)
                .recency(0)
                .build(),
        ],
        ..IndexInput::default()
    };
    let index = SearchIndex::build(input).expect("ok");
    assert_eq!(
        ids_of(&index, "reports", RecencyMode::Off),
        ["jb:1", "jb:2"]
    );
    assert_eq!(ids_of(&index, "reports", RecencyMode::On), ["jb:2", "jb:1"]);
}

#[test]
fn recency_never_lifts_a_parent_only_match_above_an_own_title_match() {
    let mut input = fixture_registry();
    for indexed in &mut input.things {
        let is_parent_only_match = indexed.thing.id.as_str() == common::fixture_ids::SPEC_TAB;
        indexed.recency = Some(tfiid_search::RecencyRank(
            u32::from(!is_parent_only_match) * 50,
        ));
    }
    let index = SearchIndex::build(input).expect("ok");
    let results = ids_of(&index, "stopbath", RecencyMode::On);
    let spec_position = results
        .iter()
        .position(|id| id == common::fixture_ids::SPEC_TAB)
        .expect("found");
    let session_position = results
        .iter()
        .position(|id| id == common::fixture_ids::STOPBATH_SESSION)
        .expect("found");
    assert!(session_position < spec_position, "{results:?}");
}
