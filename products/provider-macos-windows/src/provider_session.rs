//! The provider's session with the daemon (section 5), and the loop that
//! drives the provider's logic beside it.
//!
//! Two threads share the work. The provider's logic runs on the thread that
//! owns the platform: on macOS the main thread, whose run loop delivers the
//! Accessibility observers' notifications and keeps the workspace's list of
//! running applications current. The session runs on the async runtime's
//! thread, which owns the socket. They meet through two bounded queues: what
//! the logic publishes and its focus answers go one way, focus requests the
//! other, and the session wakes the logic's thread whenever it hands it one.
//!
//! The logic's thread never waits on the session. When the outgoing queue is
//! full the daemon has stopped reading, so the logic stops, counted and
//! logged; the session sees it stop, even mid write, and ends, and the
//! process exits for `launchd` to start afresh.
//!
//! Every focus request is answered by its deadline, whatever the logic's
//! thread is doing. The logic claims a request when it starts the focus;
//! one still unclaimed at its deadline, as behind one message stuck in a
//! slow application, the session claims and answers `timed_out` itself, and
//! the logic, finding it claimed, never performs it.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError, sync_channel};
use std::time::Instant;

use tfii_client::{
    ClientError, DaemonEndpoint, DaemonWait, FocusRequest, ProviderClient, ProviderHello,
    SendError, WaitEvent,
};
use tfii_protocol::generated::{FocusFailure, FocusOutcome};
use tokio::sync::{mpsc, oneshot};

use crate::observability::{
    ProviderCounters, category, daemon_wait_ended_line, focus_line, started_line, status_line,
    waiting_for_daemon_line,
};
use crate::provider_values::{
    DAEMON_WAIT, FOCUS_ANSWER_BUDGET, FOCUS_QUEUE_BOUND, INSTANCE_LABEL, OUTGOING_QUEUE_BOUND,
    PROVIDER_DISPLAY_NAME, PROVIDER_ID,
};
use crate::publishing_rule::{constant_text, window_kind_declaration};
use crate::window_provider::{Outgoing, WindowProvider, focus_timed_out};
use crate::window_system::{ProviderWaker, WindowSystem};

/// A message from the provider's logic to the session.
#[derive(Debug, Clone)]
pub enum EngineMessage {
    Publish(Outgoing),
    FocusAnswer(FocusRequest, FocusOutcome),
}

/// Taken once, by whichever side answers a focus request: the logic when it
/// starts the focus, or the session at the answer's deadline.
#[derive(Clone, Default)]
struct FocusClaim(Arc<AtomicBool>);

impl FocusClaim {
    /// True for the one side that claims it first.
    fn take(&self) -> bool {
        !self.0.swap(true, Ordering::AcqRel)
    }

    fn taken(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// A focus request with the deadline for its answer, counted from the moment
/// the session received it.
struct ReceivedFocus {
    request: FocusRequest,
    deadline: Instant,
    claim: FocusClaim,
}

/// The session's ends of the queues. Dropping it, as when the session ends
/// or is cancelled, closes the focus queue and wakes the logic's thread, so
/// the logic stops at once rather than at its next deadline.
pub struct SessionLink {
    outgoing: mpsc::Receiver<EngineMessage>,
    focus_requests: Option<SyncSender<ReceivedFocus>>,
    /// Requests handed to the logic and not yet claimed, earliest deadline
    /// first: no more than the focus queue holds and the one in hand.
    unclaimed: VecDeque<ReceivedFocus>,
    /// What the session gave up, for the logic's thread to count and log.
    session_counts: Arc<SessionCounts>,
    /// The client's dropped focus requests as last seen.
    dropped_seen: u64,
    /// Completes when the logic's thread stops.
    engine_stopped: oneshot::Receiver<()>,
    waker: Arc<dyn ProviderWaker>,
}

impl SessionLink {
    /// Hands a focus request to the logic's thread and wakes it, keeping it
    /// to answer at its deadline if the logic has not claimed it by then. A
    /// request that finds the queue full is given back, to be answered at
    /// once, and counted.
    fn forward(&mut self, request: FocusRequest) -> Result<(), FocusRequest> {
        let Some(focus_requests) = &self.focus_requests else {
            return Err(request);
        };
        self.unclaimed.retain(|kept| !kept.claim.taken());
        let deadline = Instant::now() + FOCUS_ANSWER_BUDGET;
        let claim = FocusClaim::default();
        let received = ReceivedFocus {
            request: request.clone(),
            deadline,
            claim: claim.clone(),
        };
        let forwarded = match focus_requests.try_send(received) {
            Ok(()) => {
                self.unclaimed.push_back(ReceivedFocus {
                    request,
                    deadline,
                    claim,
                });
                Ok(())
            }
            Err(TrySendError::Full(refused)) => {
                self.session_counts
                    .focus_queue_full
                    .fetch_add(1, Ordering::Relaxed);
                Err(refused.request)
            }
            Err(TrySendError::Disconnected(refused)) => Err(refused.request),
        };
        self.waker.wake();
        forwarded
    }

    /// The earliest deadline of a request still unclaimed.
    fn next_deadline(&self) -> Option<Instant> {
        self.unclaimed.front().map(|earliest| earliest.deadline)
    }

    /// Claims every request whose deadline has passed and that the logic has
    /// not, and answers each `timed_out`. The logic counts and logs them when
    /// it finds them claimed.
    fn expire(&mut self, now: Instant) -> Vec<EngineMessage> {
        let mut answers = Vec::new();
        while let Some(earliest) = self.unclaimed.front() {
            if earliest.deadline > now {
                break;
            }
            if let Some(expired) = self.unclaimed.pop_front()
                && expired.claim.take()
            {
                answers.push(EngineMessage::FocusAnswer(
                    expired.request,
                    focus_timed_out(),
                ));
            }
        }
        answers
    }
}

impl SessionLink {
    /// Takes the client's running total of dropped focus requests, handing
    /// any rise to the logic's thread, which counts and logs it, so a dropped
    /// request is never silent (datum 0.15).
    fn note_dropped(&mut self, total: u64) {
        let rise = total.saturating_sub(self.dropped_seen);
        if rise == 0 {
            return;
        }
        self.dropped_seen = total;
        self.session_counts
            .focus_requests_dropped
            .fetch_add(rise, Ordering::Relaxed);
        self.waker.wake();
    }
}

impl Drop for SessionLink {
    fn drop(&mut self) {
        // The sender goes first, so the woken thread finds the queue closed.
        drop(self.focus_requests.take());
        self.waker.wake();
    }
}

/// Requests the session gave up on its own, for the logic's thread to take
/// into its counts and log.
#[derive(Default)]
struct SessionCounts {
    /// Answered busy because the focus queue was full.
    focus_queue_full: AtomicU64,
    /// Dropped by the client's reader before the session could take them.
    focus_requests_dropped: AtomicU64,
}

impl SessionCounts {
    fn take_dropped(&self) -> u64 {
        self.focus_requests_dropped.swap(0, Ordering::Relaxed)
    }
}

/// The logic's ends of the queues. Dropping it tells the session the logic
/// has stopped.
pub struct EngineLink {
    outgoing: mpsc::Sender<EngineMessage>,
    focus_requests: Receiver<ReceivedFocus>,
    session_counts: Arc<SessionCounts>,
    _running: oneshot::Sender<()>,
}

/// Both links, joined by bounded queues.
#[must_use]
pub fn link_pair(waker: Arc<dyn ProviderWaker>) -> (SessionLink, EngineLink) {
    let (outgoing_sender, outgoing_receiver) = mpsc::channel(OUTGOING_QUEUE_BOUND);
    let (focus_sender, focus_receiver) = sync_channel(FOCUS_QUEUE_BOUND);
    let (running, engine_stopped) = oneshot::channel();
    let session_counts = Arc::new(SessionCounts::default());
    (
        SessionLink {
            outgoing: outgoing_receiver,
            focus_requests: Some(focus_sender),
            unclaimed: VecDeque::new(),
            session_counts: Arc::clone(&session_counts),
            dropped_seen: 0,
            engine_stopped,
            waker,
        },
        EngineLink {
            outgoing: outgoing_sender,
            focus_requests: focus_receiver,
            session_counts,
            _running: running,
        },
    )
}

/// The provider's hello (section 5): its id, one kind with session
/// continuity, and that it can focus.
#[must_use]
pub fn provider_hello() -> ProviderHello {
    ProviderHello {
        provider_id: constant_text(PROVIDER_ID),
        display_name: constant_text(PROVIDER_DISPLAY_NAME),
        instance_label: constant_text(INSTANCE_LABEL),
        kinds: vec![window_kind_declaration()],
        can_focus: true,
    }
}

/// Why the session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEnd {
    /// The daemon could not be reached: it was still not listening when the
    /// wait for it gave up, or the connect failed in a way waiting cannot
    /// mend.
    DaemonUnreachable,
    /// The daemon refused the hello.
    HelloRefused,
    /// The daemon closed the connection.
    ConnectionEnded,
    /// A message could not be written.
    SendFailed,
    /// The provider's logic stopped.
    EngineStopped,
    /// The process was asked to stop, and said goodbye.
    Terminated,
}

impl SessionEnd {
    /// The category for the session ended line.
    #[must_use]
    pub const fn category(self) -> &'static str {
        match self {
            Self::DaemonUnreachable => "daemon_unreachable",
            Self::HelloRefused => "hello_refused",
            Self::ConnectionEnded => "connection_ended",
            Self::SendFailed => "send_failed",
            Self::EngineStopped => "engine_stopped",
            Self::Terminated => "terminated",
        }
    }
}

/// Runs one session: hello, then whatever the logic publishes and the
/// daemon's focus requests, until either side ends. A refused hello ends it
/// at once, sending nothing more (section 5).
pub async fn serve_session(endpoint: &DaemonEndpoint, link: SessionLink) -> SessionEnd {
    serve_session_until(endpoint, link, std::future::pending()).await
}

/// As [`serve_session`], ending with a goodbye when `shutdown` completes, as
/// when the process is asked to stop. It waits for a daemon not yet
/// listening as [`DAEMON_WAIT`] says, writing the line that says so to
/// standard error, as the executable writes every line.
pub async fn serve_session_until(
    endpoint: &DaemonEndpoint,
    link: SessionLink,
    shutdown: impl std::future::Future<Output = ()>,
) -> SessionEnd {
    serve_session_waiting(endpoint, link, shutdown, &DAEMON_WAIT, |line| {
        eprintln!("{line}");
    })
    .await
}

/// As [`serve_session_until`], waiting for the daemon as `wait` says and
/// writing the one line that says it is waiting through `write_line`.
/// Asked to stop, or the logic stopping, ends the wait at once.
pub async fn serve_session_waiting(
    endpoint: &DaemonEndpoint,
    mut link: SessionLink,
    shutdown: impl std::future::Future<Output = ()>,
    wait: &DaemonWait,
    mut write_line: impl FnMut(String),
) -> SessionEnd {
    let mut shutdown = std::pin::pin!(shutdown);
    let hello = provider_hello();
    let say_waiting = |event: WaitEvent| match event {
        WaitEvent::Started(reason) => {
            write_line(waiting_for_daemon_line(
                reason.category(),
                wait.give_up_after,
            ));
        }
        WaitEvent::Ended(ended) => write_line(daemon_wait_ended_line(&ended)),
    };
    let connected = tokio::select! {
        connected = ProviderClient::connect_waiting(endpoint, &hello, wait, say_waiting) => connected,
        () = &mut shutdown => return SessionEnd::Terminated,
        _ = &mut link.engine_stopped => return SessionEnd::EngineStopped,
    };
    let mut client = match connected {
        Ok(client) => client,
        Err(ClientError::Connect(_)) => return SessionEnd::DaemonUnreachable,
        Err(ClientError::Hello(_) | ClientError::WrongGrant) => return SessionEnd::HelloRefused,
    };
    loop {
        link.note_dropped(client.counters().dropped_requests());
        let next_deadline = link.next_deadline();
        let messages = tokio::select! {
            () = &mut shutdown => {
                client.goodbye().await;
                return SessionEnd::Terminated;
            }
            _ = &mut link.engine_stopped => return SessionEnd::EngineStopped,
            () = reached(next_deadline) => link.expire(Instant::now()),
            message = link.outgoing.recv() => {
                let Some(message) = message else {
                    return SessionEnd::EngineStopped;
                };
                vec![message]
            }
            request = client.next_focus_request() => {
                let Some(request) = request else {
                    return SessionEnd::ConnectionEnded;
                };
                let Err(request) = link.forward(request) else {
                    continue;
                };
                // Answered rather than dropped, so the consumer learns at
                // once instead of at the daemon's timeout (WR11).
                let busy = FocusOutcome::Failed {
                    detail: Some(constant_text("the window provider is busy")),
                    reason: FocusFailure::ProviderUnavailable,
                };
                vec![EngineMessage::FocusAnswer(request, busy)]
            }
        };
        for message in messages {
            // A write the daemon never reads must not hold the session once
            // the logic has stopped.
            let sent = tokio::select! {
                sent = send(&mut client, message) => sent,
                _ = &mut link.engine_stopped => return SessionEnd::EngineStopped,
            };
            if sent.is_err() {
                return SessionEnd::SendFailed;
            }
        }
    }
}

/// Completes at `deadline`, or never when there is none.
async fn reached(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)).await,
        None => std::future::pending().await,
    }
}

async fn send(client: &mut ProviderClient, message: EngineMessage) -> Result<(), SendError> {
    match message {
        EngineMessage::Publish(Outgoing::Status(status)) => client.send_status(status).await,
        EngineMessage::Publish(Outgoing::Snapshot(things)) => client.send_snapshot(things).await,
        EngineMessage::Publish(Outgoing::Changes(changes)) => client.send_changes(changes).await,
        EngineMessage::FocusAnswer(request, outcome) => {
            client.answer_focus(&request, outcome).await
        }
    }
}

/// The session has gone, or stopped taking messages.
struct SessionGone;

/// The logic's side of one session: its link, the focus request in hand, and
/// where lines go.
struct EngineSide<'driver> {
    link: &'driver EngineLink,
    /// One request taken from the queue to see whether a focus waits; the
    /// queue keeps its bound because no more than one is taken this way.
    in_hand: Option<ReceivedFocus>,
    session_closed: bool,
    write_line: &'driver mut dyn FnMut(String),
    /// The counts as last written.
    counts_written: ProviderCounters,
}

impl EngineSide<'_> {
    /// Whether a focus request waits, taking at most one from the queue.
    fn focus_waiting(&mut self) -> bool {
        if self.in_hand.is_none() {
            match self.link.focus_requests.try_recv() {
                Ok(received) => self.in_hand = Some(received),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.session_closed = true,
            }
        }
        self.in_hand.is_some() || self.session_closed
    }

    /// Answers every waiting focus, each by its own deadline. One the
    /// session has already answered at its deadline is only counted and
    /// logged, never performed.
    fn answer_focuses<System: WindowSystem>(
        &mut self,
        provider: &mut WindowProvider<System>,
    ) -> Result<(), SessionGone> {
        while self.focus_waiting() {
            let Some(received) = self.in_hand.take() else {
                return Err(SessionGone);
            };
            if !received.claim.take() {
                provider.count(category::FOCUS_TIMED_OUT, 1);
                (self.write_line)(focus_line(&focus_timed_out()));
                continue;
            }
            let outcome = provider.focus_before(&received.request.local_id, received.deadline);
            (self.write_line)(focus_line(&outcome));
            self.send(
                provider,
                EngineMessage::FocusAnswer(received.request, outcome),
            )?;
        }
        Ok(())
    }

    /// Queues one message for the session without waiting. A full queue
    /// means the daemon has stopped reading: counted, logged, and the end.
    fn send<System: WindowSystem>(
        &mut self,
        provider: &mut WindowProvider<System>,
        message: EngineMessage,
    ) -> Result<(), SessionGone> {
        match self.link.outgoing.try_send(message) {
            Ok(()) => Ok(()),
            Err(mpsc::error::TrySendError::Full(_)) => {
                provider.count(category::OUTGOING_QUEUE_FULL, 1);
                self.write_counts(provider.counters());
                Err(SessionGone)
            }
            Err(mpsc::error::TrySendError::Closed(_)) => Err(SessionGone),
        }
    }

    /// Sends each message, writing a line for each status.
    fn deliver<System: WindowSystem>(
        &mut self,
        provider: &mut WindowProvider<System>,
        outgoing: Vec<Outgoing>,
    ) -> Result<(), SessionGone> {
        for message in outgoing {
            if let Outgoing::Status(status) = &message {
                (self.write_line)(status_line(status));
            }
            self.send(provider, EngineMessage::Publish(message))?;
        }
        Ok(())
    }

    /// Takes what the session gave up into the counts, then writes the
    /// counts when something urgent changed, or after a resync when anything
    /// but routine work did.
    fn report_counts<System: WindowSystem>(&mut self, provider: &mut WindowProvider<System>) {
        let counts = &self.link.session_counts;
        provider.count(
            category::FOCUS_QUEUE_FULL,
            counts.focus_queue_full.swap(0, Ordering::Relaxed),
        );
        provider.count(category::FOCUS_REQUESTS_DROPPED, counts.take_dropped());
        let counts = provider.counters();
        let urgent = counts.changed_in(&self.counts_written, &category::URGENT);
        let resynced = counts.changed_in(&self.counts_written, &[category::RESYNCS])
            && counts.changed_apart_from(&self.counts_written, &category::ROUTINE);
        if urgent || resynced {
            self.write_counts(counts);
        }
    }

    fn write_counts(&mut self, counts: &ProviderCounters) {
        (self.write_line)(counts.line());
        self.counts_written = counts.clone();
    }
}

/// Drives the provider's logic on this thread until the session ends,
/// writing each structured line through `write_line`: its start, each
/// status, each focus by result, and its counts when they matter. Focus
/// requests come first, in their own step, and reads stop between
/// applications, and between one window's messages and the next, whenever
/// one waits.
pub fn drive_provider<System: WindowSystem>(
    mut provider: WindowProvider<System>,
    link: EngineLink,
    write_line: &mut dyn FnMut(String),
) {
    write_line(started_line(provider.system_mut().accessibility_trusted()));
    let mut side = EngineSide {
        link: &link,
        in_hand: None,
        session_closed: false,
        counts_written: provider.counters().clone(),
        write_line,
    };
    let _ = serve_engine(&mut provider, &mut side);
    // Dropping the link tells the session the logic has stopped.
    drop(link);
}

fn serve_engine<System: WindowSystem>(
    provider: &mut WindowProvider<System>,
    side: &mut EngineSide<'_>,
) -> Result<(), SessionGone> {
    let started = provider.start(Instant::now());
    side.deliver(provider, started)?;
    loop {
        let timeout = provider.next_wake(Instant::now());
        let signals = provider.system_mut().wait_for_signals(timeout);
        provider.note_signals(signals, Instant::now());
        side.answer_focuses(provider)?;
        let due = provider.due_work_until(Instant::now(), &mut || side.focus_waiting());
        side.deliver(provider, due)?;
        side.report_counts(provider);
        if side.session_closed && side.in_hand.is_none() {
            return Err(SessionGone);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoWaker;

    impl ProviderWaker for NoWaker {
        fn wake(&self) {}
    }

    #[test]
    fn only_a_rise_in_the_client_s_dropped_requests_is_handed_on_once() {
        let (mut session_link, engine_link) = link_pair(Arc::new(NoWaker));
        for total in [0, 3, 3, 5] {
            session_link.note_dropped(total);
        }
        assert_eq!(engine_link.session_counts.take_dropped(), 5);
        session_link.note_dropped(5);
        assert_eq!(engine_link.session_counts.take_dropped(), 0);
    }
}
