//! Associator probes (section 4; WD7): ambiguity, ties, anchors that change,
//! and an association outliving neither side's session.

use tfii_protocol::bounded::BoundedInteger;
use tfii_protocol::generated::{Anchors, ProvidedThing};
use tfiid_registry::{Association, Registry, SessionEpoch};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, BROWSER_WINDOW_KIND, MACOS_WINDOW_KIND, TAB_KIND,
    WINDOW_KINDS, WINDOW_PROVIDER, added, changed, new_registry, open, provided, removed,
    session_id, snapshot, with_parent, with_window_anchors,
};
use crate::probe_fixtures::report;

const SHARED_TITLE: &str = "StopBath / Actions";

fn native(local_id: &str, frame_x: i64) -> ProvidedThing {
    with_window_anchors(
        provided(local_id, MACOS_WINDOW_KIND, "Firefox"),
        SHARED_TITLE,
        frame_x,
        800,
    )
}

fn browser_window(local_id: &str, frame_x: i64) -> ProvidedThing {
    with_window_anchors(
        provided(local_id, BROWSER_WINDOW_KIND, "Firefox"),
        SHARED_TITLE,
        frame_x,
        800,
    )
}

fn tab(local_id: &str, window: &str) -> ProvidedThing {
    with_parent(provided(local_id, TAB_KIND, "Tab"), window)
}

struct Setup {
    registry: Registry,
    window_epoch: SessionEpoch,
    browser_epoch: SessionEpoch,
}

fn setup(native_things: Vec<ProvidedThing>, browser_things: Vec<ProvidedThing>) -> Setup {
    let mut registry = new_registry();
    let window_epoch = open(&mut registry, WINDOW_PROVIDER, "macOS", WINDOW_KINDS);
    let browser_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, window_epoch, native_things);
    snapshot(&mut registry, browser_epoch, browser_things);
    Setup {
        registry,
        window_epoch,
        browser_epoch,
    }
}

/// One native window and one browser window holding a tab, which associate.
fn associated_pair() -> Setup {
    setup(
        vec![native("41", 0)],
        vec![browser_window("w1", 0), tab("t1", "w1")],
    )
}

#[test]
fn an_ambiguity_resolves_into_an_association_once_the_duplicate_goes() {
    let mut state = setup(
        vec![native("41", 0), native("42", 0)],
        vec![browser_window("w1", 0), tab("t1", "w1")],
    );
    assert!(
        state.registry.associations().is_empty(),
        "{:?}",
        state.registry.associations()
    );
    report(&mut state.registry, state.window_epoch, vec![removed("42")]);
    assert_eq!(
        state.registry.associations(),
        [Association {
            kept: session_id(BROWSER_PROVIDER, state.browser_epoch, "w1"),
            collapsed: session_id(WINDOW_PROVIDER, state.window_epoch, "41"),
        }]
    );
}

#[test]
fn two_browser_windows_matching_one_native_window_are_both_left_alone() {
    let state = setup(
        vec![native("41", 0)],
        vec![
            browser_window("w1", 0),
            tab("t1", "w1"),
            browser_window("w2", 0),
            tab("t2", "w2"),
        ],
    );
    assert!(
        state.registry.associations().is_empty(),
        "{:?}",
        state.registry.associations()
    );
    assert!(state.registry.counters().associations_declined_ambiguous() >= 1);
}

#[test]
fn two_browser_sessions_matching_one_native_window_are_ambiguous() {
    let mut registry = new_registry();
    let window_epoch = open(&mut registry, WINDOW_PROVIDER, "macOS", WINDOW_KINDS);
    let chrome = open(&mut registry, BROWSER_PROVIDER, "Chrome", BROWSER_KINDS);
    let firefox = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, window_epoch, vec![native("41", 0)]);
    snapshot(
        &mut registry,
        chrome,
        vec![browser_window("w1", 0), tab("t1", "w1")],
    );
    snapshot(
        &mut registry,
        firefox,
        vec![browser_window("w1", 0), tab("t1", "w1")],
    );
    assert!(
        registry.associations().is_empty(),
        "{:?}",
        registry.associations()
    );
    // Ending one leaves the other unambiguous.
    registry.end_session(chrome).expect("the session is live");
    assert_eq!(registry.associations().len(), 1);
    assert_eq!(
        registry.associations()[0].kept,
        session_id(BROWSER_PROVIDER, firefox, "w1")
    );
}

#[test]
fn an_association_ends_with_either_sides_session() {
    for end_browser in [true, false] {
        let mut state = associated_pair();
        assert_eq!(state.registry.associations().len(), 1);
        let ending = if end_browser {
            state.browser_epoch
        } else {
            state.window_epoch
        };
        state
            .registry
            .end_session(ending)
            .expect("the session is live");
        assert!(
            state.registry.associations().is_empty(),
            "{:?}",
            state.registry.associations()
        );
        let survivor = if end_browser {
            session_id(WINDOW_PROVIDER, state.window_epoch, "41")
        } else {
            session_id(BROWSER_PROVIDER, state.browser_epoch, "w1")
        };
        assert!(state.registry.association_of(&survivor).is_none());
        assert!(state.registry.thing(&survivor).is_some());
    }
}

#[test]
fn an_equal_children_tie_forms_no_association_until_one_side_is_richer() {
    let mut state = setup(vec![native("41", 0)], vec![browser_window("w1", 0)]);
    assert!(
        state.registry.associations().is_empty(),
        "{:?}",
        state.registry.associations()
    );
    assert_eq!(
        state
            .registry
            .counters()
            .associations_declined_without_richer_side(),
        1
    );
    report(
        &mut state.registry,
        state.browser_epoch,
        vec![added(tab("t1", "w1"))],
    );
    assert_eq!(state.registry.associations().len(), 1);
    assert_eq!(state.registry.counters().associations_made(), 1);
    // Losing the tab makes it a tie again.
    report(
        &mut state.registry,
        state.browser_epoch,
        vec![removed("t1")],
    );
    assert!(
        state.registry.associations().is_empty(),
        "{:?}",
        state.registry.associations()
    );
}

#[test]
fn anchors_changing_to_disagree_end_an_association() {
    let mut state = associated_pair();
    assert_eq!(state.registry.associations().len(), 1);
    report(
        &mut state.registry,
        state.window_epoch,
        vec![changed(native("41", 500))],
    );
    assert!(
        state.registry.associations().is_empty(),
        "{:?}",
        state.registry.associations()
    );
}

#[test]
fn disagreeing_process_ids_rule_out_an_otherwise_full_match() {
    let with_process = |mut thing: ProvidedThing, process_id: i64| {
        let anchors = thing.details.anchors.get_or_insert_with(Anchors::default);
        anchors.process_id = Some(BoundedInteger::new(process_id).expect("fits"));
        thing
    };
    let state = setup(
        vec![with_process(native("41", 0), 100)],
        vec![with_process(browser_window("w1", 0), 200), tab("t1", "w1")],
    );
    assert!(
        state.registry.associations().is_empty(),
        "{:?}",
        state.registry.associations()
    );
}

/// Pinned on purpose (browser bridge, DB6): a process id one side carries
/// and the other does not neither helps nor hinders, so a browser bridge
/// window, which carries the browser's process id and its bounds and nothing
/// else, links to a window from a provider that sends equal bounds and no
/// process id. The bridge's trust in its bounds depends on every window
/// provider sending a process id; change this only together with DB6.
#[test]
fn a_bridge_window_links_to_a_window_with_equal_bounds_and_no_process_id() {
    let bridge_window = |local_id: &str| {
        let mut thing = browser_window(local_id, 0);
        let anchors = thing.details.anchors.get_or_insert_with(Anchors::default);
        anchors.window_title = None;
        anchors.process_id = Some(BoundedInteger::new(500).expect("fits"));
        thing
    };
    let state = setup(
        vec![native("41", 0)],
        vec![bridge_window("w1"), tab("t1", "w1")],
    );
    assert_eq!(
        state.registry.associations().len(),
        1,
        "{:?}",
        state.registry.associations()
    );
}

#[test]
fn a_one_sided_window_number_neither_helps_nor_hinders() {
    let with_number = |mut thing: ProvidedThing| {
        let anchors = thing.details.anchors.get_or_insert_with(Anchors::default);
        anchors.window_number = Some(BoundedInteger::new(9).expect("fits"));
        thing
    };
    let state = setup(
        vec![with_number(native("41", 0))],
        vec![browser_window("w1", 0), tab("t1", "w1")],
    );
    assert_eq!(state.registry.associations().len(), 1);
}

#[test]
fn a_chain_across_three_providers_is_ambiguous() {
    let mut registry = new_registry();
    let window_epoch = open(&mut registry, WINDOW_PROVIDER, "macOS", WINDOW_KINDS);
    let browser_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let third = open(
        &mut registry,
        "third",
        "Third",
        &[(
            MACOS_WINDOW_KIND,
            tfii_protocol::generated::Continuity::Session,
        )],
    );
    snapshot(&mut registry, window_epoch, vec![native("41", 0)]);
    snapshot(
        &mut registry,
        browser_epoch,
        vec![browser_window("w1", 0), tab("t1", "w1")],
    );
    snapshot(&mut registry, third, vec![native("x", 0)]);
    assert!(
        registry.associations().is_empty(),
        "{:?}",
        registry.associations()
    );
}

/// A window title is shared here and nothing else, and titles such as
/// Untitled repeat across applications, so it can only rule a match out.
#[test]
fn a_title_alone_is_not_enough_to_associate() {
    let title_only = |mut thing: ProvidedThing| {
        if let Some(anchors) = thing.details.anchors.as_mut() {
            anchors.bounds = None;
        }
        thing
    };
    let state = setup(
        vec![title_only(native("41", 0))],
        vec![browser_window("w1", 0), tab("t1", "w1")],
    );
    assert!(
        state.registry.associations().is_empty(),
        "{:?}",
        state.registry.associations()
    );
}

#[test]
fn a_process_id_and_title_alone_are_not_enough_to_associate() {
    let process_and_title = |mut thing: ProvidedThing| {
        if let Some(anchors) = thing.details.anchors.as_mut() {
            anchors.bounds = None;
            anchors.process_id = Some(BoundedInteger::new(77).expect("fits"));
        }
        thing
    };
    let state = setup(
        vec![process_and_title(native("41", 0))],
        vec![process_and_title(browser_window("w1", 0)), tab("t1", "w1")],
    );
    assert!(
        state.registry.associations().is_empty(),
        "{:?}",
        state.registry.associations()
    );
}

#[test]
fn a_window_number_alone_associates_and_a_disagreeing_title_rules_it_out() {
    let numbered = |mut thing: ProvidedThing, title: &str| {
        thing.details.anchors = Some(Anchors {
            window_number: Some(BoundedInteger::new(9).expect("fits")),
            window_title: Some(title.try_into().expect("fits")),
            ..Anchors::default()
        });
        thing
    };
    let agreeing = setup(
        vec![numbered(provided("41", MACOS_WINDOW_KIND, "W"), "Same")],
        vec![
            numbered(provided("w1", BROWSER_WINDOW_KIND, "W"), "Same"),
            tab("t1", "w1"),
        ],
    );
    assert_eq!(agreeing.registry.associations().len(), 1);
    let disagreeing = setup(
        vec![numbered(provided("41", MACOS_WINDOW_KIND, "W"), "One")],
        vec![
            numbered(provided("w1", BROWSER_WINDOW_KIND, "W"), "Two"),
            tab("t1", "w1"),
        ],
    );
    assert!(
        disagreeing.registry.associations().is_empty(),
        "{:?}",
        disagreeing.registry.associations()
    );
}
