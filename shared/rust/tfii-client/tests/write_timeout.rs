//! Every client write is bounded by the contract's write timeout: a daemon
//! that stops reading, or never reads at all, ends the connection with a
//! distinct error the caller can act on, and the timeout is counted. The
//! clock is paused, so the five seconds pass at once.

use std::future::Future;

use serde_json::{Value, json};
use tfii_client::contract_values::WRITE_TIMEOUT;
use tfii_client::framing::{BoundedLineReader, LineRead, WriteError};
use tfii_client::{
    CallError, ClientError, ConsumerClient, ProviderClient, ProviderHello, SendError,
};
use tfii_protocol::generated::{
    ClientName, Continuity, DisplayName, InstanceLabel, Kind, KindDeclaration, ProvidedThing,
    ProviderId, Query, SearchLimit,
};
use tokio::io::{AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use tokio::time::Instant;

/// Bytes the in memory stream buffers each way: enough for a hello and its
/// welcome, less than two of the longest searches, far less than a large
/// snapshot.
const STREAM_BUFFER_BYTES: usize = 1024;

/// Fails a test that would otherwise wait for ever, well after the write
/// timeout should have fired.
async fn within_bound<Outcome>(work: impl Future<Output = Outcome>) -> Outcome {
    tokio::time::timeout(WRITE_TIMEOUT * 4, work)
        .await
        .expect("the write timeout ended the wait")
}

/// A daemon double that answers hello, then never reads again.
struct DaemonThatStopsReading {
    lines: BoundedLineReader<ReadHalf<DuplexStream>>,
    writer: WriteHalf<DuplexStream>,
}

impl DaemonThatStopsReading {
    fn new() -> (DuplexStream, Self) {
        let (client_end, daemon_end) = tokio::io::duplex(STREAM_BUFFER_BYTES);
        let (read_half, writer) = tokio::io::split(daemon_end);
        let daemon = Self {
            lines: BoundedLineReader::new(read_half),
            writer,
        };
        (client_end, daemon)
    }

    /// Reads the hello and answers it with `welcome`, built from its id.
    async fn welcome(&mut self, welcome: impl FnOnce(&Value) -> Value) {
        let LineRead::Line(line) = self.lines.read_line().await.expect("in memory") else {
            panic!("expected the hello");
        };
        let hello: Value = serde_json::from_slice(&line).expect("JSON");
        let mut answer = serde_json::to_vec(&welcome(&hello["id"])).expect("JSON");
        answer.push(b'\n');
        self.writer.write_all(&answer).await.expect("in memory");
    }
}

fn provider_hello() -> ProviderHello {
    ProviderHello {
        provider_id: ProviderId::try_from("unread").expect("short"),
        display_name: DisplayName::try_from("Unread").expect("short"),
        instance_label: InstanceLabel::try_from("Only").expect("short"),
        kinds: vec![KindDeclaration {
            continuity: Continuity::Session,
            display_name: None,
            kind: Kind::try_from("unread.thing").expect("short"),
        }],
        can_focus: true,
    }
}

fn many_things() -> Vec<ProvidedThing> {
    (0..500)
        .map(|index| {
            serde_json::from_value(json!({"local_id": format!("thing-{index}"),
                "details": {"title": "A Thing nobody reads", "kind": "unread.thing",
                "application": {"bundle_identifier": "org.example.unread",
                "display_name": "Unread"}, "focusable": {"state": "focusable"}}}))
            .expect("a provided Thing")
        })
        .collect()
}

fn is_write_timeout(write_error: &WriteError) -> bool {
    matches!(write_error, WriteError::TimedOut)
}

#[tokio::test(start_paused = true)]
async fn a_provider_whose_daemon_stops_reading_ends_its_send_at_the_write_timeout() {
    let (client_end, mut daemon) = DaemonThatStopsReading::new();
    let connecting =
        tokio::spawn(
            async move { ProviderClient::over_stream(client_end, &provider_hello()).await },
        );
    daemon
        .welcome(|id| {
            json!({"jsonrpc":"2.0","id":id,"result":{"method":"hello",
                "protocol":{"major":0,"minor":1},"session":{"role":"provider","epoch":3},
                "operations":[],"filter_fields":[],"kinds":[]}})
        })
        .await;
    let mut provider = connecting.await.expect("joins").expect("welcomed");
    let started = Instant::now();
    let sent = within_bound(provider.send_snapshot(many_things())).await;
    assert!(
        matches!(&sent, Err(SendError::Write(write_error)) if is_write_timeout(write_error)),
        "{sent:?}"
    );
    assert!(started.elapsed() >= WRITE_TIMEOUT);
    assert_eq!(provider.counters().write_timeouts(), 1);
    // The connection has ended: a later send fails at once, not after
    // another wait, and the timeout is not counted twice.
    let started = Instant::now();
    let again = within_bound(provider.send_snapshot(Vec::new())).await;
    assert!(
        matches!(&again, Err(SendError::Write(write_error)) if is_write_timeout(write_error)),
        "{again:?}"
    );
    assert!(started.elapsed() < WRITE_TIMEOUT);
    assert_eq!(provider.counters().write_timeouts(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_consumer_call_to_a_daemon_that_stops_reading_fails_at_the_write_timeout() {
    let (client_end, mut daemon) = DaemonThatStopsReading::new();
    let connecting = tokio::spawn(async move {
        ConsumerClient::over_stream(client_end, ClientName::try_from("test").expect("short")).await
    });
    daemon
        .welcome(|id| {
            json!({"jsonrpc":"2.0","id":id,"result":{"method":"hello",
                "protocol":{"major":0,"minor":1},"session":{"role":"consumer"},
                "operations":[],"filter_fields":[],"kinds":[]}})
        })
        .await;
    let mut consumer = connecting.await.expect("joins").expect("welcomed");
    // The longest query the schema allows: the first search fits in the
    // buffer and goes unanswered; the second cannot be written.
    let longest_query = Query::try_from("q".repeat(512)).expect("within the bound");
    let limit: SearchLimit = serde_json::from_value(json!(10)).expect("a limit");
    let failed = within_bound(async {
        loop {
            match consumer.search(longest_query.clone(), limit).await {
                Err(CallError::Write(write_error)) => return write_error,
                // Written but unanswered: the daemon stopped reading.
                Err(CallError::TimedOut) => {}
                other => panic!("expected a write timeout, got {other:?}"),
            }
        }
    })
    .await;
    assert!(is_write_timeout(&failed), "{failed:?}");
    assert_eq!(consumer.counters().write_timeouts(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_hello_to_a_daemon_that_never_reads_fails_at_the_write_timeout() {
    // A buffer smaller than any hello: the daemon double holds its end and
    // never reads a byte.
    let (client_end, _daemon_end) = tokio::io::duplex(8);
    let connected = within_bound(ProviderClient::over_stream(client_end, &provider_hello())).await;
    assert!(
        matches!(
            &connected,
            Err(ClientError::Hello(CallError::Write(write_error))) if is_write_timeout(write_error)
        ),
        "{:?}",
        connected.as_ref().err()
    );
}
