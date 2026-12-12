//! Subscriptions without replay (section 6, datum 0.17 item 10): a snapshot,
//! then changes; a subscriber that returns or falls behind starts again from a
//! fresh snapshot, and its queue never passes its bound.
#![cfg(unix)]

mod common;

use common::{BROWSER_LIKE, start_daemon};
use serde_json::{Value, json};
use tfii_protocol::generated::{ChangesEventParams, FeedChange, ProviderChange};
use tfii_provider_contract::fixtures::{local_id, provided_thing};
use tfii_provider_contract::raw_peer::{RawPeer, RawRead};

fn titles_in_snapshot(event: &ChangesEventParams) -> Vec<String> {
    match &event.change {
        FeedChange::Snapshot { things, .. } => things
            .iter()
            .map(|thing| thing.details.title.to_string())
            .collect(),
        other => panic!("expected a snapshot, got {other:?}"),
    }
}

#[tokio::test]
async fn a_subscription_starts_with_a_snapshot_and_then_receives_changes_in_sequence() {
    let test = start_daemon();
    let double = test
        .provider(BROWSER_LIKE, "Firefox", &[("tab-1", "Before")])
        .await
        .expect("session");
    test.wait_for_thing_count(1).await;
    let mut consumer = test.consumer().await;
    consumer.subscribe().await.expect("subscribed");
    let snapshot = consumer.next_event().await.expect("a snapshot");
    assert_eq!(titles_in_snapshot(&snapshot), vec!["Before"]);
    double
        .send_changes(vec![ProviderChange::Added {
            thing: provided_thing("tab-2", "After"),
        }])
        .await
        .expect("sent");
    let added = consumer.next_event().await.expect("a change");
    assert!(added.sequence.get() > snapshot.sequence.get());
    match added.change {
        FeedChange::Added { thing } => assert_eq!(thing.details.title.as_str(), "After"),
        other => panic!("expected an addition, got {other:?}"),
    }
}

#[tokio::test]
async fn a_subscriber_that_disconnects_gets_a_fresh_snapshot_not_a_replay() {
    let test = start_daemon();
    let double = test
        .provider(
            BROWSER_LIKE,
            "Firefox",
            &[("tab-1", "Kept"), ("tab-2", "Removed while away")],
        )
        .await
        .expect("session");
    test.wait_for_thing_count(2).await;
    let mut first = test.consumer().await;
    first.subscribe().await.expect("subscribed");
    let _snapshot = first.next_event().await.expect("a snapshot");
    drop(first);
    // While the subscriber is away: one Thing added, one removed.
    double
        .send_changes(vec![
            ProviderChange::Added {
                thing: provided_thing("tab-3", "Added while away"),
            },
            ProviderChange::Removed {
                local_id: local_id("tab-2"),
            },
        ])
        .await
        .expect("sent");
    test.wait_for_thing_count(2).await;
    let mut returned = test.consumer().await;
    returned.subscribe().await.expect("subscribed");
    let snapshot = returned.next_event().await.expect("a fresh snapshot");
    let mut titles = titles_in_snapshot(&snapshot);
    titles.sort();
    assert_eq!(titles, vec!["Added while away", "Kept"]);
    // The next event is a change made after the snapshot, never one of the
    // changes made while it was away.
    double
        .send_changes(vec![ProviderChange::Added {
            thing: provided_thing("tab-4", "After returning"),
        }])
        .await
        .expect("sent");
    let next = returned.next_event().await.expect("a change");
    assert!(next.sequence.get() > snapshot.sequence.get());
    match next.change {
        FeedChange::Added { thing } => {
            assert_eq!(thing.details.title.as_str(), "After returning");
        }
        other => panic!("expected the new addition, got {other:?}"),
    }
}

async fn subscribed_raw_peer(test: &common::TestDaemon) -> RawPeer {
    let mut peer = test.consumer_raw_after_hello().await;
    peer.send_json(&json!({"jsonrpc":"2.0","id":2,"method":"changes.subscribe","params":{}}))
        .await
        .expect("sent");
    let accepted = peer.expect_message().await;
    assert_eq!(accepted["result"]["method"], "changes.subscribe");
    let snapshot = peer.expect_message().await;
    assert_eq!(snapshot["params"]["change"]["change"], "snapshot");
    peer
}

fn change_kind(event: &Value) -> &str {
    event["params"]["change"]["change"].as_str().unwrap_or("")
}

#[tokio::test]
async fn a_subscriber_that_falls_behind_gets_a_fresh_snapshot_and_its_queue_stays_bounded() {
    let test = start_daemon();
    let double = test
        .provider(BROWSER_LIKE, "Firefox", &[])
        .await
        .expect("session");
    let mut slow = subscribed_raw_peer(&test).await;
    // Large titles fill the socket's buffers, so the daemon's queue for this
    // subscriber fills while it reads nothing.
    let long_title = "t".repeat(1000);
    let change_count = 400;
    for index in 0..change_count {
        double
            .send_changes(vec![ProviderChange::Added {
                thing: provided_thing(&format!("tab-{index}"), &long_title),
            }])
            .await
            .expect("sent");
    }
    test.wait_for_thing_count(change_count).await;
    test.wait_for(|daemon| daemon.counters().resnapshots() >= 1)
        .await;
    assert!(test.daemon.largest_subscriber_queue() <= test.bounds.subscriber_queue_events);
    // Reading now: some changes, then a fresh snapshot, and never all of the
    // changes one by one.
    let mut additions = 0;
    let mut fresh_snapshot = None;
    while fresh_snapshot.is_none() {
        match slow.read().await {
            RawRead::Message(event) if change_kind(&event) == "added" => additions += 1,
            RawRead::Message(event) if change_kind(&event) == "snapshot" => {
                fresh_snapshot = Some(event);
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    assert!(additions < change_count);
    let mut snapshot_things = fresh_snapshot
        .as_ref()
        .and_then(|event| event["params"]["change"]["things"].as_array())
        .map_or(0, Vec::len);
    // A large snapshot arrives in parts; count them all.
    while fresh_snapshot
        .as_ref()
        .is_some_and(|event| event["params"]["change"]["last"] != true)
    {
        let part = slow.expect_message().await;
        snapshot_things += part["params"]["change"]["things"]
            .as_array()
            .map_or(0, Vec::len);
        fresh_snapshot = Some(part);
    }
    assert_eq!(snapshot_things, change_count);
}
