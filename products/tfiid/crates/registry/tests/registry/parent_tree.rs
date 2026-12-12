//! The parent tree: orphans are kept, links follow parents as they come and
//! go, and no sequence of reports can form a cycle.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use tfii_protocol::generated::ThingId;
use tfiid_registry::{RefusalCategory, Registry, SessionEpoch};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, BROWSER_WINDOW_KIND, FeedEntry, TAB_KIND, added, changed,
    changes, new_registry, open, provided, removed, session_id, snapshot, sorted_feed,
    whole_snapshot, with_parent,
};

fn parent_of(registry: &Registry, id: &ThingId) -> Option<ThingId> {
    registry.thing(id).and_then(|thing| thing.parent.clone())
}

#[test]
fn an_orphan_is_linked_when_its_parent_arrives() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(
        &mut registry,
        epoch,
        vec![with_parent(provided("t1", TAB_KIND, "StopBath"), "w1")],
    );
    let tab = session_id(BROWSER_PROVIDER, epoch, "t1");
    let window = session_id(BROWSER_PROVIDER, epoch, "w1");
    assert_eq!(parent_of(&registry, &tab), None);

    let outcome = registry
        .apply_changes(
            epoch,
            changes(vec![added(provided("w1", BROWSER_WINDOW_KIND, "Firefox"))]),
        )
        .expect("the session is live");

    assert_eq!(
        sorted_feed(&outcome),
        vec![
            FeedEntry::Added(window.clone()),
            FeedEntry::Changed(tab.clone()),
        ]
    );
    assert_eq!(parent_of(&registry, &tab), Some(window.clone()));
    assert_eq!(registry.children_of(&window), vec![&tab]);
}

#[test]
fn a_child_reported_before_its_parent_in_one_snapshot_is_linked() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let outcome = registry
        .apply_snapshot_part(
            epoch,
            whole_snapshot(vec![
                with_parent(provided("t1", TAB_KIND, "StopBath"), "w1"),
                provided("w1", BROWSER_WINDOW_KIND, "Firefox"),
            ]),
        )
        .expect("the session is live");
    let tab = session_id(BROWSER_PROVIDER, epoch, "t1");
    let window = session_id(BROWSER_PROVIDER, epoch, "w1");
    assert_eq!(parent_of(&registry, &tab), Some(window.clone()));
    // Each Thing appears once in the feed, in its final state.
    assert_eq!(
        sorted_feed(&outcome),
        vec![FeedEntry::Added(tab), FeedEntry::Added(window)]
    );
}

#[test]
fn a_parent_link_that_would_form_a_cycle_is_refused_and_counted() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let outcome = registry
        .apply_snapshot_part(
            epoch,
            whole_snapshot(vec![
                with_parent(provided("a", TAB_KIND, "A"), "b"),
                with_parent(provided("b", TAB_KIND, "B"), "a"),
                with_parent(provided("self", TAB_KIND, "Its own parent"), "self"),
            ]),
        )
        .expect("the session is live");

    let first = session_id(BROWSER_PROVIDER, epoch, "a");
    let second = session_id(BROWSER_PROVIDER, epoch, "b");
    let own_parent = session_id(BROWSER_PROVIDER, epoch, "self");
    let linked = [&first, &second]
        .iter()
        .filter(|id| parent_of(&registry, id).is_some())
        .count();
    assert_eq!(linked, 1, "exactly one of the pair is linked");
    assert_eq!(parent_of(&registry, &own_parent), None);
    assert!(registry.thing(&own_parent).is_some(), "kept, not dropped");
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::ParentWouldFormCycle),
        2
    );
    assert_eq!(
        outcome
            .refusals
            .iter()
            .filter(|refusal| refusal.category == RefusalCategory::ParentWouldFormCycle)
            .count(),
        2
    );

    // When the cycle is broken, the refused link is made.
    registry
        .apply_changes(epoch, changes(vec![changed(provided("a", TAB_KIND, "A"))]))
        .expect("the session is live");
    assert_eq!(parent_of(&registry, &first), None);
    assert_eq!(parent_of(&registry, &second), Some(first));
}

#[test]
fn children_of_lists_linked_children_in_id_order() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(
        &mut registry,
        epoch,
        vec![
            provided("w1", BROWSER_WINDOW_KIND, "Firefox"),
            with_parent(provided("t2", TAB_KIND, "Two"), "w1"),
            with_parent(provided("t1", TAB_KIND, "One"), "w1"),
        ],
    );
    let window = session_id(BROWSER_PROVIDER, epoch, "w1");
    let first_tab = session_id(BROWSER_PROVIDER, epoch, "t1");
    let second_tab = session_id(BROWSER_PROVIDER, epoch, "t2");
    assert_eq!(registry.children_of(&window), vec![&first_tab, &second_tab]);
    assert_eq!(
        registry.children_of(&first_tab),
        [] as [&tfii_protocol::generated::ThingId; 0]
    );
}

/// One step a provider might take, over a small pool of local ids so that
/// parents, cycles and removals collide often.
#[derive(Debug, Clone)]
enum TreeStep {
    Report { local: u8, parent: Option<u8> },
    Remove { local: u8 },
    Snapshot { reports: Vec<(u8, Option<u8>)> },
}

const LOCAL_ID_POOL: u8 = 6;

fn any_parent() -> impl Strategy<Value = Option<u8>> {
    prop::option::of(0..LOCAL_ID_POOL)
}

fn any_tree_step() -> impl Strategy<Value = TreeStep> {
    prop_oneof![
        5 => (0..LOCAL_ID_POOL, any_parent())
            .prop_map(|(local, parent)| TreeStep::Report { local, parent }),
        2 => (0..LOCAL_ID_POOL).prop_map(|local| TreeStep::Remove { local }),
        1 => prop::collection::vec((0..LOCAL_ID_POOL, any_parent()), 0..8)
            .prop_map(|reports| TreeStep::Snapshot { reports }),
    ]
}

fn reported(local: u8, parent: Option<u8>) -> tfii_protocol::generated::ProvidedThing {
    let thing = provided(&local.to_string(), TAB_KIND, "Tab");
    match parent {
        Some(parent_local) => with_parent(thing, &parent_local.to_string()),
        None => thing,
    }
}

/// The checks every state must pass: no cycle, every link names a live Thing
/// and agrees with `children_of`, nothing reported is dropped, and every
/// unlinked Thing whose declared parent is live is unlinked only because the
/// link would close a cycle.
fn check_tree(
    registry: &Registry,
    epoch: SessionEpoch,
    declared_parents: &BTreeMap<u8, Option<u8>>,
) -> Result<(), TestCaseError> {
    let id_of = |local: u8| session_id(BROWSER_PROVIDER, epoch, &local.to_string());
    let live: BTreeSet<ThingId> = registry.things().map(|thing| thing.id.clone()).collect();
    let expected: BTreeSet<ThingId> = declared_parents.keys().map(|local| id_of(*local)).collect();
    prop_assert_eq!(&live, &expected);

    for thing in registry.things() {
        let mut visited = BTreeSet::from([thing.id.clone()]);
        let mut current = thing.parent.clone();
        while let Some(ancestor) = current {
            prop_assert!(live.contains(&ancestor), "a link names a live Thing");
            prop_assert!(
                visited.insert(ancestor.clone()),
                "the tree never forms a cycle"
            );
            current = parent_of(registry, &ancestor);
        }
        if let Some(parent) = &thing.parent {
            prop_assert!(registry.children_of(parent).contains(&&thing.id));
        }
        for child in registry.children_of(&thing.id) {
            prop_assert_eq!(parent_of(registry, child), Some(thing.id.clone()));
        }
    }

    for (local, declared) in declared_parents {
        let id = id_of(*local);
        let linked = parent_of(registry, &id);
        match declared {
            Some(parent_local) if declared_parents.contains_key(parent_local) => {
                let parent_id = id_of(*parent_local);
                if linked.is_none() {
                    // Unlinked only if linking would close a cycle: the
                    // parent's own ancestry reaches back to this Thing.
                    let mut current = Some(parent_id);
                    let mut closes_cycle = false;
                    while let Some(ancestor) = current {
                        if ancestor == id {
                            closes_cycle = true;
                            break;
                        }
                        current = parent_of(registry, &ancestor);
                    }
                    prop_assert!(closes_cycle, "a possible link is always made");
                } else {
                    prop_assert_eq!(linked, Some(parent_id));
                }
            }
            _ => prop_assert_eq!(linked, None),
        }
    }
    Ok(())
}

proptest! {
    #[test]
    fn the_parent_tree_never_forms_a_cycle(steps in prop::collection::vec(any_tree_step(), 1..40)) {
        let mut registry = new_registry();
        let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
        let mut declared_parents: BTreeMap<u8, Option<u8>> = BTreeMap::new();
        for step in steps {
            match step {
                TreeStep::Report { local, parent } => {
                    registry
                        .apply_changes(epoch, changes(vec![added(reported(local, parent))]))
                        .expect("the session is live");
                    declared_parents.insert(local, parent);
                }
                TreeStep::Remove { local } => {
                    registry
                        .apply_changes(epoch, changes(vec![removed(&local.to_string())]))
                        .expect("the session is live");
                    declared_parents.remove(&local);
                }
                TreeStep::Snapshot { reports } => {
                    let things = reports
                        .iter()
                        .map(|(local, parent)| reported(*local, *parent))
                        .collect();
                    registry
                        .apply_snapshot_part(epoch, whole_snapshot(things))
                        .expect("the session is live");
                    // Within one snapshot a later report of a local id wins.
                    declared_parents = reports.into_iter().collect();
                }
            }
            check_tree(&registry, epoch, &declared_parents)?;
        }
    }
}
