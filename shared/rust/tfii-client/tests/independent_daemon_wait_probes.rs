//! Independent probes of waiting for the daemon (test-T10a), against real
//! Unix sockets and the real clock: what is at the socket path decides
//! whether the wait goes on, a daemon met just before the bound is
//! connected to, and nothing is tried past the bound.
#![cfg(unix)]

use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tfii_client::DaemonEndpoint;
use tfii_client::daemon_wait::{
    DaemonWait, NotYetListening, WaitEnded, WaitEvent, WaitOutcome, connect_waiting,
    connect_waiting_reporting, wait_for_daemon, wait_for_daemon_reporting,
};
use tfii_client::transport::ConnectError;

/// A bound long enough that a failure ending the wait at once is plainly
/// shorter than it, short enough to run out in a test.
const PROBE_WAIT: DaemonWait = DaemonWait {
    first_pause: Duration::from_millis(5),
    longest_pause: Duration::from_millis(40),
    give_up_after: Duration::from_millis(600),
};

/// Well under the bound: a wait ended at once ends within it.
const AT_ONCE: Duration = Duration::from_millis(200);

/// Far past any bound a probe sets: a wait still going then never ends.
const NEVER_ENDS: Duration = Duration::from_secs(5);

/// A wait for a daemon that starts late, the probe's pauses with a longer
/// bound, so a loaded machine that wakes the binding thread late still has
/// it listening before the bound.
const LATE_START_WAIT: DaemonWait = DaemonWait {
    give_up_after: Duration::from_millis(2_000),
    ..PROBE_WAIT
};

/// When a daemon that starts late starts listening: 500 ms before
/// [`LATE_START_WAIT`]'s bound, well past the probe's first pauses, with
/// room for a late wake on a busy CI runner (80 ms was not enough).
const JUST_BEFORE_THE_BOUND: Duration = Duration::from_millis(1_500);

/// A fresh directory of its own, short enough for a socket path, removed
/// when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "t10a-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("a scratch directory");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn endpoint(&self, name: &str) -> DaemonEndpoint {
        DaemonEndpoint::at_socket_path(self.0.join(name)).expect("a short path")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o700));
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a wait at `endpoint` did: its error, the reason it said it was
/// waiting, if any, and how long it took.
struct Waited {
    error: Option<ErrorKind>,
    reasons: Vec<NotYetListening>,
    took: Duration,
}

async fn wait_at(endpoint: &DaemonEndpoint, wait: &DaemonWait) -> Waited {
    let started = Instant::now();
    let mut reasons = Vec::new();
    let outcome = tokio::time::timeout(
        NEVER_ENDS,
        connect_waiting(endpoint, wait, |reason| reasons.push(reason)),
    )
    .await
    .expect("the wait never ends");
    let took = started.elapsed();
    let error = match outcome {
        Ok(_) => None,
        Err(ConnectError::Io(error)) => Some(error.kind()),
        Err(other) => panic!("not an input or output error: {other}"),
    };
    Waited {
        error,
        reasons,
        took,
    }
}

fn assert_ended_at_once(waited: &Waited, what: &str) {
    assert!(waited.error.is_some(), "{what}: connected");
    assert!(waited.took < AT_ONCE, "{what}: waited {:?}", waited.took);
    assert_eq!(waited.reasons, vec![], "{what}: said it was waiting");
}

#[tokio::test]
async fn a_directory_at_the_socket_path_is_not_waited_for() {
    let scratch = Scratch::new();
    std::fs::create_dir(scratch.path().join("d")).expect("a directory");
    let waited = wait_at(&scratch.endpoint("d"), &PROBE_WAIT).await;
    assert_ended_at_once(&waited, "a directory");
}

#[tokio::test]
async fn a_regular_file_at_the_socket_path_is_not_waited_for() {
    let scratch = Scratch::new();
    std::fs::write(scratch.path().join("f"), b"").expect("a file");
    let waited = wait_at(&scratch.endpoint("f"), &PROBE_WAIT).await;
    assert_ended_at_once(&waited, "a regular file");
}

#[tokio::test]
async fn a_file_where_the_socket_directory_should_be_is_not_waited_for() {
    let scratch = Scratch::new();
    std::fs::write(scratch.path().join("f"), b"").expect("a file");
    let waited = wait_at(&scratch.endpoint("f/s"), &PROBE_WAIT).await;
    assert_ended_at_once(&waited, "a file in the way");
    assert_eq!(waited.error, Some(ErrorKind::NotADirectory));
}

#[tokio::test]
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

#[tokio::test]
async fn a_stale_socket_is_waited_for_to_the_bound_and_no_further() {
    let scratch = Scratch::new();
    drop(UnixListener::bind(scratch.path().join("s")).expect("binds"));
    let waited = wait_at(&scratch.endpoint("s"), &PROBE_WAIT).await;
    assert_eq!(waited.error, Some(ErrorKind::ConnectionRefused));
    assert_eq!(waited.reasons, vec![NotYetListening::ConnectRefused]);
    assert!(waited.took >= PROBE_WAIT.give_up_after, "{:?}", waited.took);
    // At most one cut short pause and an attempt past the bound.
    assert!(
        waited.took < PROBE_WAIT.give_up_after + Duration::from_millis(100),
        "{:?}",
        waited.took
    );
}

#[tokio::test]
async fn a_daemon_that_starts_listening_just_before_the_bound_is_met() {
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("s");
    let socket_path = endpoint.socket_path().to_owned();
    let binding = std::thread::spawn(move || {
        std::thread::sleep(JUST_BEFORE_THE_BOUND);
        UnixListener::bind(socket_path).expect("binds")
    });
    let waited = wait_at(&endpoint, &LATE_START_WAIT).await;
    let _listener = binding.join().expect("bound");
    assert_eq!(waited.error, None, "took {:?}", waited.took);
    assert_eq!(waited.reasons, vec![NotYetListening::SocketMissing]);
    assert!(waited.took >= JUST_BEFORE_THE_BOUND, "{:?}", waited.took);
}

#[tokio::test]
async fn a_daemon_that_goes_away_during_the_wait_is_waited_for_again() {
    // Bound, then unbound and removed: the socket appears and goes again
    // before the daemon is ready, and the wait goes on to the bound.
    let scratch = Scratch::new();
    let endpoint = scratch.endpoint("s");
    let socket_path = endpoint.socket_path().to_owned();
    let flapping = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        drop(UnixListener::bind(&socket_path).expect("binds"));
        std::thread::sleep(Duration::from_millis(100));
        std::fs::remove_file(&socket_path).expect("removed");
    });
    let waited = wait_at(&endpoint, &PROBE_WAIT).await;
    flapping.join().expect("flapped");
    assert_eq!(waited.error, Some(ErrorKind::NotFound));
    assert_eq!(waited.reasons, vec![NotYetListening::SocketMissing]);
    assert!(waited.took >= PROBE_WAIT.give_up_after, "{:?}", waited.took);
}

/// The helper's own document says the first pause is "not zero, or the
/// attempts would follow each other with no pause"; nothing enforces it,
/// but the timer's millisecond resolution still keeps a zero pause from
/// spinning.
#[tokio::test]
async fn a_zero_first_pause_does_not_spin() {
    let wait = DaemonWait {
        first_pause: Duration::ZERO,
        longest_pause: Duration::from_millis(40),
        give_up_after: Duration::from_millis(200),
    };
    let attempts = AtomicUsize::new(0);
    let outcome: Result<(), ConnectError> = tokio::time::timeout(
        NEVER_ENDS,
        wait_for_daemon(
            &wait,
            |_reason| {},
            || {
                attempts.fetch_add(1, Ordering::Relaxed);
                async { Err(ConnectError::Io(ErrorKind::NotFound.into())) }
            },
        ),
    )
    .await
    .expect("the wait never ends");
    assert!(outcome.is_err());
    let attempts = attempts.load(Ordering::Relaxed);
    assert!(attempts < 1_000, "{attempts} attempts in 200 ms");
}

/// A bound past what the clock can hold is a value a product may choose
/// (`Duration::MAX` for "wait forever"); the wait should not panic on it.
#[tokio::test]
async fn a_bound_past_the_clock_does_not_panic() {
    let wait = DaemonWait {
        give_up_after: Duration::MAX,
        ..PROBE_WAIT
    };
    // Under a time limit: with no bound, a permission denied retried by
    // mistake would wait for ever rather than fail.
    let outcome = tokio::time::timeout(
        AT_ONCE,
        tokio::spawn(async move {
            wait_for_daemon(
                &wait,
                |_reason| {},
                || async { Err::<(), _>(ConnectError::Io(ErrorKind::PermissionDenied.into())) },
            )
            .await
            .map_err(|error| error.to_string())
        }),
    )
    .await
    .expect("a permission denied ends the wait at once");
    assert!(outcome.is_ok(), "the wait panicked: {outcome:?}");
}

// Retest (test-T10a, round 2): how the wait reports its start and its end.

/// The events a reporting wait at a real `endpoint` gave, when `stop`
/// completes first or the wait ends of itself.
async fn events_until(
    endpoint: &DaemonEndpoint,
    wait: &DaemonWait,
    stop: impl std::future::Future<Output = ()>,
) -> Vec<WaitEvent> {
    let mut events = Vec::new();
    let stopped = tokio::time::timeout(NEVER_ENDS, async {
        tokio::select! {
            _ = connect_waiting_reporting(endpoint, wait, |event| events.push(event)) => {}
            () = stop => {}
        }
    })
    .await;
    assert!(stopped.is_ok(), "the wait never ends");
    events
}

fn ends(events: &[WaitEvent]) -> Vec<WaitEnded> {
    events
        .iter()
        .filter_map(|event| match event {
            WaitEvent::Ended(ended) => Some(*ended),
            WaitEvent::Started(_) => None,
        })
        .collect()
}

#[tokio::test]
async fn each_way_a_started_wait_ends_is_reported_exactly_once_after_its_start() {
    let scratch = Scratch::new();
    // Gives up: a stale socket.
    drop(UnixListener::bind(scratch.path().join("stale")).expect("binds"));
    let gave_up = events_until(
        &scratch.endpoint("stale"),
        &PROBE_WAIT,
        std::future::pending(),
    )
    .await;
    // Connected: a daemon bound 100 ms late.
    let late = scratch.endpoint("late");
    let late_path = late.socket_path().to_owned();
    let binding = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        UnixListener::bind(late_path).expect("binds")
    });
    let connected = events_until(&late, &PROBE_WAIT, std::future::pending()).await;
    let _listener = binding.join().expect("bound");
    // Cancelled: stopped 100 ms in.
    let cancelled = events_until(
        &scratch.endpoint("never"),
        &PROBE_WAIT,
        tokio::time::sleep(Duration::from_millis(100)),
    )
    .await;
    for (events, outcome) in [
        (&gave_up, WaitOutcome::GaveUp),
        (&connected, WaitOutcome::Connected),
        (&cancelled, WaitOutcome::Cancelled),
    ] {
        assert_eq!(events.len(), 2, "{outcome:?}: {events:?}");
        assert!(matches!(events[0], WaitEvent::Started(_)), "{events:?}");
        let ended = ends(events);
        assert_eq!(ended.len(), 1, "{events:?}");
        assert_eq!(ended[0].outcome, outcome);
        assert!(ended[0].attempts >= 2, "{events:?}");
    }
    assert!(ends(&gave_up)[0].waited >= PROBE_WAIT.give_up_after);
    assert!(ends(&cancelled)[0].waited >= Duration::from_millis(100));
    assert!(ends(&cancelled)[0].waited < Duration::from_millis(300));
}

#[tokio::test]
async fn a_wait_settled_by_its_first_attempt_or_stopped_during_it_reports_nothing() {
    let scratch = Scratch::new();
    let _listener = UnixListener::bind(scratch.path().join("up")).expect("binds");
    let at_once = events_until(&scratch.endpoint("up"), &PROBE_WAIT, std::future::pending()).await;
    assert_eq!(at_once, vec![]);
    std::fs::create_dir(scratch.path().join("d")).expect("a directory");
    let refused = events_until(&scratch.endpoint("d"), &PROBE_WAIT, std::future::pending()).await;
    assert_eq!(refused, vec![]);
    // A first attempt that never settles, stopped: the wait never started.
    let mut events = Vec::new();
    let stopped = tokio::time::timeout(
        Duration::from_millis(50),
        wait_for_daemon_reporting(
            &PROBE_WAIT,
            |event| events.push(event),
            std::future::pending::<Result<(), ConnectError>>,
        ),
    )
    .await;
    assert!(stopped.is_err());
    assert_eq!(events, vec![]);
}

#[tokio::test]
async fn a_wait_stopped_during_a_later_attempt_counts_that_attempt_and_ends_cancelled() {
    let mut events = Vec::new();
    let attempts = AtomicUsize::new(0);
    let stopped = tokio::time::timeout(
        Duration::from_millis(100),
        wait_for_daemon_reporting(
            &PROBE_WAIT,
            |event| events.push(event),
            || {
                let this = attempts.fetch_add(1, Ordering::Relaxed);
                async move {
                    if this == 0 {
                        Err(ConnectError::Io(ErrorKind::ConnectionRefused.into()))
                    } else {
                        std::future::pending::<Result<(), ConnectError>>().await
                    }
                }
            },
        ),
    )
    .await;
    assert!(stopped.is_err());
    assert_eq!(
        events.first(),
        Some(&WaitEvent::Started(NotYetListening::ConnectRefused))
    );
    let ended = ends(&events);
    assert_eq!(ended.len(), 1, "{events:?}");
    assert_eq!(ended[0].outcome, WaitOutcome::Cancelled);
    assert_eq!(ended[0].attempts, 2);
}

#[tokio::test]
async fn with_no_bound_the_wait_tries_no_faster_than_its_longest_pause_until_stopped() {
    let wait = DaemonWait {
        give_up_after: Duration::MAX,
        ..PROBE_WAIT
    };
    let scratch = Scratch::new();
    let events = events_until(
        &scratch.endpoint("never"),
        &wait,
        tokio::time::sleep(Duration::from_millis(400)),
    )
    .await;
    let ended = ends(&events);
    assert_eq!(ended.len(), 1, "{events:?}");
    assert_eq!(ended[0].outcome, WaitOutcome::Cancelled);
    // 5, 10, 20, 40 ms, then every 40 ms: about 13 in 400 ms.
    assert!(ended[0].attempts <= 16, "{:?}", ended[0]);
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
        |_reason| {},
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
