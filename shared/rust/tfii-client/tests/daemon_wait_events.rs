//! On macOS the wait for the daemon is woken by the daemon's socket taking
//! its name (TRANSPORT.md, sections 1 and 3), against real sockets and the
//! real clock. Every pause here is far longer than the test allows, so only
//! the change to the directory can explain a wait that ends in time.
#![cfg(target_os = "macos")]

mod wait_by_event;
mod wait_scratch;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tfii_client::DaemonEndpoint;
use tfii_client::daemon_wait::{DaemonWait, FailedWait, WaitOutcome, connect_waiting};
use wait_by_event::{ONLY_THE_CHANGE, listen_at};
use wait_scratch::Scratch;

/// Long for a busy machine, and far shorter than any pause.
const PROMPT: Duration = Duration::from_secs(5);

/// How late the daemon is.
const LATE: Duration = Duration::from_millis(100);

/// Waits at `endpoint` while `daemon` runs, [`LATE`], on a thread of its
/// own; the wait must connect in time and report nothing.
async fn assert_woken<Ready: Send + 'static>(
    endpoint: &DaemonEndpoint,
    daemon: impl FnOnce() -> Ready + Send + 'static,
) {
    let starting = std::thread::spawn(move || {
        std::thread::sleep(LATE);
        daemon()
    });
    let mut reported = None;
    let started = Instant::now();
    let connected = tokio::time::timeout(
        PROMPT,
        connect_waiting(endpoint, &ONLY_THE_CHANGE, |failed| reported = Some(failed)),
    )
    .await;
    let took = started.elapsed();
    let _ready = starting.join().expect("the daemon started");
    let connected = connected.expect("no change woke the wait");
    assert!(connected.is_ok(), "{:?}", connected.err());
    assert!(took >= LATE, "{took:?}");
    assert_eq!(reported, None::<FailedWait>);
}

#[tokio::test]
async fn a_daemon_that_starts_listening_wakes_the_wait() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("s.sock");
    let socket_path = endpoint.socket_path().to_owned();
    assert_woken(&endpoint, move || listen_at(&socket_path)).await;
}

#[tokio::test]
async fn a_stale_socket_replaced_by_a_daemon_wakes_the_wait() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("s.sock");
    let socket_path = endpoint.socket_path().to_owned();
    drop(listen_at(&socket_path));
    assert_woken(&endpoint, move || listen_at(&socket_path)).await;
}

/// The first start ever: neither the socket's directory nor those above it.
#[tokio::test]
async fn directories_made_during_the_wait_are_followed_to_the_socket() {
    for between in [Duration::ZERO, Duration::from_millis(60)] {
        let scratch = Scratch::new();
        let endpoint = scratch.endpoint("one/two/s.sock");
        let socket_path = endpoint.socket_path().to_owned();
        let first = scratch.path().join("one");
        assert_woken(&endpoint, move || {
            for directory in [first.clone(), first.join("two")] {
                std::fs::create_dir(directory).expect("made");
                std::thread::sleep(between);
            }
            listen_at(&socket_path)
        })
        .await;
    }
}

#[tokio::test]
async fn a_socket_directory_removed_and_made_again_is_followed() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("one/s.sock");
    let socket_path = endpoint.socket_path().to_owned();
    let directory = endpoint.socket_directory().to_owned();
    std::fs::create_dir(&directory).expect("made");
    assert_woken(&endpoint, move || {
        std::fs::remove_dir(&directory).expect("removed");
        std::thread::sleep(Duration::from_millis(60));
        std::fs::create_dir(&directory).expect("made");
        listen_at(&socket_path)
    })
    .await;
}

#[tokio::test]
async fn a_directory_that_changes_all_the_time_is_looked_at_at_a_bounded_rate() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("s.sock");
    let churned = scratch.path().join("other");
    let bound = Duration::from_millis(500);
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let stopping = std::sync::Arc::clone(&stop);
    let churning = std::thread::spawn(move || {
        let mut changes = 0_u32;
        while !stopping.load(Ordering::Relaxed) {
            std::fs::write(&churned, b"").expect("written");
            std::fs::remove_file(&churned).expect("removed");
            changes += 2;
        }
        changes
    });
    let wait = DaemonWait {
        give_up_after: bound,
        ..ONLY_THE_CHANGE
    };
    let mut reported = None;
    let outcome = connect_waiting(&endpoint, &wait, |failed| reported = Some(failed)).await;
    stop.store(true, Ordering::Relaxed);
    let changes = churning.join().expect("churned");
    assert!(outcome.is_err());
    // The changes do not put off the end either.
    let failed = reported.expect("a wait that gave up is reported");
    assert_eq!(failed.outcome, WaitOutcome::GaveUp);
    assert!(failed.waited >= bound, "{failed:?}");
    assert!(failed.waited < bound + PROMPT, "{failed:?}");
    // At most one look each 10 ms, whatever the number of changes.
    assert!(
        changes > 200,
        "only {changes} changes, so nothing was tested"
    );
    let most = failed.waited.as_millis() / 10 + 2;
    assert!(u128::from(failed.attempts) <= most, "{failed:?}");
    assert!(failed.attempts > 2, "no change woke the wait: {failed:?}");
}

#[tokio::test]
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
    assert!(failed.waited >= wait.give_up_after, "{failed:?}");
}
