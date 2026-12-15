//! The consumer and provider clients against a daemon scripted line by line
//! over an in memory stream, so each test states exactly what the daemon
//! sends and checks exactly what the client wrote.

use std::marker::PhantomData;

use serde_json::{Value, json};
use tfii_client::bounds::list_capacity;
use tfii_client::framing::{BoundedLineReader, LineRead};
use tfii_client::{
    CallError, ClientError, ConsumerClient, ProviderClient, ProviderHello, SubscriptionError,
};
use tfii_protocol::generated::{
    ClientName, Continuity, DisplayName, FocusOutcome, InstanceLabel, Kind, KindDeclaration,
    LocalId, ProvidedThingList, ProviderId, Query, RefusalReason,
};
use tokio::io::{AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use tokio::task::JoinHandle;

/// The daemon's end of the stream.
struct ScriptedDaemon {
    lines: BoundedLineReader<ReadHalf<DuplexStream>>,
    writer: WriteHalf<DuplexStream>,
}

impl ScriptedDaemon {
    async fn received(&mut self) -> Value {
        match self.lines.read_line().await.expect("in memory") {
            LineRead::Line(line) => serde_json::from_slice(&line).expect("the client sends JSON"),
            other => panic!("expected a line, got {other:?}"),
        }
    }

    async fn send(&mut self, message: &Value) {
        let mut line = serde_json::to_vec(message).expect("JSON");
        line.push(b'\n');
        self.writer.write_all(&line).await.expect("in memory");
    }

    async fn ended(&mut self) -> bool {
        matches!(self.lines.read_line().await, Ok(LineRead::End))
    }
}

fn connected_pair() -> (DuplexStream, ScriptedDaemon) {
    // Large enough for a snapshot part to pass without the reader keeping up.
    let (client_end, daemon_end) = tokio::io::duplex(8 * 1024 * 1024);
    let (read_half, writer) = tokio::io::split(daemon_end);
    (
        client_end,
        ScriptedDaemon {
            lines: BoundedLineReader::new(read_half),
            writer,
        },
    )
}

fn consumer_welcome(id: &Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":{"method":"hello","protocol":{"major":0,"minor":1},
        "session":{"role":"consumer"},"operations":["things.list"],"filter_fields":["kind"],"kinds":[]}})
}

/// The welcome of a provider session with epoch 7.
fn provider_welcome(id: &Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":{"method":"hello",
        "protocol":{"major":0,"minor":1},"session":{"role":"provider","epoch":7},
        "operations":[],"filter_fields":[],"kinds":[]}})
}

/// A consumer saying hello on `client_end`, on its own task.
fn consumer_connecting(
    client_end: DuplexStream,
    name: &'static str,
) -> JoinHandle<Result<ConsumerClient, ClientError>> {
    tokio::spawn(async move {
        ConsumerClient::over_stream(client_end, ClientName::try_from(name).expect("short")).await
    })
}

/// A provider saying hello on `client_end`, on its own task.
fn provider_connecting(
    client_end: DuplexStream,
) -> JoinHandle<Result<ProviderClient, ClientError>> {
    tokio::spawn(async move { ProviderClient::over_stream(client_end, &provider_hello()).await })
}

fn provider_hello() -> ProviderHello {
    ProviderHello {
        provider_id: ProviderId::try_from("scripted").expect("short"),
        display_name: DisplayName::try_from("Scripted").expect("short"),
        instance_label: InstanceLabel::try_from("Only").expect("short"),
        kinds: vec![KindDeclaration {
            continuity: Continuity::Session,
            display_name: None,
            kind: Kind::try_from("scripted.thing").expect("short"),
        }],
        can_focus: true,
    }
}

fn provided_thing(local_id: usize) -> Value {
    json!({"local_id": format!("thing-{local_id}"), "details": {"title": "A Thing",
        "kind": "scripted.thing", "application": {"bundle_identifier": "org.example.scripted",
        "display_name": "Scripted"}, "focusable": {"state": "focusable"}}})
}

async fn connected_consumer() -> (ConsumerClient, ScriptedDaemon) {
    let (client_end, mut daemon) = connected_pair();
    let connecting = consumer_connecting(client_end, "test");
    let hello = daemon.received().await;
    daemon.send(&consumer_welcome(&hello["id"])).await;
    let consumer = connecting.await.expect("joins").expect("welcomed");
    (consumer, daemon)
}

async fn connected_provider() -> (ProviderClient, ScriptedDaemon) {
    let (client_end, mut daemon) = connected_pair();
    let connecting = provider_connecting(client_end);
    let hello = daemon.received().await;
    daemon.send(&provider_welcome(&hello["id"])).await;
    let provider = connecting.await.expect("joins").expect("welcomed");
    (provider, daemon)
}

#[tokio::test]
async fn a_consumer_says_hello_first_with_its_role_name_and_this_builds_version() {
    let (client_end, mut daemon) = connected_pair();
    let connecting = consumer_connecting(client_end, "panel");
    let hello = daemon.received().await;
    assert_eq!(hello["method"], "hello");
    assert_eq!(hello["params"]["role"], "consumer");
    assert_eq!(hello["params"]["client_name"], "panel");
    assert_eq!(hello["params"]["protocol"], json!({"major":0,"minor":2}));
    daemon.send(&consumer_welcome(&hello["id"])).await;
    let consumer = connecting.await.expect("joins").expect("welcomed");
    assert_eq!(consumer.welcome().operations.len(), 1);
    assert_eq!(consumer.welcome().filter_fields.len(), 1);
}

#[tokio::test]
async fn a_refused_hello_reports_the_daemons_reason() {
    let (client_end, mut daemon) = connected_pair();
    let connecting = consumer_connecting(client_end, "panel");
    let hello = daemon.received().await;
    daemon
        .send(&json!({"jsonrpc":"2.0","id":hello["id"],"error":{"code":-32000,
            "message":"protocol major 0 is not supported","data":{"reason":"unsupported_version"}}}))
        .await;
    match connecting.await.expect("joins") {
        Err(ClientError::Hello(CallError::Refused { code, reason, .. })) => {
            assert_eq!(code, -32_000);
            assert_eq!(reason, Some(RefusalReason::UnsupportedVersion));
        }
        Err(other) => panic!("expected a refusal, got {other}"),
        Ok(_) => panic!("expected a refusal, got a session"),
    }
}

#[tokio::test]
async fn a_result_for_another_method_is_refused_rather_than_misread() {
    let (mut consumer, mut daemon) = connected_consumer().await;
    let calling = tokio::spawn(async move { consumer.providers().await });
    let request = daemon.received().await;
    assert_eq!(request["method"], "providers.list");
    daemon
        .send(&json!({"jsonrpc":"2.0","id":request["id"],"result":{"method":"changes.subscribe"}}))
        .await;
    assert!(matches!(
        calling.await.expect("joins"),
        Err(CallError::UnexpectedResult)
    ));
}

#[tokio::test]
async fn a_response_to_another_request_id_is_not_taken_as_this_calls_answer() {
    let (mut consumer, mut daemon) = connected_consumer().await;
    let calling = tokio::spawn(async move {
        let outcome = consumer.providers().await;
        (outcome, consumer.counters().unexpected_responses())
    });
    let request = daemon.received().await;
    let stray_id = request["id"].as_i64().expect("an integer id") + 100;
    daemon
        .send(&json!({"jsonrpc":"2.0","id":stray_id,"result":{"method":"providers.list","providers":[]}}))
        .await;
    daemon
        .send(&json!({"jsonrpc":"2.0","id":request["id"],"result":{"method":"providers.list","providers":[]}}))
        .await;
    let (outcome, unexpected) = calling.await.expect("joins");
    assert!(outcome.expect("answered").is_empty());
    assert_eq!(unexpected, 1);
}

#[tokio::test]
async fn request_ids_differ_for_each_call() {
    let (mut consumer, mut daemon) = connected_consumer().await;
    let calling = tokio::spawn(async move {
        consumer.providers().await.expect("answered");
        consumer.providers().await.expect("answered");
    });
    let first = daemon.received().await;
    daemon
        .send(&json!({"jsonrpc":"2.0","id":first["id"],"result":{"method":"providers.list","providers":[]}}))
        .await;
    let second = daemon.received().await;
    daemon
        .send(&json!({"jsonrpc":"2.0","id":second["id"],"result":{"method":"providers.list","providers":[]}}))
        .await;
    calling.await.expect("joins");
    assert_ne!(first["id"], second["id"]);
}

#[tokio::test]
async fn a_call_whose_connection_ends_reports_the_end() {
    let (mut consumer, daemon) = connected_consumer().await;
    drop(daemon);
    assert!(matches!(
        consumer.providers().await,
        Err(CallError::ConnectionEnded | CallError::Write(_))
    ));
}

#[tokio::test]
async fn change_events_are_read_in_order_after_subscribing() {
    let (mut consumer, mut daemon) = connected_consumer().await;
    let subscribing = tokio::spawn(async move {
        consumer.subscribe().await.expect("subscribed");
        let first = consumer.next_event().await.expect("an event");
        let second = consumer.next_event().await.expect("an event");
        (first.sequence.get(), second.sequence.get())
    });
    let request = daemon.received().await;
    assert_eq!(request["method"], "changes.subscribe");
    daemon
        .send(&json!({"jsonrpc":"2.0","id":request["id"],"result":{"method":"changes.subscribe"}}))
        .await;
    daemon
        .send(
            &json!({"jsonrpc":"2.0","method":"changes.event","params":{"sequence":4,
            "change":{"change":"snapshot","part":0,"last":true,"things":[]}}}),
        )
        .await;
    daemon
        .send(
            &json!({"jsonrpc":"2.0","method":"changes.event","params":{"sequence":5,
            "change":{"change":"removed","id":"x"}}}),
        )
        .await;
    assert_eq!(subscribing.await.expect("joins"), (4, 5));
}

/// The parameters a subscription request carried, once the daemon grants it.
async fn subscription_parameters_sent(filter: Option<&str>) -> Value {
    let (mut consumer, mut daemon) = connected_consumer().await;
    let filter = filter.map(|text| Query::try_from(text).expect("short"));
    let subscribing = tokio::spawn(async move {
        consumer
            .subscribe_with_filter(filter)
            .await
            .expect("subscribed");
    });
    let request = daemon.received().await;
    daemon.send(&subscription_granted(&request)).await;
    subscribing.await.expect("joins");
    assert_eq!(request["method"], "changes.subscribe");
    request["params"].clone()
}

/// The daemon's answer granting a subscription request.
fn subscription_granted(request: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": request["id"], "result": {"method": "changes.subscribe"}})
}

#[tokio::test]
async fn a_filtered_subscription_sends_its_query_as_given_for_the_daemon_to_parse() {
    assert_eq!(
        subscription_parameters_sent(Some("stop bath kind:browser.tab")).await,
        json!({"query": "stop bath kind:browser.tab"})
    );
}

#[tokio::test]
async fn a_subscription_without_a_filter_sends_no_query_at_all() {
    assert_eq!(subscription_parameters_sent(None).await, json!({}));
}

#[tokio::test]
async fn a_filtered_subscription_the_daemon_refuses_reports_the_reason_and_then_a_lag() {
    let (mut consumer, mut daemon) = connected_consumer().await;
    let subscribing = tokio::spawn(async move {
        let refused = consumer
            .subscribe_with_filter(Some(Query::try_from("colour:red").expect("short")))
            .await;
        (refused, consumer)
    });
    let request = daemon.received().await;
    daemon
        .send(
            &json!({"jsonrpc":"2.0","id":request["id"],"error":{"code":-32000,
            "message":"colour is not a filter field","data":{"reason":"invalid_query"}}}),
        )
        .await;
    let (refused, mut consumer) = subscribing.await.expect("joins");
    match refused {
        Err(CallError::Refused { reason, .. }) => {
            assert_eq!(reason, Some(RefusalReason::InvalidQuery));
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert!(matches!(
        consumer.next_event().await,
        Err(SubscriptionError::Lagged)
    ));
}

#[tokio::test]
async fn a_consumer_that_falls_behind_is_told_it_lagged_instead_of_missing_events_silently() {
    let (mut consumer, mut daemon) = connected_consumer().await;
    let subscribing = tokio::spawn(async move {
        consumer.subscribe().await.expect("subscribed");
        consumer
    });
    let request = daemon.received().await;
    daemon
        .send(&json!({"jsonrpc":"2.0","id":request["id"],"result":{"method":"changes.subscribe"}}))
        .await;
    let mut consumer = subscribing.await.expect("joins");
    let past_capacity = tfii_client::connection::EVENT_QUEUE_CAPACITY + 5;
    for sequence in 1..=past_capacity {
        daemon
            .send(
                &json!({"jsonrpc":"2.0","method":"changes.event","params":{"sequence":sequence,
                "change":{"change":"removed","id":"x"}}}),
            )
            .await;
    }
    // A request after the events proves the reader has seen them all.
    let calling = tokio::spawn(async move {
        consumer.providers().await.expect("answered");
        consumer
    });
    let request = daemon.received().await;
    daemon
        .send(&json!({"jsonrpc":"2.0","id":request["id"],"result":{"method":"providers.list","providers":[]}}))
        .await;
    let mut consumer = calling.await.expect("joins");
    assert!(matches!(
        consumer.next_event().await,
        Err(SubscriptionError::Lagged)
    ));
    assert!(consumer.counters().dropped_events() >= 5);
}

#[tokio::test]
async fn a_provider_says_hello_with_its_declaration_and_keeps_its_epoch() {
    let (client_end, mut daemon) = connected_pair();
    let connecting = provider_connecting(client_end);
    let hello = daemon.received().await;
    assert_eq!(hello["params"]["role"], "provider");
    assert_eq!(hello["params"]["provider_id"], "scripted");
    assert_eq!(hello["params"]["instance_label"], "Only");
    assert_eq!(hello["params"]["kinds"][0]["continuity"], "session");
    assert_eq!(hello["params"]["can_focus"], true);
    daemon.send(&provider_welcome(&hello["id"])).await;
    let provider = connecting.await.expect("joins").expect("welcomed");
    assert_eq!(provider.epoch().get(), 7);
}

#[tokio::test]
async fn a_provider_granted_a_consumer_session_is_refused() {
    let (client_end, mut daemon) = connected_pair();
    let connecting = provider_connecting(client_end);
    let hello = daemon.received().await;
    daemon.send(&consumer_welcome(&hello["id"])).await;
    assert!(matches!(
        connecting.await.expect("joins"),
        Err(ClientError::WrongGrant)
    ));
}

#[tokio::test]
async fn a_large_snapshot_is_sent_in_numbered_parts_each_within_the_list_bound() {
    let (mut provider, mut daemon) = connected_provider().await;
    let per_part = list_capacity(PhantomData::<ProvidedThingList>);
    let total = per_part * 2 + 1;
    let things = (0..total)
        .map(|index| serde_json::from_value(provided_thing(index)).expect("a valid Thing"))
        .collect();
    let sending = tokio::spawn(async move { provider.send_snapshot(things).await });
    let mut parts = Vec::new();
    loop {
        let part = daemon.received().await;
        assert_eq!(part["method"], "provider.snapshot");
        let last = part["params"]["last"] == true;
        parts.push((
            part["params"]["part"].as_i64().expect("a number"),
            part["params"]["things"].as_array().expect("a list").len(),
            last,
        ));
        if last {
            break;
        }
    }
    sending.await.expect("joins").expect("sent");
    assert_eq!(
        parts,
        vec![(0, per_part, false), (1, per_part, false), (2, 1, true)]
    );
}

#[tokio::test]
async fn an_empty_snapshot_is_one_empty_part_marked_last() {
    let (mut provider, mut daemon) = connected_provider().await;
    let sending = tokio::spawn(async move { provider.send_snapshot(Vec::new()).await });
    let part = daemon.received().await;
    sending.await.expect("joins").expect("sent");
    assert_eq!(part["params"], json!({"part":0,"last":true,"things":[]}));
}

#[tokio::test]
async fn a_focus_request_is_answered_with_its_own_id() {
    let (mut provider, mut daemon) = connected_provider().await;
    daemon
        .send(&json!({"jsonrpc":"2.0","id":31,"method":"provider.focus","params":{"local_id":"thing-1"}}))
        .await;
    let request = provider.next_focus_request().await.expect("a request");
    assert_eq!(
        request.local_id,
        LocalId::try_from("thing-1").expect("short")
    );
    provider
        .answer_focus(&request, FocusOutcome::Focused)
        .await
        .expect("sent");
    let answer = daemon.received().await;
    assert_eq!(
        answer,
        json!({"jsonrpc":"2.0","id":31,"result":{"method":"provider.focus","outcome":{"result":"focused"}}})
    );
}

#[tokio::test]
async fn goodbye_is_sent_and_then_the_stream_ends() {
    let (provider, mut daemon) = connected_provider().await;
    provider.goodbye().await;
    let goodbye = daemon.received().await;
    assert_eq!(
        goodbye,
        json!({"jsonrpc":"2.0","method":"goodbye","params":{}})
    );
    assert!(daemon.ended().await);
}
