//! A Thing's position among its siblings (specification revision 29,
//! protocol 0.3). The daemon gives a positioned Thing's place among its held
//! siblings (revision 30) and names the nearest in its context line, built
//! from the registry at search time, so a neighbour renamed, added, moved or
//! removed shows in the next search. A consumer that
//! negotiated an earlier minor version is never sent the position, since a
//! peer never sends anything newer than the negotiated minor version.
#![cfg(unix)]

mod common;

use common::{BROWSER_LIKE, TestDaemon, WAIT_BOUND, start_daemon};
use serde_json::{Value, json};
use tfii_client::ConsumerClient;
use tfii_protocol::bounded::BoundedInteger;
use tfii_protocol::generated::{
    PROTOCOL_VERSION, ProvidedThing, ProviderChange, Query, SearchLimit,
};
use tfii_provider_contract::fixtures::{local_id, provided_thing, provider_hello};
use tfii_provider_contract::provider_double::{ProviderDouble, ProviderDoubleScript};

/// A tab of the fixture kind in `window-1` at `place`.
fn tab(local: &str, title: &str, place: i64) -> ProvidedThing {
    let mut thing = provided_thing(local, title);
    thing.parent_local_id = Some(local_id("window-1"));
    thing.details.position = Some(BoundedInteger::new(place).expect("fits"));
    thing
}

/// A window and three tabs at 0, 1 and 3; the tab at 2 is one the provider
/// never reports, as the bridge never reports a private tab.
fn window_and_tabs() -> Vec<ProvidedThing> {
    vec![
        provided_thing("window-1", "Window"),
        tab("tab-1", "Inbox", 0),
        tab("tab-2", "Middle", 1),
        tab("tab-4", "Docs", 3),
    ]
}

async fn provider_of_window_and_tabs(test: &TestDaemon) -> ProviderDouble {
    let double = test
        .provider_with(ProviderDoubleScript::new(
            provider_hello(BROWSER_LIKE, "Firefox"),
            window_and_tabs(),
        ))
        .await
        .expect("session");
    test.wait_for_thing_count(4).await;
    double
}

/// The context line of the only search result titled `title`.
async fn context_of(consumer: &mut ConsumerClient, title: &str) -> Option<String> {
    consumer
        .search(
            Query::try_from(title).expect("fits"),
            SearchLimit::new_const(200),
        )
        .await
        .expect("searched")
        .into_iter()
        .find(|result| result.thing.details.title.as_str() == title)
        .map(|result| result.context.to_string())
}

/// Searches until the line of `title` is `expected`, at most `WAIT_BOUND`,
/// since a change applies after the provider's message is read.
async fn wait_for_context(consumer: &mut ConsumerClient, title: &str, expected: &str) {
    let deadline = tokio::time::Instant::now() + WAIT_BOUND;
    loop {
        let line = context_of(consumer, title).await;
        if line.as_deref() == Some(expected) {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the line of {title} stayed {line:?}, not {expected}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn a_positioned_things_line_names_its_nearest_held_siblings() {
    let test = start_daemon();
    let _double = provider_of_window_and_tabs(&test).await;
    let mut consumer = test.consumer().await;
    assert_eq!(
        context_of(&mut consumer, "Middle").await.as_deref(),
        Some("Double · Double thing 2 of 3 · left: Inbox · right: Docs"),
        "the tab never reported, at 2, is passed over and not counted"
    );
    assert_eq!(
        context_of(&mut consumer, "Window").await.as_deref(),
        Some("Double · Double thing"),
        "a Thing without a position keeps its line"
    );
}

#[tokio::test]
async fn the_line_follows_a_neighbour_renamed_added_moved_or_removed() {
    let test = start_daemon();
    let double = provider_of_window_and_tabs(&test).await;
    let mut consumer = test.consumer().await;
    let send = |change: ProviderChange| {
        let double = &double;
        async move { double.send_changes(vec![change]).await.expect("sent") }
    };
    send(ProviderChange::Changed {
        thing: tab("tab-4", "Renamed", 3),
    })
    .await;
    wait_for_context(
        &mut consumer,
        "Middle",
        "Double · Double thing 2 of 3 · left: Inbox · right: Renamed",
    )
    .await;
    send(ProviderChange::Added {
        thing: tab("tab-3", "Newcomer", 2),
    })
    .await;
    wait_for_context(
        &mut consumer,
        "Middle",
        "Double · Double thing 2 of 4 · left: Inbox · right: Newcomer",
    )
    .await;
    send(ProviderChange::Changed {
        thing: tab("tab-1", "Inbox", 5),
    })
    .await;
    wait_for_context(
        &mut consumer,
        "Middle",
        "Double · Double thing 1 of 4 · right: Newcomer",
    )
    .await;
    send(ProviderChange::Removed {
        local_id: local_id("tab-3"),
    })
    .await;
    wait_for_context(
        &mut consumer,
        "Middle",
        "Double · Double thing 1 of 3 · right: Renamed",
    )
    .await;
}

/// What a raw consumer at minor version `minor` is sent for the tab `Middle`
/// by list, search, get and a subscription's snapshot, then the Things of
/// the live `added` and `changed` events that follow: `Newcomer` added at
/// 2, then `Middle` moved to 5.
async fn tabs_as_sent_at_minor(minor: u32) -> Vec<Value> {
    let test = start_daemon();
    let double = provider_of_window_and_tabs(&test).await;
    let mut peer = test.consumer_raw_at_minor(minor).await;
    let middle_of = |things: &Value| {
        things
            .as_array()
            .expect("a list")
            .iter()
            .find(|thing| thing["details"]["title"] == "Middle")
            .cloned()
            .unwrap_or_else(|| panic!("Middle is in {things}"))
    };
    let mut sent = Vec::new();
    peer.send_json(&json!({"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1000}}))
        .await
        .expect("sent");
    let listed = middle_of(&peer.expect_message().await["result"]["things"]);
    sent.push(listed.clone());
    peer.send_json(
        &json!({"jsonrpc":"2.0","id":3,"method":"things.search","params":{"query":"Middle","limit":10}}),
    )
    .await
    .expect("sent");
    let searched = peer.expect_message().await;
    sent.push(searched["result"]["results"][0]["thing"].clone());
    peer.send_json(
        &json!({"jsonrpc":"2.0","id":4,"method":"things.get","params":{"id":listed["id"]}}),
    )
    .await
    .expect("sent");
    sent.push(peer.expect_message().await["result"]["thing"].clone());
    peer.send_json(&json!({"jsonrpc":"2.0","id":5,"method":"changes.subscribe","params":{}}))
        .await
        .expect("sent");
    let subscribed = peer.expect_message().await;
    assert_eq!(subscribed["result"]["method"], "changes.subscribe");
    let snapshot = peer.expect_message().await;
    sent.push(middle_of(&snapshot["params"]["change"]["things"]));
    for (change, expected) in [
        (
            ProviderChange::Added {
                thing: tab("tab-3", "Newcomer", 2),
            },
            "added",
        ),
        (
            ProviderChange::Changed {
                thing: tab("tab-2", "Middle", 5),
            },
            "changed",
        ),
    ] {
        double.send_changes(vec![change]).await.expect("sent");
        let event = peer.expect_message().await;
        assert_eq!(event["params"]["change"]["change"], expected, "{event}");
        sent.push(event["params"]["change"]["thing"].clone());
    }
    sent
}

#[tokio::test]
async fn a_consumer_at_protocol_0_2_is_never_sent_a_position() {
    let sent = tabs_as_sent_at_minor(2).await;
    assert_eq!(sent.len(), 6);
    for thing in sent {
        assert_eq!(thing["details"].get("position"), None, "{thing}");
        assert!(thing["details"]["title"].is_string(), "{thing}");
    }
}

#[tokio::test]
async fn a_consumer_at_protocol_0_3_is_sent_the_position() {
    let current_minor = u32::try_from(PROTOCOL_VERSION.minor.get()).expect("small");
    assert!(current_minor >= 3, "the position arrived with protocol 0.3");
    let positions: Vec<Value> = tabs_as_sent_at_minor(3)
        .await
        .iter()
        .map(|thing| thing["details"]["position"].clone())
        .collect();
    assert_eq!(positions, [1, 1, 1, 1, 2, 5].map(Value::from));
}
