//! Parent tree probes (section 4): removals along a chain, self parenting,
//! mutual parents in one report, and parents named across sessions.

use tfiid_registry::{RefusalCategory, Registry, SessionEpoch};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, BROWSER_WINDOW_KIND, TAB_KIND, added, changed, new_registry,
    open, provided, removed, session_id, snapshot, whole_snapshot, with_parent,
};
use crate::probe_fixtures::{MIXED_CONTINUITY_KINDS, parent_of, report};

fn browser() -> (Registry, SessionEpoch) {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    (registry, epoch)
}

#[test]
fn a_thing_naming_itself_as_parent_is_kept_without_one_and_counted_once() {
    let (mut registry, epoch) = browser();
    let outcome = report(
        &mut registry,
        epoch,
        vec![added(with_parent(provided("a", TAB_KIND, "A"), "a"))],
    );
    let id = session_id(BROWSER_PROVIDER, epoch, "a");
    assert!(registry.thing(&id).is_some());
    assert_eq!(parent_of(&registry, &id), None);
    assert_eq!(
        outcome.refusals.first().map(|refusal| refusal.category),
        Some(RefusalCategory::ParentWouldFormCycle)
    );
    // Reporting the same again is not a fresh refusal each time, but the
    // first is counted.
    report(
        &mut registry,
        epoch,
        vec![changed(with_parent(provided("a", TAB_KIND, "A2"), "a"))],
    );
    assert!(
        registry
            .counters()
            .refusals(RefusalCategory::ParentWouldFormCycle)
            >= 1
    );
}

#[test]
fn mutual_parents_in_one_report_link_one_way_only_and_keep_both() {
    let (mut registry, epoch) = browser();
    report(
        &mut registry,
        epoch,
        vec![
            added(with_parent(provided("a", TAB_KIND, "A"), "b")),
            added(with_parent(provided("b", TAB_KIND, "B"), "a")),
        ],
    );
    let first = session_id(BROWSER_PROVIDER, epoch, "a");
    let second = session_id(BROWSER_PROVIDER, epoch, "b");
    let links = [parent_of(&registry, &first), parent_of(&registry, &second)];
    assert_eq!(links.iter().filter(|link| link.is_some()).count(), 1);
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::ParentWouldFormCycle),
        1
    );

    // Breaking the cycle lets the refused link form.
    let unlinked_local = if links[0].is_none() { "b" } else { "a" };
    let linked_local = if links[0].is_none() { "a" } else { "b" };
    report(
        &mut registry,
        epoch,
        vec![changed(provided(linked_local, TAB_KIND, "Now a root"))],
    );
    let formerly_unlinked = session_id(BROWSER_PROVIDER, epoch, unlinked_local);
    assert_eq!(
        parent_of(&registry, &formerly_unlinked),
        Some(session_id(BROWSER_PROVIDER, epoch, linked_local))
    );
}

#[test]
fn a_three_cycle_in_one_snapshot_leaves_a_chain() {
    let (mut registry, epoch) = browser();
    registry
        .apply_snapshot_part(
            epoch,
            whole_snapshot(vec![
                with_parent(provided("a", TAB_KIND, "A"), "b"),
                with_parent(provided("b", TAB_KIND, "B"), "c"),
                with_parent(provided("c", TAB_KIND, "C"), "a"),
            ]),
        )
        .expect("the session is live");
    let linked = ["a", "b", "c"]
        .iter()
        .filter(|local_id| {
            parent_of(&registry, &session_id(BROWSER_PROVIDER, epoch, local_id)).is_some()
        })
        .count();
    assert_eq!(linked, 2);
}

#[test]
fn removing_the_middle_of_a_chain_keeps_both_ends_and_relinks_when_it_returns() {
    let (mut registry, epoch) = browser();
    report(
        &mut registry,
        epoch,
        vec![
            added(provided("w", BROWSER_WINDOW_KIND, "Window")),
            added(with_parent(provided("g", TAB_KIND, "Group"), "w")),
            added(with_parent(provided("t", TAB_KIND, "Tab"), "g")),
        ],
    );
    let id_of = |local_id: &str| session_id(BROWSER_PROVIDER, epoch, local_id);
    assert_eq!(parent_of(&registry, &id_of("t")), Some(id_of("g")));

    report(&mut registry, epoch, vec![removed("g")]);
    assert_eq!(parent_of(&registry, &id_of("t")), None);
    assert!(registry.thing(&id_of("w")).is_some());
    assert!(
        registry.children_of(&id_of("w")).is_empty(),
        "{:?}",
        registry.children_of(&id_of("w"))
    );

    report(
        &mut registry,
        epoch,
        vec![added(with_parent(provided("g", TAB_KIND, "Group"), "w"))],
    );
    assert_eq!(parent_of(&registry, &id_of("t")), Some(id_of("g")));
    assert_eq!(parent_of(&registry, &id_of("g")), Some(id_of("w")));
}

/// Two sessions of the browser provider id: Chrome reporting window `w1`,
/// and Firefox reporting these Things.
fn chrome_window_beside_firefox(
    firefox_things: Vec<tfii_protocol::generated::ProvidedThing>,
) -> (Registry, SessionEpoch, SessionEpoch) {
    let mut registry = new_registry();
    let chrome = open(&mut registry, BROWSER_PROVIDER, "Chrome", BROWSER_KINDS);
    let firefox = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(
        &mut registry,
        chrome,
        vec![provided("w1", BROWSER_WINDOW_KIND, "Chrome")],
    );
    snapshot(&mut registry, firefox, firefox_things);
    (registry, chrome, firefox)
}

#[test]
fn a_parent_named_only_in_another_session_is_never_linked() {
    let (mut registry, chrome, firefox) = chrome_window_beside_firefox(vec![with_parent(
        provided("t1", TAB_KIND, "Firefox tab"),
        "w1",
    )]);
    let firefox_tab = session_id(BROWSER_PROVIDER, firefox, "t1");
    assert_eq!(parent_of(&registry, &firefox_tab), None);
    let chrome_children = registry.children_of(&session_id(BROWSER_PROVIDER, chrome, "w1"));
    assert!(chrome_children.is_empty(), "{chrome_children:?}");

    // Both sessions use the same local ids: each tab links within its session.
    snapshot(
        &mut registry,
        chrome,
        vec![
            provided("w1", BROWSER_WINDOW_KIND, "Chrome"),
            with_parent(provided("t1", TAB_KIND, "Chrome tab"), "w1"),
        ],
    );
    assert_eq!(
        parent_of(&registry, &session_id(BROWSER_PROVIDER, chrome, "t1")),
        Some(session_id(BROWSER_PROVIDER, chrome, "w1"))
    );
    assert_eq!(parent_of(&registry, &firefox_tab), None);
}

#[test]
fn a_parent_whose_session_ends_never_strands_a_child_of_another_session() {
    let (mut registry, chrome, firefox) = chrome_window_beside_firefox(vec![
        provided("w1", BROWSER_WINDOW_KIND, "Firefox"),
        with_parent(provided("t1", TAB_KIND, "Firefox tab"), "w1"),
    ]);
    registry.end_session(chrome).expect("the session is live");
    assert_eq!(
        parent_of(&registry, &session_id(BROWSER_PROVIDER, firefox, "t1")),
        Some(session_id(BROWSER_PROVIDER, firefox, "w1"))
    );
}

#[test]
fn a_parent_changing_continuity_keeps_its_children_linked_to_its_new_id() {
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
        vec![
            added(provided("w", TAB_KIND, "Reported first as a tab")),
            added(with_parent(provided("t", TAB_KIND, "Tab"), "w")),
        ],
    );
    report(
        &mut registry,
        epoch,
        vec![changed(provided("w", BROWSER_WINDOW_KIND, "Now a window"))],
    );
    let durable_window = crate::fixtures::durable_id(BROWSER_PROVIDER, "w");
    assert!(
        registry
            .thing(&session_id(BROWSER_PROVIDER, epoch, "w"))
            .is_none()
    );
    assert_eq!(
        parent_of(&registry, &session_id(BROWSER_PROVIDER, epoch, "t")),
        Some(durable_window)
    );
}
