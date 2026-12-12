//! Independent probes of the daemon's transport (test-T5), written from
//! section 11, WE5 and datum 0.10 rather than from the development tests:
//! the socket directory and path under hostile arrangements, daemons racing
//! for a stale socket, the line bound at exactly its value, slow and silent
//! peers, pipelined requests, and the bound on open connections.
#![cfg(unix)]

mod common;

use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Barrier};
use std::time::Duration;

use common::{start_daemon, start_daemon_with, test_bounds};
use serde_json::{Value, json};
use tfii_client::DaemonEndpoint;
use tfii_protocol::generated::MAX_MESSAGE_BYTES;
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::raw_peer::{RawPeer, RawRead};
use tfiid_ipc::configuration::DaemonBounds;
use tfiid_ipc::events::RefusalCategory;
use tfiid_ipc::peer::{PeerUser, current_user};
use tfiid_ipc::transport::{BindError, UnixSocketListener};

/// How many daemons race for one stale socket in each round, and how many
/// rounds are run: enough for the window between probing and removing a
/// stale socket to be hit on an ordinary machine.
const RACING_DAEMONS: usize = 8;
const RACE_ROUNDS: usize = 150;

fn single_thread_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
}

fn own_user() -> PeerUser {
    let runtime = single_thread_runtime();
    runtime.block_on(async { current_user().expect("the test's own user") })
}

fn endpoint_in(scratch: &ScratchDirectory) -> DaemonEndpoint {
    DaemonEndpoint::for_home_directory(scratch.path()).expect("a short scratch path")
}

fn permission_bits(path: &std::path::Path) -> u32 {
    std::fs::symlink_metadata(path)
        .expect("present")
        .permissions()
        .mode()
        & 0o777
}

/// A hello as one line of exactly `length` bytes before its line feed,
/// padded with JSON whitespace, which the codec must accept.
fn consumer_hello_line_of_length(length: usize) -> Vec<u8> {
    let compact = json!({"jsonrpc":"2.0","id":11,"method":"hello","params":{
        "role":"consumer","protocol":{"major":0,"minor":1},"client_name":"independent"}})
    .to_string();
    assert!(compact.len() < length);
    let mut line = Vec::with_capacity(length + 1);
    line.push(b'{');
    line.resize(1 + length - compact.len(), b' ');
    line.extend_from_slice(&compact.as_bytes()[1..]);
    assert_eq!(line.len(), length);
    line.push(b'\n');
    line
}

async fn said_hello_as_consumer(peer: &mut RawPeer) {
    peer.send_bytes(&consumer_hello_line_of_length(200))
        .await
        .expect("sent");
    let welcome = peer.expect_message().await;
    assert_eq!(welcome["result"]["session"]["role"], "consumer");
}

// Socket directory and path.

#[test]
fn a_socket_directory_the_group_may_enter_is_refused_and_left_unchanged() {
    let scratch = ScratchDirectory::new();
    let endpoint = endpoint_in(&scratch);
    std::fs::create_dir_all(endpoint.socket_directory()).expect("made");
    std::fs::set_permissions(
        endpoint.socket_directory(),
        std::fs::Permissions::from_mode(0o750),
    )
    .expect("set");
    let runtime = single_thread_runtime();
    let _entered = runtime.enter();
    let bound = UnixSocketListener::bind(&endpoint, own_user());
    assert!(matches!(
        bound,
        Err(BindError::DirectoryNotPrivate { mode: 0o750 })
    ));
    assert_eq!(permission_bits(endpoint.socket_directory()), 0o750);
    assert!(!endpoint.socket_path().exists());
}

#[test]
fn a_daemon_running_as_another_user_refuses_a_directory_this_user_owns() {
    let scratch = ScratchDirectory::new();
    let endpoint = endpoint_in(&scratch);
    let someone_else = PeerUser {
        user_id: own_user().user_id + 1,
    };
    let runtime = single_thread_runtime();
    let _entered = runtime.enter();
    assert!(matches!(
        UnixSocketListener::bind(&endpoint, someone_else),
        Err(BindError::DirectoryOwnedByAnotherUser)
    ));
    assert!(!endpoint.socket_path().exists());
}

#[test]
fn a_link_at_the_socket_path_is_neither_followed_nor_deleted() {
    let scratch = ScratchDirectory::new();
    let endpoint = endpoint_in(&scratch);
    let runtime = single_thread_runtime();
    let _entered = runtime.enter();
    // A private directory, as the daemon would make it, holding a link to a
    // socket somewhere else that nothing listens on.
    let first = UnixSocketListener::bind(&endpoint, own_user()).expect("binds");
    drop(first);
    std::fs::remove_file(endpoint.socket_path()).expect("removed");
    let target = scratch.path().join("target.sock");
    let stale_target = std::os::unix::net::UnixListener::bind(&target).expect("binds");
    drop(stale_target);
    std::os::unix::fs::symlink(&target, endpoint.socket_path()).expect("linked");
    assert!(matches!(
        UnixSocketListener::bind(&endpoint, own_user()),
        Err(BindError::SocketPathTaken)
    ));
    assert!(
        std::fs::symlink_metadata(endpoint.socket_path())
            .expect("still there")
            .file_type()
            .is_symlink()
    );
    assert!(target.exists(), "the link's target is untouched");
}

#[test]
fn a_stale_socket_is_replaced_and_the_new_one_is_private_and_answers() {
    let scratch = ScratchDirectory::new();
    let endpoint = endpoint_in(&scratch);
    let runtime = single_thread_runtime();
    let _entered = runtime.enter();
    let vanished = UnixSocketListener::bind(&endpoint, own_user()).expect("binds");
    drop(vanished);
    assert!(endpoint.socket_path().exists(), "the stale socket remains");
    let replacement = UnixSocketListener::bind(&endpoint, own_user()).expect("replaces");
    assert_eq!(permission_bits(endpoint.socket_path()), 0o600);
    assert_eq!(permission_bits(endpoint.socket_directory()), 0o700);
    assert!(std::os::unix::net::UnixStream::connect(endpoint.socket_path()).is_ok());
    drop(replacement);
}

/// Section 11 and WE5: one daemon per user. Daemons started together over a
/// socket left by one that died must not both believe they listen, or one is
/// left serving a socket nobody can reach.
#[test]
fn racing_daemons_over_a_stale_socket_never_both_bind() {
    let user = own_user();
    let mut rounds_with_two_listeners = 0;
    for _ in 0..RACE_ROUNDS {
        let scratch = ScratchDirectory::new();
        let endpoint = endpoint_in(&scratch);
        {
            let runtime = single_thread_runtime();
            let _entered = runtime.enter();
            drop(UnixSocketListener::bind(&endpoint, user).expect("binds"));
        }
        let start_together = Arc::new(Barrier::new(RACING_DAEMONS));
        let racers: Vec<_> = (0..RACING_DAEMONS)
            .map(|_| {
                let endpoint = endpoint.clone();
                let start_together = Arc::clone(&start_together);
                std::thread::spawn(move || {
                    let runtime = single_thread_runtime();
                    let bound = {
                        let _entered = runtime.enter();
                        start_together.wait();
                        UnixSocketListener::bind(&endpoint, user)
                    };
                    (bound.is_ok(), bound.ok(), runtime)
                })
            })
            .collect();
        let outcomes: Vec<_> = racers
            .into_iter()
            .map(|racer| racer.join().expect("the racer finishes"))
            .collect();
        let listening = outcomes.iter().filter(|outcome| outcome.0).count();
        if listening > 1 {
            rounds_with_two_listeners += 1;
        }
        drop(outcomes);
    }
    assert_eq!(
        rounds_with_two_listeners, 0,
        "in {rounds_with_two_listeners} of {RACE_ROUNDS} rounds more than one daemon bound"
    );
}

/// A live daemon that is slow to accept, so its listen queue is full, still
/// answers on its socket: the kernel refuses a new connection, but nothing
/// is stale. Taking such a socket leaves the live daemon serving a path
/// nobody reaches.
#[tokio::test]
async fn a_live_daemon_with_a_full_listen_queue_is_not_taken_for_stale() {
    let scratch = ScratchDirectory::new();
    let endpoint = endpoint_in(&scratch);
    let user = current_user().expect("own user");
    let live = UnixSocketListener::bind(&endpoint, user).expect("binds");
    let mut queued = Vec::new();
    while let Ok(waiting) = std::os::unix::net::UnixStream::connect(endpoint.socket_path()) {
        queued.push(waiting);
        assert!(queued.len() < 10_000, "the listen queue never filled");
    }
    let second = UnixSocketListener::bind(&endpoint, user);
    assert!(
        matches!(second, Err(BindError::DaemonAlreadyListening)),
        "a second daemon took the socket of a live one whose queue was full"
    );
    drop(live);
}

// The line policy.

#[tokio::test]
async fn a_hello_of_exactly_the_maximum_message_bytes_is_welcomed() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    peer.send_bytes(&consumer_hello_line_of_length(MAX_MESSAGE_BYTES))
        .await
        .expect("sent");
    let welcome = peer.expect_message().await;
    assert_eq!(welcome["id"], 11);
    assert_eq!(welcome["result"]["session"]["role"], "consumer");
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::OversizedLine),
        0
    );
}

#[tokio::test]
async fn a_hello_one_byte_past_the_maximum_is_answered_with_a_null_id_and_closed() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    // The daemon stops reading at the bound, so the end of this write may
    // fail once it closes the connection.
    let _ = peer
        .send_bytes(&consumer_hello_line_of_length(MAX_MESSAGE_BYTES + 1))
        .await;
    let answer = peer.expect_message().await;
    assert_eq!(
        (
            &answer["id"],
            &answer["error"]["code"],
            &answer["error"]["data"]["reason"]
        ),
        (&Value::Null, &json!(-32_600), &json!("oversized"))
    );
    assert_eq!(peer.read().await, RawRead::Closed);
    let oversized_lines = test
        .daemon
        .counters()
        .refusals(RefusalCategory::OversizedLine);
    assert_eq!(oversized_lines, 1);
}

#[tokio::test]
async fn a_hello_written_one_byte_at_a_time_is_read_as_one_line() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    for byte in consumer_hello_line_of_length(200) {
        peer.send_bytes(&[byte]).await.expect("sent");
        tokio::task::yield_now().await;
    }
    let welcome = peer.expect_message().await;
    assert_eq!(welcome["id"], 11);
}

/// A slow writer cannot keep a connection by dribbling: the hello timeout
/// runs from the moment of connecting, not from the last byte.
#[tokio::test]
async fn a_peer_dribbling_a_hello_is_closed_at_the_timeout_counted_from_connecting() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    assert!(test.clock.wait_for_sleeper(test.bounds.hello_timeout).await);
    peer.send_bytes(b"{\"jsonrpc\"").await.expect("sent");
    test.clock.advance(
        test.bounds
            .hello_timeout
            .saturating_sub(Duration::from_millis(1)),
    );
    peer.send_bytes(b":\"2.0\",").await.expect("sent");
    test.clock.advance(Duration::from_millis(1));
    assert_eq!(peer.read().await, RawRead::Closed);
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::HelloTimedOut),
        1
    );
}

/// A consumer that asks for a large answer and never reads it is closed at
/// the write timeout, so it cannot hold the daemon's writer for ever.
#[tokio::test]
async fn a_consumer_that_never_reads_its_answers_is_closed_at_the_write_timeout() {
    let test = start_daemon();
    let things: Vec<(String, String)> = (0..400)
        .map(|index| {
            (
                format!("unread-{index}"),
                format!("An unread Thing with a long title {}", "x".repeat(300)),
            )
        })
        .collect();
    let borrowed: Vec<(&str, &str)> = things
        .iter()
        .map(|pair| (pair.0.as_str(), pair.1.as_str()))
        .collect();
    let _provider = test
        .provider(common::BROWSER_LIKE, "Unread", &borrowed)
        .await
        .expect("welcomed");
    test.wait_for_thing_count(things.len()).await;
    let mut peer = test.raw_peer().await;
    said_hello_as_consumer(&mut peer).await;
    for request_id in 20..24 {
        peer.send_json(
            &json!({"jsonrpc":"2.0","id":request_id,"method":"things.list",
            "params":{"limit":1000}}),
        )
        .await
        .expect("sent");
    }
    // Let the daemon fill the socket and block on its write.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(test.clock.wait_for_sleeper(test.bounds.write_timeout).await);
    test.clock.advance(test.bounds.write_timeout);
    test.wait_for(|daemon| daemon.counters().refusals(RefusalCategory::WriteTimedOut) == 1)
        .await;
    // The daemon still serves everyone else: the provider in question is
    // listed with its one live session.
    let mut other = test.consumer().await;
    let listed = other.providers().await.expect("listed");
    let unread_provider = listed
        .iter()
        .find(|summary| summary.provider_id.as_str() == common::BROWSER_LIKE)
        .expect("the provider is listed");
    let labels: Vec<&str> = unread_provider
        .sessions
        .iter()
        .map(|session| session.instance_label.as_str())
        .collect();
    assert_eq!(labels, vec!["Unread"]);
}

/// Requests written together are answered in the order sent, each with its
/// own id; a request with a null id is refused with the null id; a
/// notification, even an unknown one, gets no answer.
#[tokio::test]
async fn pipelined_requests_are_answered_in_order_and_notifications_never() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    said_hello_as_consumer(&mut peer).await;
    let lines = [
        json!({"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":5}}),
        json!({"jsonrpc":"2.0","method":"no.such.notification","params":{}}),
        json!({"jsonrpc":"2.0","id":3,"method":"things.get","params":{"id":"no-such-thing"}}),
        json!({"jsonrpc":"2.0","id":null,"method":"providers.list","params":{}}),
        json!({"jsonrpc":"2.0","method":"provider.status","params":{"status":{"state":"healthy"}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"providers.list","params":{}}),
    ];
    let mut written = Vec::new();
    for line in &lines {
        written.extend_from_slice(line.to_string().as_bytes());
        written.push(b'\n');
    }
    peer.send_bytes(&written).await.expect("sent");
    let first = peer.expect_message().await;
    assert_eq!(first["id"], 2);
    assert_eq!(first["result"]["method"], "things.list");
    let second = peer.expect_message().await;
    assert_eq!(second["id"], 3);
    assert_eq!(second["error"]["data"]["reason"], "not_found");
    let third = peer.expect_message().await;
    assert_eq!(third["id"], Value::Null);
    assert_eq!(third["error"]["code"], -32_600);
    let fourth = peer.expect_message().await;
    assert_eq!(fourth["id"], 4);
    assert_eq!(fourth["result"]["method"], "providers.list");
    let counters = test.daemon.counters();
    assert_eq!(counters.refusals(RefusalCategory::MethodNotFound), 1);
    assert_eq!(counters.refusals(RefusalCategory::RoleNotPermitted), 1);
    assert_eq!(counters.refusals(RefusalCategory::InvalidRequest), 1);
}

#[tokio::test]
async fn a_notification_before_hello_closes_the_connection_unanswered_and_is_counted() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    peer.send_json(&json!({"jsonrpc":"2.0","method":"goodbye","params":{}}))
        .await
        .expect("sent");
    assert_eq!(peer.read().await, RawRead::Closed);
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::HelloRequired),
        1
    );
}

#[tokio::test]
async fn a_line_that_is_not_utf8_before_hello_is_answered_and_hello_may_follow() {
    let test = start_daemon();
    let mut peer = test.raw_peer().await;
    peer.send_bytes(b"\xff\xfe{}\n").await.expect("sent");
    let answer = peer.expect_message().await;
    assert_eq!(answer["error"]["code"], -32_700);
    assert_eq!(answer["id"], Value::Null);
    said_hello_as_consumer(&mut peer).await;
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::UnparseableLine),
        1
    );
}

// The bound on open connections.

#[tokio::test]
async fn connections_past_the_bound_are_closed_and_counted_and_a_freed_place_is_reused() {
    let bounds = DaemonBounds {
        maximum_connections: 3,
        ..test_bounds()
    };
    let test = start_daemon_with(bounds, None);
    let mut held = Vec::new();
    for _ in 0..3 {
        let mut peer = test.raw_peer().await;
        said_hello_as_consumer(&mut peer).await;
        held.push(peer);
    }
    let mut refused = test.raw_peer().await;
    assert_eq!(refused.read().await, RawRead::Closed);
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::TooManyConnections),
        1
    );
    drop(held.pop());
    // The freed place is given back when the daemon reads the end.
    let deadline = tokio::time::Instant::now() + common::WAIT_BOUND;
    loop {
        if test.try_consumer().await.is_ok() {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the freed place was never reused"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn peers_of_another_user_are_refused_and_never_take_a_place() {
    let bounds = DaemonBounds {
        maximum_connections: 1,
        ..test_bounds()
    };
    let someone_else = PeerUser {
        user_id: current_user().expect("own user").user_id + 1,
    };
    let test = start_daemon_with(bounds, Some(someone_else));
    for _ in 0..5 {
        let mut peer = test.raw_peer().await;
        assert_eq!(peer.read().await, RawRead::Closed);
    }
    let counters = test.daemon.counters();
    assert_eq!(counters.refusals(RefusalCategory::PeerUserMismatch), 5);
    assert_eq!(counters.refusals(RefusalCategory::TooManyConnections), 0);
    assert_eq!(
        counters.connections(tfiid_ipc::events::ConnectionRole::Consumer),
        0
    );
}

#[tokio::test]
async fn root_is_another_user_too() {
    let test = start_daemon_with(test_bounds(), Some(PeerUser { user_id: 0 }));
    assert!(test.try_consumer().await.is_err());
    assert_eq!(
        test.daemon
            .counters()
            .refusals(RefusalCategory::PeerUserMismatch),
        1
    );
}
