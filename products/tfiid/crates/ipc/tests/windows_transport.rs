//! WE5's Windows tests (TRANSPORT.md, sections 1 and 2, Windows; WD15): the
//! daemon's named pipe and the client library talking over a real pipe, the
//! pipe's descriptor read back, the tokens the descriptor refuses, the level
//! a client opens at, and a held name. Windows only, so they run on
//! Windows CI.
//!
//! Not testable with one user on one machine, and covered instead by the
//! portable tests of the same decisions at the boundary: a real second
//! user's client (the deny only token stands in for it, as in experiment
//! 11), a remote client, another user's process holding the name, a server
//! process of another user or with an unreadable token met by the client,
//! and a client whose process token cannot be read. An `AppContainer` client
//! is not tried: making one needs a package profile this test does not
//! create.
#![cfg(windows)]

mod win32_support;

use std::collections::BTreeSet;
use std::sync::Arc;

use tfii_client::named_pipe::{ServerUserMismatch, pipe_name_for, security_descriptor_for};
use tfii_client::transport::{ConnectError, TransportStream, connect};
use tfii_client::win32::{current_process_user, current_session_id, pipe_owner};
use tfii_client::{ConsumerClient, DaemonEndpoint};
use tfii_protocol::generated::ClientName;
use tfiid_ipc::clock::RuntimeClock;
use tfiid_ipc::configuration::{
    DaemonBounds, DaemonConfiguration, OwnedProviderTable, RecencyMode,
};
use tfiid_ipc::daemon::{Daemon, DaemonSettings};
use tfiid_ipc::events::QuietEventLog;
use tfiid_ipc::peer::{PeerUser, current_user};
use tfiid_ipc::transport::{
    AcceptedConnection, BindError, ConnectionListener, NamedPipeListener, PeerCredentials,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};

use win32_support::{
    RefusedToken, access_list_of, client_impersonation_level, elevated, full_sid_string, open_as,
};

/// `SecurityIdentification` in `SECURITY_IMPERSONATION_LEVEL`.
const SECURITY_IDENTIFICATION_LEVEL: i32 = 1;

/// A pipe of this test alone, so tests running together never meet.
fn test_endpoint(label: &str) -> DaemonEndpoint {
    DaemonEndpoint::at_pipe_name(format!(
        r"\\.\pipe\tfii-test-{}-{label}",
        std::process::id()
    ))
    .expect("a local pipe name")
}

fn own_user() -> PeerUser {
    current_user().expect("this process's user")
}

/// A daemon serving the pipe at `endpoint`, with no provider enabled.
async fn serve_daemon(endpoint: &DaemonEndpoint) -> tokio::task::JoinHandle<()> {
    let daemon = Daemon::new(DaemonSettings {
        configuration: DaemonConfiguration::new(BTreeSet::new(), RecencyMode::Off)
            .expect("an empty configuration"),
        owned_providers: OwnedProviderTable::new(Vec::new()).expect("an empty table"),
        bounds: DaemonBounds::PROPOSED,
        daemon_user: own_user(),
        provider_programs: tfiid_ipc::provider_program::ProviderPrograms::AnyOfTheUser,
        clock: Arc::new(RuntimeClock),
        event_log: Arc::new(QuietEventLog),
    })
    .expect("valid settings");
    let listener = NamedPipeListener::bind(endpoint, own_user())
        .await
        .expect("binds");
    tokio::spawn(async move { daemon.serve(listener).await })
}

fn client_name() -> ClientName {
    ClientName::try_from("windows-transport-test").expect("short")
}

#[tokio::test]
async fn a_daemon_and_a_client_talk_over_a_real_pipe() {
    let endpoint = test_endpoint("round-trip");
    let serving = serve_daemon(&endpoint).await;
    let mut consumer = ConsumerClient::connect(&endpoint, client_name())
        .await
        .expect("welcomed over the pipe");
    assert_ne!(consumer.welcome().operations.len(), 0);
    assert!(consumer.providers().await.expect("answered").is_empty());
    consumer.close().await;
    serving.abort();
}

/// The daemon's listener on a pipe of this test, a client connected to it
/// through the client library, and the connection the listener accepted.
async fn connected(
    label: &str,
) -> (
    NamedPipeListener,
    impl TransportStream,
    AcceptedConnection<NamedPipeServer>,
) {
    let endpoint = test_endpoint(label);
    let mut listener = NamedPipeListener::bind(&endpoint, own_user())
        .await
        .expect("binds");
    let client = connect(&endpoint).await.expect("connects");
    let accepted = listener.accept().await.expect("accepted");
    (listener, client, accepted)
}

/// Opens the daemon's pipe under `token` and checks the descriptor refuses
/// it with access denied.
async fn assert_refused(token: RefusedToken, label: &str) {
    let endpoint = test_endpoint(label);
    let _listener = NamedPipeListener::bind(&endpoint, own_user())
        .await
        .expect("binds");
    let refused = open_as(token, endpoint.pipe_name());
    assert_eq!(
        refused.as_ref().map_err(std::io::Error::raw_os_error),
        Err(Some(5)),
        "{token:?}: {refused:?}"
    );
}

#[tokio::test]
async fn an_accepted_client_is_this_processs_user_with_its_process_id() {
    let (_listener, _client, accepted) = connected("peer").await;
    assert_eq!(accepted.peer, PeerCredentials::User(own_user()));
    assert_eq!(accepted.peer_process_id, Some(std::process::id()));
}

#[tokio::test]
async fn the_first_instance_carries_the_protected_descriptor_naming_only_the_user() {
    let (_listener, _client, accepted) = connected("descriptor").await;
    let user = current_process_user().expect("this process's user");
    let read_back = access_list_of(&accepted.stream).expect("the descriptor reads back");
    // Windows maps generic all to the file object's all access when the
    // pipe is made, so either may be read back, and it writes a well known
    // user by its alias, such as LA for the built in administrator; either
    // way one protected entry, for the user alone.
    assert!(security_descriptor_for(&user).contains("D:P(A;;GA;;;"));
    let (rights, trustee) = read_back
        .strip_prefix("D:P(A;;")
        .and_then(|entry| entry.strip_suffix(')'))
        .and_then(|entry| entry.split_once(";;;"))
        .unwrap_or_else(|| panic!("one protected allow entry: {read_back}"));
    assert!(matches!(rights, "GA" | "FA"), "{read_back}");
    assert!(!trustee.contains(')'), "one entry only: {read_back}");
    assert_eq!(
        full_sid_string(trustee).expect("the entry names an identifier"),
        user.to_string(),
        "{read_back}"
    );
}

/// Named in the descriptor, so it is the user even where this process's
/// token would give what it makes to the Administrators group.
#[tokio::test]
async fn the_pipe_is_owned_by_the_user() {
    let endpoint = test_endpoint("owner");
    let _listener = NamedPipeListener::bind(&endpoint, own_user())
        .await
        .expect("binds");
    let client = ClientOptions::new()
        .open(endpoint.pipe_name())
        .expect("opens");
    let user = current_process_user().expect("this process's user");
    assert_eq!(pipe_owner(&client).expect("the owner reads"), user);
}

/// A pipe owned by another identity is refused though this very process
/// serves it, as when an ended server's process id has come to be the user's.
#[tokio::test]
async fn a_client_refuses_a_pipe_the_user_does_not_own() {
    let endpoint = test_endpoint("owned-by-another");
    let holder = ServerOptions::new()
        .first_pipe_instance(true)
        .create(endpoint.pipe_name())
        .expect("the test holds the name");
    let user = current_process_user().expect("this process's user");
    let owner = pipe_owner(&holder).expect("the owner reads");
    if owner == user {
        // Only an administrator's token gives its pipes to another identity.
        eprintln!("windows transport test: this user owns its pipes, so no refusal to see");
        return;
    }
    let refusal = connect(&endpoint).await.err();
    assert!(
        matches!(
            refusal,
            Some(ConnectError::ServerUserMismatch(
                ServerUserMismatch::AnotherUser
            ))
        ),
        "{refusal:?}"
    );
}

#[tokio::test]
async fn a_client_opens_at_the_identification_level() {
    let (_listener, mut client, mut accepted) = connected("identification").await;
    // Impersonating a pipe client needs something read from it first.
    client.write_all(b"\n").await.expect("written");
    let mut first = [0_u8; 1];
    accepted.stream.read_exact(&mut first).await.expect("read");
    assert_eq!(
        client_impersonation_level(&accepted.stream).expect("impersonated"),
        SECURITY_IDENTIFICATION_LEVEL
    );
}

#[tokio::test]
async fn an_anonymous_client_is_refused_by_the_descriptor() {
    assert_refused(RefusedToken::Anonymous, "anonymous").await;
}

#[tokio::test]
async fn a_client_whose_user_is_deny_only_is_refused_by_the_descriptor() {
    assert_refused(RefusedToken::DenyOnlyUser, "deny-only").await;
}

#[tokio::test]
async fn a_low_integrity_client_of_the_user_is_refused() {
    assert_refused(RefusedToken::LowIntegrity, "low-integrity").await;
}

/// The runner's own token connects; whether it is elevated is written to
/// the test's output, so a run shows which case it exercised.
#[tokio::test]
async fn this_processs_token_connects_and_says_whether_it_is_elevated() {
    let endpoint = test_endpoint("elevation");
    let serving = serve_daemon(&endpoint).await;
    let is_elevated = elevated().expect("the elevation reads");
    eprintln!("windows transport test: this process's token elevated: {is_elevated}");
    let consumer = ConsumerClient::connect(&endpoint, client_name()).await;
    assert!(
        consumer.is_ok(),
        "elevated {is_elevated}: {:?}",
        consumer.err()
    );
    serving.abort();
}

#[tokio::test]
async fn a_second_daemon_meets_the_held_name_and_stops_as_already_listening() {
    let endpoint = test_endpoint("second-daemon");
    let serving = serve_daemon(&endpoint).await;
    assert!(matches!(
        NamedPipeListener::bind(&endpoint, own_user()).await,
        Err(BindError::DaemonAlreadyListening)
    ));
    serving.abort();
}

#[tokio::test]
async fn a_name_held_by_a_process_that_is_not_a_daemon_stops_it_with_pipe_name_taken() {
    let endpoint = test_endpoint("squatted");
    // Held by this process, the user's, under the default descriptor, and
    // never answering anything.
    let _holder = ServerOptions::new()
        .first_pipe_instance(true)
        .create(endpoint.pipe_name())
        .expect("the test holds the name");
    assert!(matches!(
        NamedPipeListener::bind(&endpoint, own_user()).await,
        Err(BindError::PipeNameTaken)
    ));
}

#[tokio::test]
async fn the_name_is_free_again_once_the_daemon_has_ended() {
    let endpoint = test_endpoint("released");
    let first = NamedPipeListener::bind(&endpoint, own_user())
        .await
        .expect("binds");
    drop(first);
    assert!(
        NamedPipeListener::bind(&endpoint, own_user()).await.is_ok(),
        "nothing stale is left behind"
    );
}

#[test]
fn the_users_endpoint_is_named_from_this_processs_user_and_session() {
    let endpoint = DaemonEndpoint::for_current_user().expect("the user and session read");
    assert_eq!(
        endpoint.pipe_name(),
        pipe_name_for(
            &current_process_user().expect("this process's user"),
            current_session_id().expect("this process's session")
        )
    );
}
