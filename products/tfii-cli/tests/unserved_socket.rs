//! A command against a socket with no working daemon behind it, on a paused
//! clock: the executable's own connector, in process, since nobody can hold
//! a real process's clock.
//!
//! In a program of its own because nothing here may start a process. A child
//! holds copies of its parent's open files until it has begun its own
//! program, so one started by a test beside these would keep a closed
//! listener listening for a moment, and a stale socket would not be stale.
#![cfg(unix)]

#[path = "independent_doubles.rs"]
mod independent_doubles;

use std::os::unix::net::UnixListener;
use std::time::Duration;

use independent_doubles::perform;
use tfii_cli::command_outcome::CommandOutcome;
use tfii_cli::daemon_connector::EndpointConnector;
use tfii_client::DaemonEndpoint;
use tfii_client::connection::CALL_TIMEOUT;
use tfii_provider_contract::fixtures::ScratchDirectory;

/// How a command that needs the daemon at `endpoint` ends, and how long it
/// waited.
async fn daemon_wanted_at(endpoint: &DaemonEndpoint) -> (CommandOutcome, Duration) {
    let connector = EndpointConnector::at(endpoint.clone());
    let started = tokio::time::Instant::now();
    let performed = perform(&["kinds"], &connector).await;
    (performed.outcome, started.elapsed())
}

fn endpoint_in(scratch: &ScratchDirectory) -> DaemonEndpoint {
    DaemonEndpoint::at_socket_path(scratch.path().join("s.sock")).expect("a short path")
}

#[tokio::test(start_paused = true)]
async fn a_socket_nobody_serves_is_daemon_unavailable_with_nothing_waited_for() {
    let scratch = ScratchDirectory::new();
    let endpoint = endpoint_in(&scratch);
    let at_once = (CommandOutcome::DaemonUnavailable, Duration::ZERO);
    drop(UnixListener::bind(endpoint.socket_path()).expect("bind"));
    assert_eq!(daemon_wanted_at(&endpoint).await, at_once, "a stale socket");
    std::fs::remove_file(endpoint.socket_path()).expect("removed");
    std::fs::write(endpoint.socket_path(), b"").expect("a plain file");
    assert_eq!(daemon_wanted_at(&endpoint).await, at_once, "a plain file");
}

/// The listener takes the connection and the hello, and says nothing.
#[tokio::test(start_paused = true)]
async fn a_listener_that_never_answers_the_hello_is_daemon_unavailable_after_the_call_timeout() {
    let scratch = ScratchDirectory::new();
    let endpoint = endpoint_in(&scratch);
    let _silent = UnixListener::bind(endpoint.socket_path()).expect("bind");
    assert_eq!(
        daemon_wanted_at(&endpoint).await,
        (CommandOutcome::DaemonUnavailable, CALL_TIMEOUT)
    );
}
