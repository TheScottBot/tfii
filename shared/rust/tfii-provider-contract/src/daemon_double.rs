//! The daemon double every provider runs against (section 5). It listens on a
//! real Unix socket, accepts one provider, welcomes or refuses its hello as
//! told, records every line the provider sends with when it arrived, and
//! sends focus requests on demand. It is deliberately lenient: it never
//! refuses what the real daemon would, so the suite can see a breach rather
//! than a closed connection.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tfii_client::DaemonEndpoint;
use tfii_client::contract_values::FOCUS_TIMEOUT;
use tfii_client::envelope::{refusal_response, success_response};
use tfii_client::framing::{BoundedLineReader, LineRead, write_message};
use tfii_protocol::codec::{DecodeFailure, ProtocolMessage, decode_line};
use tfii_protocol::generated::{
    Epoch, FilterFieldList, FocusOutcome, HelloParams, KindDeclarationList, LocalId,
    MethodNameList, PROTOCOL_VERSION, ProviderFocusParams, RefusalReason, Request, RequestId,
    RequestJsonrpc, Response, ResultBody, SessionGrant,
};
use tokio::io::{AsyncWriteExt, WriteHalf};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Notify, mpsc, oneshot};
use tokio::task::JoinHandle;

/// The socket file the double listens on inside its directory.
const DOUBLE_SOCKET_FILE_NAME: &str = "double.sock";

/// The name that socket is made under, until it is listening.
const NEW_DOUBLE_SOCKET_FILE_NAME: &str = "double.new";

/// The epoch the double grants. Any valid epoch would do; the real daemon's
/// first.
const DOUBLE_EPOCH: i64 = 1;

/// Focus requests a test may have in flight at once.
const FOCUS_COMMAND_CAPACITY: usize = 4;

/// How the double answers the provider's hello.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelloAnswer {
    Welcome,
    Refuse(RefusalReason),
}

/// One line the provider sent.
#[derive(Debug, Clone)]
#[allow(
    clippy::large_enum_variant,
    reason = "one per line, read once; boxing would allocate for every line"
)]
pub enum ObservedLine {
    Message(ProtocolMessage),
    Undecodable(DecodeFailure),
    Oversized,
}

/// A line and when it arrived.
#[derive(Debug, Clone)]
pub struct Observed {
    pub arrived: Instant,
    pub line: ObservedLine,
}

/// Everything the double saw of one provider connection.
#[derive(Debug, Clone, Default)]
pub struct DoubleRecord {
    pub observed: Vec<Observed>,
    /// When the double answered the hello.
    pub hello_answered: Option<Instant>,
    pub connection_ended: bool,
}

struct FocusCommand {
    local_id: LocalId,
    reply: oneshot::Sender<FocusOutcome>,
}

/// A listening daemon double.
pub struct DaemonDouble {
    endpoint: DaemonEndpoint,
    record: Arc<Mutex<DoubleRecord>>,
    changed: Arc<Notify>,
    focus_commands: mpsc::Sender<FocusCommand>,
    session_task: JoinHandle<()>,
}

impl Drop for DaemonDouble {
    fn drop(&mut self) {
        self.session_task.abort();
    }
}

impl DaemonDouble {
    /// Listens in `directory` and serves the first provider that connects.
    ///
    /// # Errors
    ///
    /// When the socket cannot be bound there.
    pub fn listen(directory: &Path, hello_answer: HelloAnswer) -> std::io::Result<Self> {
        let endpoint = Self::endpoint_in(directory)?;
        // As the daemon does (TRANSPORT.md, section 1): the socket has its
        // own name only once it is listening.
        let new_path = directory.join(NEW_DOUBLE_SOCKET_FILE_NAME);
        let listener = UnixListener::bind(&new_path)?;
        std::fs::rename(&new_path, endpoint.socket_path())?;
        let record = Arc::new(Mutex::new(DoubleRecord::default()));
        let changed = Arc::new(Notify::new());
        let (focus_commands, focus_receiver) = mpsc::channel(FOCUS_COMMAND_CAPACITY);
        let session_task = tokio::spawn(serve_one_provider(
            listener,
            hello_answer,
            Arc::clone(&record),
            Arc::clone(&changed),
            focus_receiver,
        ));
        Ok(Self {
            endpoint,
            record,
            changed,
            focus_commands,
            session_task,
        })
    }

    /// Where a double listening in `directory` listens, known before it
    /// does, so a provider can be started before its daemon.
    ///
    /// # Errors
    ///
    /// When the path is too long or not absolute.
    pub fn endpoint_in(directory: &Path) -> std::io::Result<DaemonEndpoint> {
        DaemonEndpoint::at_socket_path(directory.join(DOUBLE_SOCKET_FILE_NAME))
            .map_err(|endpoint_error| std::io::Error::other(endpoint_error.to_string()))
    }

    #[must_use]
    pub fn endpoint(&self) -> &DaemonEndpoint {
        &self.endpoint
    }

    /// A copy of everything seen so far.
    #[must_use]
    pub fn record(&self) -> DoubleRecord {
        self.record
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Waits, at most `bound`, until the record satisfies `condition`.
    pub async fn wait_until(
        &self,
        bound: Duration,
        condition: impl Fn(&DoubleRecord) -> bool,
    ) -> bool {
        let deadline = tokio::time::Instant::now() + bound;
        loop {
            let notified = self.changed.notified();
            if condition(&self.record()) {
                return true;
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return condition(&self.record());
            }
        }
    }

    /// Sends a focus request and waits, at most the contract's focus timeout,
    /// for the provider's outcome and how long it took.
    pub async fn request_focus(&self, local_id: LocalId) -> Option<(FocusOutcome, Duration)> {
        let (reply, answer) = oneshot::channel();
        let started = Instant::now();
        self.focus_commands
            .send(FocusCommand { local_id, reply })
            .await
            .ok()?;
        let outcome = tokio::time::timeout(FOCUS_TIMEOUT, answer)
            .await
            .ok()?
            .ok()?;
        Some((outcome, started.elapsed()))
    }
}

async fn serve_one_provider(
    listener: UnixListener,
    hello_answer: HelloAnswer,
    record: Arc<Mutex<DoubleRecord>>,
    changed: Arc<Notify>,
    mut focus_commands: mpsc::Receiver<FocusCommand>,
) {
    let Ok((stream, _)) = listener.accept().await else {
        return;
    };
    let (read_half, mut writer) = tokio::io::split(stream);
    let mut lines = BoundedLineReader::new(read_half);
    let mut pending: Vec<(RequestId, oneshot::Sender<FocusOutcome>)> = Vec::new();
    let mut last_request_id = 0_i64;
    let mut writing_open = true;
    let note = |line: ObservedLine| {
        record
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .observed
            .push(Observed {
                arrived: Instant::now(),
                line,
            });
        changed.notify_waiters();
    };
    loop {
        tokio::select! {
            read = lines.read_line() => {
                let line = match read {
                    Ok(LineRead::Line(line)) => line,
                    Ok(LineRead::Oversized) => {
                        note(ObservedLine::Oversized);
                        break;
                    }
                    Ok(LineRead::End) | Err(_) => break,
                };
                match decode_line(&line) {
                    Ok(message) => {
                        let answer = answer_for(&message, hello_answer, &record);
                        if let ProtocolMessage::Response(Response::Success { id, result: ResultBody::ProviderFocus { outcome }, .. }) = &message
                            && let Some(position) = pending.iter().position(|(sent, _)| sent == id)
                        {
                            let (_, reply) = pending.remove(position);
                            let _ = reply.send(outcome.clone());
                        }
                        note(ObservedLine::Message(message));
                        if let Some((reply, then_close)) = answer && writing_open {
                            writing_open = write_message(&mut writer, &reply).await.is_ok();
                            record.lock().unwrap_or_else(PoisonError::into_inner).hello_answered = Some(Instant::now());
                            if then_close {
                                // As the real daemon does after a refusal:
                                // nothing more is sent, but the double keeps
                                // reading to see whether the provider stops.
                                close_writing(&mut writer).await;
                                writing_open = false;
                            }
                        }
                    }
                    Err(refusal) => note(ObservedLine::Undecodable(refusal.failure)),
                }
            }
            command = focus_commands.recv(), if writing_open => {
                let Some(FocusCommand { local_id, reply }) = command else { continue };
                last_request_id += 1;
                let Some(request_id) = RequestId::new(last_request_id) else { continue };
                let request = ProtocolMessage::Request(Request::ProviderFocus {
                    id: request_id,
                    jsonrpc: RequestJsonrpc::X20,
                    params: ProviderFocusParams { local_id },
                });
                if write_message(&mut writer, &request).await.is_ok() {
                    pending.push((request_id, reply));
                }
            }
        }
    }
    record
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .connection_ended = true;
    changed.notify_waiters();
}

async fn close_writing(writer: &mut WriteHalf<UnixStream>) {
    // The provider may already have gone; there is nothing to tell it.
    let _ = writer.shutdown().await;
}

/// The double's answer to a message, and whether to stop writing after it:
/// only a provider hello, the first time, is answered.
fn answer_for(
    message: &ProtocolMessage,
    hello_answer: HelloAnswer,
    record: &Mutex<DoubleRecord>,
) -> Option<(ProtocolMessage, bool)> {
    let ProtocolMessage::Request(Request::Hello { id, params, .. }) = message else {
        return None;
    };
    if record
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .hello_answered
        .is_some()
    {
        return None;
    }
    match (hello_answer, params) {
        (HelloAnswer::Welcome, HelloParams::Provider { .. }) => Some((
            success_response(
                *id,
                ResultBody::Hello {
                    filter_fields: FilterFieldList::default(),
                    kinds: KindDeclarationList::default(),
                    operations: MethodNameList::default(),
                    protocol: PROTOCOL_VERSION,
                    session: SessionGrant::Provider(Epoch::new_const(DOUBLE_EPOCH)),
                },
            ),
            false,
        )),
        (HelloAnswer::Refuse(reason), _) => Some((
            refusal_response(*id, reason, "the daemon double refuses this hello"),
            true,
        )),
        (HelloAnswer::Welcome, HelloParams::Consumer { .. }) => Some((
            refusal_response(
                *id,
                RefusalReason::RoleNotPermitted,
                "the daemon double serves providers only",
            ),
            true,
        )),
    }
}
