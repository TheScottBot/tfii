//! Ranking, limits, determinism, D2 and recency, against section 7, D2 and
//! the order documented in the crate root.

use std::collections::BTreeSet;

use crate::common::{
    FixtureApplication, SeededSequence, fixture_index, fixture_registry, result_ids, search,
    search_ids, synthetic_registry, thing,
};
use tfii_protocol::generated::{AliasName, AliasNameList};
use tfiid_search::{IndexInput, RecencyMode, RecencyRank, SearchIndex};

/// An application whose name holds none of the letters the probes search
/// for, so no probe matches through the application field by accident.
const QUIET: FixtureApplication = FixtureApplication {
    display_name: "Qu",
    bundle_identifier: "org.fixture.qu",
    provider: "qu",
};

const PROBE_QUERIES: &[&str] = &[
    "",
    "s",
    "re",
    "stopbath",
    "review draft",
    "a b c",
    "kind:browser.tab",
    "app:firefox update",
    "provider:terminal",
    "window",
    "e",
];

fn shuffled(mut input: IndexInput, seed: u64) -> IndexInput {
    let mut sequence = SeededSequence::new(seed);
    for position in (1..input.things.len()).rev() {
        let other = sequence.next_below(position + 1);
        input.things.swap(position, other);
    }
    input.collapsed.reverse();
    input
}

#[test]
fn a_smaller_limit_always_returns_a_prefix_of_a_larger_one() {
    let index = SearchIndex::build(synthetic_registry(2_000, 11)).expect("well formed");
    for recency in [RecencyMode::Off, RecencyMode::On] {
        for query in PROBE_QUERIES {
            let full = result_ids(&search(&index, query, 200, recency));
            assert!(full.len() <= 200);
            for limit in [1_i64, 2, 3, 7, 50, 199] {
                let partial = result_ids(&search(&index, query, limit, recency));
                let expected_length = full.len().min(usize::try_from(limit).expect("small"));
                assert_eq!(partial.len(), expected_length, "{query:?} limit {limit}");
                assert_eq!(
                    partial[..],
                    full[..expected_length],
                    "{query:?} limit {limit}"
                );
            }
        }
    }
}

#[test]
fn the_limit_of_two_hundred_is_reached_and_never_passed() {
    let index = SearchIndex::build(synthetic_registry(3_000, 4)).expect("well formed");
    assert_eq!(search_ids(&index, "", 200).len(), 200);
    assert_eq!(search_ids(&index, "e", 200).len(), 200);
    assert_eq!(search_ids(&index, "e", 1).len(), 1);
}

#[test]
fn results_are_unique_indexed_things_never_a_collapsed_generic() {
    let input = synthetic_registry(1_500, 21);
    let generic_ids: BTreeSet<String> = input
        .collapsed
        .iter()
        .map(|association| association.generic.to_string())
        .collect();
    let indexed_ids: BTreeSet<String> = input
        .things
        .iter()
        .map(|indexed| indexed.thing.id.to_string())
        .collect();
    let index = SearchIndex::build(input).expect("well formed");
    for query in PROBE_QUERIES
        .iter()
        .chain(&["kind:macos.window", "provider:macos-windows"])
    {
        let ids = search_ids(&index, query, 200);
        let unique: BTreeSet<&String> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "{query:?} repeats a Thing");
        for id in &ids {
            assert!(indexed_ids.contains(id), "{query:?} returned {id}");
            assert!(!generic_ids.contains(id), "{query:?} returned generic {id}");
        }
    }
}

#[test]
fn the_order_is_the_same_for_any_supply_order_and_on_every_rebuild() {
    let reference = SearchIndex::build(synthetic_registry(1_500, 8)).expect("well formed");
    let rebuilt = SearchIndex::build(synthetic_registry(1_500, 8)).expect("well formed");
    for seed in [1_u64, 2, 3] {
        let reordered =
            SearchIndex::build(shuffled(synthetic_registry(1_500, 8), seed)).expect("well formed");
        for recency in [RecencyMode::Off, RecencyMode::On] {
            for query in PROBE_QUERIES {
                let expected = result_ids(&search(&reference, query, 200, recency));
                assert_eq!(
                    result_ids(&search(&rebuilt, query, 200, recency)),
                    expected,
                    "{query:?} rebuilt"
                );
                assert_eq!(
                    result_ids(&search(&reordered, query, 200, recency)),
                    expected,
                    "{query:?} shuffled with seed {seed}"
                );
            }
        }
    }
}

#[test]
fn context_lines_do_not_depend_on_the_supply_order() {
    let reference = fixture_index();
    let reordered = SearchIndex::build(shuffled(fixture_registry(), 5)).expect("well formed");
    let contexts = |index: &SearchIndex| {
        search(index, "", 200, RecencyMode::Off)
            .into_iter()
            .map(|result| (result.thing.id.to_string(), result.context.to_string()))
            .collect::<Vec<_>>()
    };
    assert_eq!(contexts(&reordered), contexts(&reference));
}

/// Builds a registry where one Thing matches the needle only weakly in its own
/// title, and many children match only through an exact parent title, with
/// aliases, metadata and recency all favouring the children.
fn d2_adversarial_input() -> IndexInput {
    let mut things = vec![
        thing(
            "weak:own",
            "s x t x o x p x b x a x t x h",
            "probe.kind",
            QUIET,
        )
        .build(),
        thing("parent:exact", "stopbath", "probe.container", QUIET).build(),
    ];
    for position in 0..20 {
        things.push(
            thing(&format!("child:{position}"), "zzz", "probe.leaf", QUIET)
                .parent("parent:exact")
                .alias("unrelated")
                .metadata("note", "nothing here", true)
                .recency(u32::try_from(position % 10).expect("small"))
                .build(),
        );
    }
    IndexInput {
        things,
        ..IndexInput::default()
    }
}

#[test]
fn a_weak_own_title_match_outranks_every_exact_parent_only_match_with_recency_on() {
    let index = SearchIndex::build(d2_adversarial_input()).expect("well formed");
    for recency in [RecencyMode::Off, RecencyMode::On] {
        let ids = result_ids(&search(&index, "stopbath", 200, recency));
        let weak = ids.iter().position(|id| id == "weak:own").expect("matches");
        let first_child = ids
            .iter()
            .position(|id| id.starts_with("child:"))
            .expect("children match through the parent");
        assert!(weak < first_child, "{recency:?}: {ids:?}");
    }
}

#[test]
fn an_own_title_match_on_one_term_outranks_a_thing_matching_every_term_through_parents() {
    let things = vec![
        thing("own:partial", "stopbath", "probe.kind", QUIET)
            .parent("parent:spec")
            .build(),
        thing("parent:spec", "spec", "probe.container", QUIET).build(),
        thing("parent:both", "stopbath spec", "probe.container", QUIET).build(),
        thing("child:both", "zzz", "probe.leaf", QUIET)
            .parent("parent:both")
            .recency(0)
            .build(),
    ];
    let index = SearchIndex::build(IndexInput {
        things,
        ..IndexInput::default()
    })
    .expect("well formed");
    let ids = result_ids(&search(&index, "stopbath spec", 200, RecencyMode::On));
    let own = ids
        .iter()
        .position(|id| id == "own:partial")
        .expect("matches");
    let child = ids
        .iter()
        .position(|id| id == "child:both")
        .expect("matches");
    assert!(own < child, "{ids:?}");
}

#[test]
fn fields_weigh_in_section_seven_order_for_the_same_text() {
    let zebra_application = FixtureApplication {
        display_name: "zebra",
        bundle_identifier: "org.fixture.zebra",
        provider: "qu",
    };
    let things = vec![
        thing("by:title", "zebra", "probe.kind", QUIET).build(),
        thing("by:alias", "qq", "probe.kind", QUIET)
            .alias("zebra")
            .build(),
        thing("by:metadata", "qq", "probe.kind", QUIET)
            .metadata("note", "zebra", true)
            .build(),
        thing("by:application", "qq", "probe.kind", zebra_application).build(),
        thing("by:parent", "qq", "probe.kind", QUIET)
            .parent("by:title")
            .build(),
        thing("by:hidden", "qq", "probe.kind", QUIET)
            .metadata("note", "zebra", false)
            .build(),
    ];
    let index = SearchIndex::build(IndexInput {
        things,
        ..IndexInput::default()
    })
    .expect("well formed");
    assert_eq!(
        search_ids(&index, "zebra", 200),
        [
            "by:title",
            "by:alias",
            "by:metadata",
            "by:application",
            "by:parent"
        ]
    );
}

#[test]
fn with_recency_off_ranks_are_ignored_entirely() {
    let plain = synthetic_registry(1_500, 30);
    let mut focused = plain.clone();
    let mut sequence = SeededSequence::new(99);
    for indexed in &mut focused.things {
        if sequence.next_below(3) == 0 {
            let rank = u32::try_from(sequence.next_below(40)).expect("small");
            indexed.recency = Some(RecencyRank(rank));
        }
    }
    let plain_index = SearchIndex::build(plain).expect("well formed");
    let focused_index = SearchIndex::build(focused).expect("well formed");
    for query in PROBE_QUERIES {
        assert_eq!(
            result_ids(&search(&focused_index, query, 200, RecencyMode::Off)),
            result_ids(&search(&plain_index, query, 200, RecencyMode::Off)),
            "{query:?}"
        );
    }
}

#[test]
fn with_recency_on_an_empty_query_follows_focus_order_then_never_focused() {
    let mut things = Vec::new();
    for (id, rank) in [
        ("t:a", Some(3)),
        ("t:b", None),
        ("t:c", Some(0)),
        ("t:d", Some(25)),
    ] {
        let mut builder = thing(id, "same", "probe.kind", QUIET);
        if let Some(rank) = rank {
            builder = builder.recency(rank);
        }
        things.push(builder.build());
    }
    let index = SearchIndex::build(IndexInput {
        things,
        ..IndexInput::default()
    })
    .expect("well formed");
    assert_eq!(
        result_ids(&search(&index, "", 10, RecencyMode::On)),
        ["t:c", "t:a", "t:d", "t:b"]
    );
    assert_eq!(
        result_ids(&search(&index, "", 10, RecencyMode::Off)),
        ["t:a", "t:b", "t:c", "t:d"]
    );
}

#[test]
fn filters_combine_as_documented() {
    let index = fixture_index();
    let firefox_tabs = search_ids(&index, "kind:browser.tab app:FIREFOX", 200);
    assert_ne!(firefox_tabs, Vec::<String>::new());
    let edge_or_firefox = search_ids(&index, "app:edge app:org.mozilla.firefox kind:browser", 200);
    assert!(edge_or_firefox.len() > firefox_tabs.len());
    assert_eq!(search_ids(&index, "kind:browse", 200), Vec::<String>::new());
    assert_eq!(
        search_ids(&index, "kind:browser.", 200),
        Vec::<String>::new()
    );
    assert_eq!(
        search_ids(&index, "provider:Terminal", 200),
        Vec::<String>::new()
    );
    assert_eq!(
        search_ids(&index, "kind:terminal app:firefox", 200),
        Vec::<String>::new()
    );
    let goland = search_ids(&index, "app:goland", 200);
    assert!(goland.iter().all(|id| id.starts_with("jetbrains:")));
}

/// Alias bounds live in the schema's `AliasNameList` (32 names of 1 to 64
/// characters), shared with the registry (datum 0.7). A Thing at the bound
/// indexes and is found by its last alias, and one name more cannot be built.
#[test]
fn alias_names_at_the_schema_bound_index_and_one_more_cannot_be_built() {
    let longest_names: Vec<String> = (0..32).map(|position| format!("{position:0>64}")).collect();
    let mut crowded = thing("crowded", "crowded", "browser.tab", QUIET);
    for name in &longest_names {
        crowded = crowded.alias(name);
    }
    let things = vec![
        crowded.build(),
        thing("other", "unrelated", "probe.kind", QUIET).build(),
    ];
    let index = SearchIndex::build(IndexInput {
        things,
        ..IndexInput::default()
    })
    .expect("an alias list at the schema bound");
    assert_eq!(search_ids(&index, "unrelated", 10), ["other"]);
    assert_eq!(search_ids(&index, &longest_names[31], 1), ["crowded"]);
    let one_too_many: Vec<AliasName> = (0..33)
        .map(|position| AliasName::try_from(format!("a{position}").as_str()).expect("fits"))
        .collect();
    assert!(AliasNameList::new(one_too_many).is_none());
    assert!(AliasName::try_from("n".repeat(65).as_str()).is_err());
    assert!(AliasName::try_from("").is_err());
}

#[test]
fn text_at_the_protocol_bounds_is_still_matched() {
    let long_title = format!("{}stopbath", "x".repeat(1_016));
    let long_wide_title = format!("{}stopbath", "東".repeat(1_016));
    let long_metadata = format!("{}kestrel", "y".repeat(4_089));
    let things = vec![
        thing("t:long", &long_title, "probe.kind", QUIET).build(),
        thing("t:wide", &long_wide_title, "probe.kind", QUIET).build(),
        thing("t:meta", "qq", "probe.kind", QUIET)
            .metadata("note", &long_metadata, true)
            .build(),
    ];
    let index = SearchIndex::build(IndexInput {
        things,
        ..IndexInput::default()
    })
    .expect("well formed");
    let mut found = search_ids(&index, "stopbath", 10);
    found.sort();
    assert_eq!(found, ["t:long", "t:wide"]);
    assert_eq!(search_ids(&index, "kestrel", 10), ["t:meta"]);
}
