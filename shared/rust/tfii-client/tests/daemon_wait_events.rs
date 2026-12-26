//! On macOS the wait for the daemon is woken by the daemon's socket taking
//! its name (TRANSPORT.md, sections 1 and 3), against real sockets. No pause
//! ends before a test's backstop, so only the change to the directory can
//! explain a wait that ends. The changes that come one after another, each
//! once the wait has looked again, are tested beside the wait itself.
#![cfg(target_os = "macos")]

mod wait_by_event;
mod wait_scratch;

use std::pin::pin;
use std::time::Duration;

use tfii_client::DaemonEndpoint;
use tfii_client::daemon_wait::{DaemonWait, FailedWait, WaitOutcome, connect_waiting};
use tfii_provider_contract::fixtures::listen_at;
use tfii_provider_contract::waits::within_backstop;
use wait_by_event::{ONLY_THE_CHANGE, look_once};
use wait_scratch::Scratch;

/// Waits at `endpoint`, and once the wait is in its pause runs `daemon`; the
/// wait must connect and report nothing.
async fn assert_woken<Ready>(endpoint: &DaemonEndpoint, daemon: impl FnOnce() -> Ready) {
    let mut reported = None;
    {
        let mut waiting = pin!(connect_waiting(endpoint, &ONLY_THE_CHANGE, |failed| {
            reported = Some(failed);
        }));
        look_once(waiting.as_mut()).await;
        let _ready = daemon();
        let connected = within_backstop("a change to wake the wait", waiting).await;
        assert!(connected.is_ok(), "{:?}", connected.err());
    }
    assert_eq!(reported, None::<FailedWait>);
}

#[tokio::test]
async fn a_daemon_that_starts_listening_wakes_the_wait() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("s.sock");
    assert_woken(&endpoint, || listen_at(endpoint.socket_path())).await;
}

#[tokio::test]
async fn a_stale_socket_replaced_by_a_daemon_wakes_the_wait() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("s.sock");
    drop(listen_at(endpoint.socket_path()));
    assert_woken(&endpoint, || listen_at(endpoint.socket_path())).await;
}

/// The first start ever: neither the socket's directory nor those above it,
/// all made at once.
#[tokio::test]
async fn directories_made_during_the_wait_are_followed_to_the_socket() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("one/two/s.sock");
    assert_woken(&endpoint, || {
        std::fs::create_dir_all(scratch.path().join("one/two")).expect("made");
        listen_at(endpoint.socket_path())
    })
    .await;
}

/// Nothing changes the directory, so the paused clock runs from the first
/// look straight to the bound.
#[tokio::test(start_paused = true)]
async fn a_daemon_that_never_comes_is_given_up_on_at_the_bound() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("missing/s.sock");
    let wait = DaemonWait {
        give_up_after: Duration::from_millis(300),
        ..ONLY_THE_CHANGE
    };
    let mut reported = None;
    let outcome = connect_waiting(&endpoint, &wait, |failed| reported = Some(failed)).await;
    assert!(outcome.is_err());
    let failed = reported.expect("a wait that gave up is reported");
    assert_eq!(failed.outcome, WaitOutcome::GaveUp);
    // One look at the start and one at the bound, with nothing between.
    assert_eq!(failed.attempts, 2);
    assert_eq!(failed.waited, wait.give_up_after);
}
