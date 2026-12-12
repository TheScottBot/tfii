//! The second round: collapse carry over against the D2 tiers, the recency
//! merge, determinism under many collapses, and cutting and reporting long
//! parent chains, against the crate root's rewritten account of them.

use crate::collapse_probes::association;
use crate::common::{
    FIREFOX, FixtureApplication, SeededSequence, WINDOW_PROVIDER, result_ids, search, search_ids,
    synthetic_registry, thing,
};
use tfiid_search::index::MAX_PARENT_DEPTH;
use tfiid_search::{
    CollapsedAssociation, IndexInput, IndexRefusal, IndexedThing, RecencyMode, SearchIndex,
};

const QUIET: FixtureApplication = FixtureApplication {
    display_name: "Qu",
    bundle_identifier: "org.fixture.qu",
    provider: "qu",
};

fn build(things: Vec<IndexedThing>, collapsed: Vec<CollapsedAssociation>) -> SearchIndex {
    SearchIndex::build(IndexInput {
        things,
        collapsed,
        ..IndexInput::default()
    })
    .expect("well formed")
}

/// A richer window found only by its generic twin's alias ranks in the own
/// tier, above a Thing whose parent is titled with that exact text; a tab of
/// the richer window is not found by its parent's carried over alias, since
/// D2 makes only parent titles a matched field.
#[test]
fn a_carried_over_alias_ranks_in_the_own_tier_and_never_reaches_children() {
    let things = vec![
        thing("bridge:window", "", "browser.window", FIREFOX).build(),
        thing("bridge:tab", "zzz", "browser.tab", FIREFOX)
            .parent("bridge:window")
            .build(),
        thing("windows:generic", "Generic", "macos.window", FIREFOX)
            .provider(WINDOW_PROVIDER)
            .alias("mailbox")
            .build(),
        thing("other:parent", "mailbox", "probe.container", QUIET).build(),
        thing("other:child", "qqq", "probe.leaf", QUIET)
            .parent("other:parent")
            .recency(0)
            .build(),
    ];
    let index = build(
        things,
        vec![association("windows:generic", "bridge:window")],
    );
    for recency in [RecencyMode::Off, RecencyMode::On] {
        let ids = result_ids(&search(&index, "mailbox", 200, recency));
        let richer = ids.iter().position(|id| id == "bridge:window");
        let child = ids.iter().position(|id| id == "other:child");
        assert!(richer.is_some() && child.is_some(), "{ids:?}");
        assert!(richer < child, "{recency:?}: {ids:?}");
        assert!(!ids.contains(&"bridge:tab".to_owned()), "{ids:?}");
        assert!(!ids.contains(&"windows:generic".to_owned()), "{ids:?}");
    }
}

#[test]
fn the_richer_thing_takes_the_more_recent_rank_of_the_pair() {
    let index_with = |generic_rank: Option<u32>, richer_rank: Option<u32>| {
        let mut richer = thing("bridge:window", "same", "browser.window", FIREFOX);
        if let Some(rank) = richer_rank {
            richer = richer.recency(rank);
        }
        let mut generic =
            thing("windows:generic", "same", "macos.window", FIREFOX).provider(WINDOW_PROVIDER);
        if let Some(rank) = generic_rank {
            generic = generic.recency(rank);
        }
        let things = vec![
            richer.build(),
            generic.build(),
            thing("a:rival", "same", "probe.kind", QUIET)
                .recency(3)
                .build(),
        ];
        build(
            things,
            vec![association("windows:generic", "bridge:window")],
        )
    };
    let first_with_recency =
        |index: &SearchIndex| result_ids(&search(index, "", 10, RecencyMode::On))[0].clone();
    assert_eq!(
        first_with_recency(&index_with(Some(0), None)),
        "bridge:window"
    );
    assert_eq!(
        first_with_recency(&index_with(Some(0), Some(9))),
        "bridge:window"
    );
    assert_eq!(
        first_with_recency(&index_with(Some(8), Some(1))),
        "bridge:window"
    );
    assert_eq!(first_with_recency(&index_with(Some(5), None)), "a:rival");
    assert_eq!(first_with_recency(&index_with(None, None)), "a:rival");
    assert_eq!(
        result_ids(&search(
            &index_with(Some(0), None),
            "",
            10,
            RecencyMode::Off
        )),
        ["a:rival", "bridge:window"]
    );
}

/// The synthetic registry with a generic twin for every browser window, half
/// of them focused, so many collapses and recency merges are in play.
fn registry_with_many_collapses() -> IndexInput {
    let mut input = synthetic_registry(1_500, 17);
    let mut sequence = SeededSequence::new(3);
    let windows: Vec<(String, bool)> = input
        .things
        .iter()
        .filter(|indexed| indexed.thing.details.kind.as_str() == "browser.window")
        .filter(|indexed| {
            !input
                .collapsed
                .iter()
                .any(|existing| existing.richer == indexed.thing.id)
        })
        .map(|indexed| {
            (
                indexed.thing.id.to_string(),
                indexed.thing.details.title.trim().is_empty(),
            )
        })
        .collect();
    for (position, (window_id, _)) in windows.iter().enumerate() {
        let generic_id = format!("macos-windows:9:twin-{position}");
        let mut generic = thing(
            &generic_id,
            &format!("Twin window {position} signal"),
            "macos.window",
            FIREFOX,
        )
        .provider(WINDOW_PROVIDER)
        .alias("twin");
        if sequence.next_below(2) == 0 {
            generic = generic.recency(u32::try_from(sequence.next_below(20)).expect("small"));
        }
        input.things.push(generic.build());
        input.collapsed.push(association(&generic_id, window_id));
    }
    assert!(windows.len() > 10, "the registry has browser windows");
    input
}

#[test]
fn many_collapses_give_the_same_results_and_contexts_in_any_supply_order() {
    let snapshot = |index: &SearchIndex, query: &str, recency: RecencyMode| {
        search(index, query, 200, recency)
            .into_iter()
            .map(|result| format!("{} {}", result.thing.id.as_str(), result.context.as_str()))
            .collect::<Vec<_>>()
    };
    let reference = SearchIndex::build(registry_with_many_collapses()).expect("well formed");
    for seed in [1_u64, 2, 3, 4] {
        let mut input = registry_with_many_collapses();
        let mut sequence = SeededSequence::new(seed);
        for position in (1..input.things.len()).rev() {
            input
                .things
                .swap(position, sequence.next_below(position + 1));
        }
        for position in (1..input.collapsed.len()).rev() {
            input
                .collapsed
                .swap(position, sequence.next_below(position + 1));
        }
        let reordered = SearchIndex::build(input).expect("well formed");
        for recency in [RecencyMode::Off, RecencyMode::On] {
            for query in [
                "",
                "twin",
                "signal",
                "window",
                "e",
                "kind:browser.window",
                "re",
            ] {
                assert_eq!(
                    snapshot(&reordered, query, recency),
                    snapshot(&reference, query, recency),
                    "{query:?} {recency:?} seed {seed}"
                );
            }
        }
    }
}

fn chain_things(length: usize, closes_into_cycle: bool) -> Vec<IndexedThing> {
    (0..length)
        .map(|position| {
            let builder = thing(
                &format!("level:{position:03}"),
                &format!("Level {position}"),
                "probe.folder",
                QUIET,
            );
            let parent = match (position, closes_into_cycle) {
                (0, false) => None,
                (0, true) => Some(length - 1),
                (_, _) => Some(position - 1),
            };
            match parent {
                Some(parent_position) => builder
                    .parent(&format!("level:{parent_position:03}"))
                    .build(),
                None => builder.build(),
            }
        })
        .collect()
}

#[test]
fn a_chain_past_the_depth_bound_is_cut_and_reported_once_per_deep_thing() {
    let length = MAX_PARENT_DEPTH + 6;
    let index = build(chain_things(length, false), Vec::new());
    let problems = index.thing_problems();
    let reported: Vec<String> = problems
        .iter()
        .map(|problem| {
            assert_eq!(problem.category(), "parent_chain_cut");
            assert_ne!(problem.to_string(), "");
            match problem {
                tfiid_search::ThingProblem::ParentChainCut { thing } => thing.to_string(),
            }
        })
        .collect();
    let expected: Vec<String> = ((MAX_PARENT_DEPTH + 1)..length)
        .map(|position| format!("level:{position:03}"))
        .collect();
    assert_eq!(reported, expected);
    assert_eq!(index.len(), length);
    assert_eq!(search_ids(&index, "", 200).len(), length);
    let deepest = format!("Level {}", length - 1);
    let found = search(&index, &format!("\"{deepest}\""), 1, RecencyMode::Off);
    assert_eq!(
        found[0].context.as_str(),
        format!(
            "Qu · Level {} · Level {} · Level {} · Folder",
            length - 4,
            length - 3,
            length - 2
        )
    );
}

#[test]
fn a_well_formed_index_reports_no_problems() {
    let index = build(chain_things(MAX_PARENT_DEPTH + 1, false), Vec::new());
    assert_eq!(index.thing_problems(), []);
}

/// The crate root: a cycle is refused, and "a cycle longer than the depth
/// bound is cut and reported for each Thing on it instead". The boundary is
/// probed on both sides; both lengths past the bound must behave alike.
#[test]
fn cycles_just_past_the_depth_bound_are_cut_and_reported_alike() {
    for length in [MAX_PARENT_DEPTH + 1, MAX_PARENT_DEPTH + 2] {
        let outcome = SearchIndex::build(IndexInput {
            things: chain_things(length, true),
            ..IndexInput::default()
        });
        match outcome {
            Ok(index) => assert_eq!(index.thing_problems().len(), length, "cycle of {length}"),
            Err(refusal) => panic!("a cycle of {length} was refused: {refusal}"),
        }
    }
}

#[test]
fn a_short_cycle_still_refuses_the_build() {
    let outcome = SearchIndex::build(IndexInput {
        things: chain_things(3, true),
        ..IndexInput::default()
    });
    let refusal = outcome.expect_err("a short cycle is refused");
    assert!(matches!(refusal, IndexRefusal::ParentCycle { .. }));
    assert_eq!(refusal.category(), "parent_cycle");
}

/// Problems reported for an index, or the refusal's category.
fn problem_count_or_refusal(things: Vec<IndexedThing>) -> Result<usize, &'static str> {
    SearchIndex::build(IndexInput {
        things,
        ..IndexInput::default()
    })
    .map(|index| index.thing_problems().len())
    .map_err(|refusal| refusal.category())
}

/// `tail_length` Things hanging in a line off `level:000` of `things`.
fn with_tail(mut things: Vec<IndexedThing>, tail_length: usize) -> Vec<IndexedThing> {
    for position in 0..tail_length {
        let parent = if position == 0 {
            "level:000".to_owned()
        } else {
            format!("tail:{:03}", position - 1)
        };
        things.push(
            thing(
                &format!("tail:{position:03}"),
                &format!("Tail {position}"),
                "probe.leaf",
                QUIET,
            )
            .parent(&parent)
            .build(),
        );
    }
    things
}

#[test]
fn chains_and_cycles_from_sixty_three_to_sixty_six_fall_on_the_documented_side() {
    for length in (MAX_PARENT_DEPTH - 1)..=(MAX_PARENT_DEPTH + 2) {
        let expected_cycle = if length <= MAX_PARENT_DEPTH {
            Err("parent_cycle")
        } else {
            Ok(length)
        };
        assert_eq!(
            problem_count_or_refusal(chain_things(length, true)),
            expected_cycle,
            "cycle of {length}"
        );
        let deepest_ancestor_count = length - 1;
        assert_eq!(
            problem_count_or_refusal(chain_things(length, false)),
            Ok(deepest_ancestor_count.saturating_sub(MAX_PARENT_DEPTH)),
            "chain of {length}"
        );
    }
}

#[test]
fn chains_hanging_off_cycles_follow_the_cycle_they_hang_from() {
    for tail_length in [1, 5, MAX_PARENT_DEPTH + 3] {
        assert_eq!(
            problem_count_or_refusal(with_tail(chain_things(3, true), tail_length)),
            Err("parent_cycle"),
            "tail of {tail_length} off a cycle of 3"
        );
        assert_eq!(
            problem_count_or_refusal(with_tail(chain_things(MAX_PARENT_DEPTH, true), tail_length)),
            Err("parent_cycle"),
            "tail of {tail_length} off a cycle of 64"
        );
        let long_cycle = MAX_PARENT_DEPTH + 1;
        assert_eq!(
            problem_count_or_refusal(with_tail(chain_things(long_cycle, true), tail_length)),
            Ok(long_cycle + tail_length),
            "tail of {tail_length} off a cycle of 65"
        );
    }
}
