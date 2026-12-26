//! Waiting for the daemon to start listening (TRANSPORT.md, section 3).
//!
//! A provider started beside the daemon, as both `LaunchAgent`s are at
//! login, can try to connect before the daemon is listening, so a connect
//! that finds no daemon is tried again rather than given up on.
//!
//! On macOS the wait is woken by the daemon itself: the daemon's socket
//! takes its name only once it is listening, and the wait watches for that
//! change to the socket's directory. The pauses of a [`DaemonWait`] are then
//! only a safety check for a change that was never told, and its bound only
//! an end for a daemon that never comes; neither is how a daemon is met.
//! Windows has no such event for a pipe being created, so there the pauses
//! are the mechanism: the connect is tried again with bounded exponential
//! backoff.
//!
//! Only the connect is retried: once connected, whatever the daemon answers
//! to the hello is final, so a refused hello is never tried again. The
//! values belong to the product that waits, which passes them in.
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

/// The shortest time between two connects when changes wake the wait. The
/// first change after a quiet time is acted on at once; this only stops a
/// directory that changes all the time from keeping the process busy.
const LEAST_BETWEEN_CHANGES: Duration = Duration::from_millis(10);

/// How long to wait for the daemon, and how often to look when nothing says
/// it is ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DaemonWait {
    /// The pause after the first failed connect. Each later pause doubles.
    /// Taken as [`LEAST_PAUSE`] when shorter. A change to the socket's
    /// directory cuts a pause short in [`connect_waiting`] on macOS.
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

/// A wait that ended with no daemon, with what it cost.
///
/// Only this is reported. The datum (0.15) wants a retry said, so that a
/// component that is stuck does not look like one that works. A provider
/// that starts a moment before its daemon and is then connected, or is asked
/// to stop meanwhile, is not stuck: that is a normal start, and a line for
/// each would hide the ones that matter. A wait that fails is always
/// reported, with its reason and every attempt counted, and the wait's bound
/// limits how long it can go unsaid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FailedWait {
    /// Why the wait began: what the first connect found.
    pub reason: NotYetListening,
    pub outcome: WaitOutcome,
    /// Every connect tried, the first included.
    pub attempts: u32,
    /// From the first connect to the end.
    pub waited: Duration,
}

/// How a wait ended with no daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitOutcome {
    /// The bound passed with no daemon listening.
    GaveUp,
    /// A connect failed in a way waiting cannot mend.
    Failed,
}

impl WaitOutcome {
    /// The outcome's category, for a structured line.
    #[must_use]
    pub const fn category(self) -> &'static str {
        match self {
            Self::GaveUp => "gave_up",
            Self::Failed => "failed",
        }
    }
}

/// Runs `attempt` until it connects, fails other than by finding no daemon
/// listening, or the wait's bound passes, pausing between attempts as `wait`
/// says. `on_failed` is called, once, only when a wait that began ends with
/// no daemon (see [`FailedWait`]): not when the wait connects or is dropped,
/// nor when the first attempt fails in a way waiting cannot mend, since then
/// nothing was waited for.
///
/// # Errors
///
/// The first error that is not [`NotYetListening`], or the last one when
/// the bound passes.
pub async fn wait_for_daemon<Connected, Attempt, AttemptFuture>(
    wait: &DaemonWait,
    on_failed: impl FnOnce(FailedWait),
    attempt: Attempt,
) -> Result<Connected, ConnectError>
where
    Attempt: FnMut() -> AttemptFuture,
    AttemptFuture: Future<Output = Result<Connected, ConnectError>>,
{
    let retried = NotYetListening::from_error;
    wait_retrying(wait, retried, on_failed, std::future::pending, attempt).await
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
    wait_retrying(wait, busy_only, |_| {}, std::future::pending, attempt).await
}

/// The wait itself. `retried` says which failures are waited out, and why.
/// `next_change` is called before each attempt and gives a future that ends
/// when the endpoint may have changed since that call, which cuts the pause
/// after the attempt short. Called before the attempt, it cannot miss a
/// daemon that is ready between the attempt and the pause.
async fn wait_retrying<Connected, Change, Attempt, AttemptFuture>(
    wait: &DaemonWait,
    retried: impl Fn(&ConnectError) -> Option<NotYetListening>,
    on_failed: impl FnOnce(FailedWait),
    next_change: impl Fn() -> Change,
    mut attempt: Attempt,
) -> Result<Connected, ConnectError>
where
    Change: Future<Output = ()>,
    Attempt: FnMut() -> AttemptFuture,
    AttemptFuture: Future<Output = Result<Connected, ConnectError>>,
{
    let started = Instant::now();
    // A bound past what the clock can hold is no bound: the wait goes on
    // until a connect settles it or the caller drops it.
    let deadline = started.checked_add(wait.give_up_after);
    let mut pause = wait.first_pause.min(wait.longest_pause).max(LEAST_PAUSE);
    let mut attempts = 0_u32;
    let mut first_reason = None;
    loop {
        let changed = next_change();
        attempts = attempts.saturating_add(1);
        let error = match attempt().await {
            Ok(connected) => return Ok(connected),
            Err(error) => error,
        };
        let now = Instant::now();
        let left = deadline.map(|deadline| deadline.saturating_duration_since(now));
        let reason = retried(&error);
        first_reason = first_reason.or(reason);
        let outcome = if reason.is_none() {
            Some(WaitOutcome::Failed)
        } else if left == Some(Duration::ZERO) {
            Some(WaitOutcome::GaveUp)
        } else {
            None
        };
        if let Some(outcome) = outcome {
            if let Some(reason) = first_reason {
                on_failed(FailedWait {
                    reason,
                    outcome,
                    attempts,
                    waited: started.elapsed(),
                });
            }
            return Err(error);
        }
        // The last pause is cut short, so the last attempt falls on the
        // bound rather than up to a whole pause past it.
        let this_pause = left.map_or(pause, |left| pause.min(left));
        let _ = tokio::time::timeout(this_pause, async {
            changed.await;
            tokio::time::sleep_until(now + LEAST_BETWEEN_CHANGES).await;
        })
        .await;
        pause = pause
            .saturating_mul(2)
            .min(wait.longest_pause)
            .max(LEAST_PAUSE);
    }
}

/// Connects to the daemon's endpoint, waiting for it as [`wait_for_daemon`]
/// does. On macOS a daemon that starts listening wakes the wait at once,
/// and `wait`'s pauses are only the safety check behind that.
///
/// # Errors
///
/// As [`wait_for_daemon`].
pub async fn connect_waiting(
    endpoint: &DaemonEndpoint,
    wait: &DaemonWait,
    on_failed: impl FnOnce(FailedWait),
) -> Result<impl TransportStream, ConnectError> {
    #[cfg(target_os = "macos")]
    let next_change = || crate::directory_watch::next_change(endpoint.socket_directory());
    #[cfg(not(target_os = "macos"))]
    let next_change = std::future::pending;
    let retried = NotYetListening::from_error;
    wait_retrying(wait, retried, on_failed, next_change, || connect(endpoint)).await
}

#[cfg(test)]
mod tests {
    use std::io::ErrorKind;
    use std::time::Duration;

    use tokio::time::Instant;

    use super::{DaemonWait, FailedWait, NotYetListening, WaitOutcome, wait_retrying};
    use crate::transport::ConnectError;

    /// Changes all the time must neither spin the wait nor put off its end.
    #[tokio::test(start_paused = true)]
    async fn changes_all_the_time_are_acted_on_at_a_bounded_rate_until_the_bound() {
        let wait = DaemonWait {
            first_pause: Duration::from_secs(60),
            longest_pause: Duration::from_secs(60),
            give_up_after: Duration::from_millis(55),
        };
        let started = Instant::now();
        let mut looked_at = Vec::new();
        let mut reported = None;
        let outcome = wait_retrying(
            &wait,
            NotYetListening::from_error,
            |failed| reported = Some(failed),
            || std::future::ready(()),
            || {
                looked_at.push(started.elapsed());
                // The clock stands still for a wait that never pauses.
                assert!(looked_at.len() <= 100, "the wait spins");
                std::future::ready(Err::<(), _>(ConnectError::Io(ErrorKind::NotFound.into())))
            },
        )
        .await;
        assert!(outcome.is_err());
        assert_eq!(
            looked_at,
            [0, 10, 20, 30, 40, 50, 55].map(Duration::from_millis)
        );
        // What is missing is a named pipe on Windows and a socket elsewhere.
        let missing = if cfg!(windows) {
            NotYetListening::PipeMissing
        } else {
            NotYetListening::SocketMissing
        };
        assert_eq!(
            reported,
            Some(FailedWait {
                reason: missing,
                outcome: WaitOutcome::GaveUp,
                attempts: 7,
                waited: wait.give_up_after,
            })
        );
    }
}

/// The wait and the directory's changes, one step at a time: each step is
/// taken only once the wait has looked again after the one before.
#[cfg(all(test, target_os = "macos"))]
mod directory_change_tests {
    use std::io::ErrorKind;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::time::Duration;

    use tfii_provider_contract::fixtures::listen_at;
    use tfii_provider_contract::waits::within_backstop;
    use tokio::sync::watch;

    use super::{DaemonWait, NotYetListening, wait_retrying};
    use crate::directory_watch::next_change;
    use crate::endpoint::DaemonEndpoint;
    use crate::transport::{ConnectError, connect};

    /// No pause ends before a test's backstop, so only a change can wake it.
    const ONLY_THE_CHANGE: DaemonWait = DaemonWait {
        first_pause: Duration::from_secs(3600),
        longest_pause: Duration::from_secs(3600),
        give_up_after: Duration::from_secs(7200),
    };

    /// A directory of the test's own, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let directory = std::env::temp_dir().join(format!("t47-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&directory).expect("a scratch directory");
            Self(directory)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The looks a wait has taken so far.
    struct Looks(watch::Receiver<u32>);

    impl Looks {
        /// Waits for look `count`, by when the next change is watched for.
        async fn reach(&mut self, count: u32) {
            within_backstop(
                &format!("a change to wake the wait for look {count}"),
                self.0.wait_for(|taken| *taken >= count),
            )
            .await
            .expect("the wait goes on");
        }
    }

    /// Waits at `socket_path` while `daemon` acts between the looks; the
    /// wait must connect and report nothing.
    async fn assert_met(socket_path: PathBuf, daemon: impl AsyncFnOnce(Looks) -> UnixListener) {
        let endpoint = DaemonEndpoint::at_socket_path(socket_path).expect("a short path");
        let (taken, looks) = watch::channel(0);
        let waiting = wait_retrying(
            &ONLY_THE_CHANGE,
            NotYetListening::from_error,
            |failed| panic!("{failed:?}"),
            || next_change(endpoint.socket_directory()),
            || {
                taken.send_modify(|taken| *taken += 1);
                connect(&endpoint)
            },
        );
        let (connected, _listener) = within_backstop("the wait to connect", async {
            tokio::join!(waiting, daemon(Looks(looks)))
        })
        .await;
        assert!(connected.is_ok(), "{:?}", connected.err());
    }

    /// The daemon is made ready inside the attempt that finds none, after
    /// that attempt has settled on its answer and before the pause begins.
    #[tokio::test]
    async fn a_daemon_ready_between_the_attempt_and_the_pause_is_not_missed() {
        let scratch = Scratch::new("between");
        let ready = scratch.0.join("ready");
        let waiting = wait_retrying(
            &ONLY_THE_CHANGE,
            NotYetListening::from_error,
            |failed| panic!("{failed:?}"),
            || next_change(&scratch.0),
            || {
                std::future::ready(if ready.exists() {
                    Ok(())
                } else {
                    std::fs::write(&ready, b"").expect("written");
                    Err(ConnectError::Io(ErrorKind::NotFound.into()))
                })
            },
        );
        let outcome = within_backstop("the change to wake the wait", waiting).await;
        assert!(outcome.is_ok(), "{outcome:?}");
    }

    /// The first start ever: neither the socket's directory nor those above
    /// it, each made once the wait has seen the one before.
    #[tokio::test]
    async fn directories_made_one_by_one_are_followed_to_the_socket() {
        let scratch = Scratch::new("made");
        let first = scratch.0.join("one");
        let second = first.join("two");
        let socket_path = second.join("s");
        assert_met(socket_path.clone(), async |mut looks| {
            looks.reach(1).await;
            std::fs::create_dir(&first).expect("made");
            looks.reach(2).await;
            std::fs::create_dir(&second).expect("made");
            looks.reach(3).await;
            listen_at(&socket_path)
        })
        .await;
    }

    #[tokio::test]
    async fn a_socket_directory_removed_and_made_again_is_followed() {
        let scratch = Scratch::new("again");
        let directory = scratch.0.join("one");
        let socket_path = directory.join("s");
        std::fs::create_dir(&directory).expect("made");
        assert_met(socket_path.clone(), async |mut looks| {
            looks.reach(1).await;
            std::fs::remove_dir(&directory).expect("removed");
            looks.reach(2).await;
            std::fs::create_dir(&directory).expect("made");
            listen_at(&socket_path)
        })
        .await;
    }

    #[tokio::test]
    async fn directories_removed_from_above_and_made_again_are_followed() {
        let scratch = Scratch::new("above");
        let top = scratch.0.join("one");
        let directory = top.join("two");
        let socket_path = directory.join("s");
        std::fs::create_dir_all(&directory).expect("made");
        drop(listen_at(&socket_path));
        assert_met(socket_path.clone(), async |mut looks| {
            looks.reach(1).await;
            std::fs::remove_dir_all(&top).expect("removed");
            looks.reach(2).await;
            std::fs::create_dir_all(&directory).expect("made");
            listen_at(&socket_path)
        })
        .await;
    }
}
