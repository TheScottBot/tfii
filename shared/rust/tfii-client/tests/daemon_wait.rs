//! Waiting for a daemon that is not yet listening (TRANSPORT.md, sections 1
//! and 3): a missing socket or a refused connect, or on Windows a missing or
//! busy pipe, is tried again with bounded exponential backoff, any other
//! failure ends the wait at once, and the wait gives up at its bound. The
//! attempts are scripted and the clock is paused, so every pause is exact
//! and passes at once. A scripted missing endpoint or refused connect is
//! made as this platform's transport reports it.

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::time::Duration;

use tfii_client::daemon_wait::{
    BUSY_PIPE_WAIT, DaemonWait, NotYetListening, TransportKind, WaitEnded, WaitEvent, WaitOutcome,
    wait_for_daemon_reporting, wait_out_busy_pipe,
};
use tfii_client::named_pipe::ServerUserMismatch;
use tfii_client::transport::ConnectError;
use tokio::time::Instant;

/// Small values, so the doubling reaches its cap within a few attempts.
const WAIT: DaemonWait = DaemonWait {
    first_pause: Duration::from_millis(10),
    longest_pause: Duration::from_millis(80),
    give_up_after: Duration::from_millis(500),
};

/// What one scripted connect does.
#[derive(Debug, Clone, Copy)]
enum Scripted {
    Connects,
    Fails(ErrorKind),
    /// The client's check of a Windows server's user failed.
    ServerUserMismatch,
}

/// The reasons a missing endpoint and a refused connect give on this
/// platform's transport: a missing socket and a refused connect on Unix, a
/// missing pipe and a busy one on Windows.
#[cfg(unix)]
const MISSING: NotYetListening = NotYetListening::SocketMissing;
#[cfg(unix)]
const REFUSED: NotYetListening = NotYetListening::ConnectRefused;
#[cfg(windows)]
const MISSING: NotYetListening = NotYetListening::PipeMissing;
#[cfg(windows)]
const REFUSED: NotYetListening = NotYetListening::PipeBusy;

/// The error this platform's transport gives for `kind`: on Windows a
/// missing pipe is `ERROR_FILE_NOT_FOUND` and every instance busy, its
/// refused connect, is `ERROR_PIPE_BUSY`.
fn transport_error(kind: ErrorKind) -> std::io::Error {
    if cfg!(windows) {
        match kind {
            ErrorKind::NotFound => return std::io::Error::from_raw_os_error(2),
            ErrorKind::ConnectionRefused => return std::io::Error::from_raw_os_error(231),
            _ => {}
        }
    }
    kind.into()
}

/// Every attempt's time from the start, what the wait reported, and the
/// outcome.
struct WaitSeen {
    attempts_at: Vec<Duration>,
    waiting_reasons: Vec<NotYetListening>,
    events: Vec<WaitEvent>,
    outcome: Result<(), ConnectError>,
}

/// More attempts than any wait here makes: past it, a wait with no bound or
/// no pause fails the test instead of hanging the run.
const MOST_ATTEMPTS: usize = 10_000;

/// What one scripted connect returns.
fn scripted(next: Scripted) -> std::future::Ready<Result<(), ConnectError>> {
    std::future::ready(match next {
        Scripted::Connects => Ok(()),
        Scripted::Fails(kind) => Err(ConnectError::Io(transport_error(kind))),
        Scripted::ServerUserMismatch => Err(ConnectError::ServerUserMismatch(
            ServerUserMismatch::AnotherUser,
        )),
    })
}

/// Runs the wait over `script`, one entry per attempt; past its end, every
/// attempt finds the socket missing.
async fn wait_through(wait: &DaemonWait, script: &[Scripted]) -> WaitSeen {
    let started = Instant::now();
    let mut script: VecDeque<Scripted> = script.iter().copied().collect();
    let mut attempts_at = Vec::new();
    let mut events = Vec::new();
    let outcome = wait_for_daemon_reporting(
        wait,
        |event| events.push(event),
        || {
            attempts_at.push(started.elapsed());
            assert!(attempts_at.len() <= MOST_ATTEMPTS, "the wait never ends");
            scripted(
                script
                    .pop_front()
                    .unwrap_or(Scripted::Fails(ErrorKind::NotFound)),
            )
        },
    )
    .await;
    let waiting_reasons = events
        .iter()
        .filter_map(|event| match event {
            WaitEvent::Started(reason) => Some(*reason),
            WaitEvent::Ended(_) => None,
        })
        .collect();
    WaitSeen {
        attempts_at,
        waiting_reasons,
        events,
        outcome,
    }
}

/// The one end the wait reported, if any.
fn ended(seen: &WaitSeen) -> Vec<WaitEnded> {
    seen.events
        .iter()
        .filter_map(|event| match event {
            WaitEvent::Ended(ended) => Some(*ended),
            WaitEvent::Started(_) => None,
        })
        .collect()
}

fn ended_as(outcome: WaitOutcome, attempts: u32, waited_milliseconds: u64) -> Vec<WaitEnded> {
    vec![WaitEnded {
        outcome,
        attempts,
        waited: Duration::from_millis(waited_milliseconds),
    }]
}

fn milliseconds(values: &[u64]) -> Vec<Duration> {
    values.iter().copied().map(Duration::from_millis).collect()
}

#[tokio::test(start_paused = true)]
async fn a_daemon_that_starts_listening_during_the_wait_is_connected_to() {
    let seen = wait_through(
        &WAIT,
        &[
            Scripted::Fails(ErrorKind::NotFound),
            Scripted::Fails(ErrorKind::NotFound),
            Scripted::Fails(ErrorKind::ConnectionRefused),
            Scripted::Connects,
        ],
    )
    .await;
    assert!(seen.outcome.is_ok(), "{:?}", seen.outcome);
    assert_eq!(seen.attempts_at, milliseconds(&[0, 10, 30, 70]));
    // The wait that met the daemon reports its attempts and time, once.
    assert_eq!(ended(&seen), ended_as(WaitOutcome::Connected, 4, 70));
    assert_eq!(seen.events.len(), 2, "{:?}", seen.events);
}

#[tokio::test(start_paused = true)]
async fn the_pauses_double_from_the_first_and_stop_growing_at_the_longest() {
    let mut script = vec![Scripted::Fails(ErrorKind::ConnectionRefused); 7];
    script.push(Scripted::Connects);
    let seen = wait_through(&WAIT, &script).await;
    assert!(seen.outcome.is_ok(), "{:?}", seen.outcome);
    // Pauses of 10, 20, 40, 80, 80, 80, 80.
    assert_eq!(
        seen.attempts_at,
        milliseconds(&[0, 10, 30, 70, 150, 230, 310, 390])
    );
}

#[tokio::test(start_paused = true)]
async fn the_wait_gives_up_at_its_bound_with_the_last_failure() {
    let started = Instant::now();
    let seen = wait_through(&WAIT, &[]).await;
    assert!(
        matches!(&seen.outcome, Err(ConnectError::Io(error)) if error.kind() == ErrorKind::NotFound),
        "{:?}",
        seen.outcome
    );
    // The last pause is cut short so the last attempt falls on the bound,
    // and nothing is tried after it.
    assert_eq!(
        seen.attempts_at,
        milliseconds(&[0, 10, 30, 70, 150, 230, 310, 390, 470, 500])
    );
    assert_eq!(started.elapsed(), WAIT.give_up_after);
}

#[tokio::test(start_paused = true)]
async fn waiting_is_reported_once_with_the_first_reason_however_many_attempts_fail() {
    let seen = wait_through(
        &WAIT,
        &[
            Scripted::Fails(ErrorKind::ConnectionRefused),
            Scripted::Fails(ErrorKind::NotFound),
        ],
    )
    .await;
    assert!(seen.attempts_at.len() > 2);
    assert_eq!(seen.waiting_reasons, vec![REFUSED]);
}

#[tokio::test(start_paused = true)]
async fn a_connect_that_succeeds_at_once_reports_no_waiting() {
    let seen = wait_through(&WAIT, &[Scripted::Connects]).await;
    assert!(seen.outcome.is_ok());
    assert_eq!(seen.attempts_at, milliseconds(&[0]));
    assert_eq!(seen.waiting_reasons, vec![]);
}

#[tokio::test(start_paused = true)]
async fn a_failure_that_waiting_cannot_mend_ends_the_wait_at_once() {
    for failure in [
        Scripted::Fails(ErrorKind::PermissionDenied),
        Scripted::Fails(ErrorKind::Other),
        Scripted::ServerUserMismatch,
    ] {
        let seen = wait_through(&WAIT, &[failure]).await;
        assert!(seen.outcome.is_err(), "{failure:?}");
        assert_eq!(seen.attempts_at, milliseconds(&[0]), "{failure:?}");
        assert_eq!(seen.waiting_reasons, vec![], "{failure:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn such_a_failure_after_some_waiting_ends_the_wait_there() {
    let seen = wait_through(
        &WAIT,
        &[
            Scripted::Fails(ErrorKind::NotFound),
            Scripted::Fails(ErrorKind::PermissionDenied),
        ],
    )
    .await;
    assert!(
        matches!(&seen.outcome, Err(ConnectError::Io(error)) if error.kind() == ErrorKind::PermissionDenied),
        "{:?}",
        seen.outcome
    );
    assert_eq!(seen.attempts_at, milliseconds(&[0, 10]));
}

#[test]
fn each_reason_has_its_own_category() {
    assert_eq!(NotYetListening::SocketMissing.category(), "socket_missing");
    assert_eq!(
        NotYetListening::ConnectRefused.category(),
        "connect_refused"
    );
    assert_eq!(NotYetListening::PipeMissing.category(), "pipe_missing");
    assert_eq!(NotYetListening::PipeBusy.category(), "pipe_busy");
    assert_eq!(
        NotYetListening::from_error(&ConnectError::Io(transport_error(ErrorKind::NotFound))),
        Some(MISSING)
    );
    assert_eq!(
        NotYetListening::from_error(&ConnectError::Io(transport_error(
            ErrorKind::ConnectionRefused
        ))),
        Some(REFUSED)
    );
}

/// Each transport's errors read as that transport means them, whichever
/// platform the test runs on.
fn reason(transport: TransportKind, error: std::io::Error) -> Option<NotYetListening> {
    NotYetListening::from_transport_error(&ConnectError::Io(error), transport)
}

#[test]
fn a_missing_or_refused_socket_waits_and_nothing_else_does() {
    let socket = TransportKind::UnixSocket;
    assert_eq!(
        reason(socket, ErrorKind::NotFound.into()),
        Some(NotYetListening::SocketMissing)
    );
    assert_eq!(
        reason(socket, ErrorKind::ConnectionRefused.into()),
        Some(NotYetListening::ConnectRefused)
    );
    assert_eq!(reason(socket, ErrorKind::PermissionDenied.into()), None);
}

#[test]
fn a_missing_or_busy_pipe_waits_and_nothing_else_does() {
    let pipe = TransportKind::NamedPipe;
    let raw = std::io::Error::from_raw_os_error;
    assert_eq!(reason(pipe, raw(2)), Some(NotYetListening::PipeMissing));
    assert_eq!(reason(pipe, raw(231)), Some(NotYetListening::PipeBusy));
    // Access denied, as another user's pipe or a token the descriptor
    // refuses gives, will not mend by waiting.
    assert_eq!(reason(pipe, raw(5)), None);
    // A refused connect is a socket's failure; a pipe never gives it.
    assert_eq!(reason(pipe, ErrorKind::ConnectionRefused.into()), None);
}

#[test]
fn a_server_user_mismatch_is_never_waited_out() {
    for transport in [TransportKind::UnixSocket, TransportKind::NamedPipe] {
        assert_eq!(
            NotYetListening::from_transport_error(
                &ConnectError::ServerUserMismatch(ServerUserMismatch::Unreadable),
                transport
            ),
            None
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_wait_that_gives_up_reports_its_attempts_and_time() {
    let seen = wait_through(&WAIT, &[]).await;
    assert_eq!(ended(&seen), ended_as(WaitOutcome::GaveUp, 10, 500));
}

#[tokio::test(start_paused = true)]
async fn a_wait_ended_by_a_failure_it_cannot_mend_reports_it() {
    let seen = wait_through(
        &WAIT,
        &[
            Scripted::Fails(ErrorKind::NotFound),
            Scripted::Fails(ErrorKind::PermissionDenied),
        ],
    )
    .await;
    assert_eq!(ended(&seen), ended_as(WaitOutcome::Failed, 2, 10));
}

#[tokio::test(start_paused = true)]
async fn no_wait_is_reported_when_the_first_attempt_settles_it() {
    for script in [
        Scripted::Connects,
        Scripted::Fails(ErrorKind::PermissionDenied),
    ] {
        let seen = wait_through(&WAIT, &[script]).await;
        assert_eq!(seen.events, vec![], "{script:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_wait_dropped_part_way_reports_itself_cancelled_with_its_attempts() {
    let mut events = Vec::new();
    let mut attempts = 0_usize;
    let cut_short = tokio::time::timeout(
        Duration::from_millis(35),
        wait_for_daemon_reporting(
            &WAIT,
            |event| events.push(event),
            || {
                attempts += 1;
                assert!(attempts <= MOST_ATTEMPTS, "the wait never ends");
                scripted(Scripted::Fails(ErrorKind::NotFound))
            },
        ),
    )
    .await;
    assert!(cut_short.is_err());
    // Attempts at 0, 10 and 30 ms; dropped at 35.
    assert_eq!(
        events,
        vec![
            WaitEvent::Started(MISSING),
            WaitEvent::Ended(WaitEnded {
                outcome: WaitOutcome::Cancelled,
                attempts: 3,
                waited: Duration::from_millis(35),
            }),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_bound_past_the_clock_waits_without_a_bound() {
    let wait = DaemonWait {
        give_up_after: Duration::MAX,
        ..WAIT
    };
    let mut script = vec![Scripted::Fails(ErrorKind::NotFound); 20];
    script.push(Scripted::Connects);
    let seen = wait_through(&wait, &script).await;
    assert!(seen.outcome.is_ok(), "{:?}", seen.outcome);
    assert_eq!(seen.attempts_at.len(), 21);
}

#[tokio::test(start_paused = true)]
async fn a_zero_pause_is_taken_as_the_least_pause_so_the_wait_never_spins() {
    let wait = DaemonWait {
        first_pause: Duration::ZERO,
        longest_pause: Duration::ZERO,
        give_up_after: Duration::from_millis(20),
    };
    let seen = wait_through(&wait, &[]).await;
    let least = tfii_client::daemon_wait::LEAST_PAUSE;
    let expected_attempts = 20 / least.as_millis() + 1;
    assert_eq!(seen.attempts_at.len() as u128, expected_attempts);
    assert_eq!(seen.attempts_at[1], least);
}

#[tokio::test(start_paused = true)]
async fn a_first_pause_longer_than_the_longest_is_capped_at_the_longest() {
    let wait = DaemonWait {
        first_pause: Duration::from_millis(100),
        longest_pause: Duration::from_millis(10),
        give_up_after: Duration::from_millis(35),
    };
    let seen = wait_through(&wait, &[]).await;
    assert_eq!(seen.attempts_at, milliseconds(&[0, 10, 20, 30, 35]));
}

/// Runs the busy pipe wait over `script`, one raw Win32 error per attempt
/// (`None` connects); past its end every attempt finds the pipe busy.
async fn busy_wait_through(
    transport: TransportKind,
    script: &[Option<i32>],
) -> (Vec<Duration>, Result<(), ConnectError>) {
    let started = Instant::now();
    let mut script: VecDeque<Option<i32>> = script.iter().copied().collect();
    let mut attempts_at = Vec::new();
    let outcome = wait_out_busy_pipe(&BUSY_PIPE_WAIT, transport, || {
        attempts_at.push(started.elapsed());
        assert!(attempts_at.len() <= MOST_ATTEMPTS, "the wait never ends");
        std::future::ready(match script.pop_front().unwrap_or(Some(231)) {
            None => Ok(()),
            Some(code) => Err(ConnectError::Io(std::io::Error::from_raw_os_error(code))),
        })
    })
    .await;
    (attempts_at, outcome)
}

#[tokio::test(start_paused = true)]
async fn a_consumer_waits_out_a_pipe_busy_for_a_moment() {
    let (attempts_at, outcome) =
        busy_wait_through(TransportKind::NamedPipe, &[Some(231), Some(231), None]).await;
    assert!(outcome.is_ok(), "{outcome:?}");
    assert_eq!(attempts_at, milliseconds(&[0, 5, 15]));
}

#[tokio::test(start_paused = true)]
async fn a_consumer_does_not_wait_for_a_missing_pipe_or_anything_else() {
    for code in [2, 5] {
        let (attempts_at, outcome) =
            busy_wait_through(TransportKind::NamedPipe, &[Some(231), Some(code)]).await;
        assert!(
            matches!(&outcome, Err(ConnectError::Io(error)) if error.raw_os_error() == Some(code)),
            "{code}: {outcome:?}"
        );
        assert_eq!(attempts_at, milliseconds(&[0, 5]), "{code}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_pipe_busy_past_the_bound_is_given_up_on() {
    let started = Instant::now();
    let (_, outcome) = busy_wait_through(TransportKind::NamedPipe, &[]).await;
    assert!(
        matches!(&outcome, Err(ConnectError::Io(error)) if error.raw_os_error() == Some(231)),
        "{outcome:?}"
    );
    assert_eq!(started.elapsed(), BUSY_PIPE_WAIT.give_up_after);
}

#[tokio::test(start_paused = true)]
async fn a_socket_is_tried_once_by_a_consumer() {
    let started = Instant::now();
    let mut attempts = 0_u32;
    let outcome = wait_out_busy_pipe(&BUSY_PIPE_WAIT, TransportKind::UnixSocket, || {
        attempts += 1;
        std::future::ready(Err::<(), _>(ConnectError::Io(
            ErrorKind::ConnectionRefused.into(),
        )))
    })
    .await;
    assert!(outcome.is_err());
    assert_eq!(attempts, 1);
    assert_eq!(started.elapsed(), Duration::ZERO);
}
