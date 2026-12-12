//! Probes of the eviction rule (`reconciliation` module doc): while a snapshot
//! is in progress, a newcomer that would bring a session to twice its bound
//! first removes the first Thing, in local id order, that the snapshot has not
//! reported.

use tfii_protocol::generated::FeedChange;
use tfiid_registry::{MutationOutcome, RefusalCategory, Registry, SessionEpoch};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, BROWSER_WINDOW_KIND, MACOS_WINDOW_KIND, TAB_KIND,
    WINDOW_KINDS, WINDOW_PROVIDER, added, live_ids, local, open, provided, session_id, snapshot,
    with_parent, with_window_anchors,
};
use crate::probe_fixtures::{
    bounded_registry, browser_ids, parent_of, report, report_part, tab_things,
};
use crate::subscriber::{Subscriber, registry_view};

/// A browser session with a bound of 3 holding `a`, `b`, `c` from a completed
/// snapshot, then an abandoned snapshot that added `d`, `e`, `f`, so it holds
/// twice its bound with no snapshot in progress.
fn session_at_twice_its_bound() -> (Registry, SessionEpoch) {
    let mut registry = bounded_registry(2, 3);
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, epoch, tab_things(&["a", "b", "c"]));
    report_part(&mut registry, epoch, 0, false, tab_things(&["d", "e", "f"]));
    report_part(&mut registry, epoch, 0, false, vec![]);
    assert_eq!(live_ids(&registry).len(), 6);
    (registry, epoch)
}

/// The local ids an outcome reports as evicted, in order, provided it
/// reports nothing else.
fn evictions(outcome: &MutationOutcome) -> Vec<String> {
    outcome
        .refusals
        .iter()
        .map(|refusal| {
            assert_eq!(
                refusal.category,
                RefusalCategory::EvictedAtBound,
                "{refusal:?}"
            );
            refusal
                .local_id
                .as_ref()
                .map_or_else(String::new, |local_id| local_id.as_str().to_owned())
        })
        .collect()
}

fn removed_ids(outcome: &MutationOutcome) -> Vec<String> {
    outcome
        .feed_changes
        .iter()
        .filter_map(|event| match &event.change {
            FeedChange::Removed { id } => Some(id.as_str().to_owned()),
            _ => None,
        })
        .collect()
}

#[test]
fn an_eviction_is_published_as_removed_and_takes_the_first_unreported_local_id() {
    let (mut registry, epoch) = session_at_twice_its_bound();
    let mut subscriber = Subscriber::starting_from(&registry);
    let outcome = report_part(&mut registry, epoch, 1, false, tab_things(&["g"]));
    assert_eq!(
        removed_ids(&outcome),
        [session_id(BROWSER_PROVIDER, epoch, "a").as_str()]
    );
    subscriber.take(&outcome);
    assert!(
        subscriber.inconsistencies.is_empty(),
        "{:?}",
        subscriber.inconsistencies
    );
    assert_eq!(subscriber.view(), &registry_view(&registry));
    assert_eq!(live_ids(&registry).len(), 6);
}

/// Datum 0.15: a resource limit reached is counted and surfaced. Evicting a
/// Thing the provider never reported gone is the registry acting on its own
/// bound, so it must be visible beyond the bare Removed in the feed.
#[test]
fn an_eviction_is_reported_in_the_outcome_and_counted() {
    let (mut registry, epoch) = session_at_twice_its_bound();
    let outcome = report_part(&mut registry, epoch, 1, false, tab_things(&["g"]));
    let surfaced = outcome
        .refusals
        .iter()
        .find(|refusal| refusal.local_id == Some(local("a")));
    let Some(surfaced) = surfaced else {
        panic!(
            "the eviction of a is neither reported nor counted: {:?}",
            outcome.refusals
        );
    };
    assert!(registry.counters().refusals(surfaced.category) >= 1);
}

#[test]
fn a_thing_a_change_reported_during_the_snapshot_is_never_evicted() {
    let (mut registry, epoch) = session_at_twice_its_bound();
    report_part(&mut registry, epoch, 0, false, vec![]);
    // A change reports a and b during this snapshot, so neither may go.
    report(
        &mut registry,
        epoch,
        vec![
            added(provided("a", TAB_KIND, "A")),
            added(provided("b", TAB_KIND, "B")),
        ],
    );
    let outcome = report_part(&mut registry, epoch, 1, false, tab_things(&["g"]));
    assert_eq!(
        removed_ids(&outcome),
        [session_id(BROWSER_PROVIDER, epoch, "c").as_str()]
    );
}

#[test]
fn an_evicted_thing_reported_by_a_later_part_comes_back_and_the_snapshot_ends_exact() {
    let (mut registry, epoch) = session_at_twice_its_bound();
    report_part(&mut registry, epoch, 0, false, tab_things(&["g"]));
    assert!(
        registry
            .thing(&session_id(BROWSER_PROVIDER, epoch, "a"))
            .is_none()
    );
    let mut subscriber = Subscriber::starting_from(&registry);
    let outcome = report_part(&mut registry, epoch, 1, true, tab_things(&["a", "h"]));
    subscriber.take(&outcome);
    // a comes back by evicting b, then h evicts c; the completion then
    // removes d, e and f, which is not an eviction.
    assert_eq!(evictions(&outcome), ["b", "c"]);
    assert_eq!(live_ids(&registry), browser_ids(epoch, &["a", "g", "h"]));
    assert!(
        subscriber.inconsistencies.is_empty(),
        "{:?}",
        subscriber.inconsistencies
    );
    assert_eq!(subscriber.view(), &registry_view(&registry));
}

#[test]
fn an_evicted_parents_children_are_kept_and_relinked_when_it_returns() {
    let mut registry = bounded_registry(2, 3);
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let family = || {
        vec![
            with_parent(provided("b", TAB_KIND, "Tab"), "a"),
            with_parent(provided("c", TAB_KIND, "Tab"), "a"),
        ]
    };
    let mut first = vec![provided("a", BROWSER_WINDOW_KIND, "Window")];
    first.extend(family());
    snapshot(&mut registry, epoch, first);
    report_part(&mut registry, epoch, 0, false, tab_things(&["d", "e", "f"]));
    // The restart reports child b, then a newcomer, which evicts a, the first
    // Thing it has not reported. Child c stays until a later eviction or the
    // snapshot's completion.
    let mut restart = family();
    restart.truncate(1);
    restart.extend(tab_things(&["g"]));
    let mut subscriber = Subscriber::starting_from(&registry);
    let eviction = report_part(&mut registry, epoch, 0, false, restart);
    subscriber.take(&eviction);
    let id_of = |local_id: &str| session_id(BROWSER_PROVIDER, epoch, local_id);
    assert!(registry.thing(&id_of("a")).is_none());
    for child in ["b", "c"] {
        assert!(registry.thing(&id_of(child)).is_some(), "{child} kept");
        assert_eq!(parent_of(&registry, &id_of(child)), None);
    }
    assert!(
        subscriber.inconsistencies.is_empty(),
        "{:?}",
        subscriber.inconsistencies
    );
    let last = report_part(
        &mut registry,
        epoch,
        1,
        true,
        vec![provided("a", BROWSER_WINDOW_KIND, "Window")],
    );
    subscriber.take(&last);
    // a comes back by evicting c, the first Thing the snapshot has not
    // reported, other than a itself.
    assert_eq!(evictions(&last), ["c"]);
    assert_eq!(parent_of(&registry, &id_of("b")), Some(id_of("a")));
    assert_eq!(live_ids(&registry), browser_ids(epoch, &["a", "b", "g"]));
    assert!(
        subscriber.inconsistencies.is_empty(),
        "{:?}",
        subscriber.inconsistencies
    );
}

#[test]
fn an_evicted_things_association_ends() {
    let mut registry = bounded_registry(2, 3);
    let window_epoch = open(&mut registry, WINDOW_PROVIDER, "macOS", WINDOW_KINDS);
    let browser_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let anchored = |local_id: &str, kind: &str| {
        with_window_anchors(provided(local_id, kind, "Window"), "Shared", 0, 800)
    };
    snapshot(
        &mut registry,
        window_epoch,
        vec![anchored("41", MACOS_WINDOW_KIND)],
    );
    snapshot(
        &mut registry,
        browser_epoch,
        vec![
            anchored("a", BROWSER_WINDOW_KIND),
            with_parent(provided("b", TAB_KIND, "Tab"), "a"),
            provided("c", TAB_KIND, "Tab"),
        ],
    );
    assert_eq!(registry.associations().len(), 1);
    report_part(
        &mut registry,
        browser_epoch,
        0,
        false,
        tab_things(&["d", "e", "f"]),
    );
    report_part(&mut registry, browser_epoch, 0, false, tab_things(&["g"]));
    assert!(
        registry
            .thing(&session_id(BROWSER_PROVIDER, browser_epoch, "a"))
            .is_none()
    );
    assert!(
        registry.associations().is_empty(),
        "{:?}",
        registry.associations()
    );
}

#[test]
fn the_same_inputs_evict_the_same_things() {
    let evictions = || {
        let (mut registry, epoch) = session_at_twice_its_bound();
        let first = report_part(&mut registry, epoch, 0, false, tab_things(&["z", "y"]));
        let second = report_part(&mut registry, epoch, 1, false, tab_things(&["x"]));
        [removed_ids(&first), removed_ids(&second)]
    };
    let once = evictions();
    assert_eq!(once, evictions());
    let epoch_text = |local_id: &str| format!("7:browser/s1/{local_id}");
    assert_eq!(
        once,
        [
            vec![epoch_text("a"), epoch_text("b")],
            vec![epoch_text("c")],
        ]
    );
}
