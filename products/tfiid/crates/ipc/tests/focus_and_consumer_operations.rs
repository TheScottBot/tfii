//! Focus routing with its timeout (section 8), and the consumer operations
//! list, search and get (section 11).
#![cfg(unix)]

mod common;

use common::{BROWSER_LIKE, id_of_title, start_daemon};
use serde_json::json;
use tfii_client::CallError;
use tfii_protocol::generated::{
    Detail, FocusFailure, FocusOutcome, ListLimit, Query, RefusalReason, SearchLimit,
};
use tfii_provider_contract::provider_double::FocusBehaviour;
use tfiid_ipc::events::{FocusResultCategory, RefusalCategory};

#[tokio::test]
async fn focus_goes_to_the_owning_provider_and_its_outcome_comes_back_as_reported() {
    let test = start_daemon();
    let script = common::script(BROWSER_LIKE, "Firefox", &[("tab-1", "Stubborn tab")]).answering(
        "tab-1",
        FocusBehaviour::Answer(FocusOutcome::Failed {
            detail: Some(Detail::try_from("Firefox did not become active").expect("short")),
            reason: FocusFailure::ApplicationNotActivated,
        }),
    );
    let double = test.provider_with(script).await.expect("session");
    test.wait_for_thing_count(1).await;
    let mut consumer = test.consumer().await;
    let id = id_of_title(&mut consumer, "Stubborn tab").await;
    match consumer.focus(id).await.expect("answered") {
        FocusOutcome::Failed { detail, reason } => {
            assert_eq!(reason, FocusFailure::ApplicationNotActivated);
            assert_eq!(
                detail.map(|text| text.to_string()),
                Some("Firefox did not become active".to_owned())
            );
        }
        other => panic!("expected the provider's failure, got {other:?}"),
    }
    assert_eq!(double.focus_requests_seen(), 1);
}

#[tokio::test]
async fn a_focus_the_provider_answers_focused_is_counted_by_its_result() {
    let test = start_daemon();
    let _double = test
        .provider(BROWSER_LIKE, "Firefox", &[("tab-1", "A tab")])
        .await
        .expect("session");
    test.wait_for_thing_count(1).await;
    let mut consumer = test.consumer().await;
    let id = id_of_title(&mut consumer, "A tab").await;
    assert!(matches!(
        consumer.focus(id).await.expect("answered"),
        FocusOutcome::Focused
    ));
    assert_eq!(
        test.daemon
            .counters()
            .focus_results(FocusResultCategory::Focused),
        1
    );
}

#[tokio::test]
async fn a_provider_that_never_answers_a_focus_returns_failed_at_the_timeout() {
    let (test, double, focusing) = focus_waiting_on_a_hung_provider().await;
    // Just short of the timeout, nothing is answered yet.
    test.clock.advance(
        test.bounds
            .focus_timeout
            .saturating_sub(std::time::Duration::from_millis(1)),
    );
    assert!(
        test.clock.is_sleeping(test.bounds.focus_timeout),
        "the wait for the answer ended before the timeout"
    );
    test.clock.advance(std::time::Duration::from_millis(1));
    match focusing.await.expect("joins").expect("answered") {
        FocusOutcome::Failed { reason, .. } => assert_eq!(reason, FocusFailure::TimedOut),
        other => panic!("expected timed out, got {other:?}"),
    }
    assert_eq!(double.focus_requests_seen(), 1);
}

#[tokio::test]
async fn a_focus_of_an_id_naming_no_live_thing_is_not_found_without_asking_any_provider() {
    let test = start_daemon();
    let double = test
        .provider(BROWSER_LIKE, "Firefox", &[("tab-1", "A tab")])
        .await
        .expect("session");
    test.wait_for_thing_count(1).await;
    let mut consumer = test.consumer().await;
    let unknown =
        tfii_protocol::generated::ThingId::try_from("12:browser-like/s999/tab-1").expect("short");
    assert!(matches!(
        consumer.focus(unknown).await.expect("answered"),
        FocusOutcome::NotFound
    ));
    assert_eq!(double.focus_requests_seen(), 0);
}

#[tokio::test]
async fn a_session_ending_while_a_focus_waits_answers_failed_provider_unavailable() {
    let (_test, double, focusing) = focus_waiting_on_a_hung_provider().await;
    double.end_unexpectedly().await;
    match focusing.await.expect("joins").expect("answered") {
        FocusOutcome::Failed { reason, .. } => {
            assert_eq!(reason, FocusFailure::ProviderUnavailable);
        }
        other => panic!("expected provider unavailable, got {other:?}"),
    }
}

#[tokio::test]
async fn things_are_listed_in_pages_with_a_cursor_until_none_remain() {
    let test = start_daemon();
    let _double = test
        .provider_of_tabs(5, |index| format!("Tab {index}"))
        .await;
    test.wait_for_thing_count(5).await;
    let mut consumer = test.consumer().await;
    let mut seen = Vec::new();
    let mut cursor = None;
    loop {
        let (page, next) = consumer
            .list(ListLimit::new_const(2), cursor)
            .await
            .expect("listed");
        assert!(page.len() <= 2);
        seen.extend(
            page.into_iter()
                .map(|thing| thing.details.title.to_string()),
        );
        match next {
            Some(next) => cursor = Some(next),
            None => break,
        }
    }
    seen.sort();
    assert_eq!(seen, vec!["Tab 0", "Tab 1", "Tab 2", "Tab 3", "Tab 4"]);
}

#[tokio::test]
async fn an_unreadable_cursor_is_refused_as_invalid_params() {
    let test = start_daemon();
    let mut peer = test.consumer_raw_after_hello().await;
    peer.send_json(&json!({"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":5,"cursor":"page-two"}}))
        .await
        .expect("sent");
    let answer = peer.expect_message().await;
    assert_eq!(answer["error"]["code"], -32_602);
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::InvalidCursor),
        1
    );
}

#[tokio::test]
async fn search_returns_matching_things_with_their_context_line() {
    let test = start_daemon();
    let _double = test
        .provider(
            BROWSER_LIKE,
            "Firefox",
            &[("tab-1", "StopBath actions"), ("tab-2", "Unrelated")],
        )
        .await
        .expect("session");
    test.wait_for_thing_count(2).await;
    let mut consumer = test.consumer().await;
    let results = consumer
        .search(
            Query::try_from("stopbath").expect("short"),
            SearchLimit::new_const(10),
        )
        .await
        .expect("searched");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].thing.details.title.as_str(), "StopBath actions");
    assert_eq!(results[0].context.as_str(), "Double \u{b7} Double thing");
    assert_eq!(test.daemon.counters().searches(), 1);
}

#[tokio::test]
async fn a_query_the_grammar_refuses_is_refused_as_invalid_query() {
    let test = start_daemon();
    let mut consumer = test.consumer().await;
    match consumer
        .search(
            Query::try_from("https://example.org").expect("short"),
            SearchLimit::new_const(10),
        )
        .await
    {
        Err(CallError::Refused { reason, .. }) => {
            assert_eq!(reason, Some(RefusalReason::InvalidQuery));
        }
        other => panic!("expected invalid query, got {other:?}"),
    }
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::InvalidQuery),
        1
    );
}

#[tokio::test]
async fn get_returns_a_live_thing_by_its_id() {
    let test = start_daemon();
    let _double = test
        .provider(BROWSER_LIKE, "Firefox", &[("tab-1", "Wanted")])
        .await
        .expect("session");
    test.wait_for_thing_count(1).await;
    let mut consumer = test.consumer().await;
    let id = id_of_title(&mut consumer, "Wanted").await;
    let thing = consumer.get(id.clone()).await.expect("found");
    assert_eq!(thing.id, id);
    assert_eq!(thing.provider.as_str(), BROWSER_LIKE);
}

/// A consumer's focus sent to a provider that never answers, with the
/// daemon waiting on its focus timeout.
async fn focus_waiting_on_a_hung_provider() -> (
    common::TestDaemon,
    tfii_provider_contract::provider_double::ProviderDouble,
    tokio::task::JoinHandle<Result<FocusOutcome, CallError>>,
) {
    let test = start_daemon();
    let script = common::script(BROWSER_LIKE, "Hung", &[("tab-1", "Hung tab")])
        .answering("tab-1", FocusBehaviour::NeverAnswer);
    let double = test.provider_with(script).await.expect("session");
    test.wait_for_thing_count(1).await;
    let mut consumer = test.consumer().await;
    let id = id_of_title(&mut consumer, "Hung tab").await;
    let focusing = tokio::spawn(async move { consumer.focus(id).await });
    assert!(test.clock.wait_for_sleeper(test.bounds.focus_timeout).await);
    (test, double, focusing)
}
