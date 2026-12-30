//! Bounds by bytes as well as items, places held for providers, the line
//! completion deadline, the event log off the state lock, capability
//! discovery in a provider's welcome, and cursors tied to the registry's
//! generation (datum 0.10, 0.15; section 11).
#![cfg(unix)]

mod common;

use std::sync::Arc;

use common::{
    BROWSER_LIKE, OWNED_MULTIPLE, OWNED_SINGLE, raw_provider_hello, start_daemon,
    start_daemon_with, test_bounds,
};
use serde_json::json;
use tfii_client::{CallError, ClientError, ConsumerClient};
use tfii_protocol::generated::{ListLimit, MAX_MESSAGE_BYTES, ProviderChange, RefusalReason};
use tfii_provider_contract::fixtures::{ScratchDirectory, provided_thing, provider_id};
use tfii_provider_contract::provider_double::ProviderDouble;
use tfii_provider_contract::raw_peer::RawRead;
use tfiid_ipc::{
    clock::ManualClock,
    configuration::{DaemonBounds, DaemonConfiguration, OwnedProviderTable},
    daemon::{Daemon, DaemonSettings},
    events::{DaemonEvent, EventLog, RefusalCategory},
    peer::current_user,
    transport::UnixSocketListener,
};

#[tokio::test]
async fn a_providers_welcome_lists_its_permitted_operations_its_kinds_and_the_filter_fields() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    peer.send_json(&raw_provider_hello(BROWSER_LIKE, "Firefox"))
        .await
        .expect("sent");
    let welcome = peer.expect_message().await;
    assert_eq!(
        welcome["result"]["operations"],
        json!([
            "provider.snapshot",
            "provider.changes",
            "provider.status",
            "goodbye"
        ])
    );
    assert_eq!(welcome["result"]["kinds"][0]["kind"], "browser.tab");
    assert_eq!(
        welcome["result"]["filter_fields"],
        json!(["kind", "app", "provider"])
    );
}

#[tokio::test]
async fn a_cursor_from_before_a_change_is_refused_and_counted() {
    let test = start_daemon();
    let double = test
        .provider(
            BROWSER_LIKE,
            "Firefox",
            &[("tab-1", "One"), ("tab-2", "Two"), ("tab-3", "Three")],
        )
        .await
        .expect("session");
    test.wait_for_thing_count(3).await;
    let mut consumer = test.consumer().await;
    let (_, cursor) = consumer
        .list(ListLimit::new_const(1), None)
        .await
        .expect("listed");
    let cursor = cursor.expect("more remain");
    double
        .send_changes(vec![ProviderChange::Added {
            thing: provided_thing("tab-4", "Four"),
        }])
        .await
        .expect("sent");
    test.wait_for_thing_count(4).await;
    match consumer.list(ListLimit::new_const(1), Some(cursor)).await {
        Err(CallError::Refused { code, .. }) => assert_eq!(code, -32_602),
        other => panic!("a stale cursor was accepted: {other:?}"),
    }
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::InvalidCursor),
        1
    );
}

/// A daemon holding two Things, its provider, and a consumer that listed the
/// first, with the generation and offset of the cursor it was given.
async fn listed_one_of_two() -> (
    common::TestDaemon,
    ProviderDouble,
    ConsumerClient,
    String,
    String,
) {
    let test = start_daemon();
    let double = test
        .provider(
            BROWSER_LIKE,
            "Firefox",
            &[("tab-1", "One"), ("tab-2", "Two")],
        )
        .await
        .expect("session");
    test.wait_for_thing_count(2).await;
    let mut consumer = test.consumer().await;
    let (_, cursor) = consumer
        .list(ListLimit::new_const(1), None)
        .await
        .expect("listed");
    let given = cursor.expect("more remain").to_string();
    let (generation, offset) = given.split_once('.').expect("generation and offset");
    let (generation, offset) = (generation.to_owned(), offset.to_owned());
    (test, double, consumer, generation, offset)
}

#[tokio::test]
async fn a_cursor_past_the_end_of_the_listing_is_refused_and_counted() {
    let (test, _double, mut consumer, generation, _) = listed_one_of_two().await;
    // The cursor's generation, with an offset no listing reaches.
    let past_the_end =
        tfii_protocol::generated::Cursor::try_from(format!("{generation}.999")).expect("short");
    assert!(matches!(
        consumer
            .list(ListLimit::new_const(1), Some(past_the_end))
            .await,
        Err(CallError::Refused { code: -32_602, .. })
    ));
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::InvalidCursor),
        1
    );
}

#[tokio::test]
async fn a_cursor_whose_parts_are_signed_is_refused_and_counted() {
    let (test, _double, mut consumer, generation, offset) = listed_one_of_two().await;
    // The same place, written with a sign the daemon never writes.
    for signed in [
        format!("+{generation}.{offset}"),
        format!("{generation}.+{offset}"),
    ] {
        let signed = tfii_protocol::generated::Cursor::try_from(signed).expect("short");
        assert!(matches!(
            consumer.list(ListLimit::new_const(1), Some(signed)).await,
            Err(CallError::Refused { code: -32_602, .. })
        ));
    }
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::InvalidCursor),
        2
    );
}

#[tokio::test]
async fn consumers_never_take_the_places_held_for_providers() {
    let bounds = DaemonBounds {
        maximum_connections: 3,
        reserved_provider_connections: 1,
        ..test_bounds()
    };
    let test = start_daemon_with(bounds, None);
    let _first = test.consumer().await;
    let _second = test.consumer().await;
    match test.try_consumer().await {
        Err(ClientError::Hello(CallError::Refused { reason, .. })) => {
            assert_eq!(reason, Some(RefusalReason::TooManySessions));
        }
        other => panic!("a consumer took a provider's place: {:?}", other.is_ok()),
    }
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::ConsumerPlacesFull),
        1
    );
    let _window = test
        .provider(OWNED_SINGLE, "Windows", &[])
        .await
        .expect("the held place is the provider's");
}

#[tokio::test]
async fn a_provider_gets_in_past_full_consumer_places_and_any_number_yet_to_say_hello() {
    let bounds = DaemonBounds {
        maximum_connections: 6,
        reserved_provider_connections: 2,
        ..test_bounds()
    };
    let test = start_daemon_with(bounds, None);
    let mut consumers = Vec::new();
    for _ in 0..4 {
        consumers.push(test.consumer().await);
    }
    // Far more connections than places, none saying hello: each takes the
    // place of the longest waiting one.
    let mut waiting = Vec::new();
    for _ in 0..9 {
        waiting.push(test.raw_peer().await);
    }
    test.wait_for(|daemon| {
        daemon
            .counters()
            .refusals(RefusalCategory::PlaceTakenBeforeHello)
            == 7
    })
    .await;
    let _window = test
        .provider(OWNED_SINGLE, "Windows", &[])
        .await
        .expect("a provider always finds a place");
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::TooManyConnections),
        0
    );
    // The consumer places stay full.
    assert!(test.try_consumer().await.is_err());
}

#[tokio::test]
async fn a_thing_id_from_an_earlier_run_never_resolves() {
    let earlier = start_daemon();
    let _firefox = earlier
        .provider(BROWSER_LIKE, "Firefox", &[("tab-1", "Kept tab")])
        .await
        .expect("session");
    earlier.wait_for_thing_count(1).await;
    let mut consumer = earlier.consumer().await;
    let earlier_id = common::id_of_title(&mut consumer, "Kept tab").await;
    drop(consumer);
    drop(earlier);
    // The next run: the same provider reports the same local id.
    let later = start_daemon();
    let _firefox = later
        .provider(BROWSER_LIKE, "Firefox", &[("tab-1", "Kept tab")])
        .await
        .expect("session");
    later.wait_for_thing_count(1).await;
    let mut consumer = later.consumer().await;
    let later_id = common::id_of_title(&mut consumer, "Kept tab").await;
    assert_ne!(earlier_id, later_id);
    assert!(consumer.get(earlier_id).await.is_err());
}

#[tokio::test]
async fn a_line_begun_after_hello_and_never_finished_is_closed_at_its_deadline() {
    let test = start_daemon();
    let mut peer = test.consumer_raw_after_hello().await;
    peer.send_bytes(b"{\"jsonrpc\":\"2.0\",")
        .await
        .expect("sent");
    assert!(
        test.clock
            .wait_for_sleeper(test.bounds.line_completion_timeout)
            .await
    );
    test.clock.advance(test.bounds.line_completion_timeout);
    assert_eq!(peer.read().await, RawRead::Closed);
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::LineNeverFinished),
        1
    );
}

#[tokio::test]
async fn things_past_a_sessions_byte_budget_are_refused_and_counted() {
    let bounds = DaemonBounds {
        session_thing_bytes: 3_000,
        ..test_bounds()
    };
    let (test, _double) =
        five_long_tabs_until_refused(bounds, RefusalCategory::SessionByteBudgetReached).await;
    let held: usize = test
        .daemon
        .live_sessions()
        .iter()
        .map(|session| session.thing_count)
        .sum();
    assert!((1..5).contains(&held), "{held} Things held");
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::SessionByteBudgetReached),
        u64::try_from(5 - held).expect("small")
    );
}

#[tokio::test]
async fn things_past_the_bound_across_all_sessions_are_refused_and_counted() {
    let bounds = DaemonBounds {
        maximum_things_total: 3,
        ..test_bounds()
    };
    let test = start_daemon_with(bounds, None);
    let _firefox = test
        .provider(BROWSER_LIKE, "Firefox", &[("a", "A"), ("b", "B")])
        .await
        .expect("session");
    test.wait_for_thing_count(2).await;
    let _chrome = test
        .provider(BROWSER_LIKE, "Chrome", &[("c", "C"), ("d", "D")])
        .await
        .expect("session");
    test.wait_for(|daemon| {
        daemon
            .counters()
            .refusals(RefusalCategory::TotalThingBoundReached)
            == 1
    })
    .await;
    test.wait_for_thing_count(3).await;
}

#[tokio::test]
async fn things_a_session_could_not_keep_leave_room_in_the_total_for_others() {
    let bounds = DaemonBounds {
        maximum_things_per_session: 2,
        maximum_things_total: 3,
        ..test_bounds()
    };
    let test = start_daemon_with(bounds, None);
    // Five reported, two kept by the session's own bound.
    let firefox = test
        .provider_of_tabs(5, |index| format!("Tab {index}"))
        .await;
    test.wait_for_thing_count(2).await;
    let _second = test
        .provider(OWNED_MULTIPLE, "Second", &[("e", "E")])
        .await
        .expect("session");
    test.wait_for_thing_count(3).await;
    // A removal gives its place back, so another Thing fits again.
    firefox
        .send_changes(vec![ProviderChange::Removed {
            local_id: provided_thing("tab-0", "Tab 0").local_id,
        }])
        .await
        .expect("sent");
    test.wait_for_thing_count(2).await;
    let _third = test
        .provider(OWNED_MULTIPLE, "Third", &[("f", "F")])
        .await
        .expect("session");
    test.wait_for_thing_count(3).await;
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::TotalThingBoundReached),
        0
    );
}

#[tokio::test]
async fn a_change_to_a_thing_never_reported_is_refused_and_counted() {
    let test = start_daemon();
    let firefox = test
        .provider(BROWSER_LIKE, "Firefox", &[("a", "A")])
        .await
        .expect("session");
    test.wait_for_thing_count(1).await;
    firefox
        .send_changes(vec![ProviderChange::Changed {
            thing: provided_thing("never-reported", "Never"),
        }])
        .await
        .expect("sent");
    test.wait_for(|daemon| {
        daemon
            .counters()
            .refusals(RefusalCategory::ChangedThingNeverReported)
            == 1
    })
    .await;
    test.wait_for_thing_count(1).await;
}

#[tokio::test]
async fn things_past_the_byte_bound_across_all_sessions_are_refused_and_counted() {
    let one_thing = serde_json::to_vec(&provided_thing("tab-0", &"t".repeat(1_000)))
        .expect("encodes")
        .len();
    let bounds = DaemonBounds {
        maximum_thing_bytes_total: one_thing * 3,
        ..test_bounds()
    };
    let (test, _double) =
        five_long_tabs_until_refused(bounds, RefusalCategory::TotalThingBytesReached).await;
    test.wait_for_thing_count(3).await;
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::TotalThingBytesReached),
        2
    );
}

#[tokio::test]
async fn tabs_past_every_open_place_leave_the_window_providers_things_their_own() {
    let bounds = DaemonBounds {
        maximum_things_total: 5,
        reserved_owned_things: 2,
        ..test_bounds()
    };
    let (test, _browser) =
        five_long_tabs_until_refused(bounds, RefusalCategory::TotalThingBoundReached).await;
    test.wait_for_thing_count(3).await;
    let _windows = test
        .provider(
            OWNED_SINGLE,
            "Windows",
            &[("w1", "One"), ("w2", "Two"), ("w3", "Three")],
        )
        .await
        .expect("session");
    // Two in the Things held for it; the third is past the whole total.
    test.wait_for(|daemon| {
        daemon
            .counters()
            .refusals(RefusalCategory::TotalThingBoundReached)
            == 3
    })
    .await;
    test.wait_for_thing_count(5).await;
}

/// A daemon under `bounds` and its provider, which reported five tabs with
/// 1,000 character titles, once at least one was refused as `category`.
async fn five_long_tabs_until_refused(
    bounds: DaemonBounds,
    category: RefusalCategory,
) -> (common::TestDaemon, ProviderDouble) {
    let test = start_daemon_with(bounds, None);
    let double = test.provider_of_tabs(5, |_| "t".repeat(1_000)).await;
    test.wait_for(|daemon| daemon.counters().refusals(category) >= 1)
        .await;
    (test, double)
}

#[test]
fn the_byte_and_place_bounds_are_validated() {
    for invalid in [
        DaemonBounds {
            reserved_provider_connections: 64,
            ..DaemonBounds::PROPOSED
        },
        DaemonBounds {
            subscriber_queue_bytes: 0,
            ..DaemonBounds::PROPOSED
        },
        DaemonBounds {
            session_thing_bytes: 0,
            ..DaemonBounds::PROPOSED
        },
        DaemonBounds {
            maximum_things_total: 0,
            ..DaemonBounds::PROPOSED
        },
        DaemonBounds {
            event_log_queue_events: 0,
            ..DaemonBounds::PROPOSED
        },
        DaemonBounds {
            maximum_thing_bytes_total: 0,
            ..DaemonBounds::PROPOSED
        },
        DaemonBounds {
            maximum_filtered_subscriptions: 0,
            ..DaemonBounds::PROPOSED
        },
        // What is held for owned providers must leave something for others.
        DaemonBounds {
            reserved_owned_connections: 64,
            ..DaemonBounds::PROPOSED
        },
        DaemonBounds {
            reserved_owned_things: DaemonBounds::PROPOSED.maximum_things_total,
            ..DaemonBounds::PROPOSED
        },
        DaemonBounds {
            reserved_owned_thing_bytes: DaemonBounds::PROPOSED.maximum_thing_bytes_total,
            ..DaemonBounds::PROPOSED
        },
        // The queue must hold at least one event of the largest message.
        DaemonBounds {
            subscriber_queue_bytes: MAX_MESSAGE_BYTES - 1,
            ..DaemonBounds::PROPOSED
        },
    ] {
        assert!(invalid.validate().is_err(), "{invalid:?}");
    }
}

/// An event log whose writes block until released, as a stderr nobody reads.
#[derive(Default)]
struct BlockedEventLog(common::Gate);

impl EventLog for BlockedEventLog {
    fn write(&self, _event: &DaemonEvent) {
        self.0.pass();
    }
}

#[tokio::test]
async fn a_blocked_event_log_never_stalls_the_daemon_and_its_drops_are_counted() {
    let scratch = ScratchDirectory::new();
    let endpoint = tfii_client::DaemonEndpoint::for_home_directory(scratch.path()).expect("short");
    let user = current_user().expect("own user");
    let log = Arc::new(BlockedEventLog::default());
    let daemon = Arc::new(
        Daemon::new(DaemonSettings {
            configuration: DaemonConfiguration::new(
                [provider_id(BROWSER_LIKE)].into_iter().collect(),
                tfiid_ipc::configuration::RecencyMode::Off,
            )
            .expect("valid"),
            owned_providers: OwnedProviderTable::default(),
            bounds: DaemonBounds {
                event_log_queue_events: 2,
                ..test_bounds()
            },
            daemon_user: user,
            provider_programs: tfiid_ipc::provider_program::ProviderPrograms::AnyOfTheUser,
            clock: Arc::new(ManualClock::new()),
            event_log: log.clone(),
        })
        .expect("valid"),
    );
    let listener = UnixSocketListener::bind(&endpoint, user).expect("binds");
    let serving_daemon = Arc::clone(&daemon);
    let serving = tokio::spawn(async move { serving_daemon.serve(listener).await });
    // Each consumer adds events; the log takes none of them.
    for _ in 0..5 {
        let mut consumer = tfii_client::ConsumerClient::connect(
            &endpoint,
            tfii_protocol::generated::ClientName::try_from("test").expect("short"),
        )
        .await
        .expect("the daemon still serves");
        consumer.providers().await.expect("answered");
    }
    assert!(daemon.counters().events_dropped() >= 1);
    log.0.open();
    serving.abort();
}
