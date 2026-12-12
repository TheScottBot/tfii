//! Independent probes of the client library (test-T5), over real socket
//! pairs: the line reader cancelled at every await point, a subscription
//! restarted while the old one's events are still in flight, and a daemon
//! that sends responses nobody asked for.
#![cfg(unix)]

use std::time::Duration;

use serde_json::{Value, json};
use tfii_client::framing::{BoundedLineReader, LineRead};
use tfii_client::{ConsumerClient, ProviderClient, ProviderHello};
use tfii_protocol::generated::{
    ClientName, Continuity, DisplayName, FeedChange, InstanceLabel, Kind, KindDeclaration,
    ProviderId,
};
use tokio::io::AsyncWriteExt;
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};

/// How long a probe waits for something the client should have done.
const PROBE_WAIT: Duration = Duration::from_secs(3);

/// A small, fixed pseudo random sequence, so a failing run repeats exactly.
struct ChunkSizes {
    state: u64,
}

impl ChunkSizes {
    fn next_size(&mut self, largest: usize) -> usize {
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let largest = u64::try_from(largest).expect("small");
        usize::try_from((self.state >> 33) % largest).expect("small") + 1
    }
}

/// Reads every line, cancelling each read whenever it has to wait, as a
/// losing branch of `select!` is cancelled.
async fn read_all_with_cancellation<Reader: tokio::io::AsyncRead + Unpin>(
    lines: &mut BoundedLineReader<Reader>,
) -> (Vec<LineRead>, usize) {
    let mut reads = Vec::new();
    let mut cancellations = 0;
    loop {
        tokio::select! {
            biased;
            read = lines.read_line() => {
                let read = read.expect("a socket pair does not fail");
                let finished = matches!(read, LineRead::End | LineRead::Oversized);
                reads.push(read);
                if finished {
                    return (reads, cancellations);
                }
            }
            () = tokio::task::yield_now() => cancellations += 1,
        }
    }
}

#[tokio::test]
async fn lines_written_in_ragged_chunks_survive_a_reader_cancelled_at_every_wait() {
    let (mut writing_end, reading_end) = UnixStream::pair().expect("a socket pair");
    let expected: Vec<Vec<u8>> = (0..300)
        .map(|index| {
            format!(
                "{{\"line\":{index},\"pad\":\"{}\"}}",
                "p".repeat(index % 97)
            )
            .into_bytes()
        })
        .collect();
    let mut stream = Vec::new();
    for line in &expected {
        stream.extend_from_slice(line);
        stream.push(b'\n');
    }
    let writer = tokio::spawn(async move {
        let mut sizes = ChunkSizes { state: 7 };
        let mut offset = 0;
        while offset < stream.len() {
            let end = (offset + sizes.next_size(37)).min(stream.len());
            writing_end
                .write_all(&stream[offset..end])
                .await
                .expect("written");
            offset = end;
            tokio::task::yield_now().await;
        }
    });
    let mut lines = BoundedLineReader::with_maximum_line_bytes(reading_end, 256);
    let (reads, cancellations) = read_all_with_cancellation(&mut lines).await;
    writer.await.expect("joined");
    assert!(cancellations > 0, "the reads were never cancelled mid line");
    let mut received: Vec<Vec<u8>> = Vec::new();
    for read in reads {
        match read {
            LineRead::Line(line) => received.push(line),
            LineRead::End => {}
            LineRead::Oversized => panic!("no line here passes the bound"),
        }
    }
    assert_eq!(received, expected);
}

#[tokio::test]
async fn the_bound_holds_exactly_when_the_reader_is_cancelled_mid_line() {
    for (length, oversized) in [(64, false), (65, true)] {
        let (mut writing_end, reading_end) = UnixStream::pair().expect("a socket pair");
        let writer = tokio::spawn(async move {
            let mut line = vec![b'z'; length];
            line.push(b'\n');
            for byte in line {
                // The reader may stop at the bound and drop its end.
                if writing_end.write_all(&[byte]).await.is_err() {
                    return;
                }
                tokio::task::yield_now().await;
            }
        });
        let mut lines = BoundedLineReader::with_maximum_line_bytes(reading_end, 64);
        let (reads, _) = read_all_with_cancellation(&mut lines).await;
        if oversized {
            assert_eq!(reads, vec![LineRead::Oversized]);
        } else {
            assert_eq!(reads, vec![LineRead::Line(vec![b'z'; 64]), LineRead::End]);
        }
        writer.await.expect("joined");
    }
}

/// The daemon's end of a real socket pair, played line by line.
struct DaemonEnd {
    lines: BoundedLineReader<OwnedReadHalf>,
    writer: OwnedWriteHalf,
}

impl DaemonEnd {
    async fn next_request(&mut self) -> Value {
        let read = tokio::time::timeout(PROBE_WAIT, self.lines.read_line())
            .await
            .expect("the client wrote in time")
            .expect("a socket pair does not fail");
        let LineRead::Line(line) = read else {
            panic!("expected a line from the client, got {read:?}");
        };
        serde_json::from_slice(&line).expect("the client writes JSON")
    }

    async fn write_lines(&mut self, messages: &[Value]) {
        let mut bytes = Vec::new();
        for message in messages {
            bytes.extend_from_slice(message.to_string().as_bytes());
            bytes.push(b'\n');
        }
        self.writer.write_all(&bytes).await.expect("written");
    }
}

fn socket_pair_with_daemon_end() -> (UnixStream, DaemonEnd) {
    let (client_end, daemon_end) = UnixStream::pair().expect("a socket pair");
    let (read_half, writer) = daemon_end.into_split();
    (
        client_end,
        DaemonEnd {
            lines: BoundedLineReader::new(read_half),
            writer,
        },
    )
}

fn welcome_for(request: &Value, session: &Value) -> Value {
    json!({"jsonrpc":"2.0","id":request["id"],"result":{"method":"hello",
        "protocol":{"major":0,"minor":1},"session":session,
        "operations":[],"filter_fields":[],"kinds":[]}})
}

fn subscribe_accepted(request: &Value) -> Value {
    json!({"jsonrpc":"2.0","id":request["id"],"result":{"method":"changes.subscribe"}})
}

fn empty_snapshot_at(sequence: i64) -> Value {
    json!({"jsonrpc":"2.0","method":"changes.event","params":{"sequence":sequence,
        "change":{"change":"snapshot","part":0,"last":true,"things":[]}}})
}

fn removal_at(sequence: i64) -> Value {
    json!({"jsonrpc":"2.0","method":"changes.event","params":{"sequence":sequence,
        "change":{"change":"removed","id":"gone"}}})
}

async fn welcomed_consumer() -> (ConsumerClient, DaemonEnd) {
    let (client_end, mut daemon) = socket_pair_with_daemon_end();
    let connecting = tokio::spawn(async move {
        ConsumerClient::over_stream(client_end, ClientName::try_from("probe").expect("short")).await
    });
    let hello = daemon.next_request().await;
    daemon
        .write_lines(&[welcome_for(&hello, &json!({"role":"consumer"}))])
        .await;
    (connecting.await.expect("joined").expect("welcomed"), daemon)
}

/// Subscribing again starts from a fresh snapshot (section 6). Events the
/// daemon wrote for the old subscription before it read the new request are
/// still in flight when the client clears its queue; the client's own
/// contract is that they are dropped, so the first event the new
/// subscription yields must be the fresh snapshot.
#[tokio::test]
async fn after_subscribing_again_the_first_event_is_the_fresh_snapshot_not_an_old_change() {
    let (mut consumer, mut daemon) = welcomed_consumer().await;
    let (subscribed, ()) = tokio::join!(consumer.subscribe(), async {
        let request = daemon.next_request().await;
        daemon
            .write_lines(&[subscribe_accepted(&request), empty_snapshot_at(0)])
            .await;
    });
    subscribed.expect("subscribed");
    let first = consumer.next_event().await.expect("the first snapshot");
    assert!(matches!(first.change, FeedChange::Snapshot { .. }));
    let (subscribed_again, ()) = tokio::join!(consumer.subscribe(), async {
        let request = daemon.next_request().await;
        // Written by the daemon for the old subscription before it read the
        // new request, so it reaches the client after the client cleared
        // its queue.
        daemon
            .write_lines(&[
                removal_at(1),
                subscribe_accepted(&request),
                empty_snapshot_at(1),
            ])
            .await;
    });
    subscribed_again.expect("subscribed again");
    let first_of_new = tokio::time::timeout(PROBE_WAIT, consumer.next_event())
        .await
        .expect("an event")
        .expect("live");
    assert!(
        matches!(first_of_new.change, FeedChange::Snapshot { .. }),
        "an event of the old subscription came before the fresh snapshot: {first_of_new:?}"
    );
}

fn probe_provider_hello() -> ProviderHello {
    ProviderHello {
        provider_id: ProviderId::try_from("probe-provider").expect("short"),
        display_name: DisplayName::try_from("Probe").expect("short"),
        instance_label: InstanceLabel::try_from("Probe").expect("short"),
        kinds: vec![KindDeclaration {
            continuity: Continuity::Session,
            display_name: None,
            kind: Kind::try_from("probe.thing").expect("short"),
        }],
        can_focus: true,
    }
}

/// Datum 0.10 and 0.15: what the client's reader cannot use it counts and
/// drops, and it never stops reading because of it. A daemon that sends
/// responses no call waits for must not stop a provider's focus requests.
#[tokio::test]
async fn stray_responses_never_stop_a_providers_focus_requests_arriving() {
    let (client_end, mut daemon) = socket_pair_with_daemon_end();
    let connecting = tokio::spawn(async move {
        ProviderClient::over_stream(client_end, &probe_provider_hello()).await
    });
    let hello = daemon.next_request().await;
    daemon
        .write_lines(&[welcome_for(&hello, &json!({"role":"provider","epoch":3}))])
        .await;
    let mut provider = connecting.await.expect("joined").expect("welcomed");
    let mut stray: Vec<Value> = (0..20)
        .map(|index| {
            json!({"jsonrpc":"2.0","id":900 + index,
                "result":{"method":"providers.list","providers":[]}})
        })
        .collect();
    stray.push(json!({"jsonrpc":"2.0","id":5,"method":"provider.focus",
        "params":{"local_id":"probe-1"}}));
    daemon.write_lines(&stray).await;
    let request = tokio::time::timeout(PROBE_WAIT, provider.next_focus_request())
        .await
        .expect("the focus request arrives despite the stray responses")
        .expect("the connection is live");
    assert_eq!(request.local_id.as_str(), "probe-1");
}
