//! One protocol connection, shared by the consumer and provider clients. A
//! reader task reads bounded lines, decodes each with the codec, and sorts
//! them: responses to the call waiting for them, requests from the daemon
//! (a provider's focus requests) and notifications (a consumer's change
//! events) each into a bounded queue (datum 0.10).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use tfii_protocol::codec::{ProtocolMessage, decode_line};
use tfii_protocol::generated::{
    Notification, RefusalReason, Request, RequestId, Response, ResultBody,
};
use tokio::io::{AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::contract_values::{FOCUS_TIMEOUT, WRITE_TIMEOUT};
use crate::framing::{BoundedLineReader, LineRead, WriteError, write_message};
use crate::transport::TransportStream;

/// How long a call waits for its response. A focus call waits for the
/// daemon's own focus timeout and then for its answer, so the bound is three
/// times that, which leaves the daemon a full timeout of margin.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(FOCUS_TIMEOUT.as_secs() * 3);

/// Change events held for a consumer that has not read them yet. Past this
/// the consumer is lagging: the rest are dropped, never queued without end,
/// and the next read reports the lag so the consumer subscribes again and
/// starts from a fresh snapshot (datum 0.17 item 10).
pub const EVENT_QUEUE_CAPACITY: usize = 1024;

/// Focus requests held for a provider that has not taken them yet. The daemon
/// bounds its own outstanding focus requests per session below this, so a
/// well behaved daemon never fills it.
pub const FOCUS_REQUEST_QUEUE_CAPACITY: usize = 32;

/// Responses held between the reader and the waiting call. Calls are made one
/// at a time and the reader passes on only the response the current call
/// awaits, so one is enough; a few leave margin.
const RESPONSE_QUEUE_CAPACITY: usize = 8;

/// No call is waiting. Request ids start at 1, so 0 is never a real one.
const NO_CALL_WAITING: i64 = 0;

/// Whether change events are being passed on. Held under one lock by the
/// reader as it routes an event and by a new subscription as it starts, so
/// no event of an old subscription slips in between (section 6).
#[derive(Debug, Default)]
pub(crate) struct EventGate {
    /// From a new subscription's request until its response arrives, every
    /// event belongs to the old subscription and is discarded.
    discarding: bool,
}

/// Why a call did not produce its result.
#[derive(Debug)]
pub enum CallError {
    /// The daemon answered with an error: a refusal carries its reason.
    Refused {
        code: i64,
        reason: Option<RefusalReason>,
        message: String,
    },
    /// The connection ended before the response arrived.
    ConnectionEnded,
    /// No response within [`CALL_TIMEOUT`].
    TimedOut,
    /// The request could not be written.
    Write(WriteError),
    /// A result for a different method from the one called.
    UnexpectedResult,
    /// Every request id the protocol allows has been used on this connection.
    RequestIdsExhausted,
}

impl std::fmt::Display for CallError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused { code, message, .. } => {
                write!(formatter, "the daemon refused the call ({code}): {message}")
            }
            Self::ConnectionEnded => write!(formatter, "the connection ended"),
            Self::TimedOut => write!(formatter, "no response in time"),
            Self::Write(write_error) => write!(formatter, "{write_error}"),
            Self::UnexpectedResult => write!(formatter, "a result for another method"),
            Self::RequestIdsExhausted => write!(formatter, "request ids are exhausted"),
        }
    }
}

impl std::error::Error for CallError {}

/// Counts of what the reader set aside, so nothing it drops is silent (datum
/// 0.15).
#[derive(Debug, Default)]
pub struct ConnectionCounters {
    undecodable_lines: AtomicU64,
    unexpected_responses: AtomicU64,
    dropped_requests: AtomicU64,
    dropped_events: AtomicU64,
    superseded_events: AtomicU64,
    write_timeouts: AtomicU64,
}

impl ConnectionCounters {
    #[must_use]
    pub fn undecodable_lines(&self) -> u64 {
        self.undecodable_lines.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn unexpected_responses(&self) -> u64 {
        self.unexpected_responses.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn dropped_requests(&self) -> u64 {
        self.dropped_requests.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn dropped_events(&self) -> u64 {
        self.dropped_events.load(Ordering::Relaxed)
    }

    /// Events of an old subscription that arrived after a new one was
    /// requested, and were discarded.
    #[must_use]
    pub fn superseded_events(&self) -> u64 {
        self.superseded_events.load(Ordering::Relaxed)
    }

    /// Writes the peer did not take within the write timeout; each ended the
    /// connection.
    #[must_use]
    pub fn write_timeouts(&self) -> u64 {
        self.write_timeouts.load(Ordering::Relaxed)
    }
}

fn count(counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::Relaxed);
}

/// The shared core of both clients.
pub(crate) struct ProtocolConnection {
    writer: Box<dyn AsyncWrite + Send + Unpin>,
    responses: mpsc::Receiver<Response>,
    /// Each with when it was read, since it may wait here for a provider
    /// busy with an earlier one.
    pub(crate) requests: mpsc::Receiver<(Request, Instant)>,
    pub(crate) notifications: mpsc::Receiver<Notification>,
    pub(crate) lagged: Arc<AtomicBool>,
    pub(crate) counters: Arc<ConnectionCounters>,
    event_gate: Arc<Mutex<EventGate>>,
    awaited_response: Arc<AtomicI64>,
    reader_task: JoinHandle<()>,
    last_request_id: i64,
    /// A write outlasted the write timeout, so the connection has ended.
    write_timed_out: bool,
}

impl Drop for ProtocolConnection {
    fn drop(&mut self) {
        self.reader_task.abort();
    }
}

impl ProtocolConnection {
    pub(crate) fn over_stream<Stream: TransportStream>(stream: Stream) -> Self {
        let (read_half, write_half): (ReadHalf<Stream>, WriteHalf<Stream>) =
            tokio::io::split(stream);
        let (response_sender, responses) = mpsc::channel(RESPONSE_QUEUE_CAPACITY);
        let (request_sender, requests) = mpsc::channel(FOCUS_REQUEST_QUEUE_CAPACITY);
        let (notification_sender, notifications) = mpsc::channel(EVENT_QUEUE_CAPACITY);
        let lagged = Arc::new(AtomicBool::new(false));
        let counters = Arc::new(ConnectionCounters::default());
        let event_gate = Arc::new(Mutex::new(EventGate::default()));
        let awaited_response = Arc::new(AtomicI64::new(NO_CALL_WAITING));
        let reader_task = tokio::spawn(read_until_end(
            BoundedLineReader::new(read_half),
            Routes {
                responses: response_sender,
                requests: request_sender,
                notifications: notification_sender,
                lagged: Arc::clone(&lagged),
                counters: Arc::clone(&counters),
                event_gate: Arc::clone(&event_gate),
                awaited_response: Arc::clone(&awaited_response),
            },
        ));
        Self {
            writer: Box::new(write_half),
            responses,
            requests,
            notifications,
            lagged,
            counters,
            event_gate,
            awaited_response,
            reader_task,
            last_request_id: 0,
            write_timed_out: false,
        }
    }

    /// Writes one message within [`WRITE_TIMEOUT`]. A peer that does not
    /// take it in time ends the connection: the timeout is counted, the
    /// reader stops, so waiting calls and readers of events and focus
    /// requests see the end, and every later write fails at once.
    pub(crate) async fn send(&mut self, message: &ProtocolMessage) -> Result<(), WriteError> {
        if self.write_timed_out {
            return Err(WriteError::TimedOut);
        }
        if let Ok(written) =
            tokio::time::timeout(WRITE_TIMEOUT, write_message(&mut self.writer, message)).await
        {
            return written;
        }
        self.write_timed_out = true;
        count(&self.counters.write_timeouts);
        self.reader_task.abort();
        Err(WriteError::TimedOut)
    }

    /// Starts discarding events, and drops those already queued: from here
    /// until the response to the subscription about to be requested, every
    /// event belongs to the old subscription.
    pub(crate) fn begin_new_subscription(&mut self) {
        let mut gate = self
            .event_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        gate.discarding = true;
        while self.notifications.try_recv().is_ok() {}
        self.lagged.store(false, Ordering::SeqCst);
    }

    /// Closes the writing side, so the daemon reads the end of the stream.
    pub(crate) async fn shut_down(&mut self) {
        if self.write_timed_out {
            return;
        }
        // The peer may already be gone or not reading; there is nothing left
        // to tell it, so neither a failure nor the timeout is reported.
        let _ = tokio::time::timeout(WRITE_TIMEOUT, self.writer.shutdown()).await;
    }

    /// Sends a request built for a fresh id and waits for its response.
    pub(crate) async fn call(
        &mut self,
        build_request: impl FnOnce(RequestId) -> Request,
    ) -> Result<ResultBody, CallError> {
        let next = self
            .last_request_id
            .checked_add(1)
            .and_then(RequestId::new)
            .ok_or(CallError::RequestIdsExhausted)?;
        self.last_request_id = next.get();
        // Drop any response the reader queued for an earlier call that gave
        // up waiting; it is counted as unexpected.
        while self.responses.try_recv().is_ok() {
            count(&self.counters.unexpected_responses);
        }
        self.awaited_response.store(next.get(), Ordering::SeqCst);
        let outcome = self.send_and_await(build_request(next), next).await;
        self.awaited_response
            .store(NO_CALL_WAITING, Ordering::SeqCst);
        outcome
    }

    async fn send_and_await(
        &mut self,
        request: Request,
        next: RequestId,
    ) -> Result<ResultBody, CallError> {
        self.send(&ProtocolMessage::Request(request))
            .await
            .map_err(CallError::Write)?;
        let waiting = async {
            loop {
                let response = self
                    .responses
                    .recv()
                    .await
                    .ok_or(CallError::ConnectionEnded)?;
                match response {
                    Response::Success { id, result, .. } if id == next => return Ok(result),
                    // A null id answers a line the daemon could not read,
                    // which can only be the one just sent.
                    Response::Failure { error, id, .. }
                        if id.0.is_none_or(|answered| answered == next) =>
                    {
                        return Err(CallError::Refused {
                            code: error.code.get(),
                            reason: error.data.map(|error_data| error_data.reason),
                            message: error.message.to_string(),
                        });
                    }
                    _ => count(&self.counters.unexpected_responses),
                }
            }
        };
        tokio::time::timeout(CALL_TIMEOUT, waiting)
            .await
            .unwrap_or(Err(CallError::TimedOut))
    }
}

/// Where the reader sends each kind of message.
struct Routes {
    responses: mpsc::Sender<Response>,
    requests: mpsc::Sender<(Request, Instant)>,
    notifications: mpsc::Sender<Notification>,
    lagged: Arc<AtomicBool>,
    counters: Arc<ConnectionCounters>,
    event_gate: Arc<Mutex<EventGate>>,
    awaited_response: Arc<AtomicI64>,
}

impl Routes {
    /// Passes on a response only to the call awaiting it, never waiting:
    /// anything else is counted and dropped, so a stream of stray responses
    /// cannot stop the reader from routing events and focus requests.
    fn route_response(&self, response: Response) {
        let awaited = self.awaited_response.load(Ordering::SeqCst);
        let answers_the_call = awaited != NO_CALL_WAITING
            && match &response {
                Response::Success { id, .. } => id.get() == awaited,
                // A null id answers a line the daemon could not read, which
                // can only be the request just sent.
                Response::Failure { id, .. } => {
                    id.0.is_none_or(|answered| answered.get() == awaited)
                }
            };
        if !answers_the_call {
            count(&self.counters.unexpected_responses);
            return;
        }
        if matches!(
            response,
            Response::Success {
                result: ResultBody::ChangesSubscribe,
                ..
            }
        ) {
            // Events after this response belong to the new subscription.
            self.event_gate
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .discarding = false;
        }
        if self.responses.try_send(response).is_err() {
            count(&self.counters.unexpected_responses);
        }
    }

    fn route_notification(&self, notification: Notification) {
        let gate = self
            .event_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if gate.discarding {
            count(&self.counters.superseded_events);
            return;
        }
        // Once events are dropped, every later one is dropped too until the
        // consumer subscribes again, because applying events after a gap
        // would build a wrong picture.
        if self.lagged.load(Ordering::SeqCst) || self.notifications.try_send(notification).is_err()
        {
            self.lagged.store(true, Ordering::SeqCst);
            count(&self.counters.dropped_events);
        }
    }
}

async fn read_until_end<Reader: tokio::io::AsyncRead + Unpin>(
    mut lines: BoundedLineReader<Reader>,
    routes: Routes,
) {
    loop {
        let line = match lines.read_line().await {
            Ok(LineRead::Line(line)) => line,
            // An oversized line leaves the stream between lines, and an end
            // or a failure leaves nothing to read: either way the connection
            // is over, and dropping the routes tells every waiter so.
            Ok(LineRead::Oversized) => {
                count(&routes.counters.undecodable_lines);
                return;
            }
            Ok(LineRead::End) | Err(_) => return,
        };
        match decode_line(&line) {
            Ok(ProtocolMessage::Response(response)) => routes.route_response(response),
            Ok(ProtocolMessage::Request(request)) => {
                if routes.requests.try_send((request, Instant::now())).is_err() {
                    count(&routes.counters.dropped_requests);
                }
            }
            Ok(ProtocolMessage::Notification(notification)) => {
                routes.route_notification(notification);
            }
            Err(_) => count(&routes.counters.undecodable_lines),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The other tests measure against the constant, so its size is held
    /// here alone.
    #[test]
    fn a_call_is_given_six_seconds() {
        assert_eq!(CALL_TIMEOUT, Duration::from_secs(6));
    }
}
