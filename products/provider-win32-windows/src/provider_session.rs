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

use tfii_client::{DaemonEndpoint, DaemonWait, ProviderClient, ProviderHello, SendError};
use tfii_protocol::generated::{FocusOutcome, LocalId};
use tokio::sync::mpsc::Receiver;

use crate::observability::{
    Counts, category, focus_line, started_line, status_line, write_failed_daemon_wait,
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

/// Why a session ended: the ends every provider shares. This provider ends
/// in all but `EngineStopped`, since its logic runs in the session's own
/// loop rather than on an engine thread.
pub use tfii_provider_support::session_end::SessionEnd;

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
/// writing each line through `write_line`: a wait that failed, the start, each status,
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
    let report_wait = write_failed_daemon_wait(wait.give_up_after, &mut write_line);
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
    let opening = provider.start(now());
    (session.write_line)(started_line(&provider.limitation_categories()));
    if session.send_all(&mut client, opening).await.is_err() {
        return SessionEnd::SendFailed;
    }
    let mut dropped_noted = 0;
    loop {
        let dropped = client.counters().dropped_requests();
        if dropped > dropped_noted {
            provider.count_many(category::FOCUS_REQUESTS_DROPPED, dropped - dropped_noted);
            dropped_noted = dropped;
        }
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
                // From when the request arrived, not from its turn here: one
                // that waited behind another may be past its time already, and
                // is then answered without the window being touched.
                let deadline = request.received_at.into_std() + FOCUS_ANSWER_BUDGET;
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
                let due = provider.due_work(now());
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
    let mut progress = provider.begin_focus(local_id, now(), deadline);
    loop {
        match progress {
            FocusProgress::Answered(outcome) => return outcome,
            FocusProgress::LookAgainAt(when) => {
                if when > deadline {
                    provider.count(category::FOCUS_TIMED_OUT);
                    return timed_out();
                }
                sleep_until(Some(when)).await;
                progress = provider.continue_focus(now());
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
        let noted = now();
        provider.note_signal(first, noted);
        for _ in 1..SIGNAL_CHANNEL_BOUND {
            let Some(signal) = self
                .signals
                .as_mut()
                .and_then(|signals| signals.try_recv().ok())
            else {
                break;
            };
            provider.note_signal(signal, noted);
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

/// The time on the runtime's own clock, which its sleeps go by too, so the
/// two never disagree; it is the system's clock unless a test holds it.
fn now() -> Instant {
    tokio::time::Instant::now().into_std()
}

/// Completes at `when`, or never when there is nothing to wait for.
async fn sleep_until(when: Option<Instant>) {
    match when {
        Some(when) => tokio::time::sleep_until(tokio::time::Instant::from_std(when)).await,
        None => std::future::pending().await,
    }
}
