//! Provider sessions through the registry (section 5, section 15, WD2, WD6):
//! enabled ids, the concurrent session bound, single instance owned
//! providers, restarts and stale ids.
#![cfg(unix)]

mod common;

use common::{BROWSER_LIKE, NOT_ENABLED, OWNED_MULTIPLE, OWNED_SINGLE, id_of_title, start_daemon};
use tfii_client::{CallError, ClientError};
use tfii_protocol::generated::{
    DegradedReason, Detail, FocusOutcome, ProviderStatus, RefusalReason,
};
use tfii_provider_contract::fixtures::provider_id;
use tfiid_ipc::events::{RefusalCategory, SessionEndReason};

fn refusal_reason(refused: &Result<impl Sized, ClientError>) -> Option<RefusalReason> {
    match refused {
        Err(ClientError::Hello(CallError::Refused { reason, .. })) => *reason,
        _ => None,
    }
}

#[tokio::test]
async fn a_provider_id_not_enabled_in_configuration_is_refused() {
    let test = start_daemon();
    let refused = test.provider(NOT_ENABLED, "One", &[]).await;
    assert_eq!(
        refusal_reason(&refused),
        Some(RefusalReason::ProviderNotEnabled)
    );
    assert_eq!(test.daemon.live_sessions().len(), 0);
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::ProviderNotEnabled),
        1
    );
}

#[tokio::test]
async fn an_enabled_provider_id_accepts_sessions_up_to_the_bound_and_refuses_the_next() {
    let test = start_daemon();
    let bound = test.bounds.maximum_sessions_per_provider;
    let mut live = Vec::new();
    for instance in 0..bound {
        live.push(
            test.provider(BROWSER_LIKE, &format!("Browser {instance}"), &[])
                .await
                .expect("within the bound"),
        );
    }
    assert_eq!(test.session_count_of(BROWSER_LIKE), bound);
    let refused = test.provider(BROWSER_LIKE, "One too many", &[]).await;
    assert_eq!(
        refusal_reason(&refused),
        Some(RefusalReason::TooManySessions)
    );
    assert_eq!(test.session_count_of(BROWSER_LIKE), bound);
    // Each concurrent session has its own epoch.
    let mut epochs: Vec<i64> = live.iter().map(|double| double.epoch().get()).collect();
    epochs.dedup();
    assert_eq!(epochs.len(), bound);
}

#[tokio::test]
async fn a_second_concurrent_session_of_a_single_instance_owned_provider_is_refused() {
    let test = start_daemon();
    let _first = test
        .provider(OWNED_SINGLE, "Real", &[])
        .await
        .expect("first");
    let refused = test.provider(OWNED_SINGLE, "Impostor", &[]).await;
    assert_eq!(
        refusal_reason(&refused),
        Some(RefusalReason::TooManySessions)
    );
    assert_eq!(test.session_count_of(OWNED_SINGLE), 1);
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::SingleInstanceAlreadyLive),
        1
    );
    // An owned provider that is not single instance may run several.
    let _one = test
        .provider(OWNED_MULTIPLE, "One", &[])
        .await
        .expect("one");
    let _two = test
        .provider(OWNED_MULTIPLE, "Two", &[])
        .await
        .expect("two");
}

#[tokio::test]
async fn a_provider_describing_itself_as_owned_in_its_hello_changes_nothing() {
    let test = start_daemon();
    // Its labels claim ownership; ownership comes only from the built in table.
    let first = test
        .provider(BROWSER_LIKE, "owned single instance", &[])
        .await
        .expect("first");
    let second = test
        .provider(BROWSER_LIKE, "owned single instance", &[])
        .await
        .expect("a second session is allowed: the id is not single instance");
    first.end_unexpectedly().await;
    test.wait_for_session_count(1).await;
    let _returned = test
        .provider(BROWSER_LIKE, "owned single instance", &[])
        .await
        .expect("returns");
    assert_one_end_by_the_owning_application_and_no_restart(&test);
    drop(second);
}

#[tokio::test]
async fn after_a_providers_session_ends_unexpectedly_its_old_ids_go_stale() {
    let test = start_daemon();
    let double = test
        .provider(BROWSER_LIKE, "Firefox", &[("tab-1", "Stale tab")])
        .await
        .expect("session");
    test.wait_for_thing_count(1).await;
    let mut consumer = test.consumer().await;
    let old_id = id_of_title(&mut consumer, "Stale tab").await;
    double.end_unexpectedly().await;
    test.wait_for_thing_count(0).await;
    match consumer.get(old_id.clone()).await {
        Err(CallError::Refused { reason, .. }) => assert_eq!(reason, Some(RefusalReason::NotFound)),
        other => panic!("expected not found, got {other:?}"),
    }
    assert!(matches!(
        consumer.focus(old_id.clone()).await.expect("answered"),
        FocusOutcome::NotFound
    ));
    // A reconnecting provider reporting the same local id is a new session
    // with a new epoch, so the old id still names nothing (WR13).
    let _returned = test
        .provider(BROWSER_LIKE, "Firefox", &[("tab-1", "Stale tab")])
        .await
        .expect("session");
    test.wait_for_thing_count(1).await;
    let new_id = id_of_title(&mut consumer, "Stale tab").await;
    assert_ne!(new_id, old_id);
    assert!(consumer.get(old_id).await.is_err());
}

#[tokio::test]
async fn a_new_session_of_an_owned_provider_after_an_unexpected_end_counts_as_a_restart() {
    let test = start_daemon();
    let first = test
        .provider(OWNED_SINGLE, "Windows", &[])
        .await
        .expect("first");
    first.end_unexpectedly().await;
    test.wait_for_session_count(0).await;
    // The daemon starts nothing itself: no session appears until the
    // provider's own supervisor (launchd) starts it again.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(test.daemon.live_sessions().len(), 0);
    assert_eq!(test.daemon.counters().restarts_total(), 0);
    let _second = test
        .provider(OWNED_SINGLE, "Windows", &[])
        .await
        .expect("returns");
    let counters = test.daemon.counters();
    assert_eq!(counters.restarts(&provider_id(OWNED_SINGLE)), 1);
    assert_eq!(counters.sessions_ended(SessionEndReason::UnexpectedEnd), 1);
}

#[tokio::test]
async fn an_owned_provider_returning_after_a_goodbye_is_not_a_restart() {
    let test = start_daemon();
    let first = test
        .provider(OWNED_SINGLE, "Windows", &[])
        .await
        .expect("first");
    first.goodbye().await;
    test.wait_for_session_count(0).await;
    let _second = test
        .provider(OWNED_SINGLE, "Windows", &[])
        .await
        .expect("returns");
    let counters = test.daemon.counters();
    assert_eq!(counters.restarts_total(), 0);
    assert_eq!(counters.sessions_ended(SessionEndReason::Goodbye), 1);
}

#[tokio::test]
async fn a_provider_owned_by_another_application_is_never_restarted_nor_its_end_a_failure() {
    let test = start_daemon();
    let double = test
        .provider(BROWSER_LIKE, "Firefox", &[("tab-1", "A tab")])
        .await
        .expect("session");
    test.wait_for_thing_count(1).await;
    double.end_unexpectedly().await;
    test.wait_for_session_count(0).await;
    // Its Things are removed at once (WR9).
    test.wait_for_thing_count(0).await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(test.daemon.live_sessions().len(), 0);
    let _again = test
        .provider(BROWSER_LIKE, "Firefox", &[])
        .await
        .expect("returns");
    assert_one_end_by_the_owning_application_and_no_restart(&test);
}

#[tokio::test]
async fn the_providers_operation_lists_every_enabled_provider_with_its_sessions_and_status() {
    let test = start_daemon();
    let firefox = test
        .provider(BROWSER_LIKE, "Firefox", &[])
        .await
        .expect("one");
    let _chrome = test
        .provider(BROWSER_LIKE, "Chrome", &[])
        .await
        .expect("two");
    let _windows = test
        .provider(OWNED_SINGLE, "Windows", &[])
        .await
        .expect("three");
    firefox
        .send_status(ProviderStatus::Degraded {
            detail: Some(Detail::try_from("no permission").expect("short")),
            reason: DegradedReason::PermissionMissing,
        })
        .await
        .expect("sent");
    test.wait_for(|daemon| daemon.counters().status_changes() == 1)
        .await;
    let mut consumer = test.consumer().await;
    let providers = consumer.providers().await.expect("listed");
    let summary: Vec<(String, Vec<(String, String)>)> = providers
        .iter()
        .map(|provider| {
            (
                provider.provider_id.to_string(),
                provider
                    .sessions
                    .iter()
                    .map(|session| {
                        let state = match &session.status {
                            ProviderStatus::Healthy => "healthy".to_owned(),
                            ProviderStatus::Degraded { reason, .. } => {
                                format!("degraded {reason:?}")
                            }
                        };
                        (session.instance_label.to_string(), state)
                    })
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            (
                BROWSER_LIKE.to_owned(),
                vec![
                    (
                        "Firefox".to_owned(),
                        "degraded PermissionMissing".to_owned()
                    ),
                    ("Chrome".to_owned(), "healthy".to_owned()),
                ]
            ),
            // Enabled but down: listed with no sessions, so it is visible.
            (OWNED_MULTIPLE.to_owned(), vec![]),
            (
                OWNED_SINGLE.to_owned(),
                vec![("Windows".to_owned(), "healthy".to_owned())]
            ),
        ]
    );
}

#[tokio::test]
async fn a_provider_sending_a_consumer_request_is_refused_as_role_not_permitted() {
    let test = start_daemon();
    let script = common::script(BROWSER_LIKE, "Firefox", &[]).with_planted_breach(
        tfii_provider_contract::provider_double::PlantedBreach::SendsAConsumerRequest,
    );
    let _double = test.provider_with(script).await.expect("session");
    test.wait_for(|daemon| {
        daemon
            .counters()
            .refusals(RefusalCategory::RoleNotPermitted)
            == 1
    })
    .await;
}

#[tokio::test]
async fn a_provider_reporting_an_undeclared_kind_has_that_thing_refused_and_counted() {
    let test = start_daemon();
    let script = common::script(BROWSER_LIKE, "Firefox", &[("tab-1", "Declared")])
        .with_planted_breach(
            tfii_provider_contract::provider_double::PlantedBreach::UndeclaredKindInSnapshot,
        );
    let _double = test.provider_with(script).await.expect("session");
    test.wait_for_thing_count(1).await;
    test.wait_for(|daemon| {
        daemon
            .registry_counters()
            .refusals(tfiid_registry::RefusalCategory::UndeclaredKind)
            == 1
    })
    .await;
}

/// One session ended by the application that owns its provider: no restart,
/// and no unexpected end.
fn assert_one_end_by_the_owning_application_and_no_restart(test: &common::TestDaemon) {
    let counters = test.daemon.counters();
    assert_eq!(counters.restarts_total(), 0);
    assert_eq!(counters.sessions_ended(SessionEndReason::UnexpectedEnd), 0);
    assert_eq!(
        counters.sessions_ended(SessionEndReason::EndedByOwningApplication),
        1
    );
}
