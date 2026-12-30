//! One connection, from the peer check to its end: the bound on open
//! connections, the hello, and the line policy shared by both roles.
//!
//! The line policy keeps the Plan record's: an oversized line is answered
//! once with a null id and the connection closed, since the stream is no
//! longer at a line boundary; any other line the codec refuses is answered as
//! JSON-RPC says, unless it was a notification, and the connection stays.
//! Before hello, any message other than hello is refused as hello required
//! and the connection closed, as is a hello that is refused.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use std::future::Future;
use std::pin::Pin;
use tfii_client::envelope::{
    INVALID_REQUEST, decode_failure_response, error_response, oversized_line_response,
    refusal_response,
};

use tfii_client::framing::{BoundedLineReader, LineRead, ReadProgress, write_message};
use tfii_client::transport::TransportStream;
use tfii_protocol::codec::{DecodeFailure, ProtocolMessage, decode_line};
use tfii_protocol::generated::{
    HelloParams, NullableRequestId, PROTOCOL_VERSION, ProtocolVersion, RefusalReason, Request,
    RequestId,
};
use tfii_protocol::version::negotiate;
use tokio::io::{AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::sync::oneshot;

use crate::consumer_session::serve_consumer;
use crate::events::RefusalCategory;
use crate::peer::PeerRefusal;
use crate::provider_program::PeerProgram;
use crate::provider_session::{open_provider_session, serve_provider};
use crate::state::{AwaitingHello, DaemonShared};
use crate::transport::AcceptedConnection;

/// One open connection's place under the bound on open connections, given
/// back when the connection ends however it ends.
///
/// Consumers never hold more than the places not reserved for providers,
/// checked at their hello. A connection yet to say hello may take any
/// place; when every place is taken, a new connection takes the place of
/// the one that has waited longest for its hello, which is closed and
/// counted. So whatever the connections that never say hello, a provider
/// that says hello promptly always gets in; the hello timeout ends those
/// that wait.
struct ConnectionSlot {
    shared: Arc<DaemonShared>,
    ticket: u64,
    place_handed_on: Arc<AtomicBool>,
}

impl ConnectionSlot {
    /// A place, and the signal that a newer connection took it before this
    /// one said hello; `None` when every place is held by a connection that
    /// has said hello.
    fn claim(shared: &Arc<DaemonShared>) -> Option<(Self, oneshot::Receiver<()>)> {
        let mut state = shared.lock();
        if state.open_connections < shared.bounds.maximum_connections {
            state.open_connections += 1;
        } else {
            let oldest = state.awaiting_hello.pop_front()?;
            oldest.place_handed_on.store(true, Ordering::SeqCst);
            // A connection already gone has given its place back to no one.
            let _ = oldest.place_taken.send(());
        }
        let ticket = state.next_awaiting_ticket;
        state.next_awaiting_ticket = ticket.wrapping_add(1);
        let (place_taken, taken) = oneshot::channel();
        let place_handed_on = Arc::new(AtomicBool::new(false));
        state.awaiting_hello.push_back(AwaitingHello {
            ticket,
            place_taken,
            place_handed_on: Arc::clone(&place_handed_on),
        });
        Some((
            Self {
                shared: Arc::clone(shared),
                ticket,
                place_handed_on,
            },
            taken,
        ))
    }

    /// Keeps the place for good once hello is read, or says it was taken.
    fn keep_after_hello(&self) -> bool {
        let mut state = self.shared.lock();
        let position = state
            .awaiting_hello
            .iter()
            .position(|awaiting| awaiting.ticket == self.ticket);
        position
            .and_then(|position| state.awaiting_hello.remove(position))
            .is_some()
    }
}

impl Drop for ConnectionSlot {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state
            .awaiting_hello
            .retain(|awaiting| awaiting.ticket != self.ticket);
        if !self.place_handed_on.load(Ordering::SeqCst) {
            state.open_connections = state.open_connections.saturating_sub(1);
        }
    }
}

/// What reading the next line gave.
#[allow(
    clippy::large_enum_variant,
    reason = "one per line, handled at once; boxing would allocate for every line"
)]
pub(crate) enum Incoming {
    Message(ProtocolMessage),
    /// The line was refused and answered, or refused silently as a
    /// notification; the connection carries on.
    Refused,
    /// The connection is over: the peer ended it, the stream failed, or an
    /// oversized line was answered.
    Finished,
}

/// The two halves of a connection and the daemon they talk to.
pub(crate) struct PeerLink<Stream> {
    pub(crate) lines: BoundedLineReader<ReadHalf<Stream>>,
    writer: WriteHalf<Stream>,
    pub(crate) shared: Arc<DaemonShared>,
    /// The process id the transport read for this peer, if any (WD23).
    pub(crate) peer_process_id: Option<u32>,
    /// What the transport read of the peer's program, if anything.
    pub(crate) peer_program: Option<PeerProgram>,
}

impl<Stream: TransportStream> PeerLink<Stream> {
    /// Writes one message within the write timeout. Returns whether the
    /// connection is still usable: a peer that takes no line for that long
    /// is stuck, and its connection is closed.
    pub(crate) async fn send(&mut self, message: &ProtocolMessage) -> bool {
        let sleep = self.shared.clock.sleep(self.shared.bounds.write_timeout);
        tokio::select! {
            written = write_message(&mut self.writer, message) => written.is_ok(),
            () = sleep => {
                self.shared.refuse(RefusalCategory::WriteTimedOut);
                false
            }
        }
    }

    /// Counts a refusal and answers it with a refusal response.
    pub(crate) async fn refuse_request(
        &mut self,
        request_id: RequestId,
        category: RefusalCategory,
        reason: RefusalReason,
        message: &str,
    ) -> bool {
        self.shared.refuse(category);
        self.send(&refusal_response(request_id, reason, message))
            .await
    }

    /// Counts a refusal and answers it with a plain JSON-RPC error.
    pub(crate) async fn refuse_with_code(
        &mut self,
        request_id: RequestId,
        category: RefusalCategory,
        code: i64,
        message: &str,
    ) -> bool {
        self.shared.refuse(category);
        self.send(&error_response(
            NullableRequestId(Some(request_id)),
            code,
            message,
            None,
        ))
        .await
    }

    /// Turns the next line after hello into a message; a line never
    /// finished closes the connection, counted.
    pub(crate) async fn after_hello(&mut self, next: NextLine) -> Incoming {
        match next {
            NextLine::Read(read) => self.incoming(read).await,
            NextLine::Stalled => {
                self.shared.refuse(RefusalCategory::LineNeverFinished);
                Incoming::Finished
            }
        }
    }

    /// Turns one read into a message, answering what the codec refuses.
    pub(crate) async fn incoming(&mut self, read: std::io::Result<LineRead>) -> Incoming {
        match read {
            Ok(LineRead::Line(line)) => match decode_line(&line) {
                Ok(message) => Incoming::Message(message),
                Err(refusal) => {
                    self.shared
                        .refuse(category_of_decode_failure(refusal.failure));
                    match decode_failure_response(&refusal) {
                        Some(answer) if !self.send(&answer).await => Incoming::Finished,
                        _ => Incoming::Refused,
                    }
                }
            },
            Ok(LineRead::Oversized) => {
                self.shared.refuse(RefusalCategory::OversizedLine);
                // Closing follows either way; a failed write changes nothing.
                let _ = self.send(&oversized_line_response()).await;
                Incoming::Finished
            }
            Ok(LineRead::End) | Err(_) => Incoming::Finished,
        }
    }

    /// Ends the connection: nothing more is written, and dropping the link
    /// closes the socket.
    pub(crate) async fn close(mut self) {
        // The peer may already have gone; there is nobody left to tell.
        let _ = self.writer.shutdown().await;
    }
}

/// The deadline of a line begun and not yet finished, kept between reads so
/// the read stays cancel safe.
pub(crate) type LineDeadline = Option<Pin<Box<dyn Future<Output = ()> + Send>>>;

/// What waiting for the next line gave, after hello.
pub(crate) enum NextLine {
    Read(std::io::Result<LineRead>),
    /// A line was begun and not finished within the line completion
    /// timeout: a peer trickling bytes to hold its place.
    Stalled,
}

/// Reads the next line; once a line has begun, it must finish within the
/// line completion timeout. Cancel safe: the partial line stays in the
/// reader and its deadline in `deadline`.
pub(crate) async fn next_line<Reader: tokio::io::AsyncRead + Unpin>(
    lines: &mut BoundedLineReader<Reader>,
    deadline: &mut LineDeadline,
    shared: &DaemonShared,
) -> NextLine {
    loop {
        let progress = match deadline.as_mut() {
            Some(sleeping) => tokio::select! {
                progress = lines.read_line_or_partial() => progress,
                () = sleeping.as_mut() => return NextLine::Stalled,
            },
            None => lines.read_line_or_partial().await,
        };
        match progress {
            Ok(ReadProgress::Partial) => {
                if deadline.is_none() {
                    *deadline = Some(shared.clock.sleep(shared.bounds.line_completion_timeout));
                }
            }
            Ok(ReadProgress::Read(read)) => {
                *deadline = None;
                return NextLine::Read(Ok(read));
            }
            Err(read_error) => return NextLine::Read(Err(read_error)),
        }
    }
}

/// The refusal category of each way the codec refuses a line.
pub(crate) const fn category_of_decode_failure(failure: DecodeFailure) -> RefusalCategory {
    match failure {
        DecodeFailure::Oversized => RefusalCategory::OversizedLine,
        DecodeFailure::Unparseable => RefusalCategory::UnparseableLine,
        DecodeFailure::InvalidRequest => RefusalCategory::InvalidRequest,
        DecodeFailure::MethodNotFound => RefusalCategory::MethodNotFound,
        DecodeFailure::InvalidParams => RefusalCategory::InvalidParams,
    }
}

/// Serves one accepted connection to its end.
pub(crate) async fn serve_connection<Stream: TransportStream + Sync>(
    shared: Arc<DaemonShared>,
    accepted: AcceptedConnection<Stream>,
) {
    if let Err(refusal) = shared.peer_check.check(accepted.peer) {
        shared.refuse(match refusal {
            PeerRefusal::AnotherUser => RefusalCategory::PeerUserMismatch,
            PeerRefusal::UserUnknown => RefusalCategory::PeerUserUnknown,
            PeerRefusal::ClosedBeforeCheck => RefusalCategory::ConnectionClosedBeforeCheck,
        });
        return;
    }
    let Some((slot, place_taken)) = ConnectionSlot::claim(&shared) else {
        shared.refuse(RefusalCategory::TooManyConnections);
        return;
    };
    let (read_half, writer) = tokio::io::split(accepted.stream);
    let mut link = PeerLink {
        lines: BoundedLineReader::new(read_half),
        writer,
        shared,
        peer_process_id: accepted.peer_process_id,
        peer_program: accepted.peer_program,
    };
    let Some((request_id, hello)) = await_hello(&mut link, place_taken).await else {
        link.close().await;
        return;
    };
    if !slot.keep_after_hello() {
        link.shared.refuse(RefusalCategory::PlaceTakenBeforeHello);
        link.close().await;
        return;
    }
    let Ok(protocol) = negotiate(&PROTOCOL_VERSION, hello_protocol(&hello)) else {
        let _ = link
            .refuse_request(
                request_id,
                RefusalCategory::UnsupportedVersion,
                RefusalReason::UnsupportedVersion,
                "this daemon speaks protocol major version 0",
            )
            .await;
        link.close().await;
        return;
    };
    match hello {
        HelloParams::Consumer { .. } => serve_consumer(link, request_id, protocol).await,
        provider_hello @ HelloParams::Provider { .. } => {
            match open_provider_session(&mut link, request_id, protocol, provider_hello).await {
                Some(session) => serve_provider(link, session).await,
                None => link.close().await,
            }
        }
    }
}

/// The id of any request.
pub(crate) const fn request_id_of(request: &Request) -> RequestId {
    match request {
        Request::Hello { id, .. }
        | Request::ThingsList { id, .. }
        | Request::ThingsSearch { id, .. }
        | Request::ThingsGet { id, .. }
        | Request::ThingsFocus { id, .. }
        | Request::ProvidersList { id, .. }
        | Request::ChangesSubscribe { id, .. }
        | Request::ProviderFocus { id, .. } => *id,
    }
}

const fn hello_protocol(hello: &HelloParams) -> &ProtocolVersion {
    match hello {
        HelloParams::Consumer { protocol, .. } | HelloParams::Provider { protocol, .. } => protocol,
    }
}

/// Waits, at most the hello timeout from the moment of connecting, for a
/// hello. `None` means the connection is to close.
async fn await_hello<Stream: TransportStream>(
    link: &mut PeerLink<Stream>,
    mut place_taken: oneshot::Receiver<()>,
) -> Option<(RequestId, HelloParams)> {
    let mut deadline = link.shared.clock.sleep(link.shared.bounds.hello_timeout);
    loop {
        let read = tokio::select! {
            read = link.lines.read_line() => read,
            () = &mut deadline => {
                link.shared.refuse(RefusalCategory::HelloTimedOut);
                return None;
            }
            // Its sender is only ever dropped after sending, or by this
            // connection's own slot, so the branch never completes empty.
            Ok(()) = &mut place_taken => {
                link.shared.refuse(RefusalCategory::PlaceTakenBeforeHello);
                return None;
            }
        };
        match link.incoming(read).await {
            Incoming::Message(ProtocolMessage::Request(Request::Hello { id, params, .. })) => {
                return Some((id, params));
            }
            Incoming::Message(ProtocolMessage::Request(other)) => {
                let _ = link
                    .refuse_request(
                        request_id_of(&other),
                        RefusalCategory::HelloRequired,
                        RefusalReason::HelloRequired,
                        "the first message must be hello",
                    )
                    .await;
                return None;
            }
            Incoming::Message(_) => {
                // A notification or response before hello has no id to
                // answer; it is counted, and the connection closed.
                link.shared.refuse(RefusalCategory::HelloRequired);
                return None;
            }
            Incoming::Refused => {}
            Incoming::Finished => return None,
        }
    }
}

/// Answers a second hello on a connection that already has a role.
pub(crate) async fn refuse_repeated_hello<Stream: TransportStream>(
    link: &mut PeerLink<Stream>,
    request_id: RequestId,
) -> bool {
    link.refuse_with_code(
        request_id,
        RefusalCategory::HelloRepeated,
        INVALID_REQUEST,
        "hello was already accepted on this connection",
    )
    .await
}
