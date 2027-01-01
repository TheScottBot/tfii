//! The provider side of the protocol: the session lifecycle of section 5.

use std::marker::PhantomData;

use tfii_protocol::codec::ProtocolMessage;
use tfii_protocol::generated::{
    DisplayName, EmptyParams, Epoch, FocusOutcome, HelloParams, InstanceLabel, KindDeclaration,
    KindDeclarationList, LocalId, Notification, NotificationJsonrpc, PROTOCOL_VERSION,
    ProvidedThing, ProvidedThingList, ProviderChange, ProviderChangeList, ProviderChangesParams,
    ProviderId, ProviderSnapshotParams, ProviderStatus, ProviderStatusParams, Request, RequestId,
    RequestJsonrpc, ResultBody, SessionGrant, SnapshotPart,
};

use crate::bounds::list_capacity;
use crate::connection::{CallError, ConnectionCounters, ProtocolConnection};
use crate::consumer::ClientError;
use crate::daemon_wait::{DaemonWait, FailedWait, connect_waiting};
use crate::endpoint::DaemonEndpoint;
use crate::envelope::success_response;
use crate::framing::WriteError;
use crate::transport::{TransportStream, connect};
use crate::wire_budget::{ItemPastBudget, list_byte_budget, split_by_count_and_size};
use tokio::time::Instant;

/// What a provider says about itself in its hello.
#[derive(Debug, Clone)]
pub struct ProviderHello {
    pub provider_id: ProviderId,
    pub display_name: DisplayName,
    /// Display only, such as Firefox; bounded and untrusted (section 5).
    pub instance_label: InstanceLabel,
    pub kinds: Vec<KindDeclaration>,
    pub can_focus: bool,
}

impl ProviderHello {
    /// The hello's parameters at this build's protocol version.
    ///
    /// # Errors
    ///
    /// When more kinds are declared than the schema allows.
    pub fn params(&self) -> Result<HelloParams, SendError> {
        Ok(HelloParams::Provider {
            can_focus: self.can_focus,
            display_name: self.display_name.clone(),
            instance_label: self.instance_label.clone(),
            kinds: KindDeclarationList::new(self.kinds.clone()).ok_or(SendError::TooManyKinds)?,
            protocol: PROTOCOL_VERSION,
            provider_id: self.provider_id.clone(),
        })
    }
}

/// Why a provider message was not sent.
#[derive(Debug)]
pub enum SendError {
    Write(WriteError),
    /// One Thing too large for any message.
    ThingPastBudget(ItemPastBudget),
    /// More snapshot parts than the schema numbers.
    TooManyParts,
    /// More kinds than a hello holds.
    TooManyKinds,
}

impl std::fmt::Display for SendError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Write(write_error) => write!(formatter, "{write_error}"),
            Self::ThingPastBudget(past) => {
                write!(formatter, "Thing {} is too large to send", past.index)
            }
            Self::TooManyParts => write!(formatter, "the snapshot needs too many parts"),
            Self::TooManyKinds => write!(formatter, "too many kinds for one hello"),
        }
    }
}

impl std::error::Error for SendError {}

/// A focus request from the daemon, to answer with
/// [`ProviderClient::answer_focus`].
#[derive(Debug, Clone)]
pub struct FocusRequest {
    pub request_id: RequestId,
    pub local_id: LocalId,
    /// When the request was read from the daemon, which counts its timeout
    /// from about then, however long the request then waited to be taken.
    pub received_at: Instant,
}

/// A provider session.
pub struct ProviderClient {
    connection: ProtocolConnection,
    epoch: Epoch,
}

impl ProviderClient {
    /// Connects to the daemon and says hello as a provider.
    ///
    /// # Errors
    ///
    /// When the daemon cannot be reached or refuses the hello.
    pub async fn connect(
        endpoint: &DaemonEndpoint,
        hello: &ProviderHello,
    ) -> Result<Self, ClientError> {
        let stream = connect(endpoint).await.map_err(ClientError::Connect)?;
        Self::over_stream(stream, hello).await
    }

    /// As [`ProviderClient::connect`], waiting for a daemon that is not yet
    /// listening as [`connect_waiting`] does, which reports only a wait that
    /// failed. Only the connect is retried: a refused hello ends it at once.
    ///
    /// # Errors
    ///
    /// When the daemon is still not listening at the wait's bound, cannot be
    /// reached for another reason, or refuses the hello.
    pub async fn connect_waiting(
        endpoint: &DaemonEndpoint,
        hello: &ProviderHello,
        wait: &DaemonWait,
        on_failed: impl FnOnce(FailedWait),
    ) -> Result<Self, ClientError> {
        let stream = connect_waiting(endpoint, wait, on_failed)
            .await
            .map_err(ClientError::Connect)?;
        Self::over_stream(stream, hello).await
    }

    /// Says hello as a provider over a stream that is already connected.
    ///
    /// # Errors
    ///
    /// When the daemon refuses the hello.
    pub async fn over_stream<Stream: TransportStream>(
        stream: Stream,
        hello: &ProviderHello,
    ) -> Result<Self, ClientError> {
        let params = hello
            .params()
            .map_err(|_| ClientError::Hello(CallError::UnexpectedResult))?;
        let mut connection = ProtocolConnection::over_stream(stream);
        let result = connection
            .call(|id| Request::Hello {
                id,
                jsonrpc: RequestJsonrpc::X20,
                params,
            })
            .await
            .map_err(ClientError::Hello)?;
        let ResultBody::Hello { session, .. } = result else {
            return Err(ClientError::Hello(CallError::UnexpectedResult));
        };
        let SessionGrant::Provider(epoch) = session else {
            return Err(ClientError::WrongGrant);
        };
        Ok(Self { connection, epoch })
    }

    /// The epoch the daemon gave this session.
    #[must_use]
    pub fn epoch(&self) -> Epoch {
        self.epoch
    }

    #[must_use]
    pub fn counters(&self) -> &ConnectionCounters {
        &self.connection.counters
    }

    /// Sends every Thing the provider knows, as a snapshot in as many parts as
    /// the count and size bounds need, numbered from 0, the last marked last.
    ///
    /// # Errors
    ///
    /// As [`SendError`].
    pub async fn send_snapshot(&mut self, things: Vec<ProvidedThing>) -> Result<(), SendError> {
        let groups = split_by_count_and_size(
            things,
            list_capacity(PhantomData::<ProvidedThingList>),
            list_byte_budget(),
        )
        .map_err(SendError::ThingPastBudget)?;
        let part_count = groups.len();
        for (index, group) in groups.into_iter().enumerate() {
            let part = i64::try_from(index)
                .ok()
                .and_then(SnapshotPart::new)
                .ok_or(SendError::TooManyParts)?;
            self.notify(Self::snapshot_part(group, part, index + 1 == part_count))
                .await?;
        }
        Ok(())
    }

    /// Sends changes, in as many messages as the bounds need.
    ///
    /// # Errors
    ///
    /// As [`SendError`].
    pub async fn send_changes(&mut self, changes: Vec<ProviderChange>) -> Result<(), SendError> {
        let groups = split_by_count_and_size(
            changes,
            list_capacity(PhantomData::<ProviderChangeList>),
            list_byte_budget(),
        )
        .map_err(SendError::ThingPastBudget)?;
        for group in groups.into_iter().filter(|group| !group.is_empty()) {
            let changes = ProviderChangeList::new(group)
                .unwrap_or_else(|| unreachable!("each group holds at most the list's bound"));
            self.notify(Notification::ProviderChanges {
                jsonrpc: NotificationJsonrpc::X20,
                params: ProviderChangesParams { changes },
            })
            .await?;
        }
        Ok(())
    }

    /// Reports healthy, or degraded with a reason category (section 5).
    ///
    /// # Errors
    ///
    /// When the message cannot be written.
    pub async fn send_status(&mut self, status: ProviderStatus) -> Result<(), SendError> {
        self.notify(Notification::ProviderStatus {
            jsonrpc: NotificationJsonrpc::X20,
            params: ProviderStatusParams { status },
        })
        .await
    }

    /// The next focus request, or `None` once the connection has ended.
    pub async fn next_focus_request(&mut self) -> Option<FocusRequest> {
        loop {
            // The daemon sends a provider nothing else; anything else is a
            // daemon fault and is skipped.
            if let (Request::ProviderFocus { id, params, .. }, received_at) =
                self.connection.requests.recv().await?
            {
                return Some(FocusRequest {
                    request_id: id,
                    local_id: params.local_id,
                    received_at,
                });
            }
        }
    }

    /// Answers a focus request with the provider's own outcome.
    ///
    /// # Errors
    ///
    /// When the message cannot be written.
    pub async fn answer_focus(
        &mut self,
        request: &FocusRequest,
        outcome: FocusOutcome,
    ) -> Result<(), SendError> {
        self.connection
            .send(&success_response(
                request.request_id,
                ResultBody::ProviderFocus { outcome },
            ))
            .await
            .map_err(SendError::Write)
    }

    /// Ends the session with a goodbye, so the daemon records a clean end.
    pub async fn goodbye(mut self) {
        // The daemon may already have gone; a goodbye needs nothing back.
        let _ = self
            .notify(Notification::Goodbye {
                jsonrpc: NotificationJsonrpc::X20,
                params: EmptyParams {},
            })
            .await;
        self.connection.shut_down().await;
    }

    /// Sends any message, for doubles that must send what a correct provider
    /// would not.
    ///
    /// # Errors
    ///
    /// When the message cannot be written.
    pub async fn send_message(&mut self, message: &ProtocolMessage) -> Result<(), SendError> {
        self.connection
            .send(message)
            .await
            .map_err(SendError::Write)
    }

    async fn notify(&mut self, notification: Notification) -> Result<(), SendError> {
        self.send_message(&ProtocolMessage::Notification(notification))
            .await
    }

    fn snapshot_part(things: Vec<ProvidedThing>, part: SnapshotPart, last: bool) -> Notification {
        Notification::ProviderSnapshot {
            jsonrpc: NotificationJsonrpc::X20,
            params: ProviderSnapshotParams {
                last,
                part,
                things: ProvidedThingList::new(things)
                    .unwrap_or_else(|| unreachable!("each part holds at most the list's bound")),
            },
        }
    }
}
