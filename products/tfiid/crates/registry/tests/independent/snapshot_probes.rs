//! Snapshot reconciliation probes (section 5): parts out of order, repeated,
//! missing, empty, interleaved with changes, and at the Thing bound.

use tfiid_registry::{RefusalCategory, Registry, SessionEpoch};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, TAB_KIND, added, changed, live_ids, new_registry, open,
    provided, removed, snapshot, whole_snapshot,
};
use crate::probe_fixtures::{bounded_registry, browser_ids, report, report_part, tab_things};

fn browser_with(local_ids: &[&str]) -> (Registry, SessionEpoch) {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, epoch, tab_things(local_ids));
    (registry, epoch)
}

fn bounded_browser(maximum_things_per_session: usize) -> (Registry, SessionEpoch) {
    let mut registry = bounded_registry(2, maximum_things_per_session);
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    (registry, epoch)
}

#[test]
fn an_empty_single_part_snapshot_removes_every_thing_of_the_session() {
    let (mut registry, epoch) = browser_with(&["a", "b"]);
    let outcome = registry
        .apply_snapshot_part(epoch, whole_snapshot(vec![]))
        .expect("the session is live");
    assert_eq!(outcome.feed_changes.len(), 2);
    assert!(live_ids(&registry).is_empty(), "{:?}", live_ids(&registry));
}

#[test]
fn an_empty_last_part_completes_the_snapshot_with_what_earlier_parts_reported() {
    let (mut registry, epoch) = browser_with(&["a", "b", "c"]);
    report_part(&mut registry, epoch, 0, false, tab_things(&["a"]));
    report_part(&mut registry, epoch, 1, false, tab_things(&["c"]));
    let outcome = report_part(&mut registry, epoch, 2, true, vec![]);
    assert!(outcome.refusals.is_empty(), "{:?}", outcome.refusals);
    assert_eq!(live_ids(&registry), browser_ids(epoch, &["a", "c"]));
}

#[test]
fn a_part_skipping_ahead_refuses_the_rest_of_that_snapshot_and_removes_nothing() {
    let (mut registry, epoch) = browser_with(&["a", "b", "c"]);
    report_part(&mut registry, epoch, 0, false, tab_things(&["a"]));
    let skipped = report_part(&mut registry, epoch, 2, false, tab_things(&["d"]));
    assert_eq!(skipped.refusals.len(), 1);
    // Part 1 arriving late is refused too: the snapshot was abandoned.
    let late = report_part(&mut registry, epoch, 1, true, tab_things(&["b"]));
    assert_eq!(late.refusals.len(), 1);
    assert!(late.feed_changes.is_empty(), "{:?}", late.feed_changes);
    assert_eq!(live_ids(&registry), browser_ids(epoch, &["a", "b", "c"]));
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::SnapshotPartOutOfOrder),
        2
    );
}

#[test]
fn a_part_after_the_last_part_is_refused() {
    let (mut registry, epoch) = browser_with(&["a"]);
    report_part(&mut registry, epoch, 0, true, tab_things(&["a"]));
    let outcome = report_part(&mut registry, epoch, 1, true, tab_things(&["z"]));
    assert_eq!(outcome.refusals.len(), 1);
    assert_eq!(live_ids(&registry), browser_ids(epoch, &["a"]));
}

#[test]
fn a_repeated_part_zero_restarts_and_the_restarted_snapshot_alone_decides_removal() {
    let (mut registry, epoch) = browser_with(&["a", "b", "c"]);
    report_part(&mut registry, epoch, 0, false, tab_things(&["a", "b"]));
    report_part(&mut registry, epoch, 0, false, tab_things(&["c"]));
    report_part(&mut registry, epoch, 1, true, vec![]);
    assert_eq!(live_ids(&registry), browser_ids(epoch, &["c"]));
}

#[test]
fn a_thing_a_part_reported_then_a_change_removed_stays_removed_at_the_last_part() {
    let (mut registry, epoch) = browser_with(&["a", "b"]);
    report_part(&mut registry, epoch, 0, false, tab_things(&["a", "b"]));
    report(&mut registry, epoch, vec![removed("a")]);
    report_part(&mut registry, epoch, 1, true, vec![]);
    assert_eq!(live_ids(&registry), browser_ids(epoch, &["b"]));
}

#[test]
fn a_thing_changed_during_a_snapshot_survives_its_completion() {
    let (mut registry, epoch) = browser_with(&["a", "b"]);
    report_part(&mut registry, epoch, 0, false, tab_things(&["a"]));
    report(
        &mut registry,
        epoch,
        vec![changed(provided("b", TAB_KIND, "New"))],
    );
    report_part(&mut registry, epoch, 1, true, vec![]);
    assert_eq!(live_ids(&registry), browser_ids(epoch, &["a", "b"]));
}

#[test]
fn a_snapshot_after_an_abandoned_one_starts_clean() {
    let (mut registry, epoch) = browser_with(&["a", "b"]);
    report_part(&mut registry, epoch, 0, false, tab_things(&["a"]));
    report_part(&mut registry, epoch, 5, false, vec![]);
    // The abandoned snapshot's reports do not carry into the next one.
    registry
        .apply_snapshot_part(epoch, whole_snapshot(tab_things(&["b"])))
        .expect("the session is live");
    assert_eq!(live_ids(&registry), browser_ids(epoch, &["b"]));
}

/// Section 5: a snapshot holds every Thing the provider knows, replacing
/// anything earlier. A snapshot within the session's Thing bound must leave
/// exactly its Things, whatever the session held before it.
fn full_session_snapshot_leaves_exactly(replacement: &[&str]) {
    let (mut registry, epoch) = bounded_browser(3);
    snapshot(&mut registry, epoch, tab_things(&["a", "b", "c"]));
    let outcome = report_part(&mut registry, epoch, 0, true, tab_things(replacement));
    assert!(outcome.refusals.is_empty(), "{:?}", outcome.refusals);
    assert_eq!(live_ids(&registry), browser_ids(epoch, replacement));
}

#[test]
fn a_full_session_replacing_its_things_with_a_snapshot_keeps_the_new_things() {
    full_session_snapshot_leaves_exactly(&["d", "e", "f"]);
}

#[test]
fn a_full_session_swapping_one_thing_by_snapshot_keeps_the_new_thing() {
    full_session_snapshot_leaves_exactly(&["a", "b", "d"]);
}

#[test]
fn a_full_session_may_remove_then_add_within_one_report() {
    let (mut registry, epoch) = bounded_browser(2);
    snapshot(&mut registry, epoch, tab_things(&["a", "b"]));
    let outcome = report(
        &mut registry,
        epoch,
        vec![removed("a"), added(provided("c", TAB_KIND, "Tab"))],
    );
    assert!(outcome.refusals.is_empty(), "{:?}", outcome.refusals);
    assert_eq!(live_ids(&registry), browser_ids(epoch, &["b", "c"]));
}

fn session_thing_count(registry: &Registry) -> usize {
    registry
        .sessions()
        .iter()
        .map(|session| session.thing_count)
        .sum()
}

#[test]
fn a_multi_part_snapshot_past_the_bound_keeps_the_first_reported_and_refuses_the_rest() {
    let (mut registry, epoch) = bounded_browser(3);
    snapshot(&mut registry, epoch, tab_things(&["a", "b", "c"]));
    let first = report_part(&mut registry, epoch, 0, false, tab_things(&["d", "e"]));
    assert!(first.refusals.is_empty(), "{:?}", first.refusals);
    let last = report_part(&mut registry, epoch, 1, true, tab_things(&["f", "g"]));
    assert_eq!(
        last.refusals
            .iter()
            .map(|refusal| (refusal.local_id.clone(), refusal.category))
            .collect::<Vec<_>>(),
        [(
            Some(crate::fixtures::local("g")),
            RefusalCategory::TooManyThingsInSession
        )]
    );
    assert_eq!(live_ids(&registry), browser_ids(epoch, &["d", "e", "f"]));
}

#[test]
fn changes_alongside_a_snapshot_share_its_bound_and_a_removal_frees_room() {
    let (mut registry, epoch) = bounded_browser(3);
    snapshot(&mut registry, epoch, tab_things(&["a", "b", "c"]));
    report_part(&mut registry, epoch, 0, false, tab_things(&["d"]));
    let alongside = report(
        &mut registry,
        epoch,
        vec![added(provided("x", TAB_KIND, "X"))],
    );
    assert!(alongside.refusals.is_empty(), "{:?}", alongside.refusals);
    report(&mut registry, epoch, vec![removed("d")]);
    let last = report_part(&mut registry, epoch, 1, true, tab_things(&["e", "f"]));
    assert!(last.refusals.is_empty(), "{:?}", last.refusals);
    assert_eq!(live_ids(&registry), browser_ids(epoch, &["e", "f", "x"]));
    // Full again: one more change alongside a fresh snapshot is refused.
    report_part(&mut registry, epoch, 0, false, tab_things(&["e", "f", "x"]));
    let refused = report(
        &mut registry,
        epoch,
        vec![added(provided("y", TAB_KIND, "Y"))],
    );
    assert_eq!(refused.refusals.len(), 1);
}

/// Starts ten snapshots in turn, each with three fresh Things, abandoning
/// each in the given way, and checks after each that a full session of three
/// never holds more than twice its bound, as the crate documents
/// (`RegistryLimits`, `reconciliation`).
fn assert_abandoned_snapshots_stay_within_twice_the_bound(
    abandon: impl Fn(&mut Registry, SessionEpoch),
) {
    let (mut registry, epoch) = bounded_browser(3);
    snapshot(&mut registry, epoch, tab_things(&["a", "b", "c"]));
    for round in 0..10 {
        let fresh: Vec<String> = (0..3).map(|index| format!("r{round}i{index}")).collect();
        let fresh_ids: Vec<&str> = fresh.iter().map(String::as_str).collect();
        report_part(&mut registry, epoch, 0, false, tab_things(&fresh_ids));
        abandon(&mut registry, epoch);
        let held = session_thing_count(&registry);
        assert!(
            held <= 6,
            "round {round}: the session holds {held} Things against a bound of 3"
        );
    }
}

/// Restarting with part 0 abandons the snapshot without removing what its
/// parts added, and the restarted snapshot's bound counts only its own
/// reports, so each restart may add a fresh bound's worth.
#[test]
fn restarting_a_snapshot_again_and_again_never_grows_a_session_past_twice_its_bound() {
    assert_abandoned_snapshots_stay_within_twice_the_bound(|_, _| {});
}

#[test]
fn snapshots_abandoned_out_of_order_never_grow_a_session_past_twice_its_bound() {
    assert_abandoned_snapshots_stay_within_twice_the_bound(|registry, epoch| {
        report_part(registry, epoch, 7, false, vec![]);
    });
}

#[test]
fn after_an_abandoned_snapshot_new_things_are_refused_until_the_session_is_back_under() {
    let (mut registry, epoch) = bounded_browser(3);
    snapshot(&mut registry, epoch, tab_things(&["a", "b", "c"]));
    report_part(&mut registry, epoch, 0, false, tab_things(&["d", "e"]));
    report_part(&mut registry, epoch, 4, true, vec![]);
    assert_eq!(session_thing_count(&registry), 5);
    let refused = report(
        &mut registry,
        epoch,
        vec![added(provided("n", TAB_KIND, "N"))],
    );
    assert_eq!(refused.refusals.len(), 1);
    let update = report(
        &mut registry,
        epoch,
        vec![changed(provided("a", TAB_KIND, "A2"))],
    );
    assert!(update.refusals.is_empty(), "{:?}", update.refusals);
    report(
        &mut registry,
        epoch,
        vec![removed("a"), removed("b"), removed("c")],
    );
    let accepted = report(
        &mut registry,
        epoch,
        vec![added(provided("n", TAB_KIND, "N"))],
    );
    assert!(accepted.refusals.is_empty(), "{:?}", accepted.refusals);
}
