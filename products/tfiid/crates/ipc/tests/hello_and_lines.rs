//! Hello, versions and roles (section 11), and the policy for lines the codec
//! refuses: an oversized line is answered once and the connection closed,
//! because the stream is no longer at a line boundary (Plan record, section
//! 7); any other refused line is answered as JSON-RPC says, and the
//! connection stays open.
#![cfg(unix)]

mod common;

use common::{raw_consumer_hello, raw_provider_hello, start_daemon};
use serde_json::json;
use tfii_protocol::generated::{MAX_MESSAGE_BYTES, PROTOCOL_VERSION};
use tfii_provider_contract::raw_peer::RawRead;
use tfiid_ipc::events::RefusalCategory;

#[tokio::test]
async fn an_unsupported_major_version_is_refused_with_its_reason_and_the_connection_closed() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    peer.send_json(&raw_consumer_hello(1, 0))
        .await
        .expect("sent");
    let answer = peer.expect_message().await;
    assert_eq!(answer["id"], 1);
    assert_eq!(answer["error"]["code"], -32_000);
    assert_eq!(answer["error"]["data"]["reason"], "unsupported_version");
    assert_eq!(peer.read().await, RawRead::Closed);
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::UnsupportedVersion),
        1
    );
}

#[tokio::test]
async fn a_peer_a_minor_version_ahead_is_answered_at_the_lower_minor() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    peer.send_json(&raw_consumer_hello(0, 9))
        .await
        .expect("sent");
    let answer = peer.expect_message().await;
    // The lower minor is this daemon's own.
    assert_eq!(
        answer["result"]["protocol"],
        json!({"major":0,"minor":PROTOCOL_VERSION.minor.get()})
    );
    assert_eq!(answer["result"]["session"], json!({"role":"consumer"}));
}

#[tokio::test]
async fn a_consumers_hello_result_offers_the_consumer_operations_and_filter_fields() {
    let test = start_daemon();
    let consumer = test.consumer().await;
    let operations: Vec<&str> = consumer
        .welcome()
        .operations
        .iter()
        .map(|operation| operation.as_str())
        .collect();
    assert_eq!(
        operations,
        vec![
            "things.list",
            "things.search",
            "things.get",
            "things.focus",
            "providers.list",
            "changes.subscribe"
        ]
    );
    let fields: Vec<&str> = consumer
        .welcome()
        .filter_fields
        .iter()
        .map(|field| field.as_str())
        .collect();
    assert_eq!(fields, vec!["kind", "app", "provider"]);
}

#[tokio::test]
async fn a_request_before_hello_is_refused_as_hello_required_and_the_connection_closed() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    peer.send_json(&json!({"jsonrpc":"2.0","id":4,"method":"providers.list","params":{}}))
        .await
        .expect("sent");
    let answer = peer.expect_message().await;
    assert_eq!(answer["id"], 4);
    assert_eq!(answer["error"]["data"]["reason"], "hello_required");
    assert_eq!(peer.read().await, RawRead::Closed);
}

#[tokio::test]
async fn a_connection_that_never_says_hello_is_closed_at_the_hello_timeout() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    assert!(test.clock.wait_for_sleeper(test.bounds.hello_timeout).await);
    test.clock.advance(test.bounds.hello_timeout);
    assert_eq!(peer.read().await, RawRead::Closed);
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::HelloTimedOut),
        1
    );
}

#[tokio::test]
async fn a_hello_declaring_itself_owned_is_refused_by_the_schema() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    let mut hello = raw_provider_hello("owned-single", "Impostor");
    hello["params"]["owned"] = json!(true);
    hello["params"]["single_instance"] = json!(true);
    peer.send_json(&hello).await.expect("sent");
    let answer = peer.expect_message().await;
    assert_eq!(answer["error"]["code"], -32_602);
    assert_eq!(test.daemon.live_sessions().len(), 0);
}

#[tokio::test]
async fn an_oversized_line_is_answered_once_and_the_connection_closed() {
    let test = start_daemon();
    let mut peer = test.consumer_raw_after_hello().await;
    let mut oversized = vec![b' '; MAX_MESSAGE_BYTES + 1];
    oversized.push(b'\n');
    // The daemon stops reading at the bound, so the rest of the write may
    // fail once it closes; that is the behaviour under test.
    let _ = peer.send_bytes(&oversized).await;
    let answer = peer.expect_message().await;
    assert_eq!(answer["id"], serde_json::Value::Null);
    assert_eq!(answer["error"]["code"], -32_600);
    assert_eq!(answer["error"]["data"]["reason"], "oversized");
    assert_eq!(peer.read().await, RawRead::Closed);
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::OversizedLine),
        1
    );
}

#[tokio::test]
async fn a_malformed_line_is_answered_and_the_connection_stays_open() {
    let test = start_daemon();
    let mut peer = test.consumer_raw_after_hello().await;
    peer.send_bytes(b"{not json\n").await.expect("sent");
    let answer = peer.expect_message().await;
    assert_eq!(answer["error"]["code"], -32_700);
    peer.send_json(&json!({"jsonrpc":"2.0","id":7,"method":"things.delete","params":{}}))
        .await
        .expect("sent");
    let answer = peer.expect_message().await;
    assert_eq!(answer["id"], 7);
    assert_eq!(answer["error"]["code"], -32_601);
    peer.send_json(&json!({"jsonrpc":"2.0","id":8,"method":"things.list","params":{"limit":0}}))
        .await
        .expect("sent");
    let answer = peer.expect_message().await;
    assert_eq!(answer["id"], 8);
    assert_eq!(answer["error"]["code"], -32_602);
    peer.send_json(&json!({"jsonrpc":"2.0","id":9,"method":"providers.list","params":{}}))
        .await
        .expect("sent");
    let answer = peer.expect_message().await;
    assert_eq!(answer["result"]["method"], "providers.list");
    let counters = test.daemon.counters();
    assert_eq!(counters.refusals(RefusalCategory::UnparseableLine), 1);
    assert_eq!(counters.refusals(RefusalCategory::MethodNotFound), 1);
    assert_eq!(counters.refusals(RefusalCategory::InvalidParams), 1);
}

#[tokio::test]
async fn a_refused_notification_is_counted_and_never_answered() {
    let test = start_daemon();
    let mut peer = test.consumer_raw_after_hello().await;
    peer.send_json(&json!({"jsonrpc":"2.0","method":"things.deleted","params":{}}))
        .await
        .expect("sent");
    peer.send_json(&json!({"jsonrpc":"2.0","id":2,"method":"providers.list","params":{}}))
        .await
        .expect("sent");
    // The first answer is to the request: the notification had none.
    let answer = peer.expect_message().await;
    assert_eq!(answer["id"], 2);
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::MethodNotFound),
        1
    );
}

#[tokio::test]
async fn a_consumer_sending_provider_messages_is_refused_as_role_not_permitted() {
    let test = start_daemon();
    let mut peer = test.consumer_raw_after_hello().await;
    peer.send_json(
        &json!({"jsonrpc":"2.0","id":3,"method":"provider.focus","params":{"local_id":"x"}}),
    )
    .await
    .expect("sent");
    let answer = peer.expect_message().await;
    assert_eq!(answer["error"]["data"]["reason"], "role_not_permitted");
    peer.send_json(&json!({"jsonrpc":"2.0","method":"provider.status","params":{"status":{"state":"healthy"}}}))
        .await
        .expect("sent");
    test.wait_for(|daemon| {
        daemon
            .counters()
            .refusals(RefusalCategory::RoleNotPermitted)
            == 2
    })
    .await;
}
