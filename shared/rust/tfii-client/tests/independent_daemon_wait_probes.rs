//! Independent probes of waiting for the daemon (test-T10a), against real
//! Unix sockets: what is at the socket path decides
//! whether the wait goes on, a daemon met just before the bound is
//! connected to, and nothing is tried past the bound. Tokio's clock is
//! paused, so it moves only while the wait is in a pause, and every time here
//! is exact.
#![cfg(unix)]

mod wait_scratch;

use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tfii_client::DaemonEndpoint;
use tfii_client::daemon_wait::{
    DaemonWait, FailedWait, NotYetListening, WaitOutcome, connect_waiting, wait_for_daemon,
};
use tfii_client::transport::ConnectError;
use tfii_provider_contract::waits::within_backstop;
use tokio::time::Instant;
use wait_scratch::Scratch;

const PROBE_WAIT: DaemonWait = DaemonWait {
    first_pause: Duration::from_millis(5),
    longest_pause: Duration::from_millis(40),
    give_up_after: Duration::from_millis(600),
};

/// When a daemon that starts late starts listening: a millisecond, the least
/// the clock tells apart, before the bound.
const JUST_BEFORE_THE_BOUND: Duration = Duration::from_millis(599);

/// What a wait at `endpoint` did: its error, the failed wait it reported, if
/// any, and how long it took.
struct Waited {
    error: Option<ErrorKind>,
    reported: Option<FailedWait>,
    took: Duration,
}

async fn wait_at(endpoint: &DaemonEndpoint, wait: &DaemonWait) -> Waited {
    let started = Instant::now();
    let mut reported = None;
    let outcome = within_backstop(
        "the wait to end",
        connect_waiting(endpoint, wait, |failed| reported = Some(failed)),
    )
    .await;
    let took = started.elapsed();
    let error = match outcome {
        Ok(_) => None,
        Err(ConnectError::Io(error)) => Some(error.kind()),
        Err(other) => panic!("not an input or output error: {other}"),
    };
    Waited {
        error,
        reported,
        took,
    }
}

fn assert_ended_at_once(waited: &Waited, what: &str) {
    assert!(waited.error.is_some(), "{what}: connected");
    assert_eq!(waited.took, Duration::ZERO, "{what}: waited");
    assert_eq!(waited.reported, None, "{what}: said it had waited");
}

#[tokio::test(start_paused = true)]
async fn a_directory_at_the_socket_path_is_not_waited_for() {
    let scratch = Scratch::new();
    std::fs::create_dir(scratch.path().join("d")).expect("a directory");
    let waited = wait_at(&scratch.endpoint("d"), &PROBE_WAIT).await;
    assert_ended_at_once(&waited, "a directory");
}

#[tokio::test(start_paused = true)]
async fn a_regular_file_at_the_socket_path_is_not_waited_for() {
    let scratch = Scratch::new();
    std::fs::write(scratch.path().join("f"), b"").expect("a file");
    let waited = wait_at(&scratch.endpoint("f"), &PROBE_WAIT).await;
    assert_ended_at_once(&waited, "a regular file");
}

#[tokio::test(start_paused = true)]
async fn a_file_where_the_socket_directory_should_be_is_not_waited_for() {
    let scratch = Scratch::new();
    std::fs::write(scratch.path().join("f"), b"").expect("a file");
    let waited = wait_at(&scratch.endpoint("f/s"), &PROBE_WAIT).await;
    assert_ended_at_once(&waited, "a file in the way");
    assert_eq!(waited.error, Some(ErrorKind::NotADirectory));
}

#[tokio::test(start_paused = true)]
async fn a_socket_directory_the_user_may_not_search_is_not_waited_for() {
    let scratch = Scratch::new();
    let locked = scratch.path().join("locked");
    std::fs::create_dir(&locked).expect("a directory");
    let _listener = UnixListener::bind(locked.join("s")).expect("binds");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).expect("chmod");
    let waited = wait_at(&scratch.endpoint("locked/s"), &PROBE_WAIT).await;
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).expect("chmod");
    assert_ended_at_once(&waited, "permission denied");
    assert_eq!(waited.error, Some(ErrorKind::PermissionDenied));
}

#[tokio::test(start_paused = true)]
async fn a_stale_socket_is_waited_for_to_the_bound_and_no_further() {
    let scratch = Scratch::new();
    drop(UnixListener::bind(scratch.path().join("s")).expect("binds"));
    let waited = wait_at(&scratch.endpoint("s"), &PROBE_WAIT).await;
    assert_eq!(waited.error, Some(ErrorKind::ConnectionRefused));
    let reported = waited.reported.expect("a failed wait is reported");
    assert_eq!(reported.reason, NotYetListening::ConnectRefused);
    assert_eq!(reported.outcome, WaitOutcome::GaveUp);
    // At 0, 5, 15 and 35 ms, then every 40 ms, and last at the bound.
    assert_eq!(reported.attempts, 19);
    assert_eq!(reported.waited, PROBE_WAIT.give_up_after);
    assert_eq!(waited.took, PROBE_WAIT.give_up_after);
}

#[tokio::test(start_paused = true)]
async fn a_daemon_that_starts_listening_just_before_the_bound_is_met() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("s");
    let socket_path = endpoint.socket_path().to_owned();
    let binding = async {
        tokio::time::sleep(JUST_BEFORE_THE_BOUND).await;
        UnixListener::bind(socket_path).expect("binds")
    };
    let (waited, _listener) = tokio::join!(wait_at(&endpoint, &PROBE_WAIT), binding);
    assert_eq!(waited.error, None, "took {:?}", waited.took);
    assert_eq!(waited.reported, None);
    assert!(waited.took >= JUST_BEFORE_THE_BOUND, "{:?}", waited.took);
}

#[tokio::test(start_paused = true)]
async fn a_daemon_that_goes_away_during_the_wait_is_waited_for_again() {
    // Bound, then unbound and removed: the socket appears and goes again
    // before the daemon is ready, and the wait goes on to the bound.
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("s");
    let socket_path = endpoint.socket_path().to_owned();
    let flapping = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        drop(UnixListener::bind(&socket_path).expect("binds"));
        tokio::time::sleep(Duration::from_millis(100)).await;
        std::fs::remove_file(&socket_path).expect("removed");
    };
    let (waited, ()) = tokio::join!(wait_at(&endpoint, &PROBE_WAIT), flapping);
    assert_eq!(waited.error, Some(ErrorKind::NotFound));
    assert_eq!(
        waited.reported.map(|failed| failed.reason),
        Some(NotYetListening::SocketMissing)
    );
    assert_eq!(waited.took, PROBE_WAIT.give_up_after);
}

/// The helper's own document says the first pause is "not zero, or the
/// attempts would follow each other with no pause". A zero pause is taken as
/// the least one, which keeps it from spinning.
#[tokio::test(start_paused = true)]
async fn a_zero_first_pause_does_not_spin() {
    let wait = DaemonWait {
        first_pause: Duration::ZERO,
        longest_pause: Duration::from_millis(40),
        give_up_after: Duration::from_millis(200),
    };
    let mut attempts = 0;
    let outcome: Result<(), ConnectError> = wait_for_daemon(
        &wait,
        |_failed| {},
        || {
            attempts += 1;
            // The clock is paused: a wait that never pauses never ends.
            assert!(attempts <= 100, "the wait spins");
            async { Err(ConnectError::Io(ErrorKind::NotFound.into())) }
        },
    )
    .await;
    assert!(outcome.is_err());
    // At 0, 1, 3, 7, 15, 31 and 63 ms, then every 40 ms, and at the bound.
    assert_eq!(attempts, 11);
}

/// A bound past what the clock can hold is a value a product may choose
/// (`Duration::MAX` for "wait forever"); the wait should not panic on it.
#[tokio::test(start_paused = true)]
async fn a_bound_past_the_clock_does_not_panic() {
    let wait = DaemonWait {
        give_up_after: Duration::MAX,
        ..PROBE_WAIT
    };
    // With no bound, a permission denied retried by mistake would wait for
    // ever rather than fail.
    let outcome = within_backstop(
        "a permission denied to end the wait",
        tokio::spawn(async move {
            wait_for_daemon(
                &wait,
                |_failed| {},
                || async { Err::<(), _>(ConnectError::Io(ErrorKind::PermissionDenied.into())) },
            )
            .await
            .map_err(|error| error.to_string())
        }),
    )
    .await;
    assert!(outcome.is_ok(), "the wait panicked: {outcome:?}");
}

#[tokio::test(start_paused = true)]
async fn with_no_bound_the_wait_tries_no_faster_than_its_longest_pause_until_stopped() {
    let wait = DaemonWait {
        give_up_after: Duration::MAX,
        ..PROBE_WAIT
    };
    let attempts = AtomicUsize::new(0);
    let mut reported = None;
    let stopped = tokio::time::timeout(
        Duration::from_millis(400),
        wait_for_daemon(
            &wait,
            |failed| reported = Some(failed),
            || {
                attempts.fetch_add(1, Ordering::Relaxed);
                std::future::ready(Err::<(), _>(ConnectError::Io(ErrorKind::NotFound.into())))
            },
        ),
    )
    .await;
    assert!(stopped.is_err(), "the wait ended with no bound");
    assert_eq!(reported, None, "a wait that was stopped is not a failure");
    // At 0, 5, 15 and 35 ms, then every 40 ms: the last at 395 ms.
    assert_eq!(attempts.load(Ordering::Relaxed), 13);
}

#[tokio::test(start_paused = true)]
async fn a_first_pause_longer_than_the_longest_is_capped() {
    // The longest pause bounds every pause, the first included.
    let wait = DaemonWait {
        first_pause: Duration::from_millis(100),
        longest_pause: Duration::from_millis(10),
        give_up_after: Duration::from_millis(125),
    };
    let started = tokio::time::Instant::now();
    let mut attempts_at = Vec::new();
    let _ = wait_for_daemon(
        &wait,
        |_failed| {},
        || {
            attempts_at.push(started.elapsed());
            // The clock is paused: a wait that never pauses never ends.
            assert!(attempts_at.len() <= 100, "the wait never ends");
            async { Err::<(), _>(ConnectError::Io(ErrorKind::NotFound.into())) }
        },
    )
    .await;
    assert_eq!(
        attempts_at,
        [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 125]
            .map(Duration::from_millis)
            .to_vec()
    );
}
