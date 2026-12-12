//! Feed probes (section 6): numbering, a snapshot plus later changes equal to
//! the live state field by field, and what a subscriber sees mid report.

use tfiid_registry::FeedSnapshot;

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, BROWSER_WINDOW_KIND, TAB_KIND, added, changed, new_registry,
    open, provided, removed, whole_snapshot, with_metadata, with_parent,
};
use crate::probe_fixtures::{MIXED_CONTINUITY_KINDS, report, report_part};
use crate::subscriber::{Subscriber, registry_view};

#[test]
fn a_subscriber_joining_mid_stream_matches_the_registry_in_every_field() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    registry
        .apply_snapshot_part(
            epoch,
            whole_snapshot(vec![
                provided("w1", BROWSER_WINDOW_KIND, "Window"),
                with_parent(provided("t1", TAB_KIND, "Tab"), "w1"),
            ]),
        )
        .expect("the session is live");
    let mut subscriber = Subscriber::starting_from(&registry);

    // Changes that alter only fields other than the title and parent.
    let mut focus_changed = with_parent(provided("t1", TAB_KIND, "Tab"), "w1");
    focus_changed.details.focusable = tfii_protocol::generated::Focusability::NotFocusable(
        tfii_protocol::generated::NotFocusableReason::Unsupported,
    );
    let outcome = report(
        &mut registry,
        epoch,
        vec![
            changed(focus_changed),
            changed(with_metadata(
                provided("w1", BROWSER_WINDOW_KIND, "Window"),
                "url",
                "https://example.org/",
            )),
        ],
    );
    assert_eq!(
        outcome.feed_changes.len(),
        2,
        "each field change is published"
    );
    subscriber.take(&outcome);
    assert!(
        subscriber.inconsistencies.is_empty(),
        "{:?}",
        subscriber.inconsistencies
    );
    assert_eq!(subscriber.view(), &registry_view(&registry));
}

#[test]
fn an_idle_registry_snapshot_names_the_last_sequence_issued() {
    let mut registry = new_registry();
    let empty: FeedSnapshot = registry.feed_snapshot().expect("fits");
    assert_eq!(empty.last_sequence, 0);
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let outcome = report(
        &mut registry,
        epoch,
        vec![
            added(provided("a", TAB_KIND, "A")),
            added(provided("b", TAB_KIND, "B")),
            removed("a"),
        ],
    );
    // a was added and removed in one report, so only b is published.
    assert_eq!(outcome.feed_changes.len(), 1);
    let snapshot = registry.feed_snapshot().expect("fits");
    assert_eq!(snapshot.last_sequence, 1);
    assert!(snapshot.reflects(&outcome.feed_changes[0]));
}

#[test]
fn refused_and_unknown_session_calls_publish_nothing_and_skip_no_number() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let mut subscriber = Subscriber::starting_from(&registry);
    let refused = report(
        &mut registry,
        epoch,
        vec![added(provided("a", "undeclared.kind", "A")), removed("zz")],
    );
    assert!(
        refused.feed_changes.is_empty(),
        "{:?}",
        refused.feed_changes
    );
    assert_eq!(refused.refusals.len(), 2);
    let out_of_order = report_part(&mut registry, epoch, 3, true, vec![]);
    assert!(
        out_of_order.feed_changes.is_empty(),
        "{:?}",
        out_of_order.feed_changes
    );
    let accepted = report(
        &mut registry,
        epoch,
        vec![added(provided("b", TAB_KIND, "B"))],
    );
    subscriber.take(&accepted);
    assert!(
        subscriber.inconsistencies.is_empty(),
        "{:?}",
        subscriber.inconsistencies
    );
    assert_eq!(accepted.feed_changes[0].sequence.get(), 1);
}

#[test]
fn a_continuity_change_publishes_the_old_id_removed_and_the_new_id_added() {
    let mut registry = new_registry();
    let epoch = open(
        &mut registry,
        BROWSER_PROVIDER,
        "Firefox",
        &MIXED_CONTINUITY_KINDS,
    );
    report(
        &mut registry,
        epoch,
        vec![added(provided("x", TAB_KIND, "X"))],
    );
    let mut subscriber = Subscriber::starting_from(&registry);
    let outcome = report(
        &mut registry,
        epoch,
        vec![changed(provided("x", BROWSER_WINDOW_KIND, "X"))],
    );
    subscriber.take(&outcome);
    assert!(
        subscriber.inconsistencies.is_empty(),
        "{:?}",
        subscriber.inconsistencies
    );
    assert_eq!(subscriber.view(), &registry_view(&registry));
    assert_eq!(registry.things().count(), 1);
}

/// Feeds the outcome to a subscriber that already holds the registry as it
/// was, and returns what it found inconsistent, including any moment between
/// two events when it held a parent id it lacked.
fn inconsistencies_after(
    registry: &mut tfiid_registry::Registry,
    mutate: impl FnOnce(&mut tfiid_registry::Registry) -> tfiid_registry::MutationOutcome,
) -> Vec<String> {
    let mut subscriber = Subscriber::starting_from(registry);
    let outcome = mutate(registry);
    subscriber.take(&outcome);
    if subscriber.view() != &registry_view(registry) {
        subscriber
            .inconsistencies
            .push("the copy differs from the registry".to_owned());
    }
    subscriber.inconsistencies
}

/// A chain of tabs reported deepest first: `t0` is the root, each `tN` names
/// `tN-1` as its parent.
fn chain_deepest_first(depth: usize) -> Vec<tfii_protocol::generated::ProviderChange> {
    (0..depth)
        .rev()
        .map(|level| {
            let thing = provided(&format!("t{level}"), TAB_KIND, "Tab");
            if level == 0 {
                added(thing)
            } else {
                added(with_parent(thing, &format!("t{}", level - 1)))
            }
        })
        .collect()
}

fn browser_session() -> (tfiid_registry::Registry, tfiid_registry::SessionEpoch) {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    (registry, epoch)
}

#[test]
fn a_published_parent_is_always_one_the_subscriber_already_holds() {
    let (mut registry, epoch) = browser_session();
    let found = inconsistencies_after(&mut registry, |registry| {
        report(
            registry,
            epoch,
            vec![
                added(with_parent(provided("t1", TAB_KIND, "Tab"), "w1")),
                added(provided("w1", BROWSER_WINDOW_KIND, "Window")),
            ],
        )
    });
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_deep_chain_reported_deepest_first_publishes_parents_first() {
    let (mut registry, epoch) = browser_session();
    let found = inconsistencies_after(&mut registry, |registry| {
        report(registry, epoch, chain_deepest_first(12))
    });
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn ending_a_session_whose_parents_sort_before_their_children_never_strands_a_child() {
    let (mut registry, epoch) = browser_session();
    // Local ids sort root first, so the store meets each parent before its
    // children when the session ends.
    report(&mut registry, epoch, chain_deepest_first(6));
    let found = inconsistencies_after(&mut registry, |registry| {
        registry.end_session(epoch).expect("the session is live")
    });
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_snapshot_dropping_a_whole_subtree_never_strands_a_child() {
    let (mut registry, epoch) = browser_session();
    report(&mut registry, epoch, chain_deepest_first(6));
    let found = inconsistencies_after(&mut registry, |registry| {
        report_part(
            registry,
            epoch,
            0,
            true,
            vec![provided("other", TAB_KIND, "Other")],
        )
    });
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn removing_a_parent_and_its_child_in_one_report_never_strands_the_child() {
    let (mut registry, epoch) = browser_session();
    report(&mut registry, epoch, chain_deepest_first(3));
    let found = inconsistencies_after(&mut registry, |registry| {
        report(registry, epoch, vec![removed("t0"), removed("t1")])
    });
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn reparenting_under_a_new_deep_parent_publishes_the_new_parent_first() {
    let (mut registry, epoch) = browser_session();
    report(
        &mut registry,
        epoch,
        vec![added(provided("leaf", TAB_KIND, "Leaf"))],
    );
    let found = inconsistencies_after(&mut registry, |registry| {
        let mut moves = vec![changed(with_parent(
            provided("leaf", TAB_KIND, "Leaf"),
            "t4",
        ))];
        moves.extend(chain_deepest_first(5));
        report(registry, epoch, moves)
    });
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn swapping_a_parent_and_child_in_one_report_keeps_the_subscriber_consistent() {
    let (mut registry, epoch) = browser_session();
    report(
        &mut registry,
        epoch,
        vec![
            added(provided("a", TAB_KIND, "A")),
            added(with_parent(provided("b", TAB_KIND, "B"), "a")),
        ],
    );
    let found = inconsistencies_after(&mut registry, |registry| {
        report(
            registry,
            epoch,
            vec![
                changed(with_parent(provided("a", TAB_KIND, "A"), "b")),
                changed(provided("b", TAB_KIND, "B")),
            ],
        )
    });
    assert!(found.is_empty(), "{found:?}");
}
