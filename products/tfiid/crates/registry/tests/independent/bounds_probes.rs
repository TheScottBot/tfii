//! Bounds probes (datum 0.10, 0.15): behaviour at each edge, and a count for
//! every refusal.

use tfiid_registry::{ProviderSessionHello, RefusalCategory, Registry, SessionRefusal};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, BROWSER_WINDOW_KIND, TAB_KIND, WINDOW_KINDS, WINDOW_PROVIDER,
    added, changed, changes, local, open, provided, provider_hello, removed,
};
use crate::probe_fixtures::{MIXED_CONTINUITY_KINDS, bounded_registry, report, tab_things};

fn try_open(
    registry: &mut Registry,
    provider_id: &str,
) -> Result<tfiid_registry::SessionEpoch, SessionRefusal> {
    let hello = ProviderSessionHello::try_from(provider_hello(provider_id, "Label", BROWSER_KINDS))
        .expect("a provider hello");
    registry.open_session(hello)
}

#[test]
fn the_session_bound_is_per_provider_id_counts_each_refusal_and_frees_on_end() {
    let mut registry = bounded_registry(2, 8);
    let first = try_open(&mut registry, BROWSER_PROVIDER).expect("within the bound");
    try_open(&mut registry, BROWSER_PROVIDER).expect("at the bound");
    for _ in 0..3 {
        assert_eq!(
            try_open(&mut registry, BROWSER_PROVIDER),
            Err(SessionRefusal::TooManySessionsForProvider)
        );
    }
    assert_eq!(
        registry
            .counters()
            .session_refusals(SessionRefusal::TooManySessionsForProvider),
        3
    );
    // Another provider id is unaffected.
    try_open(&mut registry, WINDOW_PROVIDER).expect("another provider id");
    registry.end_session(first).expect("the session is live");
    try_open(&mut registry, BROWSER_PROVIDER).expect("a slot was freed");
    assert_eq!(registry.counters().sessions_opened(), 4);
    assert_eq!(registry.counters().sessions_ended(), 1);
}

#[test]
fn a_refused_session_consumes_no_epoch() {
    let mut registry = bounded_registry(1, 8);
    let first = try_open(&mut registry, BROWSER_PROVIDER).expect("opens");
    assert!(try_open(&mut registry, BROWSER_PROVIDER).is_err());
    let other = try_open(&mut registry, WINDOW_PROVIDER).expect("opens");
    assert_eq!(other.get(), first.get() + 1);
}

#[test]
fn the_thing_bound_counts_every_refused_thing_and_allows_updates_at_the_bound() {
    let mut registry = bounded_registry(1, 2);
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let outcome = report(
        &mut registry,
        epoch,
        tab_things(&["a", "b", "c", "d"])
            .into_iter()
            .map(added)
            .collect(),
    );
    assert_eq!(outcome.refusals.len(), 2);
    assert_eq!(
        outcome
            .refusals
            .iter()
            .map(|refusal| refusal.local_id.clone())
            .collect::<Vec<_>>(),
        [Some(local("c")), Some(local("d"))]
    );
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::TooManyThingsInSession),
        2
    );
    let update = report(
        &mut registry,
        epoch,
        vec![changed(provided("a", TAB_KIND, "A2"))],
    );
    assert!(update.refusals.is_empty(), "{:?}", update.refusals);
    assert_eq!(update.feed_changes.len(), 1);
}

#[test]
fn a_continuity_change_at_the_thing_bound_is_not_refused() {
    let mut registry = bounded_registry(1, 1);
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
    let outcome = report(
        &mut registry,
        epoch,
        vec![changed(provided("x", BROWSER_WINDOW_KIND, "X"))],
    );
    assert!(outcome.refusals.is_empty(), "{:?}", outcome.refusals);
    assert_eq!(registry.things().count(), 1);
}

#[test]
fn a_zero_thing_bound_refuses_every_thing_and_counts_each() {
    let mut registry = bounded_registry(1, 0);
    let epoch = open(&mut registry, WINDOW_PROVIDER, "macOS", WINDOW_KINDS);
    let outcome = report(
        &mut registry,
        epoch,
        vec![
            added(provided("1", "macos.window", "One")),
            added(provided("2", "macos.window", "Two")),
        ],
    );
    assert_eq!(outcome.refusals.len(), 2);
    assert_eq!(registry.things().count(), 0);
}

#[test]
fn every_refusal_is_reported_and_counted_once() {
    let mut registry = bounded_registry(2, 64);
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let outcome = report(
        &mut registry,
        epoch,
        vec![
            added(provided("a", "undeclared.kind", "A")),
            removed("never"),
            removed("never"),
        ],
    );
    assert_eq!(outcome.refusals.len(), 3);
    let counters = registry.counters();
    assert_eq!(counters.refusals(RefusalCategory::UndeclaredKind), 1);
    assert_eq!(counters.refusals(RefusalCategory::UnknownLocalIdRemoved), 2);

    registry.end_session(epoch).expect("the session is live");
    assert!(registry.end_session(epoch).is_err());
    assert!(registry.apply_changes(epoch, changes(vec![])).is_err());
    assert!(
        registry
            .apply_snapshot_part(epoch, crate::fixtures::whole_snapshot(vec![]))
            .is_err()
    );
    assert_eq!(registry.counters().unknown_session_calls(), 3);
}
