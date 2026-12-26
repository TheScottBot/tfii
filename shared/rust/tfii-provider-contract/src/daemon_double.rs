//! The daemon double every provider runs against (section 5). It listens on a
//! real Unix socket, accepts one provider, welcomes or refuses its hello as
//! told, records every line the provider sends, in order, and
//! sends focus requests on demand. It is deliberately lenient: it never
//! refuses what the real daemon would, so the suite can see a breach rather
//! than a closed connection.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tfii_client::DaemonEndpoint;
use tfii_client::contract_values::FOCUS_TIMEOUT;
use tfii_client::envelope::{refusal_response, success_response};
use tfii_client::framing::{BoundedLineReader, LineRead, write_message};
use tfii_protocol::codec::{DecodeFailure, ProtocolMessage, decode_line};
use tfii_protocol::generated::{
    Epoch, FilterFieldList, FocusFailure, FocusOutcome, HelloParams, KindDeclarationList, LocalId,
    MethodNameList, PROTOCOL_VERSION, ProviderFocusParams, RefusalReason, Request, RequestId,
    RequestJsonrpc, Response, ResultBody, SessionGrant,
};
use tokio::io::{AsyncWriteExt, WriteHalf};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Notify, mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::waits::within_backstop;

/// The socket file the double listens on inside its directory.
const DOUBLE_SOCKET_FILE_NAME: &str = "double.sock";

/// The name that socket is made under, until it is listening.
const NEW_DOUBLE_SOCKET_FILE_NAME: &str = "double.new";

/// The epoch the double grants. Any valid epoch would do; the real daemon's
/// first.
const DOUBLE_EPOCH: i64 = 1;

/// Commands waiting for the double at once.
const COMMAND_CAPACITY: usize = 4;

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

/// Everything the double saw of one provider connection.
#[derive(Debug, Clone, Default)]
pub struct DoubleRecord {
    pub observed: Vec<ObservedLine>,
    /// How many lines had been read when the double answered the hello, once
    /// it has.
    pub lines_when_hello_answered: Option<usize>,
    pub connection_ended: bool,
}

enum DoubleCommand {
    Focus {
        local_id: LocalId,
        reply: oneshot::Sender<FocusOutcome>,
    },
    StopWriting,
}

/// A listening daemon double.
pub struct DaemonDouble {
    endpoint: DaemonEndpoint,
    record: Arc<Mutex<DoubleRecord>>,
    changed: Arc<Notify>,
    commands: mpsc::Sender<DoubleCommand>,
    session_task: JoinHandle<()>,
}

impl Drop for DaemonDouble {
    fn drop(&mut self) {
        self.session_task.abort();
    }
}

/// Whether what `request_focus` gave is the provider's own timed out answer.
#[must_use]
pub fn timed_out(answer: Option<&(FocusOutcome, Duration)>) -> bool {
    matches!(
        answer,
        Some((
            FocusOutcome::Failed {
                reason: FocusFailure::TimedOut,
                ..
            },
            _
        ))
    )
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
        let (commands, command_receiver) = mpsc::channel(COMMAND_CAPACITY);
        let session_task = tokio::spawn(serve_one_provider(
            listener,
            hello_answer,
            Arc::clone(&record),
            Arc::clone(&changed),
            command_receiver,
        ));
        Ok(Self {
            endpoint,
            record,
            changed,
            commands,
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

    /// Waits until the record satisfies `condition`.
    ///
    /// # Panics
    ///
    /// When it does not within the backstop, naming `awaited`.
    pub async fn wait_for(&self, awaited: &str, condition: impl Fn(&DoubleRecord) -> bool) {
        within_backstop(awaited, self.satisfied(condition)).await;
    }

    /// Waits, at most `bound` of tokio's clock, until the record satisfies
    /// `condition`, and says whether it does.
    pub(crate) async fn wait_until(
        &self,
        bound: Duration,
        condition: impl Fn(&DoubleRecord) -> bool,
    ) -> bool {
        tokio::time::timeout(bound, self.satisfied(condition))
            .await
            .is_ok()
    }

    async fn satisfied(&self, condition: impl Fn(&DoubleRecord) -> bool) {
        loop {
            let notified = self.changed.notified();
            if condition(&self.record()) {
                return;
            }
            notified.await;
        }
    }

    /// Sends a focus request and waits, at most the contract's focus timeout,
    /// for the provider's outcome and how long it took, both on tokio's clock.
    ///
    /// # Panics
    ///
    /// When neither the outcome nor the timeout comes within the backstop,
    /// as on a clock that is held and never moved.
    pub async fn request_focus(&self, local_id: LocalId) -> Option<(FocusOutcome, Duration)> {
        let (reply, answer) = oneshot::channel();
        let started = Instant::now();
        self.commands
            .send(DoubleCommand::Focus { local_id, reply })
            .await
            .ok()?;
        let answered = tokio::time::timeout_at(started + FOCUS_TIMEOUT, answer);
        let outcome = within_backstop("a focus to be answered", answered)
            .await
            .ok()?
            .ok()?;
        Some((outcome, started.elapsed()))
    }

    /// Closes the double's own side, as a daemon that goes does, and reads
    /// on. A provider ends when it sees that, so once the record says the
    /// connection ended, everything the provider sent is in it.
    pub async fn stop_writing(&self) {
        // A session that has ended already has nothing to close.
        let _ = self.commands.send(DoubleCommand::StopWriting).await;
    }
}

async fn serve_one_provider(
    listener: UnixListener,
    hello_answer: HelloAnswer,
    record: Arc<Mutex<DoubleRecord>>,
    changed: Arc<Notify>,
    mut commands: mpsc::Receiver<DoubleCommand>,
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
            .push(line);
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
                            {
                                let mut record = record.lock().unwrap_or_else(PoisonError::into_inner);
                                record.lines_when_hello_answered = Some(record.observed.len());
                            }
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
            Some(command) = commands.recv(), if writing_open => {
                let DoubleCommand::Focus { local_id, reply } = command else {
                    close_writing(&mut writer).await;
                    writing_open = false;
                    continue;
                };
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
        .lines_when_hello_answered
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
