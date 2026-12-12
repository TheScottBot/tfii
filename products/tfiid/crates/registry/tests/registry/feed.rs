//! The change feed: numbered from 1, a snapshot then changes, never a replay.

use std::collections::BTreeMap;

use tfii_protocol::generated::{ChangesEventParams, FeedChange, Thing, ThingId};
use tfiid_registry::{AliasRuleSet, Registry, RegistryLimits};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, BROWSER_WINDOW_KIND, BrowserAndWindows, TAB_KIND, added,
    browser_and_windows, changed, changes, new_registry, open, provided, removed, snapshot,
    snapshot_part, whole_snapshot, with_parent,
};

/// A subscriber's copy of the registry, built only from what the feed sends.
#[derive(Default)]
struct Subscriber {
    things: BTreeMap<ThingId, Thing>,
}

impl Subscriber {
    fn apply(&mut self, change: &FeedChange) {
        match change {
            FeedChange::Snapshot { things, .. } => {
                for thing in things.iter() {
                    self.things.insert(thing.id.clone(), thing.clone());
                }
            }
            FeedChange::Added { thing } | FeedChange::Changed { thing } => {
                self.things.insert(thing.id.clone(), thing.clone());
            }
            FeedChange::Removed { id } => {
                self.things.remove(id);
            }
        }
    }

    /// What a test compares: ids, titles and parents.
    fn view(&self) -> Vec<(ThingId, String, Option<ThingId>)> {
        self.things
            .values()
            .map(|thing| {
                (
                    thing.id.clone(),
                    thing.details.title.to_string(),
                    thing.parent.clone(),
                )
            })
            .collect()
    }
}

fn registry_view(registry: &Registry) -> Vec<(ThingId, String, Option<ThingId>)> {
    registry
        .things()
        .map(|thing| {
            (
                thing.id.clone(),
                thing.details.title.to_string(),
                thing.parent.clone(),
            )
        })
        .collect()
}

fn sequences(events: &[ChangesEventParams]) -> Vec<i64> {
    events.iter().map(|event| event.sequence.get()).collect()
}

#[test]
fn feed_changes_are_numbered_from_one_rising_by_one_across_mutations() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let first = registry
        .apply_snapshot_part(
            epoch,
            whole_snapshot(vec![
                provided("a", TAB_KIND, "A"),
                provided("b", TAB_KIND, "B"),
            ]),
        )
        .expect("the session is live");
    let second = registry
        .apply_changes(epoch, changes(vec![removed("a")]))
        .expect("the session is live");
    let third = registry.end_session(epoch).expect("the session is live");

    assert_eq!(sequences(&first.feed_changes), vec![1, 2]);
    assert_eq!(sequences(&second.feed_changes), vec![3]);
    assert_eq!(sequences(&third.feed_changes), vec![4]);
    assert_eq!(registry.feed_snapshot().expect("fits").last_sequence, 4);
}

#[test]
fn a_subscriber_starting_from_a_snapshot_then_changes_matches_the_registry() {
    let BrowserAndWindows {
        mut registry,
        browser_epoch,
        window_epoch,
    } = browser_and_windows(vec![provided("t2", TAB_KIND, "Before subscribing")]);

    // The subscriber joins here: it takes a snapshot, and is never sent what
    // happened before it.
    let starting_point = registry.feed_snapshot().expect("fits");
    let mut subscriber = Subscriber::default();
    for part in &starting_point.parts {
        subscriber.apply(part);
    }
    assert_eq!(subscriber.view(), registry_view(&registry));

    let mut published = Vec::new();
    for outcome in [
        registry.apply_changes(
            browser_epoch,
            changes(vec![
                changed(provided("t1", TAB_KIND, "StopBath renamed")),
                removed("t2"),
                added(with_parent(provided("t3", TAB_KIND, "New tab"), "w1")),
            ]),
        ),
        registry.apply_snapshot_part(
            window_epoch,
            whole_snapshot(vec![provided("41", "macos.window", "Terminal")]),
        ),
        registry.apply_changes(browser_epoch, changes(vec![removed("w1")])),
        registry.end_session(window_epoch),
    ] {
        published.extend(outcome.expect("the session is live").feed_changes);
    }

    let first_sequence = starting_point.last_sequence + 1;
    let expected: Vec<i64> = (first_sequence..).take(published.len()).collect();
    assert_eq!(sequences(&published), expected);
    for event in &published {
        assert!(!starting_point.reflects(event));
        subscriber.apply(&event.change);
    }
    assert_eq!(subscriber.view(), registry_view(&registry));
}

#[test]
fn a_snapshot_reflects_every_change_up_to_its_sequence() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let outcome = registry
        .apply_changes(epoch, changes(vec![added(provided("a", TAB_KIND, "A"))]))
        .expect("the session is live");
    let starting_point = registry.feed_snapshot().expect("fits");
    assert!(starting_point.reflects(&outcome.feed_changes[0]));
}

#[test]
fn an_unchanged_resent_snapshot_publishes_nothing() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let things = || {
        vec![
            provided("w1", BROWSER_WINDOW_KIND, "Firefox"),
            with_parent(provided("t1", TAB_KIND, "StopBath"), "w1"),
        ]
    };
    snapshot(&mut registry, epoch, things());
    let outcome = registry
        .apply_snapshot_part(epoch, whole_snapshot(things()))
        .expect("the session is live");
    assert!(outcome.feed_changes.is_empty());
}

#[test]
fn an_empty_registry_snapshots_as_one_empty_last_part() {
    let registry = new_registry();
    let starting_point = registry.feed_snapshot().expect("fits");
    assert_eq!(starting_point.last_sequence, 0);
    assert_eq!(starting_point.parts.len(), 1);
    assert!(matches!(
        &starting_point.parts[0],
        FeedChange::Snapshot { last: true, part, things } if part.get() == 0 && things.is_empty()
    ));
}

#[test]
fn a_large_registry_snapshots_in_numbered_parts_holding_every_thing_once() {
    let limits = RegistryLimits {
        maximum_sessions_per_provider: 1,
        maximum_things_per_session: 3000,
    };
    let mut registry = Registry::new(limits, AliasRuleSet::default());
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let tab_batch = |batch: usize| {
        (0..1000)
            .map(|index| provided(&format!("t{batch}-{index}"), TAB_KIND, "Tab"))
            .collect()
    };
    for (batch, last) in [(0, false), (1, false), (2, true)] {
        let part = i64::try_from(batch).expect("small");
        registry
            .apply_snapshot_part(epoch, snapshot_part(part, last, tab_batch(batch)))
            .expect("the session is live");
    }

    let starting_point = registry.feed_snapshot().expect("fits");
    assert!(starting_point.parts.len() > 1);
    let mut snapshot_ids = Vec::new();
    for (index, part_change) in starting_point.parts.iter().enumerate() {
        let FeedChange::Snapshot { last, part, things } = part_change else {
            panic!("a snapshot holds only snapshot parts");
        };
        assert_eq!(part.get(), i64::try_from(index).expect("small"));
        assert_eq!(*last, index + 1 == starting_point.parts.len());
        snapshot_ids.extend(things.iter().map(|thing| thing.id.clone()));
    }
    let live: Vec<ThingId> = registry.things().map(|thing| thing.id.clone()).collect();
    assert_eq!(live.len(), 3000);
    assert_eq!(snapshot_ids, live);
}

/// What a subscriber holds: each Thing's id and the parent it names.
type HeldThings = BTreeMap<ThingId, Option<ThingId>>;

/// Applies the events one at a time, checking that the subscriber never holds
/// a Thing naming a parent it lacks: a parent comes before any child that
/// names it, and a parent is removed only once no held child names it.
fn assert_parents_precede_children(held_before: HeldThings, events: &[ChangesEventParams]) {
    let mut held = held_before;
    for event in events {
        match &event.change {
            FeedChange::Added { thing } | FeedChange::Changed { thing } => {
                if let Some(parent) = &thing.parent {
                    assert!(
                        held.contains_key(parent),
                        "{parent:?} published after its child"
                    );
                }
                held.insert(thing.id.clone(), thing.parent.clone());
            }
            FeedChange::Removed { id } => {
                held.remove(id);
                assert!(
                    held.values().all(|parent| parent.as_ref() != Some(id)),
                    "{id:?} removed while a held child still names it"
                );
            }
            FeedChange::Snapshot { .. } => {}
        }
    }
}

fn live(registry: &Registry) -> HeldThings {
    registry
        .things()
        .map(|thing| (thing.id.clone(), thing.parent.clone()))
        .collect()
}

/// A window `a` holding tab `b` holding tab `c`. Parents sort before their
/// children, the order in which a careless removal would strand them.
fn nested_family() -> Vec<tfii_protocol::generated::ProvidedThing> {
    vec![
        provided("a", BROWSER_WINDOW_KIND, "Window"),
        with_parent(provided("b", TAB_KIND, "Tab"), "a"),
        with_parent(provided("c", TAB_KIND, "Inner"), "b"),
    ]
}

/// A browser session holding [`nested_family`], with what a subscriber holds.
fn holding_nested_family() -> (Registry, tfiid_registry::SessionEpoch, HeldThings) {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, epoch, nested_family());
    let held_before = live(&registry);
    (registry, epoch, held_before)
}

#[test]
fn ending_a_session_removes_children_before_their_parents() {
    let (mut registry, epoch, held_before) = holding_nested_family();
    let outcome = registry.end_session(epoch).expect("the session is live");
    assert_eq!(outcome.feed_changes.len(), 3);
    assert_parents_precede_children(held_before, &outcome.feed_changes);
}

#[test]
fn a_snapshot_dropping_a_whole_subtree_removes_children_first() {
    let (mut registry, epoch, held_before) = holding_nested_family();
    let outcome = registry
        .apply_snapshot_part(epoch, whole_snapshot(vec![]))
        .expect("the session is live");
    assert_eq!(outcome.feed_changes.len(), 3);
    assert_parents_precede_children(held_before, &outcome.feed_changes);
}

#[test]
fn removing_a_parent_and_its_child_in_one_report_removes_the_child_first() {
    let (mut registry, epoch, held_before) = holding_nested_family();
    let outcome = registry
        .apply_changes(
            epoch,
            changes(vec![removed("a"), removed("b"), removed("c")]),
        )
        .expect("the session is live");
    assert_eq!(outcome.feed_changes.len(), 3);
    assert_parents_precede_children(held_before, &outcome.feed_changes);
}

#[test]
fn a_session_ended_in_the_report_that_built_its_tree_strands_no_child() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let built = registry
        .apply_changes(
            epoch,
            changes(vec![
                added(with_parent(provided("1", TAB_KIND, "Child"), "0")),
                added(provided("0", BROWSER_WINDOW_KIND, "Parent")),
            ]),
        )
        .expect("the session is live");
    let ended = registry.end_session(epoch).expect("the session is live");
    let events: Vec<ChangesEventParams> = built
        .feed_changes
        .into_iter()
        .chain(ended.feed_changes)
        .collect();
    assert_parents_precede_children(HeldThings::new(), &events);
}

#[test]
fn a_parent_is_published_before_any_child_that_names_it() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let outcome = registry
        .apply_changes(
            epoch,
            changes(vec![
                added(with_parent(provided("t2", TAB_KIND, "Grandchild"), "t1")),
                added(with_parent(provided("t1", TAB_KIND, "Child"), "w1")),
                added(provided("w1", BROWSER_WINDOW_KIND, "Window")),
            ]),
        )
        .expect("the session is live");
    assert_eq!(outcome.feed_changes.len(), 3);
    assert_parents_precede_children(HeldThings::new(), &outcome.feed_changes);
}

#[test]
fn a_childs_cleared_parent_is_published_before_the_parent_is_removed() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(
        &mut registry,
        epoch,
        vec![
            provided("w1", BROWSER_WINDOW_KIND, "Window"),
            with_parent(provided("t1", TAB_KIND, "Tab"), "w1"),
        ],
    );
    let held_before = live(&registry);
    let outcome = registry
        .apply_changes(epoch, changes(vec![removed("w1")]))
        .expect("the session is live");
    let order: Vec<&str> = outcome
        .feed_changes
        .iter()
        .map(|event| match &event.change {
            FeedChange::Removed { .. } => "removed",
            _ => "changed",
        })
        .collect();
    assert_eq!(order, vec!["changed", "removed"]);
    assert_parents_precede_children(held_before, &outcome.feed_changes);
}
