//! Sessions: epochs, bounds, declared kinds and calls on ended sessions.

use tfii_protocol::generated::{Continuity, HelloParams, PROTOCOL_VERSION, SessionGrant};
use tfiid_registry::{
    AliasRuleSet, ProviderSessionHello, RefusalCategory, Registry, SessionDescription,
    SessionEpoch, SessionRefusal, UnknownSession,
};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, FIXTURE_LIMITS, IDE_PROVIDER, MACOS_WINDOW_KIND, TAB_KIND,
    WINDOW_KINDS, WINDOW_PROVIDER, added, changes, new_registry, open, provided, provider_hello,
    whole_snapshot,
};

#[test]
fn epochs_begin_at_one_and_are_unique_across_providers_and_never_reused() {
    let mut registry = new_registry();
    let browser_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let window_epoch = open(&mut registry, WINDOW_PROVIDER, "macOS", WINDOW_KINDS);
    registry
        .end_session(browser_epoch)
        .expect("the session is live");
    let reconnected_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);

    assert_eq!(
        [browser_epoch, window_epoch, reconnected_epoch].map(SessionEpoch::get),
        [1, 2, 3]
    );
}

#[test]
fn a_registry_given_an_epoch_base_issues_epochs_only_above_it() {
    let mut registry =
        Registry::issuing_epochs_after(FIXTURE_LIMITS, AliasRuleSet::default(), 4_000_000_000);
    let first = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let second = open(&mut registry, WINDOW_PROVIDER, "macOS", WINDOW_KINDS);
    assert_eq!(
        [first, second].map(SessionEpoch::get),
        [4_000_000_001, 4_000_000_002]
    );
    // A base outside the epoch bound is taken as no base at all.
    let mut unbounded = Registry::issuing_epochs_after(FIXTURE_LIMITS, AliasRuleSet::default(), -5);
    let from_one = open(&mut unbounded, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    assert_eq!(from_one.get(), 1);
}

#[test]
fn the_grant_carries_the_epoch() {
    let epoch = SessionEpoch::new(7).expect("within bounds");
    assert!(matches!(
        epoch.grant(),
        SessionGrant::Provider(granted) if granted.get() == 7
    ));
    assert_eq!(
        SessionEpoch::new(0),
        None,
        "the protocol's Epoch begins at 1"
    );
}

#[test]
fn a_session_past_the_per_provider_bound_is_refused_and_counted() {
    let mut registry = new_registry();
    for _ in 0..FIXTURE_LIMITS.maximum_sessions_per_provider {
        open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    }
    let hello = ProviderSessionHello::try_from(provider_hello(
        BROWSER_PROVIDER,
        "One too many",
        BROWSER_KINDS,
    ))
    .expect("a provider hello");

    assert_eq!(
        registry.open_session(hello),
        Err(SessionRefusal::TooManySessionsForProvider)
    );
    assert_eq!(
        registry
            .counters()
            .session_refusals(SessionRefusal::TooManySessionsForProvider),
        1
    );
    // Another provider id is unaffected by the browser's bound.
    open(&mut registry, WINDOW_PROVIDER, "macOS", WINDOW_KINDS);
}

#[test]
fn a_hello_declaring_a_kind_twice_is_refused_and_counted() {
    let mut registry = new_registry();
    let hello = ProviderSessionHello::try_from(provider_hello(
        IDE_PROVIDER,
        "GoLand",
        &[
            ("jetbrains.project", Continuity::Durable),
            ("jetbrains.project", Continuity::Session),
        ],
    ))
    .expect("a provider hello");

    assert_eq!(
        registry.open_session(hello),
        Err(SessionRefusal::KindDeclaredTwice)
    );
    assert_eq!(
        registry
            .counters()
            .session_refusals(SessionRefusal::KindDeclaredTwice),
        1
    );
    assert_eq!(
        registry.sessions(),
        [] as [tfiid_registry::SessionDescription; 0]
    );
}

#[test]
fn a_consumer_hello_is_not_a_provider_hello() {
    let consumer = HelloParams::Consumer {
        client_name: "fixture".try_into().expect("fits"),
        protocol: PROTOCOL_VERSION,
    };
    assert!(ProviderSessionHello::try_from(consumer).is_err());
}

#[test]
fn calls_naming_a_session_that_is_not_live_are_refused_and_counted() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    registry.end_session(epoch).expect("the session is live");

    assert_eq!(registry.end_session(epoch).map(|_| ()), Err(UnknownSession));
    assert_eq!(
        registry
            .apply_snapshot_part(epoch, whole_snapshot(vec![]))
            .map(|_| ()),
        Err(UnknownSession)
    );
    assert_eq!(
        registry.apply_changes(epoch, changes(vec![])).map(|_| ()),
        Err(UnknownSession)
    );
    assert_eq!(registry.counters().unknown_session_calls(), 3);
    assert_eq!(registry.counters().sessions_opened(), 1);
    assert_eq!(registry.counters().sessions_ended(), 1);
}

#[test]
fn a_thing_of_an_undeclared_kind_is_refused_and_counted() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);

    let outcome = registry
        .apply_changes(
            epoch,
            changes(vec![
                added(provided("41", MACOS_WINDOW_KIND, "Not a browser kind")),
                added(provided("t1", TAB_KIND, "Declared")),
            ]),
        )
        .expect("the session is live");

    assert_eq!(outcome.feed_changes.len(), 1, "the rest is still applied");
    assert_eq!(outcome.refusals.len(), 1);
    assert_eq!(
        outcome.refusals[0].category,
        RefusalCategory::UndeclaredKind
    );
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::UndeclaredKind),
        1
    );
}

#[test]
fn a_thing_past_the_per_session_bound_is_refused_and_counted() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let one_too_many = FIXTURE_LIMITS.maximum_things_per_session + 1;
    let tabs = (0..one_too_many)
        .map(|index| added(provided(&format!("t{index}"), TAB_KIND, "Tab")))
        .collect();

    let outcome = registry
        .apply_changes(epoch, changes(tabs))
        .expect("the session is live");

    assert_eq!(
        outcome.feed_changes.len(),
        FIXTURE_LIMITS.maximum_things_per_session
    );
    assert_eq!(outcome.refusals.len(), 1);
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::TooManyThingsInSession),
        1
    );
    // A change to a Thing already held is not a new Thing, so it is accepted.
    let outcome = registry
        .apply_changes(
            epoch,
            changes(vec![added(provided("t0", TAB_KIND, "Renamed"))]),
        )
        .expect("the session is live");
    assert_eq!(outcome.refusals, [] as [tfiid_registry::Refusal; 0]);
}

#[test]
fn sessions_lists_live_sessions_with_their_thing_counts() {
    let mut registry = new_registry();
    let chrome_epoch = open(&mut registry, BROWSER_PROVIDER, "Chrome", BROWSER_KINDS);
    let firefox_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    registry
        .apply_changes(
            firefox_epoch,
            changes(vec![added(provided("t1", TAB_KIND, "StopBath"))]),
        )
        .expect("the session is live");

    let label = |text: &str| text.try_into().expect("fits");
    let provider = BROWSER_PROVIDER.try_into().expect("fits");
    assert_eq!(
        registry.sessions(),
        vec![
            SessionDescription {
                epoch: chrome_epoch,
                provider_id: provider,
                instance_label: label("Chrome"),
                thing_count: 0,
            },
            SessionDescription {
                epoch: firefox_epoch,
                provider_id: BROWSER_PROVIDER.try_into().expect("fits"),
                instance_label: label("Firefox"),
                thing_count: 1,
            },
        ]
    );
}
