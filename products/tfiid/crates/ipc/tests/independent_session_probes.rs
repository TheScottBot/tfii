//! Independent probes of provider sessions, focus routing, subscriptions and
//! the event log (test-T5), written from sections 5, 6, 8, 15 and 21, WE5,
//! WD2 and WD6 rather than from the development tests.
#![cfg(unix)]

mod common;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use common::{
    BROWSER_LIKE, OWNED_MULTIPLE, OWNED_SINGLE, TestDaemon, id_of_title, start_daemon,
    start_daemon_with, test_bounds,
};
use serde_json::json;
use tfii_client::contract_values::FOCUS_TIMEOUT;
use tfii_client::{CallError, ClientError, ConsumerClient, DaemonEndpoint, ProviderClient};
use tfii_protocol::generated::{
    ChangesEventParams, ClientName, DegradedReason, Detail, FeedChange, FocusFailure, FocusOutcome,
    Icon, ImageBase64, ProvidedThing, ProviderChange, ProviderStatus, Query, RefusalReason,
    SearchLimit, ThingId,
};
use tfii_provider_contract::fixtures::{ScratchDirectory, provided_thing, provider_hello};
use tfii_provider_contract::provider_double::FocusBehaviour;
use tfii_provider_contract::raw_peer::RawRead;
use tfiid_ipc::clock::ManualClock;
use tfiid_ipc::configuration::{DaemonBounds, DaemonConfiguration, OwnedProviderTable};
use tfiid_ipc::daemon::{Daemon, DaemonSettings};
use tfiid_ipc::events::{DaemonEvent, EventLog, RefusalCategory, SessionEndReason};
use tfiid_ipc::peer::current_user;
use tfiid_ipc::transport::UnixSocketListener;

fn refusal_reason_of<Value>(outcome: &Result<Value, ClientError>) -> Option<RefusalReason> {
    match outcome {
        Err(ClientError::Hello(CallError::Refused { reason, .. })) => *reason,
        _ => None,
    }
}

fn things_named(prefix: &str, count: usize) -> Vec<(String, String)> {
    (0..count)
        .map(|index| {
            (
                format!("{prefix}-{index}"),
                format!("{prefix} title {index}"),
            )
        })
        .collect()
}

fn as_pairs(owned: &[(String, String)]) -> Vec<(&str, &str)> {
    owned
        .iter()
        .map(|(local, title)| (local.as_str(), title.as_str()))
        .collect()
}

async fn next_event_in_time(consumer: &mut ConsumerClient) -> ChangesEventParams {
    tokio::time::timeout(common::WAIT_BOUND, consumer.next_event())
        .await
        .expect("an event in time")
        .expect("the subscription is live")
}

fn snapshot_part(event: &ChangesEventParams) -> Option<(i64, bool, usize)> {
    match &event.change {
        FeedChange::Snapshot { part, last, things } => Some((part.get(), *last, things.len())),
        _ => None,
    }
}

// Session bounds, ownership and restarts (section 5, section 15, WD2, WD6).

#[tokio::test]
async fn sessions_up_to_the_bound_are_welcomed_the_next_refused_and_an_ended_one_frees_a_place() {
    let test = start_daemon();
    let bound = test.bounds.maximum_sessions_per_provider;
    let mut live = Vec::new();
    for index in 0..bound {
        live.push(
            test.provider(BROWSER_LIKE, &format!("Profile {index}"), &[])
                .await
                .expect("within the bound"),
        );
    }
    let refused = test.provider(BROWSER_LIKE, "One too many", &[]).await;
    assert_eq!(
        refusal_reason_of(&refused),
        Some(RefusalReason::TooManySessions)
    );
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::TooManySessionsForProvider),
        1
    );
    // The bound is per provider id: another id is unaffected.
    let _other = test
        .provider(OWNED_MULTIPLE, "Other", &[])
        .await
        .expect("another provider id has its own bound");
    live.pop().expect("one live").goodbye().await;
    test.wait_for(|daemon| daemon.live_sessions().len() == bound)
        .await;
    let _again = test
        .provider(BROWSER_LIKE, "Freed place", &[])
        .await
        .expect("the freed place is reused");
}

#[tokio::test]
async fn an_impostor_of_a_single_instance_provider_leaves_the_real_ones_things_untouched() {
    let test = start_daemon();
    let real = test
        .provider(OWNED_SINGLE, "Real", &[("window-1", "Real window")])
        .await
        .expect("welcomed");
    test.wait_for_thing_count(1).await;
    let impostor = test
        .provider(OWNED_SINGLE, "Impostor", &[("window-9", "Impostor window")])
        .await;
    assert_eq!(
        refusal_reason_of(&impostor),
        Some(RefusalReason::TooManySessions)
    );
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::SingleInstanceAlreadyLive),
        1
    );
    let mut consumer = test.consumer().await;
    let titles: Vec<String> = consumer
        .search(
            Query::try_from("window").expect("short"),
            SearchLimit::new_const(10),
        )
        .await
        .expect("searched")
        .into_iter()
        .map(|result| result.thing.details.title.to_string())
        .collect();
    assert_eq!(titles, vec!["Real window"]);
    real.end_unexpectedly().await;
    test.wait_for_session_count(0).await;
    let _restarted = test
        .provider(OWNED_SINGLE, "Real", &[("window-1", "Real window")])
        .await
        .expect("welcomed after the end");
    assert_eq!(
        test.daemon
            .counters()
            .restarts(&tfii_provider_contract::fixtures::provider_id(OWNED_SINGLE)),
        1
    );
}

/// WD6 and section 15: a hello carrying any ownership claim breaks the
/// schema and opens nothing, yet the connection may still say a correct
/// hello, whose provider stays one owned by another application.
#[tokio::test]
async fn an_ownership_claim_in_a_hello_opens_nothing_and_changes_no_lifecycle() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    let mut hello = json!({"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"provider",
        "protocol":{"major":0,"minor":1},"provider_id":BROWSER_LIKE,"display_name":"Claims",
        "instance_label":"Claims","kinds":[],"can_focus":false,
        "lifecycle":"owned_single_instance"}});
    peer.send_json(&hello).await.expect("sent");
    let refused = peer.expect_message().await;
    assert_eq!(refused["error"]["code"], -32_602);
    assert_eq!(test.daemon.live_sessions().len(), 0);
    hello["params"]
        .as_object_mut()
        .expect("an object")
        .remove("lifecycle");
    hello["id"] = json!(2);
    peer.send_json(&hello).await.expect("sent");
    let welcome = peer.expect_message().await;
    assert_eq!(welcome["result"]["session"]["role"], "provider");
    drop(peer);
    test.wait_for_session_count(0).await;
    let counters = test.daemon.counters();
    assert_eq!(
        counters.sessions_ended(SessionEndReason::EndedByOwningApplication),
        1
    );
    assert_eq!(counters.sessions_ended(SessionEndReason::UnexpectedEnd), 0);
    assert_eq!(counters.restarts_total(), 0);
}

/// WD2: restarts are counted once per unexpected end, the daemon starts
/// nothing to replace an ended provider, and a new session with no
/// unexpected end before it is no restart.
#[tokio::test]
async fn each_unexpected_end_of_an_owned_provider_is_one_restart_and_nothing_is_started() {
    let test = start_daemon();
    let first = test
        .provider(OWNED_MULTIPLE, "First", &[])
        .await
        .expect("welcomed");
    let second = test
        .provider(OWNED_MULTIPLE, "Second", &[])
        .await
        .expect("welcomed");
    first.end_unexpectedly().await;
    second.end_unexpectedly().await;
    test.wait_for_session_count(0).await;
    // The daemon starts nothing in its place.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(test.daemon.live_sessions().len(), 0);
    let mut returned = Vec::new();
    for label in ["Back one", "Back two", "Brand new"] {
        returned.push(
            test.provider(OWNED_MULTIPLE, label, &[])
                .await
                .expect("welcomed"),
        );
    }
    let counters = test.daemon.counters();
    assert_eq!(counters.sessions_ended(SessionEndReason::UnexpectedEnd), 2);
    assert_eq!(
        counters.restarts(&tfii_provider_contract::fixtures::provider_id(
            OWNED_MULTIPLE
        )),
        2
    );
    assert_eq!(counters.sessions_started(), 5);
}

#[tokio::test]
async fn things_past_the_per_session_bound_are_refused_and_counted_not_kept_silently() {
    let bounds = DaemonBounds {
        maximum_things_per_session: 3,
        ..test_bounds()
    };
    let test = start_daemon_with(bounds, None);
    let things = things_named("bounded", 5);
    let _provider = test
        .provider(BROWSER_LIKE, "Bounded", &as_pairs(&things))
        .await
        .expect("welcomed");
    test.wait_for(|daemon| daemon.counters().report_refusals() > 0)
        .await;
    let held: usize = test
        .daemon
        .live_sessions()
        .iter()
        .map(|session| session.thing_count)
        .sum();
    assert!(held <= 3, "the session holds {held} Things past its bound");
}

// Focus (section 8).

async fn provider_client_with_one_thing(test: &TestDaemon, title: &str) -> ProviderClient {
    let mut provider =
        ProviderClient::connect(&test.endpoint, &provider_hello(BROWSER_LIKE, "Manual"))
            .await
            .expect("welcomed");
    provider
        .send_snapshot(vec![provided_thing("manual-1", title)])
        .await
        .expect("sent");
    test.wait_for_thing_count(1).await;
    provider
}

#[tokio::test]
async fn a_focus_answered_one_millisecond_before_the_timeout_is_the_providers_answer() {
    let test = start_daemon();
    let mut provider = provider_client_with_one_thing(&test, "Nearly late").await;
    let mut consumer = test.consumer().await;
    let id = id_of_title(&mut consumer, "Nearly late").await;
    let focusing = tokio::spawn(async move { consumer.focus(id).await });
    let request = provider
        .next_focus_request()
        .await
        .expect("a focus request");
    assert!(test.clock.wait_for_sleeper(FOCUS_TIMEOUT).await);
    test.clock
        .advance(FOCUS_TIMEOUT.saturating_sub(Duration::from_millis(1)));
    provider
        .answer_focus(&request, FocusOutcome::Focused)
        .await
        .expect("answered");
    let outcome = focusing.await.expect("joined").expect("answered");
    assert!(matches!(outcome, FocusOutcome::Focused), "{outcome:?}");
}

/// A focus result after the timeout is late: the consumer has already been
/// told `timed_out`, the late answer is counted as such (section 21, focus
/// requests by result; datum 0.15, nothing silent), and the session still
/// routes the next focus.
#[tokio::test]
async fn a_focus_result_after_the_timeout_is_counted_late_and_the_next_focus_still_works() {
    let test = start_daemon();
    let mut provider = provider_client_with_one_thing(&test, "Slow window").await;
    let mut consumer = test.consumer().await;
    let id = id_of_title(&mut consumer, "Slow window").await;
    let focusing = tokio::spawn(async move {
        let outcome = consumer.focus(id).await;
        (consumer, outcome)
    });
    let request = provider
        .next_focus_request()
        .await
        .expect("a focus request");
    assert!(test.clock.wait_for_sleeper(FOCUS_TIMEOUT).await);
    test.clock.advance(FOCUS_TIMEOUT);
    let (mut consumer, outcome) = tokio::time::timeout(common::WAIT_BOUND, focusing)
        .await
        .expect("the consumer is answered at the timeout")
        .expect("joined");
    assert!(
        matches!(
            outcome.expect("answered"),
            FocusOutcome::Failed {
                reason: FocusFailure::TimedOut,
                ..
            }
        ),
        "the consumer is told timed out"
    );
    provider
        .answer_focus(&request, FocusOutcome::Focused)
        .await
        .expect("answered late");
    test.wait_for(|daemon| daemon.counters().refusals(RefusalCategory::LateFocusResult) == 1)
        .await;
    let id = id_of_title(&mut consumer, "Slow window").await;
    let focusing = tokio::spawn(async move { consumer.focus(id).await });
    let request = provider
        .next_focus_request()
        .await
        .expect("a focus request");
    provider
        .answer_focus(&request, FocusOutcome::Focused)
        .await
        .expect("answered");
    assert!(matches!(
        focusing.await.expect("joined").expect("answered"),
        FocusOutcome::Focused
    ));
}

#[tokio::test]
async fn a_provider_saying_goodbye_mid_focus_answers_unavailable_without_waiting_for_the_timeout() {
    let test = start_daemon();
    let mut provider = provider_client_with_one_thing(&test, "Leaving").await;
    let mut consumer = test.consumer().await;
    let id = id_of_title(&mut consumer, "Leaving").await;
    let focusing = tokio::spawn(async move { consumer.focus(id).await });
    let _request = provider
        .next_focus_request()
        .await
        .expect("a focus request");
    provider.goodbye().await;
    let outcome = tokio::time::timeout(common::WAIT_BOUND, focusing)
        .await
        .expect("answered without the clock moving")
        .expect("joined")
        .expect("answered");
    assert!(
        matches!(
            outcome,
            FocusOutcome::Failed {
                reason: FocusFailure::ProviderUnavailable,
                ..
            }
        ),
        "{outcome:?}"
    );
    assert_eq!(
        test.daemon
            .counters()
            .sessions_ended(SessionEndReason::Goodbye),
        1
    );
}

/// At most `pending_focus_requests_per_session` focus requests wait on one
/// session; the next is answered at once, and counted.
#[tokio::test]
async fn focus_requests_past_the_outstanding_bound_are_answered_unavailable_at_once() {
    let test = start_daemon();
    let bound = test.bounds.pending_focus_requests_per_session;
    let script = common::script(BROWSER_LIKE, "Hung", &[("hung-1", "Hung window")])
        .answering("hung-1", FocusBehaviour::NeverAnswer);
    let provider = test.provider_with(script).await.expect("welcomed");
    test.wait_for_thing_count(1).await;
    let mut first = test.consumer().await;
    let id = id_of_title(&mut first, "Hung window").await;
    let mut consumers = vec![first];
    for _ in 0..bound {
        consumers.push(test.consumer().await);
    }
    let waiting: Vec<_> = consumers
        .into_iter()
        .map(|mut consumer| {
            let id = id.clone();
            tokio::spawn(async move { consumer.focus(id).await })
        })
        .collect();
    test.wait_for(|daemon| daemon.counters().refusals(RefusalCategory::FocusQueueFull) == 1)
        .await;
    let deadline = tokio::time::Instant::now() + common::WAIT_BOUND;
    while provider.focus_requests_seen() < u64::try_from(bound).expect("small") {
        assert!(
            tokio::time::Instant::now() < deadline,
            "focus requests never arrived"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    test.clock.advance(FOCUS_TIMEOUT);
    let mut timed_out = 0;
    let mut unavailable = 0;
    for focus in waiting {
        let answered = tokio::time::timeout(common::WAIT_BOUND, focus)
            .await
            .expect("every waiting consumer is answered at the timeout");
        match answered.expect("joined").expect("answered") {
            FocusOutcome::Failed {
                reason: FocusFailure::TimedOut,
                ..
            } => timed_out += 1,
            FocusOutcome::Failed {
                reason: FocusFailure::ProviderUnavailable,
                ..
            } => unavailable += 1,
            other => panic!("unexpected {other:?}"),
        }
    }
    assert_eq!((timed_out, unavailable), (bound, 1));
    assert_eq!(
        provider.focus_requests_seen(),
        u64::try_from(bound).expect("small")
    );
}

/// WR13: an id from an ended session never resolves again, even when the
/// provider returns and reports the same local id.
#[tokio::test]
async fn an_id_of_an_ended_session_stays_stale_when_the_same_local_id_returns() {
    let test = start_daemon();
    let first = test
        .provider(BROWSER_LIKE, "Firefox", &[("tab-7", "Returning tab")])
        .await
        .expect("welcomed");
    test.wait_for_thing_count(1).await;
    let mut consumer = test.consumer().await;
    let old_id = id_of_title(&mut consumer, "Returning tab").await;
    first.end_unexpectedly().await;
    test.wait_for_thing_count(0).await;
    let _second = test
        .provider(BROWSER_LIKE, "Firefox", &[("tab-7", "Returning tab")])
        .await
        .expect("welcomed");
    test.wait_for_thing_count(1).await;
    let new_id = id_of_title(&mut consumer, "Returning tab").await;
    assert_ne!(old_id, new_id);
    match consumer.get(old_id.clone()).await {
        Err(CallError::Refused { reason, .. }) => {
            assert_eq!(reason, Some(RefusalReason::NotFound));
        }
        other => panic!("the stale id resolved: {other:?}"),
    }
    assert!(matches!(
        consumer.focus(old_id).await.expect("answered"),
        FocusOutcome::NotFound
    ));
    assert!(consumer.get(new_id).await.is_ok());
}

// Subscriptions (section 6, datum 0.17 item 10).

#[tokio::test]
async fn a_subscription_to_an_empty_daemon_starts_with_one_empty_part_marked_last() {
    let test = start_daemon();
    let mut consumer = test.consumer().await;
    consumer.subscribe().await.expect("subscribed");
    let first = next_event_in_time(&mut consumer).await;
    assert_eq!(snapshot_part(&first), Some((0, true, 0)));
}

fn thing_with_large_icon(index: usize) -> ProvidedThing {
    let mut thing = provided_thing(&format!("iconic-{index}"), &format!("Iconic {index}"));
    thing.details.icon = Some(Icon::Image {
        png_base64: ImageBase64::try_from("A".repeat(20_000)).expect("within the bound"),
    });
    thing
}

/// A snapshot too large for one message arrives in parts numbered from 0,
/// every part at one sequence, only the final one marked last, together
/// holding every Thing once.
#[tokio::test]
async fn a_snapshot_larger_than_one_message_arrives_in_numbered_parts_at_one_sequence() {
    let test = start_daemon();
    let mut provider =
        ProviderClient::connect(&test.endpoint, &provider_hello(BROWSER_LIKE, "Iconic"))
            .await
            .expect("welcomed");
    let count = 600;
    provider
        .send_snapshot((0..count).map(thing_with_large_icon).collect())
        .await
        .expect("sent");
    test.wait_for_thing_count(count).await;
    let mut consumer = test.consumer().await;
    consumer.subscribe().await.expect("subscribed");
    let mut sequences = BTreeSet::new();
    let mut titles = BTreeSet::new();
    let mut expected_part = 0;
    loop {
        let event = next_event_in_time(&mut consumer).await;
        sequences.insert(event.sequence.get());
        let FeedChange::Snapshot { part, last, things } = event.change else {
            panic!("a change arrived inside the snapshot");
        };
        assert_eq!(part.get(), expected_part);
        expected_part += 1;
        titles.extend(things.iter().map(|thing| thing.details.title.to_string()));
        if last {
            break;
        }
    }
    assert!(
        expected_part > 1,
        "600 Things of 20 kB each need several parts"
    );
    assert_eq!(sequences.len(), 1);
    assert_eq!(titles.len(), count);
}

/// Changes from providers writing at once reach a subscriber once each, in
/// a sequence that continues from the snapshot's without a gap.
#[tokio::test]
async fn concurrent_changes_reach_a_subscriber_once_each_in_contiguous_sequence() {
    let bounds = DaemonBounds {
        subscriber_queue_events: 1024,
        ..test_bounds()
    };
    let test = start_daemon_with(bounds, None);
    let mut providers = Vec::new();
    for label in ["One", "Two", "Three"] {
        providers.push(
            test.provider(BROWSER_LIKE, label, &[])
                .await
                .expect("welcomed"),
        );
    }
    let mut consumer = test.consumer().await;
    consumer.subscribe().await.expect("subscribed");
    let snapshot = next_event_in_time(&mut consumer).await;
    assert_eq!(snapshot_part(&snapshot), Some((0, true, 0)));
    let per_provider = 20;
    let writers: Vec<_> = providers
        .into_iter()
        .enumerate()
        .map(|(provider_index, provider)| {
            tokio::spawn(async move {
                for index in 0..per_provider {
                    provider
                        .send_changes(vec![ProviderChange::Added {
                            thing: provided_thing(
                                &format!("concurrent-{index}"),
                                &format!("Concurrent {provider_index} {index}"),
                            ),
                        }])
                        .await
                        .expect("sent");
                    tokio::task::yield_now().await;
                }
                provider
            })
        })
        .collect();
    let mut titles = BTreeSet::new();
    for expected_sequence in (snapshot.sequence.get() + 1..).take(3 * per_provider) {
        let event = next_event_in_time(&mut consumer).await;
        assert_eq!(event.sequence.get(), expected_sequence, "a gap or a repeat");
        match event.change {
            FeedChange::Added { thing } => {
                assert!(
                    titles.insert(thing.details.title.to_string()),
                    "delivered twice"
                );
            }
            other => panic!("expected an addition, got {other:?}"),
        }
    }
    for writer in writers {
        drop(writer.await.expect("joined"));
    }
}

/// A subscriber that falls behind gets one fresh snapshot reflecting
/// everything, never the events it could not take, and the feed then
/// continues from that snapshot's sequence.
#[tokio::test]
async fn a_lagging_subscriber_gets_one_fresh_snapshot_and_then_contiguous_changes() {
    let test = start_daemon();
    let provider = test
        .provider(BROWSER_LIKE, "Burst", &[])
        .await
        .expect("welcomed");
    let mut consumer = test.consumer().await;
    consumer.subscribe().await.expect("subscribed");
    let _initial = next_event_in_time(&mut consumer).await;
    let burst = test.bounds.subscriber_queue_events * 3;
    provider
        .send_snapshot(
            (0..burst)
                .map(|index| provided_thing(&format!("burst-{index}"), &format!("Burst {index}")))
                .collect(),
        )
        .await
        .expect("sent");
    let fresh = next_event_in_time(&mut consumer).await;
    assert_eq!(
        snapshot_part(&fresh),
        Some((0, true, burst)),
        "expected one fresh snapshot of the whole burst, got {fresh:?}"
    );
    assert_eq!(test.daemon.counters().resnapshots(), 1);
    provider
        .send_changes(vec![ProviderChange::Removed {
            local_id: tfii_provider_contract::fixtures::local_id("burst-0"),
        }])
        .await
        .expect("sent");
    let after = next_event_in_time(&mut consumer).await;
    assert_eq!(after.sequence.get(), fresh.sequence.get() + 1);
    assert!(matches!(after.change, FeedChange::Removed { .. }));
    assert!(test.daemon.largest_subscriber_queue() <= test.bounds.subscriber_queue_events);
}

#[tokio::test]
async fn a_returning_subscriber_sees_a_snapshot_and_then_only_what_happens_after_it() {
    let test = start_daemon();
    let provider = test
        .provider(BROWSER_LIKE, "Firefox", &[("stay", "Staying")])
        .await
        .expect("welcomed");
    test.wait_for_thing_count(1).await;
    let mut away = test.consumer().await;
    away.subscribe().await.expect("subscribed");
    let _ = next_event_in_time(&mut away).await;
    away.close().await;
    for index in 0..3 {
        provider
            .send_changes(vec![ProviderChange::Added {
                thing: provided_thing(&format!("missed-{index}"), &format!("Missed {index}")),
            }])
            .await
            .expect("sent");
    }
    test.wait_for_thing_count(4).await;
    let mut returned = test.consumer().await;
    returned.subscribe().await.expect("subscribed");
    let snapshot = next_event_in_time(&mut returned).await;
    assert_eq!(snapshot_part(&snapshot), Some((0, true, 4)));
    provider
        .send_changes(vec![ProviderChange::Added {
            thing: provided_thing("sentinel", "Sentinel"),
        }])
        .await
        .expect("sent");
    let next = next_event_in_time(&mut returned).await;
    match next.change {
        FeedChange::Added { thing } => assert_eq!(thing.details.title.as_str(), "Sentinel"),
        other => panic!("a missed change was replayed: {other:?}"),
    }
}

// The event log (section 21, datum 0.15).

/// Every event, as the line the daemon would write.
#[derive(Default)]
struct WrittenEvents {
    lines: Mutex<Vec<String>>,
}

impl EventLog for WrittenEvents {
    fn write(&self, event: &DaemonEvent) {
        let line = serde_json::to_string(event).expect("an event serialises");
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line);
    }
}

/// A daemon writing to `log`, with only the browser-like provider enabled.
/// The shared fixture always writes to a quiet log, so this one is built
/// here.
fn daemon_writing_to(
    log: Arc<WrittenEvents>,
) -> (
    Arc<Daemon>,
    DaemonEndpoint,
    ScratchDirectory,
    tokio::task::JoinHandle<()>,
) {
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonEndpoint::for_home_directory(scratch.path()).expect("short");
    let user = current_user().expect("own user");
    let enabled = [tfii_provider_contract::fixtures::provider_id(BROWSER_LIKE)]
        .into_iter()
        .collect();
    let settings = DaemonSettings {
        configuration: DaemonConfiguration::new(enabled, tfiid_ipc::configuration::RecencyMode::On)
            .expect("valid"),
        owned_providers: OwnedProviderTable::default(),
        bounds: test_bounds(),
        daemon_user: user,
        clock: Arc::new(ManualClock::new()),
        event_log: log,
    };
    let daemon = Arc::new(Daemon::new(settings).expect("valid"));
    let listener = UnixSocketListener::bind(&endpoint, user).expect("binds");
    let serving = Arc::clone(&daemon);
    let task = tokio::spawn(async move { serving.serve(listener).await });
    (daemon, endpoint, scratch, task)
}

/// Section 21 MUST NOT: no title, URL, path, metadata value, query, label,
/// client name or local id is ever written, whatever the session does.
#[tokio::test]
async fn no_event_written_carries_a_title_query_label_local_id_or_detail() {
    let log = Arc::new(WrittenEvents::default());
    let (daemon, endpoint, _scratch, serving) = daemon_writing_to(Arc::clone(&log));
    let mut provider = ProviderClient::connect(
        &endpoint,
        &provider_hello(BROWSER_LIKE, "Secretlabel Profile"),
    )
    .await
    .expect("welcomed");
    provider
        .send_snapshot(vec![provided_thing("secretlocal-1", "Secrettitle window")])
        .await
        .expect("sent");
    provider
        .send_status(ProviderStatus::Degraded {
            detail: Some(Detail::try_from("Secretdetail of the failure").expect("short")),
            reason: DegradedReason::Other,
        })
        .await
        .expect("sent");
    let deadline = tokio::time::Instant::now() + common::WAIT_BOUND;
    while daemon
        .live_sessions()
        .iter()
        .map(|session| session.thing_count)
        .sum::<usize>()
        != 1
    {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the snapshot never arrived"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let mut consumer = ConsumerClient::connect(
        &endpoint,
        ClientName::try_from("secretclient").expect("short"),
    )
    .await
    .expect("welcomed");
    let results = consumer
        .search(
            Query::try_from("Secrettitle").expect("short"),
            SearchLimit::new_const(5),
        )
        .await
        .expect("searched");
    let _ = consumer
        .search(
            Query::try_from("kind:secretquery app:").expect("short"),
            SearchLimit::new_const(5),
        )
        .await;
    let _ = consumer
        .get(ThingId::try_from("secretid-unknown").expect("short"))
        .await;
    let focusing = {
        let thing_id = results.first().expect("found").thing.id.clone();
        tokio::spawn(async move { consumer.focus(thing_id).await })
    };
    let request = provider
        .next_focus_request()
        .await
        .expect("a focus request");
    provider
        .answer_focus(
            &request,
            FocusOutcome::Failed {
                detail: Some(Detail::try_from("Secretfocusdetail").expect("short")),
                reason: FocusFailure::Other,
            },
        )
        .await
        .expect("answered");
    let _ = focusing.await.expect("joined");
    provider.goodbye().await;
    let deadline = tokio::time::Instant::now() + common::WAIT_BOUND;
    while !daemon.live_sessions().is_empty() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the session never ended"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    serving.abort();
    let lines = log
        .lines
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert!(lines.len() >= 6, "too few events were written: {lines:?}");
    for line in &lines {
        assert!(
            !line.to_lowercase().contains("secret"),
            "an event carries user content: {line}"
        );
        assert!(
            line.starts_with('{') && !line.contains('\n'),
            "one object per line: {line}"
        );
    }
}

/// A peer of another user is refused before anything is read from it.
#[tokio::test]
async fn a_peer_of_another_user_is_refused_before_its_hello_is_read() {
    let someone_else = tfiid_ipc::peer::PeerUser {
        user_id: current_user().expect("own user").user_id + 7,
    };
    let test = start_daemon_with(test_bounds(), Some(someone_else));
    let mut peer = test.raw_peer().await;
    let _ = peer
        .send_json(
            &json!({"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer",
            "protocol":{"major":0,"minor":1},"client_name":"other user"}}),
        )
        .await;
    assert_eq!(peer.read().await, RawRead::Closed);
    let counters = test.daemon.counters();
    assert_eq!(counters.refusals(RefusalCategory::PeerUserMismatch), 1);
    assert_eq!(counters.refusals(RefusalCategory::HelloRequired), 0);
}
