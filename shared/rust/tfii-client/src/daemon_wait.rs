//! Waiting for the daemon to start listening (TRANSPORT.md, section 3).
//!
//! A provider started beside the daemon, as both `LaunchAgent`s are at
//! login, can try to connect before the daemon has bound its socket, or on
//! Windows created its pipe. A refused connect, or a busy pipe, looks the
//! same as no daemon at all, so the connect is tried again with bounded
//! exponential backoff rather than given up at the first refusal. Only the
//! connect is retried: once connected, whatever the daemon answers to the
//! hello is final, so a refused hello is never tried again. The values
//! belong to the product that waits, which passes them in.
//!
//! A consumer does not wait for a daemon that is not there, but on Windows
//! it waits out a pipe that is busy for a moment, between one client's
//! connect and the daemon's next instance, within [`BUSY_PIPE_WAIT`]
//! (TRANSPORT.md, section 1, Windows, step 4).

use std::future::Future;
use std::io::ErrorKind;
use std::time::Duration;

use tokio::time::Instant;

use crate::endpoint::DaemonEndpoint;
use crate::named_pipe::{OpenFailure, open_failure};
use crate::transport::{ConnectError, TransportStream, connect};

/// The shortest pause between two connects, whatever a [`DaemonWait`]
/// says: a zero pause would try again at once, for ever, and spin.
pub const LEAST_PAUSE: Duration = Duration::from_millis(1);

/// How long to wait for the daemon, and how often to look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DaemonWait {
    /// The pause after the first failed connect. Each later pause doubles.
    /// Taken as [`LEAST_PAUSE`] when shorter.
    pub first_pause: Duration,
    /// The longest pause between two connects. Taken as [`LEAST_PAUSE`] when
    /// shorter.
    pub longest_pause: Duration,
    /// How long after the first connect the wait gives up, ending with the
    /// last connect's error. A bound past what the clock can hold, such as
    /// `Duration::MAX`, is no bound.
    pub give_up_after: Duration,
}

/// Why a connect found no daemon listening yet: the failures that mean the
/// daemon may still be starting, and the only ones the wait retries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotYetListening {
    /// No socket at the path yet: the daemon has not bound it.
    SocketMissing,
    /// A socket with nothing accepting on it: one left by a daemon that
    /// ended, or a listen queue full under a flood (TRANSPORT.md, section 3).
    ConnectRefused,
    /// On Windows, no pipe of the name yet: the daemon has not created it,
    /// or has ended and Windows removed the name with its last instance.
    PipeMissing,
    /// On Windows, every instance of the pipe is connected to another client
    /// for the moment, as a full listen queue is on macOS (TRANSPORT.md,
    /// section 1, Windows, step 4).
    PipeBusy,
}

/// The transport a connect failure came from, which says what its error
/// means: the same code means different things to a socket and a pipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportKind {
    UnixSocket,
    NamedPipe,
}

impl TransportKind {
    /// This platform's transport.
    #[cfg(unix)]
    pub const CURRENT: Self = Self::UnixSocket;
    /// This platform's transport.
    #[cfg(windows)]
    pub const CURRENT: Self = Self::NamedPipe;
}

impl NotYetListening {
    /// The failure's category, for a structured line.
    #[must_use]
    pub const fn category(self) -> &'static str {
        match self {
            Self::SocketMissing => "socket_missing",
            Self::ConnectRefused => "connect_refused",
            Self::PipeMissing => "pipe_missing",
            Self::PipeBusy => "pipe_busy",
        }
    }

    /// Whether `error`, from this platform's transport, means the daemon is
    /// not listening yet. Any other failure, such as a socket the user may
    /// not open or a pipe held by another user, will not mend by waiting, so
    /// it is not retried.
    #[must_use]
    pub fn from_error(error: &ConnectError) -> Option<Self> {
        Self::from_transport_error(error, TransportKind::CURRENT)
    }

    /// As [`NotYetListening::from_error`], for a failure from `transport`.
    #[must_use]
    pub fn from_transport_error(error: &ConnectError, transport: TransportKind) -> Option<Self> {
        let ConnectError::Io(io_error) = error else {
            return None;
        };
        match transport {
            TransportKind::UnixSocket => match io_error.kind() {
                ErrorKind::NotFound => Some(Self::SocketMissing),
                ErrorKind::ConnectionRefused => Some(Self::ConnectRefused),
                _ => None,
            },
            TransportKind::NamedPipe => match open_failure(io_error) {
                OpenFailure::Missing => Some(Self::PipeMissing),
                OpenFailure::Busy => Some(Self::PipeBusy),
                OpenFailure::Other => None,
            },
        }
    }
}

/// What the wait reports: that it started, and how it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitEvent {
    /// The first attempt found no daemon listening, so the wait begins.
    Started(NotYetListening),
    /// The wait that started has ended. Reported once, and only after
    /// [`WaitEvent::Started`].
    Ended(WaitEnded),
}

/// How a wait ended, with what it cost, so retries are counted and surfaced
/// rather than silent (datum 0.15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitEnded {
    pub outcome: WaitOutcome,
    /// Every connect tried, the first included.
    pub attempts: u32,
    /// From the first connect to the end.
    pub waited: Duration,
}

/// How a wait that started ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitOutcome {
    /// A connect succeeded.
    Connected,
    /// The bound passed with no daemon listening.
    GaveUp,
    /// A connect failed in a way waiting cannot mend.
    Failed,
    /// The wait was dropped before it ended, as when the caller is asked to
    /// stop.
    Cancelled,
}

impl WaitOutcome {
    /// The outcome's category, for a structured line.
    #[must_use]
    pub const fn category(self) -> &'static str {
        match self {
            Self::Connected => "connected",
            Self::GaveUp => "gave_up",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

/// Runs `attempt` until it connects, fails other than by finding no daemon
/// listening, or the wait's bound passes, pausing between attempts as `wait`
/// says. `on_waiting` is called once, with the reason, when the first
/// attempt finds no daemon listening, so the caller can say once that it is
/// waiting and why (datum 0.15), and never once per attempt. To hear how
/// the wait ended as well, use [`wait_for_daemon_reporting`].
///
/// # Errors
///
/// The first error that is not [`NotYetListening`], or the last one when
/// the bound passes.
pub async fn wait_for_daemon<Connected, Attempt, AttemptFuture>(
    wait: &DaemonWait,
    on_waiting: impl FnOnce(NotYetListening),
    attempt: Attempt,
) -> Result<Connected, ConnectError>
where
    Attempt: FnMut() -> AttemptFuture,
    AttemptFuture: Future<Output = Result<Connected, ConnectError>>,
{
    let mut on_waiting = Some(on_waiting);
    wait_for_daemon_reporting(
        wait,
        |event| {
            if let (WaitEvent::Started(reason), Some(say_waiting)) = (event, on_waiting.take()) {
                say_waiting(reason);
            }
        },
        attempt,
    )
    .await
}

/// As [`wait_for_daemon`], reporting through `on_event` when the wait
/// starts and, once, how it ended: connected, given up, failed, or
/// cancelled when the wait is dropped part way. Nothing is reported when
/// the first attempt connects or fails in a way waiting cannot mend.
///
/// # Errors
///
/// As [`wait_for_daemon`].
pub async fn wait_for_daemon_reporting<Connected, Attempt, AttemptFuture>(
    wait: &DaemonWait,
    on_event: impl FnMut(WaitEvent),
    attempt: Attempt,
) -> Result<Connected, ConnectError>
where
    Attempt: FnMut() -> AttemptFuture,
    AttemptFuture: Future<Output = Result<Connected, ConnectError>>,
{
    wait_retrying(wait, NotYetListening::from_error, on_event, attempt).await
}

/// How long a consumer waits out a busy pipe: every instance connected for
/// the moment, between one client's connect and the daemon's next instance.
/// Short, since the daemon makes that instance at once.
pub const BUSY_PIPE_WAIT: DaemonWait = DaemonWait {
    first_pause: Duration::from_millis(5),
    longest_pause: Duration::from_millis(50),
    give_up_after: Duration::from_millis(500),
};

/// Runs `attempt` until it connects or fails other than with a busy pipe
/// from `transport`, pausing as `wait` says: a missing pipe or socket, and
/// every other failure, ends it at once. A Unix socket is never busy, so
/// there it is one attempt.
///
/// # Errors
///
/// The first error that is not a busy pipe, or the last one when the bound
/// passes.
pub async fn wait_out_busy_pipe<Connected, Attempt, AttemptFuture>(
    wait: &DaemonWait,
    transport: TransportKind,
    attempt: Attempt,
) -> Result<Connected, ConnectError>
where
    Attempt: FnMut() -> AttemptFuture,
    AttemptFuture: Future<Output = Result<Connected, ConnectError>>,
{
    let busy_only = |error: &ConnectError| {
        NotYetListening::from_transport_error(error, transport)
            .filter(|reason| *reason == NotYetListening::PipeBusy)
    };
    wait_retrying(wait, busy_only, |_| {}, attempt).await
}

/// The wait itself: `retried` says which failures are waited out, and why.
async fn wait_retrying<Connected, Attempt, AttemptFuture>(
    wait: &DaemonWait,
    retried: impl Fn(&ConnectError) -> Option<NotYetListening>,
    on_event: impl FnMut(WaitEvent),
    mut attempt: Attempt,
) -> Result<Connected, ConnectError>
where
    Attempt: FnMut() -> AttemptFuture,
    AttemptFuture: Future<Output = Result<Connected, ConnectError>>,
{
    let mut tally = WaitTally {
        on_event,
        first_attempt: Instant::now(),
        attempts: 0,
        started: false,
        ended: false,
    };
    // A bound past what the clock can hold is no bound: the wait goes on
    // until a connect settles it or the caller drops it.
    let deadline = tally.first_attempt.checked_add(wait.give_up_after);
    let mut pause = wait.first_pause.min(wait.longest_pause).max(LEAST_PAUSE);
    loop {
        tally.attempts = tally.attempts.saturating_add(1);
        let error = match attempt().await {
            Ok(connected) => {
                tally.end(WaitOutcome::Connected);
                return Ok(connected);
            }
            Err(error) => error,
        };
        let Some(reason) = retried(&error) else {
            tally.end(WaitOutcome::Failed);
            return Err(error);
        };
        let now = Instant::now();
        let left = deadline.map(|deadline| deadline.saturating_duration_since(now));
        if left == Some(Duration::ZERO) {
            tally.end(WaitOutcome::GaveUp);
            return Err(error);
        }
        tally.start(reason);
        // The last pause is cut short, so the last attempt falls on the
        // bound rather than up to a whole pause past it.
        tokio::time::sleep(left.map_or(pause, |left| pause.min(left))).await;
        pause = pause
            .saturating_mul(2)
            .min(wait.longest_pause)
            .max(LEAST_PAUSE);
    }
}

/// What a wait has cost, and what it has reported. Dropped before the wait
/// ended, as when the caller stops waiting, it reports the wait cancelled,
/// so even a cut short wait is counted.
struct WaitTally<OnEvent: FnMut(WaitEvent)> {
    on_event: OnEvent,
    first_attempt: Instant,
    attempts: u32,
    started: bool,
    ended: bool,
}

impl<OnEvent: FnMut(WaitEvent)> WaitTally<OnEvent> {
    fn start(&mut self, reason: NotYetListening) {
        if !self.started {
            self.started = true;
            (self.on_event)(WaitEvent::Started(reason));
        }
    }

    /// Reports the end once, and only for a wait that started.
    fn end(&mut self, outcome: WaitOutcome) {
        if self.started && !self.ended {
            self.ended = true;
            let ended = WaitEnded {
                outcome,
                attempts: self.attempts,
                waited: self.first_attempt.elapsed(),
            };
            (self.on_event)(WaitEvent::Ended(ended));
        }
    }
}

impl<OnEvent: FnMut(WaitEvent)> Drop for WaitTally<OnEvent> {
    fn drop(&mut self) {
        self.end(WaitOutcome::Cancelled);
    }
}

/// Connects to the daemon's endpoint, waiting for it as [`wait_for_daemon`]
/// does.
///
/// # Errors
///
/// As [`wait_for_daemon`].
pub async fn connect_waiting(
    endpoint: &DaemonEndpoint,
    wait: &DaemonWait,
    on_waiting: impl FnOnce(NotYetListening),
) -> Result<impl TransportStream, ConnectError> {
    wait_for_daemon(wait, on_waiting, || connect(endpoint)).await
}

/// As [`connect_waiting`], reporting as [`wait_for_daemon_reporting`] does.
///
/// # Errors
///
/// As [`wait_for_daemon`].
pub async fn connect_waiting_reporting(
    endpoint: &DaemonEndpoint,
    wait: &DaemonWait,
    on_event: impl FnMut(WaitEvent),
) -> Result<impl TransportStream, ConnectError> {
    wait_for_daemon_reporting(wait, on_event, || connect(endpoint)).await
}
