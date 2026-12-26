//! The provider double the daemon runs against (section 5). It speaks the
//! provider lifecycle through the client library, reports a scripted set of
//! Things, answers focus as scripted, and can send changes and status, say
//! goodbye or vanish when a test asks. It must itself pass the contract
//! suite, which is how the daemon's tests know they exercise a correct
//! provider.
//!
//! For proving the suite, a script may plant one breach of the contract, so
//! each check is seen to fail on a provider that breaks it (datum 0.4).

use std::collections::BTreeMap;
use std::sync::Arc;

use tfii_client::framing::{BoundedLineReader, LineRead};
use tfii_client::transport::connect;
use tfii_client::{ClientError, DaemonEndpoint, ProviderClient, ProviderHello, SendError};
use tfii_protocol::codec::{ProtocolMessage, encode_line};
use tfii_protocol::generated::{
    EmptyParams, Epoch, FocusOutcome, LocalId, Notification, NotificationJsonrpc, ProvidedThing,
    ProvidedThingList, ProviderChange, ProviderSnapshotParams, ProviderStatus, Request, RequestId,
    RequestJsonrpc, SnapshotPart,
};
use tokio::io::AsyncWriteExt;
use tokio::sync::{Notify, mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use crate::fixtures::{UNDECLARED_KIND, kind_declaration, local_id, provided_thing_of_kind};
use crate::waits::within_backstop;

/// How the double answers a focus request for one local id.
#[derive(Debug, Clone)]
pub enum FocusBehaviour {
    Answer(FocusOutcome),
    /// Never answers, as a hung provider would, so the daemon's timeout is
    /// what answers the consumer.
    NeverAnswer,
}

/// One deliberate breach of the provider contract, for proving that the
/// suite's checks fail on it. A correct double plants none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlantedBreach {
    SnapshotBeforeHello,
    KindDeclaredTwice,
    SnapshotStartsAtPartOne,
    UndeclaredKindInSnapshot,
    LocalIdTwiceInSnapshot,
    RemovesAnUnreportedLocalId,
    SendsAConsumerRequest,
    NeverAnswersFocus,
    UnknownLocalIdReportedFocused,
    KeepsSendingAfterRefusedHello,
}

/// Everything the double will do.
#[derive(Debug, Clone)]
pub struct ProviderDoubleScript {
    pub hello: ProviderHello,
    pub snapshot: Vec<ProvidedThing>,
    /// Answers by local id. A local id the double reported and that is not
    /// listed is focused; any other is not found.
    pub focus_answers: BTreeMap<LocalId, FocusBehaviour>,
    pub planted_breach: Option<PlantedBreach>,
    /// Told each time the double, as scripted, leaves something unanswered
    /// or a connection open, so a test need not guess when it has.
    pub silent: Arc<Notify>,
}

impl ProviderDoubleScript {
    #[must_use]
    pub fn new(hello: ProviderHello, snapshot: Vec<ProvidedThing>) -> Self {
        Self {
            hello,
            snapshot,
            focus_answers: BTreeMap::new(),
            planted_breach: None,
            silent: Arc::default(),
        }
    }

    #[must_use]
    pub fn answering(mut self, local: &str, behaviour: FocusBehaviour) -> Self {
        self.focus_answers.insert(local_id(local), behaviour);
        self
    }

    #[must_use]
    pub fn with_planted_breach(mut self, breach: PlantedBreach) -> Self {
        self.planted_breach = Some(breach);
        self
    }

    fn behaviour_for(&self, requested: &LocalId, reported: &[LocalId]) -> FocusBehaviour {
        if self.planted_breach == Some(PlantedBreach::NeverAnswersFocus) {
            return FocusBehaviour::NeverAnswer;
        }
        if let Some(behaviour) = self.focus_answers.get(requested) {
            return behaviour.clone();
        }
        if reported.contains(requested)
            || self.planted_breach == Some(PlantedBreach::UnknownLocalIdReportedFocused)
        {
            FocusBehaviour::Answer(FocusOutcome::Focused)
        } else {
            FocusBehaviour::Answer(FocusOutcome::NotFound)
        }
    }
}

/// What a test asks a running double to do.
enum DoubleCommand {
    Snapshot(Vec<ProvidedThing>, oneshot::Sender<Result<(), SendError>>),
    Changes(Vec<ProviderChange>, oneshot::Sender<Result<(), SendError>>),
    Status(ProviderStatus, oneshot::Sender<Result<(), SendError>>),
    Goodbye(oneshot::Sender<()>),
    EndUnexpectedly(oneshot::Sender<()>),
}

/// Commands waiting for a double's loop. A test sends one at a time.
const DOUBLE_COMMAND_CAPACITY: usize = 8;

/// A running provider double.
pub struct ProviderDouble {
    commands: mpsc::Sender<DoubleCommand>,
    epoch: Epoch,
    focus_requests_seen: watch::Receiver<u64>,
    session_task: JoinHandle<()>,
}

impl ProviderDouble {
    /// Connects, says hello, sends the scripted snapshot, and keeps answering
    /// focus requests until told otherwise or the connection ends.
    ///
    /// # Errors
    ///
    /// When the daemon cannot be reached or refuses the hello.
    pub async fn start(
        endpoint: &DaemonEndpoint,
        script: ProviderDoubleScript,
    ) -> Result<Self, ClientError> {
        let mut hello = script.hello.clone();
        if script.planted_breach == Some(PlantedBreach::KindDeclaredTwice) {
            hello.kinds.push(kind_declaration());
        }
        let mut client = ProviderClient::connect(endpoint, &hello).await?;
        let epoch = client.epoch();
        let reported: Vec<LocalId> = script
            .snapshot
            .iter()
            .map(|thing| thing.local_id.clone())
            .collect();
        send_scripted_snapshot(&mut client, &script)
            .await
            .map_err(|_| ClientError::Hello(tfii_client::CallError::ConnectionEnded))?;
        plant_breach_after_snapshot(&mut client, &script).await;
        let (commands, command_receiver) = mpsc::channel(DOUBLE_COMMAND_CAPACITY);
        let (count_focus_requests, focus_requests_seen) = watch::channel(0);
        let session_task = tokio::spawn(answer_until_told(
            client,
            script,
            reported,
            command_receiver,
            count_focus_requests,
        ));
        Ok(Self {
            commands,
            epoch,
            focus_requests_seen,
            session_task,
        })
    }

    #[must_use]
    pub fn epoch(&self) -> Epoch {
        self.epoch
    }

    /// Focus requests the daemon has sent this double.
    #[must_use]
    pub fn focus_requests_seen(&self) -> u64 {
        *self.focus_requests_seen.borrow()
    }

    /// Waits until the daemon has sent this double `count` focus requests.
    ///
    /// # Panics
    ///
    /// When it has not within the backstop, or the session ended first.
    pub async fn wait_for_focus_requests(&self, count: u64) {
        let mut seen = self.focus_requests_seen.clone();
        within_backstop(
            &format!("{count} focus requests to reach the provider"),
            seen.wait_for(|seen| *seen >= count),
        )
        .await
        .expect("the session goes on until the focus requests came");
    }

    /// Sends a new snapshot.
    ///
    /// # Errors
    ///
    /// When the session has ended.
    pub async fn send_snapshot(&self, things: Vec<ProvidedThing>) -> Result<(), SendError> {
        self.command(|reply| DoubleCommand::Snapshot(things, reply))
            .await
    }

    /// Sends changes.
    ///
    /// # Errors
    ///
    /// When the session has ended.
    pub async fn send_changes(&self, changes: Vec<ProviderChange>) -> Result<(), SendError> {
        self.command(|reply| DoubleCommand::Changes(changes, reply))
            .await
    }

    /// Reports a status.
    ///
    /// # Errors
    ///
    /// When the session has ended.
    pub async fn send_status(&self, status: ProviderStatus) -> Result<(), SendError> {
        self.command(|reply| DoubleCommand::Status(status, reply))
            .await
    }

    /// Ends the session with a goodbye.
    pub async fn goodbye(self) {
        self.finish(DoubleCommand::Goodbye).await;
    }

    /// Ends the session without a goodbye, as a crashed provider would.
    pub async fn end_unexpectedly(self) {
        self.finish(DoubleCommand::EndUnexpectedly).await;
    }

    /// Waits for the session to end on its own, when the daemon closes it.
    pub async fn ended(self) {
        // The task ends when the connection does; its result carries nothing.
        let _ = self.session_task.await;
    }

    async fn command(
        &self,
        build: impl FnOnce(oneshot::Sender<Result<(), SendError>>) -> DoubleCommand,
    ) -> Result<(), SendError> {
        let (reply, answer) = oneshot::channel();
        let ended = || SendError::Write(tfii_client::framing::WriteError::Io(ended_error()));
        self.commands
            .send(build(reply))
            .await
            .map_err(|_| ended())?;
        answer.await.unwrap_or_else(|_| Err(ended()))
    }

    async fn finish(self, build: impl FnOnce(oneshot::Sender<()>) -> DoubleCommand) {
        let (reply, answer) = oneshot::channel();
        if self.commands.send(build(reply)).await.is_ok() {
            // The loop answers once the connection is closed.
            let _ = answer.await;
        }
        let _ = self.session_task.await;
    }
}

fn ended_error() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::BrokenPipe, "the double's session ended")
}

async fn send_scripted_snapshot(
    client: &mut ProviderClient,
    script: &ProviderDoubleScript,
) -> Result<(), SendError> {
    let mut things = script.snapshot.clone();
    match script.planted_breach {
        Some(PlantedBreach::UndeclaredKindInSnapshot) => {
            things.push(provided_thing_of_kind(
                "undeclared",
                "Undeclared",
                UNDECLARED_KIND,
            ));
        }
        Some(PlantedBreach::LocalIdTwiceInSnapshot) => {
            if let Some(first) = things.first().cloned() {
                things.push(first);
            }
        }
        Some(PlantedBreach::SnapshotStartsAtPartOne) => {
            let sent = client
                .send_message(&snapshot_part_message(things, 1, true))
                .await;
            script.silent.notify_one();
            return sent;
        }
        _ => {}
    }
    client.send_snapshot(things).await
}

async fn plant_breach_after_snapshot(client: &mut ProviderClient, script: &ProviderDoubleScript) {
    // A planted breach that fails to send is a test fault the suite reports
    // as a pass of that check, so a send failure here is not hidden: the
    // suite's own planted breach tests would then fail.
    match script.planted_breach {
        Some(PlantedBreach::RemovesAnUnreportedLocalId) => {
            let _ = client
                .send_changes(vec![ProviderChange::Removed {
                    local_id: local_id("never-reported"),
                }])
                .await;
        }
        Some(PlantedBreach::SendsAConsumerRequest) => {
            let _ = client
                .send_message(&ProtocolMessage::Request(Request::ProvidersList {
                    id: RequestId::new_const(900),
                    jsonrpc: RequestJsonrpc::X20,
                    params: EmptyParams {},
                }))
                .await;
        }
        _ => {}
    }
}

/// One snapshot part as a message, for breaches the client would not send.
fn snapshot_part_message(things: Vec<ProvidedThing>, part: i64, last: bool) -> ProtocolMessage {
    ProtocolMessage::Notification(Notification::ProviderSnapshot {
        jsonrpc: NotificationJsonrpc::X20,
        params: ProviderSnapshotParams {
            last,
            part: SnapshotPart::new(part).unwrap_or_else(|| unreachable!("a small part number")),
            things: ProvidedThingList::new(things)
                .unwrap_or_else(|| panic!("a breach snapshot fits one part")),
        },
    })
}

async fn answer_until_told(
    mut client: ProviderClient,
    script: ProviderDoubleScript,
    mut reported: Vec<LocalId>,
    mut commands: mpsc::Receiver<DoubleCommand>,
    focus_requests_seen: watch::Sender<u64>,
) {
    loop {
        tokio::select! {
            request = client.next_focus_request() => {
                let Some(request) = request else { return };
                focus_requests_seen.send_modify(|seen| *seen += 1);
                match script.behaviour_for(&request.local_id, &reported) {
                    FocusBehaviour::Answer(outcome) => {
                        // A failed answer means the connection is ending; the
                        // next read sees the end.
                        let _ = client.answer_focus(&request, outcome).await;
                    }
                    FocusBehaviour::NeverAnswer => script.silent.notify_one(),
                }
            }
            command = commands.recv() => {
                match command {
                    Some(DoubleCommand::Snapshot(things, reply)) => {
                        reported = things.iter().map(|thing| thing.local_id.clone()).collect();
                        let _ = reply.send(client.send_snapshot(things).await);
                    }
                    Some(DoubleCommand::Changes(changes, reply)) => {
                        for change in &changes {
                            match change {
                                ProviderChange::Added { thing } | ProviderChange::Changed { thing } => {
                                    reported.push(thing.local_id.clone());
                                }
                                ProviderChange::Removed { local_id } => {
                                    reported.retain(|known| known != local_id);
                                }
                            }
                        }
                        let _ = reply.send(client.send_changes(changes).await);
                    }
                    Some(DoubleCommand::Status(status, reply)) => {
                        let _ = reply.send(client.send_status(status).await);
                    }
                    Some(DoubleCommand::Goodbye(reply)) => {
                        client.goodbye().await;
                        let _ = reply.send(());
                        return;
                    }
                    Some(DoubleCommand::EndUnexpectedly(reply)) => {
                        drop(client);
                        let _ = reply.send(());
                        return;
                    }
                    // Every handle to the double is gone: end as a crash would.
                    None => return,
                }
            }
        }
    }
}

/// Runs a script whose breach happens outside a well formed session: a
/// message before hello, or messages after a refused hello. These need exact
/// bytes, so they bypass the client library.
pub async fn run_raw_breach(endpoint: &DaemonEndpoint, script: &ProviderDoubleScript) {
    let Ok(mut stream) = connect(endpoint).await else {
        return;
    };
    let Ok(hello_params) = script.hello.params() else {
        return;
    };
    let hello = ProtocolMessage::Request(Request::Hello {
        id: RequestId::new_const(1),
        jsonrpc: RequestJsonrpc::X20,
        params: hello_params,
    });
    let snapshot = snapshot_part_message(script.snapshot.clone(), 0, true);
    let order = match script.planted_breach {
        Some(PlantedBreach::SnapshotBeforeHello) => [&snapshot, &hello],
        _ => [&hello, &snapshot],
    };
    for message in order {
        let Ok(line) = encode_line(message) else {
            return;
        };
        if stream.write_all(&line).await.is_err() {
            return;
        }
    }
    // Answer nothing, and hold the connection open until the daemon leaves.
    let mut lines = BoundedLineReader::new(stream);
    while let Ok(LineRead::Line(_)) = lines.read_line().await {
        script.silent.notify_one();
    }
}
