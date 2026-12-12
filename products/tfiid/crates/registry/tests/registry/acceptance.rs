//! WE3's tests first list, one test each, in the specification's order. The
//! cycle property is in `parent_tree`, beside the tree's other tests.

use tfiid_registry::{FocusRoute, RefusalCategory, SessionEpoch};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, BROWSER_WINDOW_KIND, BrowserAndWindows, FeedEntry, IDE_KINDS,
    IDE_PROVIDER, MACOS_WINDOW_KIND, PROJECT_KIND, TAB_KIND, WINDOW_KINDS, WINDOW_PROVIDER, added,
    browser_and_windows, changed, changes, durable_id, live_ids, local, new_registry, open,
    provided, removed, session_id, snapshot, sorted_feed, title_of, whole_snapshot, with_parent,
    with_window_anchors,
};

#[test]
fn a_stale_epoch_never_resolves() {
    let mut registry = new_registry();
    let first_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(
        &mut registry,
        first_epoch,
        vec![provided("17", TAB_KIND, "StopBath / Actions")],
    );
    let first_id = session_id(BROWSER_PROVIDER, first_epoch, "17");
    assert!(registry.thing(&first_id).is_some());

    registry
        .end_session(first_epoch)
        .expect("the session is live");
    // The reconnecting provider reuses its local id, as a browser restarting
    // may: the old id must still name nothing.
    let second_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(
        &mut registry,
        second_epoch,
        vec![provided("17", TAB_KIND, "Something else entirely")],
    );
    let second_id = session_id(BROWSER_PROVIDER, second_epoch, "17");

    assert_ne!(first_id, second_id);
    assert!(registry.thing(&first_id).is_none());
    assert_eq!(registry.route_focus(&first_id), FocusRoute::NotFound);
    assert_eq!(
        registry.route_focus(&second_id),
        FocusRoute::Session {
            epoch: second_epoch,
            local_id: local("17"),
        }
    );

    let never_issued = SessionEpoch::new(second_epoch.get() + 100).expect("within bounds");
    let forged_id = session_id(BROWSER_PROVIDER, never_issued, "17");
    assert!(registry.thing(&forged_id).is_none());
    assert_eq!(registry.route_focus(&forged_id), FocusRoute::NotFound);
}

#[test]
fn a_providers_things_all_vanish_when_its_session_ends() {
    let BrowserAndWindows {
        mut registry,
        browser_epoch,
        window_epoch,
    } = browser_and_windows(vec![with_parent(
        provided("t2", TAB_KIND, "StopBath documentation"),
        "w1",
    )]);
    snapshot(
        &mut registry,
        window_epoch,
        vec![provided("41", MACOS_WINDOW_KIND, "Terminal")],
    );

    let outcome = registry
        .end_session(browser_epoch)
        .expect("the session is live");

    assert_eq!(
        sorted_feed(&outcome),
        vec![
            FeedEntry::Removed(session_id(BROWSER_PROVIDER, browser_epoch, "t1")),
            FeedEntry::Removed(session_id(BROWSER_PROVIDER, browser_epoch, "t2")),
            FeedEntry::Removed(session_id(BROWSER_PROVIDER, browser_epoch, "w1")),
        ]
    );
    assert_eq!(
        live_ids(&registry),
        vec![session_id(WINDOW_PROVIDER, window_epoch, "41")]
    );
    assert!(
        registry
            .sessions()
            .iter()
            .all(|session| session.epoch != browser_epoch)
    );
}

#[test]
fn an_ambiguous_anchor_match_is_not_associated() {
    let mut registry = new_registry();
    let window_epoch = open(&mut registry, WINDOW_PROVIDER, "macOS", WINDOW_KINDS);
    let browser_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    // Two native windows share every anchor, so the browser's window could be
    // either of them.
    snapshot(
        &mut registry,
        window_epoch,
        vec![
            with_window_anchors(
                provided("41", MACOS_WINDOW_KIND, "Firefox"),
                "Firefox",
                0,
                800,
            ),
            with_window_anchors(
                provided("42", MACOS_WINDOW_KIND, "Firefox"),
                "Firefox",
                0,
                800,
            ),
        ],
    );
    snapshot(
        &mut registry,
        browser_epoch,
        vec![
            with_window_anchors(
                provided("w1", BROWSER_WINDOW_KIND, "Firefox"),
                "Firefox",
                0,
                800,
            ),
            with_parent(provided("t1", TAB_KIND, "StopBath"), "w1"),
        ],
    );

    assert_eq!(registry.associations(), []);
    let browser_window = session_id(BROWSER_PROVIDER, browser_epoch, "w1");
    assert!(registry.association_of(&browser_window).is_none());
    assert_eq!(live_ids(&registry).len(), 4, "both stay as separate Things");
    assert!(registry.counters().associations_declined_ambiguous() >= 1);
}

#[test]
fn an_orphaned_child_is_kept_without_its_parent() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(
        &mut registry,
        epoch,
        vec![
            with_parent(provided("t1", TAB_KIND, "Parent never reported"), "w9"),
            provided("w1", BROWSER_WINDOW_KIND, "Firefox"),
            with_parent(provided("t2", TAB_KIND, "Parent will go"), "w1"),
        ],
    );
    let never_parented = session_id(BROWSER_PROVIDER, epoch, "t1");
    let soon_orphaned = session_id(BROWSER_PROVIDER, epoch, "t2");
    let window = session_id(BROWSER_PROVIDER, epoch, "w1");
    assert_eq!(
        registry
            .thing(&never_parented)
            .map(|thing| thing.parent.clone()),
        Some(None)
    );
    assert_eq!(
        registry
            .thing(&soon_orphaned)
            .map(|thing| thing.parent.clone()),
        Some(Some(window.clone()))
    );

    let outcome = registry
        .apply_changes(epoch, changes(vec![removed("w1")]))
        .expect("the session is live");

    assert_eq!(
        sorted_feed(&outcome),
        vec![
            FeedEntry::Changed(soon_orphaned.clone()),
            FeedEntry::Removed(window),
        ]
    );
    assert_eq!(
        registry
            .thing(&soon_orphaned)
            .map(|thing| thing.parent.clone()),
        Some(None)
    );
    assert!(registry.thing(&never_parented).is_some());
}

#[test]
fn snapshot_reconciliation_adds_changes_and_removes_correctly() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(
        &mut registry,
        epoch,
        vec![
            provided("a", TAB_KIND, "Will go"),
            provided("b", TAB_KIND, "Old title"),
            provided("c", TAB_KIND, "Unchanged"),
        ],
    );

    let outcome = registry
        .apply_snapshot_part(
            epoch,
            whole_snapshot(vec![
                provided("b", TAB_KIND, "New title"),
                provided("c", TAB_KIND, "Unchanged"),
                provided("d", TAB_KIND, "Arrived"),
            ]),
        )
        .expect("the session is live");

    let id_of = |local_id: &str| session_id(BROWSER_PROVIDER, epoch, local_id);
    assert_eq!(
        sorted_feed(&outcome),
        vec![
            FeedEntry::Added(id_of("d")),
            FeedEntry::Changed(id_of("b")),
            FeedEntry::Removed(id_of("a")),
        ]
    );
    assert_eq!(
        live_ids(&registry),
        vec![id_of("b"), id_of("c"), id_of("d")]
    );
    assert_eq!(
        title_of(&registry, &id_of("b")).as_deref(),
        Some("New title")
    );
    assert_eq!(outcome.refusals, [] as [tfiid_registry::Refusal; 0]);
}

#[test]
fn ending_one_of_two_concurrent_sessions_of_one_provider_id_removes_only_its_things() {
    let mut registry = new_registry();
    let chrome_epoch = open(&mut registry, BROWSER_PROVIDER, "Chrome", BROWSER_KINDS);
    let firefox_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    // Both browsers number their tabs from 1, so the local ids collide.
    let tabs = || {
        vec![
            provided("1", TAB_KIND, "StopBath"),
            provided("2", TAB_KIND, "StopBath documentation"),
        ]
    };
    snapshot(&mut registry, chrome_epoch, tabs());
    snapshot(&mut registry, firefox_epoch, tabs());
    assert_eq!(live_ids(&registry).len(), 4);

    let outcome = registry
        .end_session(chrome_epoch)
        .expect("the session is live");

    assert_eq!(
        sorted_feed(&outcome),
        vec![
            FeedEntry::Removed(session_id(BROWSER_PROVIDER, chrome_epoch, "1")),
            FeedEntry::Removed(session_id(BROWSER_PROVIDER, chrome_epoch, "2")),
        ]
    );
    for local_id in ["1", "2"] {
        let firefox_id = session_id(BROWSER_PROVIDER, firefox_epoch, local_id);
        assert!(registry.thing(&firefox_id).is_some());
        assert_eq!(
            registry.route_focus(&firefox_id),
            FocusRoute::Session {
                epoch: firefox_epoch,
                local_id: local(local_id),
            }
        );
        let chrome_id = session_id(BROWSER_PROVIDER, chrome_epoch, local_id);
        assert_eq!(registry.route_focus(&chrome_id), FocusRoute::NotFound);
    }
}

#[test]
fn a_durable_id_already_held_by_a_live_session_is_refused_for_another_session() {
    let mut registry = new_registry();
    let first_epoch = open(&mut registry, IDE_PROVIDER, "GoLand", IDE_KINDS);
    let second_epoch = open(&mut registry, IDE_PROVIDER, "GoLand", IDE_KINDS);
    let project = provided("/Users/fixture/StopBath", PROJECT_KIND, "StopBath");
    snapshot(&mut registry, first_epoch, vec![project.clone()]);
    let project_id = durable_id(IDE_PROVIDER, "/Users/fixture/StopBath");

    for report in [
        registry.apply_snapshot_part(second_epoch, whole_snapshot(vec![project.clone()])),
        registry.apply_changes(second_epoch, changes(vec![added(project.clone())])),
        registry.apply_changes(second_epoch, changes(vec![changed(project.clone())])),
    ] {
        let outcome = report.expect("the session is live");
        assert!(
            outcome.feed_changes.is_empty(),
            "never allowed to overwrite"
        );
        assert_eq!(outcome.refusals.len(), 1);
        assert_eq!(
            outcome.refusals[0].category,
            RefusalCategory::DurableIdHeldByAnotherSession
        );
        assert_eq!(
            registry.route_focus(&project_id),
            FocusRoute::Session {
                epoch: first_epoch,
                local_id: local("/Users/fixture/StopBath"),
            }
        );
    }
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::DurableIdHeldByAnotherSession),
        3
    );

    // Once the holder ends, the id is free for the other session to report.
    registry
        .end_session(first_epoch)
        .expect("the session is live");
    snapshot(&mut registry, second_epoch, vec![project]);
    assert_eq!(
        registry.route_focus(&project_id),
        FocusRoute::Session {
            epoch: second_epoch,
            local_id: local("/Users/fixture/StopBath"),
        }
    );
}
