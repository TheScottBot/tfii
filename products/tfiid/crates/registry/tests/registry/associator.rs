//! The associator: only unambiguous matches, only across providers, and
//! exposed with the direction WD7 collapses in. The ambiguous case is in
//! `acceptance`.

use tfii_protocol::generated::ProvidedThing;
use tfiid_registry::{Association, Registry, SessionEpoch};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, BROWSER_WINDOW_KIND, MACOS_WINDOW_KIND, TAB_KIND,
    WINDOW_KINDS, WINDOW_PROVIDER, changes, new_registry, open, provided, removed, session_id,
    snapshot, with_parent, with_process_anchor, with_window_anchors,
};

struct TwoProviders {
    registry: Registry,
    window_epoch: SessionEpoch,
    browser_epoch: SessionEpoch,
}

fn native_window(frame_x: i64) -> ProvidedThing {
    with_window_anchors(
        provided("41", MACOS_WINDOW_KIND, "Firefox"),
        "StopBath / Actions",
        frame_x,
        800,
    )
}

fn browser_window_with_tab() -> Vec<ProvidedThing> {
    vec![
        with_window_anchors(
            provided("w1", BROWSER_WINDOW_KIND, "Firefox"),
            "StopBath / Actions",
            0,
            800,
        ),
        with_parent(provided("t1", TAB_KIND, "StopBath / Actions"), "w1"),
    ]
}

fn two_providers(native: Vec<ProvidedThing>, browser: Vec<ProvidedThing>) -> TwoProviders {
    let mut registry = new_registry();
    let window_epoch = open(&mut registry, WINDOW_PROVIDER, "macOS", WINDOW_KINDS);
    let browser_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, window_epoch, native);
    snapshot(&mut registry, browser_epoch, browser);
    TwoProviders {
        registry,
        window_epoch,
        browser_epoch,
    }
}

#[test]
fn an_unambiguous_match_is_associated_with_the_richer_thing_kept() {
    let setup = two_providers(vec![native_window(0)], browser_window_with_tab());
    let expected = Association {
        kept: session_id(BROWSER_PROVIDER, setup.browser_epoch, "w1"),
        collapsed: session_id(WINDOW_PROVIDER, setup.window_epoch, "41"),
    };
    assert_eq!(
        setup.registry.associations(),
        std::slice::from_ref(&expected)
    );
    assert_eq!(
        setup.registry.association_of(&expected.kept),
        Some(&expected)
    );
    assert_eq!(
        setup.registry.association_of(&expected.collapsed),
        Some(&expected)
    );
    assert_eq!(setup.registry.counters().associations_made(), 1);
}

#[test]
fn a_conflicting_anchor_prevents_association() {
    let setup = two_providers(vec![native_window(300)], browser_window_with_tab());
    assert_eq!(setup.registry.associations(), []);
}

#[test]
fn a_match_on_process_id_alone_is_not_associated() {
    // One process owns many windows, so a shared process id identifies none.
    let setup = two_providers(
        vec![with_process_anchor(
            provided("41", MACOS_WINDOW_KIND, "Firefox"),
            900,
        )],
        vec![
            with_process_anchor(provided("w1", BROWSER_WINDOW_KIND, "Firefox"), 900),
            with_parent(provided("t1", TAB_KIND, "Tab"), "w1"),
        ],
    );
    assert_eq!(setup.registry.associations(), []);
}

#[test]
fn things_of_one_provider_id_are_never_associated() {
    let mut registry = new_registry();
    let chrome_epoch = open(&mut registry, BROWSER_PROVIDER, "Chrome", BROWSER_KINDS);
    let firefox_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, chrome_epoch, browser_window_with_tab());
    snapshot(
        &mut registry,
        firefox_epoch,
        vec![with_window_anchors(
            provided("w1", BROWSER_WINDOW_KIND, "Firefox"),
            "StopBath / Actions",
            0,
            800,
        )],
    );
    assert_eq!(registry.associations(), []);
}

#[test]
fn an_association_ends_when_either_thing_goes() {
    let mut setup = two_providers(vec![native_window(0)], browser_window_with_tab());
    assert_eq!(setup.registry.associations().len(), 1);
    setup
        .registry
        .apply_changes(setup.window_epoch, changes(vec![removed("41")]))
        .expect("the session is live");
    assert_eq!(setup.registry.associations(), []);
    let browser_window = session_id(BROWSER_PROVIDER, setup.browser_epoch, "w1");
    assert!(setup.registry.association_of(&browser_window).is_none());
}

#[test]
fn an_unambiguous_match_with_no_richer_side_is_declined_and_counted() {
    let setup = two_providers(
        vec![native_window(0)],
        vec![with_window_anchors(
            provided("w1", BROWSER_WINDOW_KIND, "Firefox"),
            "StopBath / Actions",
            0,
            800,
        )],
    );
    assert_eq!(setup.registry.associations(), []);
    assert_eq!(
        setup
            .registry
            .counters()
            .associations_declined_without_richer_side(),
        1
    );
}

#[test]
fn a_window_title_alone_is_not_enough_to_associate() {
    // Titles such as Untitled repeat across applications, so a title that
    // agrees, with no window number or frame to agree as well, proves nothing.
    let mut title_only = native_window(0);
    if let Some(anchors) = title_only.details.anchors.as_mut() {
        anchors.bounds = None;
    }
    let setup = two_providers(vec![title_only], browser_window_with_tab());
    assert_eq!(setup.registry.associations(), []);
}

#[test]
fn a_disagreeing_title_rules_out_an_agreeing_frame() {
    let mut retitled = native_window(0);
    if let Some(anchors) = retitled.details.anchors.as_mut() {
        anchors.window_title = Some("Something else".try_into().expect("fits"));
    }
    let setup = two_providers(vec![retitled], browser_window_with_tab());
    assert_eq!(setup.registry.associations(), []);
}
