//! The provider process id of each session in the `providers` result (WD23,
//! specification revision 28, protocol 0.2). The daemon copies the process
//! id its transport read for a provider's connection, which only the Windows
//! pipe reads, into that session's summary; macOS reads none, so the field is
//! left out there. A consumer that negotiated protocol 0.1 never gets it,
//! since a peer never sends anything newer than the negotiated minor version.
#![cfg(unix)]

mod common;

use common::{
    BROWSER_LIKE, OWNED_MULTIPLE, OWNED_SINGLE, TestDaemon, raw_consumer_hello, start_daemon,
    start_daemon_reading_process_ids,
};
use serde_json::{Value, json};
use tfii_client::ConsumerClient;
use tfii_protocol::bounded::BoundedInteger;
use tfii_protocol::generated::PROTOCOL_VERSION;

/// The process id of each live session, as (provider id, instance label,
/// process id), in the order the result lists them.
async fn session_process_ids(consumer: &mut ConsumerClient) -> Vec<(String, String, Option<i64>)> {
    consumer
        .providers()
        .await
        .expect("listed")
        .iter()
        .flat_map(|provider| {
            provider.sessions.iter().map(|session| {
                (
                    provider.provider_id.to_string(),
                    session.instance_label.to_string(),
                    session.process_id.map(BoundedInteger::get),
                )
            })
        })
        .collect()
}

/// Connects a provider session for each (provider id, instance label), in
/// order, then lists the sessions' process ids from a new consumer.
async fn listed_after_providers(
    test: &TestDaemon,
    providers: &[(&str, &str)],
) -> Vec<(String, String, Option<i64>)> {
    let mut live = Vec::new();
    for (provider, instance_label) in providers {
        live.push(
            test.provider(provider, instance_label, &[])
                .await
                .expect("session"),
        );
    }
    test.wait_for_session_count(providers.len()).await;
    let mut consumer = test.consumer().await;
    session_process_ids(&mut consumer).await
}

#[tokio::test]
async fn each_provider_session_carries_the_process_id_its_connection_was_read_with() {
    // The provider connections come first, then the consumer's: each takes
    // the next id, so a session showing another connection's id is caught.
    let test = start_daemon_reading_process_ids(&[4_100, 4_200, 4_300]);
    assert_eq!(
        listed_after_providers(
            &test,
            &[(OWNED_SINGLE, "Windows"), (BROWSER_LIKE, "Firefox")]
        )
        .await,
        vec![
            (BROWSER_LIKE.to_owned(), "Firefox".to_owned(), Some(4_200)),
            (OWNED_SINGLE.to_owned(), "Windows".to_owned(), Some(4_100)),
        ]
    );
}

#[tokio::test]
async fn a_provider_whose_connection_had_no_process_id_is_listed_without_one() {
    // The second connection finds the ids used up, as a transport that
    // could not read one.
    let test = start_daemon_reading_process_ids(&[4_100]);
    assert_eq!(
        listed_after_providers(
            &test,
            &[(OWNED_SINGLE, "Windows"), (OWNED_MULTIPLE, "Other")]
        )
        .await,
        vec![
            (OWNED_MULTIPLE.to_owned(), "Other".to_owned(), None),
            (OWNED_SINGLE.to_owned(), "Windows".to_owned(), Some(4_100)),
        ]
    );
}

#[tokio::test]
async fn on_the_unix_socket_no_session_carries_a_process_id() {
    // The macOS transport reads no process id (TRANSPORT.md section 2), so
    // the daemon behind the real socket leaves the field out.
    let test = start_daemon();
    assert_eq!(
        listed_after_providers(&test, &[(OWNED_SINGLE, "Windows")]).await,
        vec![(OWNED_SINGLE.to_owned(), "Windows".to_owned(), None)]
    );
}

/// The window provider's session in the `providers.list` result a raw
/// consumer gets after saying hello at minor version `minor`, its connection
/// read as process 4100.
async fn raw_window_session_at_minor(minor: u32) -> Value {
    let test = start_daemon_reading_process_ids(&[4_100]);
    let _window_provider = test
        .provider(OWNED_SINGLE, "Windows", &[])
        .await
        .expect("session");
    test.wait_for_session_count(1).await;
    let mut peer = test.raw_peer().await;
    peer.send_json(&raw_consumer_hello(0, minor))
        .await
        .expect("sent");
    let welcome = peer.expect_message().await;
    assert_eq!(
        welcome["result"]["protocol"],
        json!({"major": 0, "minor": minor})
    );
    peer.send_json(&json!({"jsonrpc":"2.0","id":2,"method":"providers.list","params":{}}))
        .await
        .expect("sent");
    let listing = peer.expect_message().await;
    let session = listing["result"]["providers"][2]["sessions"][0].clone();
    assert_eq!(session["instance_label"], "Windows", "{listing}");
    session
}

#[tokio::test]
async fn a_consumer_at_protocol_0_1_is_never_sent_the_process_id() {
    let session = raw_window_session_at_minor(1).await;
    assert_eq!(session.get("process_id"), None, "{session}");
}

#[tokio::test]
async fn a_consumer_at_protocol_0_2_is_sent_the_process_id() {
    let current_minor = u32::try_from(PROTOCOL_VERSION.minor.get()).expect("small");
    assert_eq!(current_minor, 2, "the process id arrived with protocol 0.2");
    let session = raw_window_session_at_minor(current_minor).await;
    assert_eq!(session["process_id"], 4_100, "{session}");
}
