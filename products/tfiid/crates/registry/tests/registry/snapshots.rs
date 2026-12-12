//! Snapshot reconciliation across parts: what happens out of order, with a
//! part missing, and alongside changes.

use tfii_protocol::generated::{ProvidedThing, ProviderChange, ThingId};
use tfiid_registry::{AliasRuleSet, RefusalCategory, Registry, RegistryLimits, SessionEpoch};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, FeedEntry, TAB_KIND, added, changes, live_ids, new_registry,
    open, provided, removed, session_id, snapshot, snapshot_part, sorted_feed,
};

fn tabs(local_ids: &[&str]) -> Vec<ProvidedThing> {
    local_ids
        .iter()
        .map(|local_id| provided(local_id, TAB_KIND, "Tab"))
        .collect()
}

fn browser_with(local_ids: &[&str]) -> (Registry, SessionEpoch) {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, epoch, tabs(local_ids));
    (registry, epoch)
}

fn ids(epoch: SessionEpoch, local_ids: &[&str]) -> Vec<ThingId> {
    local_ids
        .iter()
        .map(|local_id| session_id(BROWSER_PROVIDER, epoch, local_id))
        .collect()
}

#[test]
fn things_in_a_part_are_live_before_the_last_part_arrives() {
    let (mut registry, epoch) = browser_with(&[]);
    let outcome = registry
        .apply_snapshot_part(epoch, snapshot_part(0, false, tabs(&["a"])))
        .expect("the session is live");
    assert_eq!(
        sorted_feed(&outcome),
        vec![FeedEntry::Added(ids(epoch, &["a"])[0].clone())]
    );
    assert_eq!(live_ids(&registry), ids(epoch, &["a"]));
}

#[test]
fn absent_things_are_removed_only_when_the_last_part_arrives() {
    let (mut registry, epoch) = browser_with(&["a", "b", "c"]);

    let first = registry
        .apply_snapshot_part(epoch, snapshot_part(0, false, tabs(&["a"])))
        .expect("the session is live");
    assert!(first.feed_changes.is_empty());
    assert_eq!(live_ids(&registry), ids(epoch, &["a", "b", "c"]));

    let last = registry
        .apply_snapshot_part(epoch, snapshot_part(1, true, tabs(&["b"])))
        .expect("the session is live");
    assert_eq!(
        sorted_feed(&last),
        vec![FeedEntry::Removed(ids(epoch, &["c"])[0].clone())]
    );
    assert_eq!(live_ids(&registry), ids(epoch, &["a", "b"]));
}

#[test]
fn a_part_after_a_missing_part_is_refused_counted_and_removes_nothing() {
    let (mut registry, epoch) = browser_with(&["a", "b"]);
    registry
        .apply_snapshot_part(epoch, snapshot_part(0, false, tabs(&["a"])))
        .expect("the session is live");

    // Part 1 never arrives, so part 2 cannot complete the snapshot: removing
    // what is absent would remove whatever part 1 held.
    let gap = registry
        .apply_snapshot_part(epoch, snapshot_part(2, true, tabs(&["c"])))
        .expect("the session is live");
    assert!(
        gap.feed_changes.is_empty(),
        "nothing in the part is applied"
    );
    assert_eq!(gap.refusals.len(), 1);
    assert_eq!(
        gap.refusals[0].category,
        RefusalCategory::SnapshotPartOutOfOrder
    );
    assert_eq!(gap.refusals[0].local_id, None);
    assert_eq!(live_ids(&registry), ids(epoch, &["a", "b"]));

    // The snapshot was abandoned, so the late part 1 is refused too, and only a
    // fresh part 0 starts again.
    let late = registry
        .apply_snapshot_part(epoch, snapshot_part(1, true, tabs(&["b"])))
        .expect("the session is live");
    assert_eq!(late.refusals.len(), 1);
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::SnapshotPartOutOfOrder),
        2
    );

    let fresh = registry
        .apply_snapshot_part(epoch, snapshot_part(0, true, tabs(&["b"])))
        .expect("the session is live");
    assert_eq!(
        sorted_feed(&fresh),
        vec![FeedEntry::Removed(ids(epoch, &["a"])[0].clone())]
    );
}

#[test]
fn a_later_part_with_no_snapshot_started_is_refused() {
    let (mut registry, epoch) = browser_with(&["a"]);
    let outcome = registry
        .apply_snapshot_part(epoch, snapshot_part(1, true, tabs(&[])))
        .expect("the session is live");
    assert_eq!(outcome.refusals.len(), 1);
    assert_eq!(live_ids(&registry), ids(epoch, &["a"]));
}

#[test]
fn a_repeated_part_is_refused() {
    let (mut registry, epoch) = browser_with(&["a", "b"]);
    registry
        .apply_snapshot_part(epoch, snapshot_part(0, false, tabs(&["a"])))
        .expect("the session is live");
    registry
        .apply_snapshot_part(epoch, snapshot_part(1, false, tabs(&["b"])))
        .expect("the session is live");
    let repeated = registry
        .apply_snapshot_part(epoch, snapshot_part(1, true, tabs(&["b"])))
        .expect("the session is live");
    assert_eq!(repeated.refusals.len(), 1);
    assert_eq!(live_ids(&registry), ids(epoch, &["a", "b"]));
}

#[test]
fn part_zero_restarts_a_snapshot_in_progress() {
    let (mut registry, epoch) = browser_with(&["a", "b"]);
    registry
        .apply_snapshot_part(epoch, snapshot_part(0, false, tabs(&["a"])))
        .expect("the session is live");
    let restarted = registry
        .apply_snapshot_part(epoch, snapshot_part(0, true, tabs(&["b"])))
        .expect("the session is live");
    assert_eq!(restarted.refusals, [] as [tfiid_registry::Refusal; 0]);
    assert_eq!(live_ids(&registry), ids(epoch, &["b"]));
}

/// Starts a snapshot of `first_part`, applies `change` before the last
/// part, then completes the snapshot with an empty last part.
fn change_during_a_snapshot(
    held: &[&str],
    first_part: &[&str],
    change: ProviderChange,
) -> (Registry, SessionEpoch) {
    let (mut registry, epoch) = browser_with(held);
    registry
        .apply_snapshot_part(epoch, snapshot_part(0, false, tabs(first_part)))
        .expect("the session is live");
    registry
        .apply_changes(epoch, changes(vec![change]))
        .expect("the session is live");
    registry
        .apply_snapshot_part(epoch, snapshot_part(1, true, tabs(&[])))
        .expect("the session is live");
    (registry, epoch)
}

#[test]
fn a_thing_added_by_a_change_during_a_snapshot_is_not_removed_by_it() {
    let (registry, epoch) =
        change_during_a_snapshot(&["a"], &["a"], added(provided("n", TAB_KIND, "New")));
    assert_eq!(live_ids(&registry), ids(epoch, &["a", "n"]));
}

#[test]
fn a_thing_removed_by_a_change_during_a_snapshot_stays_removed() {
    let (registry, epoch) = change_during_a_snapshot(&[], &["a", "b"], removed("a"));
    assert_eq!(live_ids(&registry), ids(epoch, &["b"]));
}

#[test]
fn a_removal_of_a_local_id_the_session_does_not_hold_is_counted() {
    let (mut registry, epoch) = browser_with(&["a"]);
    let outcome = registry
        .apply_changes(epoch, changes(vec![removed("never")]))
        .expect("the session is live");
    assert_eq!(outcome.refusals.len(), 1);
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::UnknownLocalIdRemoved),
        1
    );
}

#[test]
fn snapshots_of_one_session_never_remove_another_sessions_things() {
    let mut registry = new_registry();
    let chrome_epoch = open(&mut registry, BROWSER_PROVIDER, "Chrome", BROWSER_KINDS);
    let firefox_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, chrome_epoch, tabs(&["a"]));
    snapshot(&mut registry, firefox_epoch, tabs(&["a"]));
    snapshot(&mut registry, firefox_epoch, tabs(&[]));
    assert_eq!(live_ids(&registry), ids(chrome_epoch, &["a"]));
}

/// A browser session whose Thing bound is `maximum_things`, holding `held`.
fn bounded_browser_with(maximum_things: usize, held: &[&str]) -> (Registry, SessionEpoch) {
    let limits = RegistryLimits {
        maximum_sessions_per_provider: 1,
        maximum_things_per_session: maximum_things,
    };
    let mut registry = Registry::new(limits, AliasRuleSet::default());
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, epoch, tabs(held));
    (registry, epoch)
}

#[test]
fn a_full_session_replacing_every_thing_by_snapshot_keeps_the_new_things() {
    // The bound applies to what the snapshot leaves, not to the Things it is
    // about to replace.
    let (mut registry, epoch) = bounded_browser_with(3, &["a", "b", "c"]);
    snapshot(&mut registry, epoch, tabs(&["d", "e", "f"]));
    assert_eq!(live_ids(&registry), ids(epoch, &["d", "e", "f"]));
}

#[test]
fn a_snapshot_reporting_more_than_the_bound_keeps_the_first_reported_and_refuses_the_rest() {
    let (mut registry, epoch) = bounded_browser_with(3, &["a"]);
    registry
        .apply_snapshot_part(epoch, snapshot_part(0, false, tabs(&["p", "q"])))
        .expect("the session is live");
    let last = registry
        .apply_snapshot_part(epoch, snapshot_part(1, true, tabs(&["r", "s"])))
        .expect("the session is live");

    assert_eq!(live_ids(&registry), ids(epoch, &["p", "q", "r"]));
    assert_eq!(last.refusals.len(), 1);
    assert_eq!(
        last.refusals[0].category,
        RefusalCategory::TooManyThingsInSession
    );
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::TooManyThingsInSession),
        1
    );
}

fn held_by(registry: &Registry, epoch: SessionEpoch) -> usize {
    registry
        .sessions()
        .iter()
        .find(|session| session.epoch == epoch)
        .map_or(0, |session| session.thing_count)
}

/// Three tabs never reported before, named for the round.
fn fresh_tabs(round: usize) -> Vec<ProvidedThing> {
    (0..3)
        .map(|index| provided(&format!("r{round}-{index}"), TAB_KIND, "Tab"))
        .collect()
}

/// Starts six snapshots of fresh Things into a full session of bound 3,
/// doing `after_each_start` after each, and checks the session never holds
/// more than twice its bound.
fn restarted_snapshots_stay_within_twice_the_bound(
    after_each_start: impl Fn(&mut Registry, SessionEpoch),
) {
    let (mut registry, epoch) = bounded_browser_with(3, &["a", "b", "c"]);
    for round in 0..6 {
        registry
            .apply_snapshot_part(epoch, snapshot_part(0, false, fresh_tabs(round)))
            .expect("the session is live");
        after_each_start(&mut registry, epoch);
        assert!(held_by(&registry, epoch) <= 6, "round {round}");
    }
}

#[test]
fn restarting_a_snapshot_again_and_again_never_holds_more_than_twice_the_bound() {
    restarted_snapshots_stay_within_twice_the_bound(|_, _| {});
}

#[test]
fn snapshots_abandoned_out_of_order_never_hold_more_than_twice_the_bound() {
    restarted_snapshots_stay_within_twice_the_bound(|registry, epoch| {
        registry
            .apply_snapshot_part(epoch, snapshot_part(5, true, tabs(&[])))
            .expect("the session is live");
    });
}

#[test]
fn a_snapshot_after_abandoned_ones_still_leaves_exactly_what_it_reported() {
    let (mut registry, epoch) = bounded_browser_with(3, &["a", "b", "c"]);
    for round in 0..3 {
        registry
            .apply_snapshot_part(epoch, snapshot_part(0, false, fresh_tabs(round)))
            .expect("the session is live");
    }
    let outcome = registry
        .apply_snapshot_part(epoch, snapshot_part(0, true, tabs(&["x", "y", "z"])))
        .expect("the session is live");
    // Nothing the snapshot reported is refused. Making room for it removes
    // three Things it did not report, each reported as an eviction.
    let categories: Vec<RefusalCategory> = outcome
        .refusals
        .iter()
        .map(|refusal| refusal.category)
        .collect();
    assert_eq!(categories, vec![RefusalCategory::EvictedAtBound; 3]);
    assert_eq!(live_ids(&registry), ids(epoch, &["x", "y", "z"]));
}

#[test]
fn a_thing_removed_to_make_room_is_reported_and_counted() {
    // Bound 3: a, b, c held; an abandoned snapshot leaves p and q too, and a
    // fresh snapshot reporting s brings the session to twice its bound.
    let (mut registry, epoch) = bounded_browser_with(3, &["a", "b", "c"]);
    for part in [
        snapshot_part(0, false, tabs(&["p", "q"])),
        snapshot_part(5, true, tabs(&[])),
        snapshot_part(0, false, tabs(&["s"])),
    ] {
        registry
            .apply_snapshot_part(epoch, part)
            .expect("the session is live");
    }
    let held_before = held_by(&registry, epoch);
    assert_eq!(held_before, 6);

    let outcome = registry
        .apply_changes(epoch, changes(vec![added(provided("v", TAB_KIND, "Tab"))]))
        .expect("the session is live");

    // a is the first local id the snapshot has not reported.
    assert_eq!(
        outcome.refusals,
        vec![tfiid_registry::Refusal {
            local_id: Some(crate::fixtures::local("a")),
            category: RefusalCategory::EvictedAtBound,
        }]
    );
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::EvictedAtBound),
        1
    );
    assert_eq!(held_by(&registry, epoch), 6);
}
