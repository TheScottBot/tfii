//! The consumer side of the protocol: hello, the consumer operations, and a
//! subscription to the change feed (section 11).

use std::sync::atomic::Ordering;

use tfii_protocol::codec::ProtocolMessage;
use tfii_protocol::generated::{
    ChangesEventParams, ChangesSubscribeParams, ClientName, Cursor, EmptyParams, FilterField,
    FocusOutcome, HelloParams, KindDeclaration, ListLimit, MethodName, Notification,
    PROTOCOL_VERSION, ProtocolVersion, ProviderSummary, Query, Request, RequestJsonrpc, ResultBody,
    SearchLimit, SearchResult, SessionGrant, Thing, ThingId, ThingsFocusParams, ThingsGetParams,
    ThingsListParams, ThingsSearchParams,
};

use crate::connection::{CallError, ConnectionCounters, ProtocolConnection};
use crate::daemon_wait::{BUSY_PIPE_WAIT, TransportKind, wait_out_busy_pipe};
use crate::endpoint::DaemonEndpoint;
use crate::transport::{ConnectError, TransportStream, connect};

/// Why a connection did not become a session.
#[derive(Debug)]
pub enum ClientError {
    Connect(ConnectError),
    Hello(CallError),
    /// The daemon granted a session for the other role.
    WrongGrant,
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Connect(connect_error) => write!(formatter, "{connect_error}"),
            Self::Hello(call_error) => write!(formatter, "hello failed: {call_error}"),
            Self::WrongGrant => write!(formatter, "the daemon granted the other role"),
        }
    }
}

impl std::error::Error for ClientError {}

/// What the daemon said in its hello result.
#[derive(Debug, Clone)]
pub struct Welcome {
    pub protocol: ProtocolVersion,
    pub operations: Vec<MethodName>,
    pub filter_fields: Vec<FilterField>,
    pub kinds: Vec<KindDeclaration>,
}

/// Why no change event was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionError {
    /// Events arrived faster than they were read, past
    /// [`crate::connection::EVENT_QUEUE_CAPACITY`], and some were dropped.
    /// Subscribe again to start from a fresh snapshot.
    Lagged,
    /// The connection ended.
    Ended,
}

/// A consumer session.
pub struct ConsumerClient {
    connection: ProtocolConnection,
    welcome: Welcome,
}

impl ConsumerClient {
    /// Connects to the daemon and says hello as a consumer. On Windows a
    /// pipe busy for a moment is waited out within [`BUSY_PIPE_WAIT`]; a
    /// daemon that is not there is not waited for.
    ///
    /// # Errors
    ///
    /// When the daemon cannot be reached or refuses the hello.
    pub async fn connect(
        endpoint: &DaemonEndpoint,
        client_name: ClientName,
    ) -> Result<Self, ClientError> {
        let stream = wait_out_busy_pipe(&BUSY_PIPE_WAIT, TransportKind::CURRENT, || {
            connect(endpoint)
        })
        .await
        .map_err(ClientError::Connect)?;
        Self::over_stream(stream, client_name).await
    }

    /// Says hello as a consumer over a stream that is already connected.
    ///
    /// # Errors
    ///
    /// When the daemon refuses the hello.
    pub async fn over_stream<Stream: TransportStream>(
        stream: Stream,
        client_name: ClientName,
    ) -> Result<Self, ClientError> {
        let mut connection = ProtocolConnection::over_stream(stream);
        let hello = HelloParams::Consumer {
            client_name,
            protocol: PROTOCOL_VERSION,
        };
        let result = connection
            .call(|id| Request::Hello {
                id,
                jsonrpc: RequestJsonrpc::X20,
                params: hello,
            })
            .await
            .map_err(ClientError::Hello)?;
        let ResultBody::Hello {
            filter_fields,
            kinds,
            operations,
            protocol,
            session,
        } = result
        else {
            return Err(ClientError::Hello(CallError::UnexpectedResult));
        };
        if !matches!(session, SessionGrant::Consumer) {
            return Err(ClientError::WrongGrant);
        }
        Ok(Self {
            connection,
            welcome: Welcome {
                protocol,
                operations: operations.into_vec(),
                filter_fields: filter_fields.into_vec(),
                kinds: kinds.into_vec(),
            },
        })
    }

    #[must_use]
    pub fn welcome(&self) -> &Welcome {
        &self.welcome
    }

    #[must_use]
    pub fn counters(&self) -> &ConnectionCounters {
        &self.connection.counters
    }

    /// Any request, for a caller that needs one this type has no method for.
    ///
    /// # Errors
    ///
    /// As [`CallError`].
    pub async fn call(
        &mut self,
        build_request: impl FnOnce(tfii_protocol::generated::RequestId) -> Request,
    ) -> Result<ResultBody, CallError> {
        self.connection.call(build_request).await
    }

    /// One page of Things, and the cursor of the next page if there is one.
    ///
    /// # Errors
    ///
    /// As [`CallError`].
    pub async fn list(
        &mut self,
        limit: ListLimit,
        cursor: Option<Cursor>,
    ) -> Result<(Vec<Thing>, Option<Cursor>), CallError> {
        match self
            .call(|id| Request::ThingsList {
                id,
                jsonrpc: RequestJsonrpc::X20,
                params: ThingsListParams { cursor, limit },
            })
            .await?
        {
            ResultBody::ThingsList {
                next_cursor,
                things,
            } => Ok((things.into_vec(), next_cursor)),
            _ => Err(CallError::UnexpectedResult),
        }
    }

    /// Searches with the user's raw text.
    ///
    /// # Errors
    ///
    /// As [`CallError`]; a query the grammar refuses is refused with
    /// `invalid_query`.
    pub async fn search(
        &mut self,
        query: Query,
        limit: SearchLimit,
    ) -> Result<Vec<SearchResult>, CallError> {
        match self
            .call(|id| Request::ThingsSearch {
                id,
                jsonrpc: RequestJsonrpc::X20,
                params: ThingsSearchParams { limit, query },
            })
            .await?
        {
            ResultBody::ThingsSearch { results } => Ok(results.into_vec()),
            _ => Err(CallError::UnexpectedResult),
        }
    }

    /// One Thing.
    ///
    /// # Errors
    ///
    /// As [`CallError`]; an id that names no live Thing is refused with
    /// `not_found`.
    pub async fn get(&mut self, thing_id: ThingId) -> Result<Thing, CallError> {
        match self
            .call(|id| Request::ThingsGet {
                id,
                jsonrpc: RequestJsonrpc::X20,
                params: ThingsGetParams { id: thing_id },
            })
            .await?
        {
            ResultBody::ThingsGet { thing } => Ok(thing),
            _ => Err(CallError::UnexpectedResult),
        }
    }

    /// Focuses a Thing; the outcome is the provider's own (WR11).
    ///
    /// # Errors
    ///
    /// As [`CallError`].
    pub async fn focus(&mut self, thing_id: ThingId) -> Result<FocusOutcome, CallError> {
        match self
            .call(|id| Request::ThingsFocus {
                id,
                jsonrpc: RequestJsonrpc::X20,
                params: ThingsFocusParams { id: thing_id },
            })
            .await?
        {
            ResultBody::ThingsFocus { outcome } => Ok(outcome),
            _ => Err(CallError::UnexpectedResult),
        }
    }

    /// Every enabled provider id, including those with no live session,
    /// whose session list is then empty.
    ///
    /// # Errors
    ///
    /// As [`CallError`].
    pub async fn providers(&mut self) -> Result<Vec<ProviderSummary>, CallError> {
        match self
            .call(|id| Request::ProvidersList {
                id,
                jsonrpc: RequestJsonrpc::X20,
                params: EmptyParams {},
            })
            .await?
        {
            ResultBody::ProvidersList { providers } => Ok(providers.into_vec()),
            _ => Err(CallError::UnexpectedResult),
        }
    }

    /// Subscribes to the change feed, which starts with a fresh snapshot.
    /// Subscribing again, after a lag, starts again from a fresh snapshot:
    /// the first event read after this returns is that snapshot, because
    /// every event of the earlier subscription, queued or still in flight,
    /// is discarded. If the subscription fails, the next read reports a lag.
    ///
    /// # Errors
    ///
    /// As [`CallError`].
    pub async fn subscribe(&mut self) -> Result<(), CallError> {
        self.subscribe_with_filter(None).await
    }

    /// Subscribes as [`Self::subscribe`] does, to only the Things `filter`
    /// matches when one is given (section 6, revision 22). The query is sent
    /// as given and parsed only by the daemon: the snapshot holds the
    /// matching Things, a Thing that stops matching arrives as removed, and
    /// one that starts matching arrives as added. The client keeps no
    /// filter: to subscribe again after a lag, the caller passes the same
    /// filter again, or the new subscription carries every Thing.
    ///
    /// # Errors
    ///
    /// As [`CallError`]; a query the daemon's grammar refuses is
    /// [`CallError::Refused`] with the reason `invalid_query`, as a search
    /// for it would be.
    pub async fn subscribe_with_filter(&mut self, filter: Option<Query>) -> Result<(), CallError> {
        // Events of an earlier subscription are older than the snapshot this
        // one starts with: those queued, and those still in flight until the
        // response to this request, are discarded and counted.
        self.connection.begin_new_subscription();
        let subscribed = self
            .call(|id| Request::ChangesSubscribe {
                id,
                jsonrpc: RequestJsonrpc::X20,
                params: ChangesSubscribeParams { query: filter },
            })
            .await;
        match subscribed {
            Ok(ResultBody::ChangesSubscribe) => Ok(()),
            failed => {
                // No subscription is running, so the next read reports the
                // lag and the consumer subscribes again.
                self.connection.lagged.store(true, Ordering::SeqCst);
                match failed {
                    Err(call_error) => Err(call_error),
                    Ok(_) => Err(CallError::UnexpectedResult),
                }
            }
        }
    }

    /// The next change event of the subscription.
    ///
    /// # Errors
    ///
    /// [`SubscriptionError::Lagged`] once events were dropped, and
    /// [`SubscriptionError::Ended`] when the connection ends.
    pub async fn next_event(&mut self) -> Result<ChangesEventParams, SubscriptionError> {
        loop {
            if self.connection.lagged.load(Ordering::SeqCst) {
                return Err(SubscriptionError::Lagged);
            }
            match self.connection.notifications.recv().await {
                Some(Notification::ChangesEvent { params, .. }) => return Ok(params),
                // Only change events are routed here; anything else is a
                // daemon fault, counted by the reader, and skipped.
                Some(_) => {}
                None => return Err(SubscriptionError::Ended),
            }
        }
    }

    /// Ends the session politely.
    pub async fn close(mut self) {
        let goodbye = ProtocolMessage::Notification(Notification::Goodbye {
            jsonrpc: tfii_protocol::generated::NotificationJsonrpc::X20,
            params: EmptyParams {},
        });
        // The daemon may already have gone; closing needs nothing back.
        let _ = self.connection.send(&goodbye).await;
        self.connection.shut_down().await;
    }
}
