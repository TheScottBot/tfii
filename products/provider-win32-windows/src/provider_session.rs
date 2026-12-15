//! The provider's session with the daemon (section 5), with the provider's
//! logic run inside it.
//!
//! Unlike the macOS provider, whose Accessibility reads can wait on a slow
//! application and so run on a thread of their own, nothing this provider
//! asks of Win32 waits on another application: `GetWindowTextW` reads a
//! caption the system keeps rather than asking the window, and a minimised
//! window is restored with `ShowWindowAsync`. So one loop serves everything:
//! the daemon's focus requests, the event hook's signals, and whatever falls
//! due. Only the event hook needs a thread of its own, for its message loop,
//! and it hands its signals over through a bounded channel.
//!
//! A focus is answered by its deadline: it waits for confirmation in short
//! sleeps, at most the confirmation wait, which is well inside the daemon's
//! timeout.

use std::future::Future;
use std::time::Instant;

use tfii_client::transport::{ConnectError, SERVER_USER_MISMATCH};
use tfii_client::{
    ClientError, DaemonEndpoint, DaemonWait, ProviderClient, ProviderHello, SendError, WaitEvent,
};
use tfii_protocol::generated::{FocusOutcome, LocalId};
use tokio::sync::mpsc::Receiver;

use crate::observability::{
    Counts, category, daemon_wait_line, focus_line, started_line, status_line,
};
use crate::provider_values::{
    DAEMON_WAIT, FOCUS_ANSWER_BUDGET, INSTANCE_LABEL, PROVIDER_DISPLAY_NAME, PROVIDER_ID,
    SIGNAL_CHANNEL_BOUND,
};
use crate::publishing_rule::{fixed_text, window_kind_declaration};
use crate::window_provider::{FocusProgress, Outgoing, WindowProvider, timed_out};
use crate::window_system::{PlatformSignal, WindowSystem};

/// The provider's hello (section 5): its id, one kind with session
/// continuity, and that it can focus.
#[must_use]
pub fn provider_hello() -> ProviderHello {
    ProviderHello {
        provider_id: fixed_text(PROVIDER_ID),
        display_name: fixed_text(PROVIDER_DISPLAY_NAME),
        instance_label: fixed_text(INSTANCE_LABEL),
        kinds: vec![window_kind_declaration()],
        can_focus: true,
    }
}

/// Why a session ended.
///
/// Parallel by intent to the macOS provider's `SessionEnd`
/// (`products/provider-macos-windows/src/provider_session.rs`), which has
/// one more end, its engine stopping, and one fewer, the Windows client's
/// refusal of another user's pipe, which a Unix socket never gives: the
/// same categories otherwise, kept per product until the follow up item of
/// T11's finding M3 moves both into a shared crate. Change one, change the
/// other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEnd {
    /// The daemon was not listening by the end of the wait, or could not be
    /// reached in a way waiting cannot mend.
    DaemonUnreachable,
    /// The pipe was held by a process that is not the user's, or whose user
    /// could not be read, so nothing was sent (TRANSPORT.md, section 1,
    /// Windows, step 3); its category is the client library's.
    ServerUserMismatch,
    /// The daemon refused the hello.
    HelloRefused,
    /// The daemon closed the connection.
    ConnectionEnded,
    /// A message could not be written.
    SendFailed,
    /// The process was asked to stop, and said goodbye.
    Terminated,
}

impl SessionEnd {
    /// The end of a session whose connection never opened: a daemon that
    /// did not answer, or one that refused the hello.
    #[must_use]
    pub const fn not_connected(failure: &ClientError) -> Self {
        match failure {
            ClientError::Connect(ConnectError::ServerUserMismatch(_)) => Self::ServerUserMismatch,
            ClientError::Connect(ConnectError::Io(_)) => Self::DaemonUnreachable,
            ClientError::Hello(_) | ClientError::WrongGrant => Self::HelloRefused,
        }
    }

    /// The category for the session ended line.
    #[must_use]
    pub const fn category(self) -> &'static str {
        match self {
            Self::Terminated => "terminated",
            Self::ConnectionEnded => "connection_ended",
            Self::DaemonUnreachable => "daemon_unreachable",
            Self::ServerUserMismatch => SERVER_USER_MISMATCH,
            Self::HelloRefused => "hello_refused",
            Self::SendFailed => "send_failed",
        }
    }
}

/// Runs one session until it ends or `shutdown` completes, waiting for the
/// daemon as [`DAEMON_WAIT`] says and writing every line to standard error.
pub async fn serve_session_until<System: WindowSystem>(
    endpoint: &DaemonEndpoint,
    provider: WindowProvider<System>,
    signals: Receiver<PlatformSignal>,
    shutdown: impl Future<Output = ()>,
) -> SessionEnd {
    serve_session_waiting(
        endpoint,
        provider,
        signals,
        shutdown,
        &DAEMON_WAIT,
        |line| eprintln!("{line}"),
    )
    .await
}

/// As [`serve_session_until`], waiting for the daemon as `wait` says and
/// writing each line through `write_line`: the start, the wait, each status,
/// each focus by result, and the counts when they matter. A refused hello
/// ends the session at once, sending nothing more (section 5).
pub async fn serve_session_waiting<System: WindowSystem>(
    endpoint: &DaemonEndpoint,
    mut provider: WindowProvider<System>,
    signals: Receiver<PlatformSignal>,
    shutdown: impl Future<Output = ()>,
    wait: &DaemonWait,
    mut write_line: impl FnMut(String),
) -> SessionEnd {
    let hello = provider_hello();
    let mut shutdown = std::pin::pin!(shutdown);
    let report_wait = |event: WaitEvent| write_line(daemon_wait_line(&event, wait.give_up_after));
    let connected = tokio::select! {
        connected = ProviderClient::connect_waiting(endpoint, &hello, wait, report_wait) => connected,
        () = &mut shutdown => return SessionEnd::Terminated,
    };
    let mut client = match connected {
        Ok(client) => client,
        Err(failure) => return SessionEnd::not_connected(&failure),
    };
    let mut session = Session {
        signals: Some(signals),
        counts_written: Counts::default(),
        write_line: &mut write_line,
    };
    let opening = provider.start(Instant::now());
    (session.write_line)(started_line(&provider.limitation_categories()));
    if session.send_all(&mut client, opening).await.is_err() {
        return SessionEnd::SendFailed;
    }
    loop {
        session.write_counts_if_worth(provider.counts());
        let wake = provider.next_deadline();
        tokio::select! {
            biased;
            () = &mut shutdown => {
                client.goodbye().await;
                return SessionEnd::Terminated;
            }
            request = client.next_focus_request() => {
                let Some(request) = request else {
                    return SessionEnd::ConnectionEnded;
                };
                let deadline = Instant::now() + FOCUS_ANSWER_BUDGET;
                let outcome = focus(&mut provider, &request.local_id, deadline).await;
                (session.write_line)(focus_line(&outcome));
                if client.answer_focus(&request, outcome).await.is_err() {
                    return SessionEnd::SendFailed;
                }
            }
            // Due work before signals, so a storm of signals never holds
            // back reads, updates or the resync: each turn that finds work
            // due does it first.
            () = sleep_until(wake) => {
                let due = provider.due_work(Instant::now());
                if session.send_all(&mut client, due).await.is_err() {
                    return SessionEnd::SendFailed;
                }
            }
            signal = next_signal(&mut session.signals) => {
                session.note_signals(&mut provider, signal);
            }
        }
    }
}

/// Focuses a window, looking again in short sleeps until it is confirmed,
/// refused, or the deadline arrives.
async fn focus<System: WindowSystem>(
    provider: &mut WindowProvider<System>,
    local_id: &LocalId,
    deadline: Instant,
) -> FocusOutcome {
    let mut progress = provider.begin_focus(local_id, Instant::now(), deadline);
    loop {
        match progress {
            FocusProgress::Answered(outcome) => return outcome,
            FocusProgress::LookAgainAt(when) => {
                if when > deadline {
                    provider.count(category::FOCUS_TIMED_OUT);
                    return timed_out();
                }
                sleep_until(Some(when)).await;
                progress = provider.continue_focus(Instant::now());
            }
        }
    }
}

/// The session's own state beside the provider's.
struct Session<'lines, WriteLine: FnMut(String)> {
    /// `None` once the event hook's thread has gone, so the loop stops
    /// waiting on it; the periodic resync still finds every change.
    signals: Option<Receiver<PlatformSignal>>,
    counts_written: Counts,
    write_line: &'lines mut WriteLine,
}

impl<WriteLine: FnMut(String)> Session<'_, WriteLine> {
    /// Notes a signal and the others already waiting, at most a channel's
    /// worth in one turn, or that the channel has closed.
    fn note_signals<System: WindowSystem>(
        &mut self,
        provider: &mut WindowProvider<System>,
        first: Option<PlatformSignal>,
    ) {
        let Some(first) = first else {
            self.signals = None;
            return;
        };
        let now = Instant::now();
        provider.note_signal(first, now);
        for _ in 1..SIGNAL_CHANNEL_BOUND {
            let Some(signal) = self
                .signals
                .as_mut()
                .and_then(|signals| signals.try_recv().ok())
            else {
                break;
            };
            provider.note_signal(signal, now);
        }
    }

    /// Sends each message in order, writing a line for each status.
    async fn send_all(
        &mut self,
        client: &mut ProviderClient,
        outgoing: Vec<Outgoing>,
    ) -> Result<(), SendError> {
        for message in outgoing {
            match message {
                Outgoing::Status(status) => {
                    (self.write_line)(status_line(&status));
                    client.send_status(status).await?;
                }
                Outgoing::Snapshot(things) => client.send_snapshot(things).await?,
                Outgoing::Changes(changes) => client.send_changes(changes).await?,
            }
        }
        Ok(())
    }

    fn write_counts_if_worth(&mut self, counts: &Counts) {
        if counts.worth_a_line_since(&self.counts_written) {
            (self.write_line)(counts.line());
            self.counts_written = counts.clone();
        }
    }
}

/// The next signal, or `None` once the channel has closed; never completes
/// when there is no channel.
async fn next_signal(signals: &mut Option<Receiver<PlatformSignal>>) -> Option<PlatformSignal> {
    match signals {
        Some(receiver) => receiver.recv().await,
        None => std::future::pending().await,
    }
}

/// Completes at `when`, or never when there is nothing to wait for.
async fn sleep_until(when: Option<Instant>) {
    match when {
        Some(when) => tokio::time::sleep_until(tokio::time::Instant::from_std(when)).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use tfii_client::ClientError;
    use tfii_client::connection::CallError;
    use tfii_client::named_pipe::ServerUserMismatch;
    use tfii_client::transport::ConnectError;

    use super::SessionEnd;

    #[test]
    fn a_pipe_held_by_another_user_ends_the_session_by_the_clients_own_category() {
        for mismatch in [
            ServerUserMismatch::AnotherUser,
            ServerUserMismatch::Unreadable,
        ] {
            let failure = ConnectError::ServerUserMismatch(mismatch);
            let category = failure.category();
            let ended = SessionEnd::not_connected(&ClientError::Connect(failure));
            assert_eq!(ended, SessionEnd::ServerUserMismatch);
            assert_eq!(ended.category(), category);
            assert_eq!(ended.category(), "server_user_mismatch");
        }
    }

    #[test]
    fn a_daemon_not_reached_and_a_refused_hello_keep_their_categories() {
        let unreachable = SessionEnd::not_connected(&ClientError::Connect(ConnectError::Io(
            std::io::ErrorKind::NotFound.into(),
        )));
        assert_eq!(unreachable.category(), "daemon_unreachable");
        let refused = SessionEnd::not_connected(&ClientError::Hello(CallError::TimedOut));
        assert_eq!(refused.category(), "hello_refused");
    }
}
