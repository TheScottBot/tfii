//! A consumer session (section 11): list, search, get, focus, list providers
//! and subscribe. A subscription starts with a snapshot and then carries
//! changes; it never replays, so a subscriber that falls behind is sent a
//! fresh snapshot instead (section 6).

use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::sync::Arc;
use std::time::Instant;

use tfii_client::bounds::list_capacity;
use tfii_client::envelope::{INVALID_PARAMS, changes_event, success_response};
use tfii_client::transport::TransportStream;
use tfii_client::wire_budget::{leading_items_within_budget, list_byte_budget};
use tfii_protocol::bounded::BoundedVec;
use tfii_protocol::codec::ProtocolMessage;
use tfii_protocol::generated::{
    ChangesEventParams, Cursor, DisplayName, FeedChange, FocusFailure, FocusOutcome,
    KindDeclaration, MethodName, Notification, ProtocolVersion, ProviderSummary,
    ProviderSummaryList, Query, RefusalReason, Request, RequestId, ResultBody, SearchResultList,
    SessionGrant, SessionSummary, Thing, ThingId, ThingList, ThingsListParams, ThingsSearchParams,
};
use tfiid_registry::FocusRoute;

use crate::connection::{
    Incoming, LineDeadline, PeerLink, next_line, refuse_repeated_hello, request_id_of,
};
use crate::events::{ConnectionRole, DaemonEvent, FocusResultCategory, RefusalCategory};
use crate::filtered_feed::SubscriptionFilter;
use crate::state::{DaemonShared, FocusAssignment};
use crate::subscription::{QueueTake, SubscriberQueue};

/// The operations a consumer may call, offered in its hello result.
pub const CONSUMER_OPERATIONS: [&str; 6] = [
    "things.list",
    "things.search",
    "things.get",
    "things.focus",
    "providers.list",
    "changes.subscribe",
];

/// A consumer's place, among those not held for providers, given back when
/// the connection ends.
struct ConsumerPlace {
    shared: Arc<DaemonShared>,
}

impl ConsumerPlace {
    fn claim(shared: &Arc<DaemonShared>) -> Option<Self> {
        let open_to_consumers = shared
            .bounds
            .maximum_connections
            .saturating_sub(shared.bounds.reserved_provider_connections);
        let mut state = shared.lock();
        if state.open_consumers >= open_to_consumers || !shared.has_place_beside_owned(&state) {
            return None;
        }
        state.open_consumers += 1;
        Some(Self {
            shared: Arc::clone(shared),
        })
    }
}

impl Drop for ConsumerPlace {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.open_consumers = state.open_consumers.saturating_sub(1);
    }
}

/// Serves a consumer whose hello was accepted, from its welcome to its end.
pub(crate) async fn serve_consumer<Stream: TransportStream>(
    mut link: PeerLink<Stream>,
    hello_request_id: RequestId,
    protocol: ProtocolVersion,
) {
    let Some(_place) = ConsumerPlace::claim(&link.shared) else {
        // The connection closes after a refusal whether or not it arrives.
        let _ = link
            .refuse_request(
                hello_request_id,
                RefusalCategory::ConsumerPlacesFull,
                RefusalReason::TooManySessions,
                "every place open to consumers is taken",
            )
            .await;
        link.close().await;
        return;
    };
    let negotiated_minor = protocol.minor.get();
    let welcome = consumer_welcome(&link, hello_request_id, protocol);
    if !link.send(&welcome).await {
        link.close().await;
        return;
    }
    link.shared.note_unlocked(&DaemonEvent::Connected {
        role: ConnectionRole::Consumer,
    });
    let mut subscription: Option<Arc<SubscriberQueue>> = None;
    let mut line_deadline: LineDeadline = None;
    loop {
        let carry_on = tokio::select! {
            next = next_line(&mut link.lines, &mut line_deadline, &link.shared) => {
                match link.after_hello(next).await {
                    Incoming::Message(message) => {
                        handle_consumer_message(&mut link, &mut subscription, negotiated_minor, message)
                            .await
                    }
                    Incoming::Refused => true,
                    Incoming::Finished => false,
                }
            }
            () = subscriber_ready(subscription.as_deref()) => {
                match subscription.clone() {
                    Some(queue) => deliver_queued(&mut link, &queue, negotiated_minor).await,
                    None => true,
                }
            }
        };
        if !carry_on {
            break;
        }
    }
    link.close().await;
}

async fn subscriber_ready(subscription: Option<&SubscriberQueue>) {
    match subscription {
        Some(queue) => queue.ready().await,
        None => std::future::pending().await,
    }
}

fn consumer_welcome<Stream>(
    link: &PeerLink<Stream>,
    request_id: RequestId,
    protocol: ProtocolVersion,
) -> ProtocolMessage {
    let operations = CONSUMER_OPERATIONS
        .iter()
        .filter_map(|operation| MethodName::try_from(*operation).ok())
        .collect();
    // Every kind a live provider declared, once, the earliest session's
    // declaration first, within the list's bound.
    let mut kinds: Vec<KindDeclaration> = Vec::new();
    for session in link.shared.lock().sessions.values() {
        for declaration in &session.kinds {
            if !kinds.iter().any(|known| known.kind == declaration.kind) {
                kinds.push(declaration.clone());
            }
        }
    }
    kinds.truncate(list_capacity(
        PhantomData::<tfii_protocol::generated::KindDeclarationList>,
    ));
    success_response(
        request_id,
        ResultBody::Hello {
            filter_fields: BoundedVec::new(tfiid_search::filter_fields()).unwrap_or_default(),
            kinds: BoundedVec::new(kinds).unwrap_or_default(),
            operations: BoundedVec::new(operations).unwrap_or_default(),
            protocol,
            session: SessionGrant::Consumer,
        },
    )
}

/// Handles one message; returns whether the connection carries on.
async fn handle_consumer_message<Stream: TransportStream>(
    link: &mut PeerLink<Stream>,
    subscription: &mut Option<Arc<SubscriberQueue>>,
    negotiated_minor: i64,
    message: ProtocolMessage,
) -> bool {
    match message {
        ProtocolMessage::Request(Request::ThingsList { id, params, .. }) => {
            list_things(link, id, &params, negotiated_minor).await
        }
        ProtocolMessage::Request(Request::ThingsSearch { id, params, .. }) => {
            search_things(link, id, &params, negotiated_minor).await
        }
        ProtocolMessage::Request(Request::ThingsGet { id, params, .. }) => {
            let found = link.shared.lock().registry.thing(&params.id).cloned();
            match found {
                Some(thing) => {
                    let thing = thing_for_minor(thing, negotiated_minor);
                    link.send(&success_response(id, ResultBody::ThingsGet { thing }))
                        .await
                }
                None => {
                    link.refuse_request(
                        id,
                        RefusalCategory::ThingNotFound,
                        RefusalReason::NotFound,
                        "no live Thing has this id",
                    )
                    .await
                }
            }
        }
        ProtocolMessage::Request(Request::ThingsFocus { id, params, .. }) => {
            let outcome = focus_thing(link, params.id).await;
            link.send(&success_response(id, ResultBody::ThingsFocus { outcome }))
                .await
        }
        ProtocolMessage::Request(Request::ProvidersList { id, .. }) => {
            list_providers(link, id, negotiated_minor).await
        }
        ProtocolMessage::Request(Request::ChangesSubscribe { id, params, .. }) => {
            subscribe(
                link,
                subscription,
                id,
                params.query.as_ref(),
                negotiated_minor,
            )
            .await
        }
        ProtocolMessage::Request(Request::Hello { id, .. }) => {
            refuse_repeated_hello(link, id).await
        }
        ProtocolMessage::Request(request @ Request::ProviderFocus { .. }) => {
            link.refuse_request(
                request_id_of(&request),
                RefusalCategory::RoleNotPermitted,
                RefusalReason::RoleNotPermitted,
                "a consumer session may not make this request",
            )
            .await
        }
        ProtocolMessage::Notification(Notification::Goodbye { .. }) => false,
        ProtocolMessage::Notification(_) => {
            // Provider notifications from a consumer: refused, and as
            // notifications, never answered.
            link.shared.refuse(RefusalCategory::RoleNotPermitted);
            true
        }
        ProtocolMessage::Response(_) => {
            link.shared.refuse(RefusalCategory::UnexpectedResponse);
            true
        }
    }
}

/// Lists Things in a stable order, a page at a time. The cursor is opaque
/// to consumers: it is the registry's generation and the offset of the next
/// page, `generation.offset`. A cursor this daemon did not give, one from
/// before a change to the Things, or one past the end is refused with
/// -32602 and counted, and the consumer lists again from the start.
async fn list_things<Stream: TransportStream>(
    link: &mut PeerLink<Stream>,
    request_id: RequestId,
    params: &ThingsListParams,
    negotiated_minor: i64,
) -> bool {
    let (generation, mut things) = {
        let state = link.shared.lock();
        let things: Vec<Thing> = state.registry.things().cloned().collect();
        (state.generation, things)
    };
    things.sort_by(|first, second| first.id.as_str().cmp(second.id.as_str()));
    let total = things.len();
    let offset = match &params.cursor {
        None => Some(0),
        Some(cursor) => offset_of_cursor(cursor, generation).filter(|offset| *offset < total),
    };
    let Some(offset) = offset else {
        return link
            .refuse_with_code(
                request_id,
                RefusalCategory::InvalidCursor,
                INVALID_PARAMS,
                "the cursor is not a current one this daemon gave; list again from the start",
            )
            .await;
    };
    let limit = usize::try_from(params.limit.get())
        .unwrap_or(usize::MAX)
        .min(list_capacity(PhantomData::<ThingList>));
    let page = leading_items_within_budget(
        things.into_iter().skip(offset).collect(),
        limit,
        list_byte_budget(),
    );
    let next_offset = offset.saturating_add(page.len());
    let next_cursor = if next_offset < total && !page.is_empty() {
        Cursor::try_from(format!("{generation}.{next_offset}")).ok()
    } else {
        None
    };
    let page = page
        .into_iter()
        .map(|thing| thing_for_minor(thing, negotiated_minor))
        .collect();
    let things = BoundedVec::new(page).unwrap_or_default();
    link.send(&success_response(
        request_id,
        ResultBody::ThingsList {
            next_cursor,
            things,
        },
    ))
    .await
}

/// The offset a cursor names, if it was given at `generation`.
fn offset_of_cursor(cursor: &Cursor, generation: u64) -> Option<usize> {
    let (given_generation, offset) = cursor.split_once('.')?;
    (decimal_digits(given_generation)?.parse::<u64>().ok()? == generation)
        .then(|| decimal_digits(offset)?.parse::<usize>().ok())
        .flatten()
}

/// The text, if it is only ASCII digits, as the daemon writes a cursor's
/// parts; integer parsing alone would also take a leading `+`.
fn decimal_digits(text: &str) -> Option<&str> {
    (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())).then_some(text)
}

async fn search_things<Stream: TransportStream>(
    link: &mut PeerLink<Stream>,
    request_id: RequestId,
    params: &ThingsSearchParams,
    negotiated_minor: i64,
) -> bool {
    let started = Instant::now();
    let shared = Arc::clone(&link.shared);
    let searched = {
        let mut state = shared.lock();
        match state.search_index() {
            Err(_) => Err(SearchFailure::Index),
            Ok(index) => index
                .search(params, shared.configuration.recency())
                .map_err(|refusal| SearchFailure::Query(refusal.detail().as_str().to_owned())),
        }
    };
    match searched {
        Ok(results) => {
            let results = leading_items_within_budget(
                results,
                list_capacity(PhantomData::<SearchResultList>),
                list_byte_budget(),
            );
            shared.note_unlocked(&DaemonEvent::Searched {
                latency_microseconds: u64::try_from(started.elapsed().as_micros())
                    .unwrap_or(u64::MAX),
                results: results.len(),
            });
            let results = results
                .into_iter()
                .map(|mut result| {
                    result.thing = thing_for_minor(result.thing, negotiated_minor);
                    result
                })
                .collect();
            let results = BoundedVec::new(results).unwrap_or_default();
            link.send(&success_response(
                request_id,
                ResultBody::ThingsSearch { results },
            ))
            .await
        }
        Err(SearchFailure::Query(detail)) => {
            link.refuse_request(
                request_id,
                RefusalCategory::InvalidQuery,
                RefusalReason::InvalidQuery,
                &detail,
            )
            .await
        }
        Err(SearchFailure::Index) => {
            link.refuse_request(
                request_id,
                RefusalCategory::SearchIndexRefused,
                RefusalReason::InternalError,
                "the search index could not be built",
            )
            .await
        }
    }
}

enum SearchFailure {
    Query(String),
    Index,
}

/// Routes a focus to the session that owns the Thing and waits, at most the
/// focus timeout, for its outcome (section 8). An id naming no live Thing is
/// not found without asking any provider.
async fn focus_thing<Stream>(link: &PeerLink<Stream>, id: ThingId) -> FocusOutcome {
    let shared = Arc::clone(&link.shared);
    let route = {
        let state = shared.lock();
        match state.registry.route_focus(&id) {
            FocusRoute::NotFound => None,
            FocusRoute::Session { epoch, local_id } => state
                .sessions
                .get(&epoch)
                .map(|session| (session.can_focus, session.focus_route.clone(), local_id)),
        }
    };
    let outcome = match route {
        None => FocusOutcome::NotFound,
        Some((false, _, _)) => FocusOutcome::Failed {
            detail: tfii_protocol::generated::Detail::try_from("this provider cannot focus").ok(),
            reason: FocusFailure::Other,
        },
        Some((true, focus_route, local_id)) => {
            let (reply, answer) = tokio::sync::oneshot::channel();
            match focus_route.try_send(FocusAssignment { local_id, reply }) {
                Ok(()) => {
                    let timeout = shared.clock.sleep(shared.bounds.focus_timeout);
                    tokio::select! {
                        answered = answer => answered.unwrap_or_else(|_| provider_unavailable()),
                        () = timeout => FocusOutcome::Failed {
                            detail: None,
                            reason: FocusFailure::TimedOut,
                        },
                    }
                }
                Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                    shared.refuse(RefusalCategory::FocusQueueFull);
                    provider_unavailable()
                }
                Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => provider_unavailable(),
            }
        }
    };
    let category = match &outcome {
        FocusOutcome::Focused => FocusResultCategory::Focused,
        FocusOutcome::NotFound => FocusResultCategory::NotFound,
        FocusOutcome::Failed { reason, .. } => FocusResultCategory::Failed(*reason),
    };
    let mut state = shared.lock();
    if matches!(outcome, FocusOutcome::Focused) {
        state.note_focused(id);
    }
    shared.note(&mut state, &DaemonEvent::FocusAnswered { result: category });
    outcome
}

const fn provider_unavailable() -> FocusOutcome {
    FocusOutcome::Failed {
        detail: None,
        reason: FocusFailure::ProviderUnavailable,
    }
}

/// The minor version of protocol major 0 that added a Thing's position
/// among its siblings (specification revision 29).
const POSITION_SINCE_MINOR: i64 = 3;

/// A Thing as a consumer that negotiated `negotiated_minor` may be sent it:
/// without its position before the minor version that added the field, as
/// a peer is never sent anything newer. Nothing else in the Thing is newer
/// than 0.1.
fn thing_for_minor(mut thing: Thing, negotiated_minor: i64) -> Thing {
    if negotiated_minor < POSITION_SINCE_MINOR {
        thing.details.position = None;
    }
    thing
}

/// A change event with each Thing it carries as [`thing_for_minor`] gives it.
fn event_for_minor(mut event: ChangesEventParams, negotiated_minor: i64) -> ChangesEventParams {
    event.change = match event.change {
        FeedChange::Snapshot { last, part, things } => FeedChange::Snapshot {
            last,
            part,
            // As many Things as before, so always within the bound.
            things: BoundedVec::new(
                things
                    .into_vec()
                    .into_iter()
                    .map(|thing| thing_for_minor(thing, negotiated_minor))
                    .collect(),
            )
            .unwrap_or_default(),
        },
        FeedChange::Added { thing } => FeedChange::Added {
            thing: thing_for_minor(thing, negotiated_minor),
        },
        FeedChange::Changed { thing } => FeedChange::Changed {
            thing: thing_for_minor(thing, negotiated_minor),
        },
        removed @ FeedChange::Removed { .. } => removed,
    };
    event
}

/// The minor version of protocol major 0 that added the provider process id
/// to each session summary (WD23, specification revision 28).
const PROCESS_ID_SINCE_MINOR: i64 = 2;

/// Lists each enabled provider with a live session, in provider id order,
/// its sessions in the order they began. Each session carries the process
/// id its transport read, if any, but only for a consumer that negotiated a
/// minor version that has the field: a peer is never sent anything newer.
async fn list_providers<Stream: TransportStream>(
    link: &mut PeerLink<Stream>,
    request_id: RequestId,
    negotiated_minor: i64,
) -> bool {
    let sends_process_ids = negotiated_minor >= PROCESS_ID_SINCE_MINOR;
    let summaries = {
        let state = link.shared.lock();
        // Every enabled provider, so one that is down is listed with no
        // sessions; by its last display name, or its id if it never came.
        let mut grouped: BTreeMap<String, (ProviderSummary, Vec<SessionSummary>)> = link
            .shared
            .configuration
            .enabled_providers()
            .filter_map(|provider_id| {
                let display_name = match state.display_names.get(provider_id) {
                    Some(display_name) => display_name.clone(),
                    None => DisplayName::try_from(provider_id.as_str()).ok()?,
                };
                Some((
                    provider_id.to_string(),
                    (
                        ProviderSummary {
                            display_name,
                            provider_id: provider_id.clone(),
                            sessions: BoundedVec::default(),
                        },
                        Vec::new(),
                    ),
                ))
            })
            .collect();
        for session in state.sessions.values() {
            let Some(entry) = grouped.get_mut(session.provider_id.as_str()) else {
                continue;
            };
            entry.0.display_name = session.display_name.clone();
            entry.1.push(SessionSummary {
                instance_label: session.instance_label.clone(),
                process_id: session.process_id.filter(|_| sends_process_ids),
                status: session.status.clone(),
            });
        }
        grouped
            .into_values()
            .map(|(mut summary, sessions)| {
                // The configuration bounds sessions per provider to what a
                // summary holds, so none is ever cut here.
                summary.sessions = BoundedVec::new(sessions).unwrap_or_default();
                summary
            })
            .collect::<Vec<_>>()
    };
    match BoundedVec::<ProviderSummary, { list_capacity(PhantomData::<ProviderSummaryList>) }>::new(
        summaries,
    ) {
        Some(providers) => {
            link.send(&success_response(
                request_id,
                ResultBody::ProvidersList { providers },
            ))
            .await
        }
        None => {
            link.refuse_request(
                request_id,
                RefusalCategory::SnapshotTooLarge,
                RefusalReason::InternalError,
                "more providers are live than a listing holds",
            )
            .await
        }
    }
}

/// Starts or restarts a subscription: registers the queue and takes the
/// snapshot under one lock, so every change after the snapshot is queued and
/// none before it is. A filter query is parsed here, once, and refused as
/// search refuses it (section 6, revision 22). A refused subscription ends
/// any earlier one on the connection, so a client never takes the earlier
/// one's changes for the refused one's.
async fn subscribe<Stream: TransportStream>(
    link: &mut PeerLink<Stream>,
    subscription: &mut Option<Arc<SubscriberQueue>>,
    request_id: RequestId,
    filter_query: Option<&Query>,
    negotiated_minor: i64,
) -> bool {
    *subscription = None;
    let shared = Arc::clone(&link.shared);
    let filter = match filter_query.map(|query| tfiid_search::parse_query(query.as_str())) {
        None => None,
        Some(Ok(parsed)) => Some(SubscriptionFilter::new(parsed)),
        Some(Err(refusal)) => {
            return link
                .refuse_request(
                    request_id,
                    RefusalCategory::InvalidQuery,
                    RefusalReason::InvalidQuery,
                    refusal.detail().as_str(),
                )
                .await;
        }
    };
    let started = {
        let mut state = shared.lock();
        let capacity = shared.bounds.subscriber_queue_events;
        let byte_budget = shared.bounds.subscriber_queue_bytes;
        if filter.is_some()
            && state.filtered_subscribers() >= shared.bounds.maximum_filtered_subscriptions
        {
            None
        } else {
            let queue = Arc::new(match filter {
                Some(filter) => SubscriberQueue::filtered(capacity, byte_budget, filter),
                None => SubscriberQueue::new(capacity, byte_budget),
            });
            Some(state.subscription_snapshot(queue.filter()).map(|snapshot| {
                state.add_subscriber(&queue);
                (queue, snapshot)
            }))
        }
    };
    let Some(started) = started else {
        return link
            .refuse_request(
                request_id,
                RefusalCategory::FilteredSubscriptionsFull,
                RefusalReason::TooManySessions,
                "as many subscriptions with a query are open as are allowed",
            )
            .await;
    };
    match started {
        Ok((queue, snapshot)) => {
            *subscription = Some(queue);
            if !link
                .send(&success_response(request_id, ResultBody::ChangesSubscribe))
                .await
            {
                return false;
            }
            let filter = subscription.as_deref().and_then(SubscriberQueue::filter);
            send_events(link, snapshot.iter().cloned(), filter, negotiated_minor).await
        }
        Err(category) => {
            link.refuse_request(
                request_id,
                category,
                RefusalReason::InternalError,
                "the snapshot could not be made",
            )
            .await
        }
    }
}

/// Sends what the subscriber's queue holds, or a fresh snapshot if it fell
/// behind.
async fn deliver_queued<Stream: TransportStream>(
    link: &mut PeerLink<Stream>,
    queue: &SubscriberQueue,
    negotiated_minor: i64,
) -> bool {
    match queue.take() {
        QueueTake::Events(events) => {
            send_events(link, events, queue.filter(), negotiated_minor).await
        }
        QueueTake::Empty => true,
        QueueTake::Lagging => {
            let shared = Arc::clone(&link.shared);
            let snapshot = {
                let mut state = shared.lock();
                let snapshot = state.subscription_snapshot(queue.filter());
                if snapshot.is_ok() {
                    queue.restart_after_lag();
                }
                snapshot
            };
            match snapshot {
                Ok(events) => {
                    send_events(
                        link,
                        events.iter().cloned(),
                        queue.filter(),
                        negotiated_minor,
                    )
                    .await
                }
                Err(category) => {
                    // Without a snapshot the subscriber cannot be brought up
                    // to date, and a feed with a gap would mislead it.
                    shared.refuse(category);
                    false
                }
            }
        }
    }
}

/// Sends change events, numbered by a filtered subscription's own count
/// when it has a filter. A filtered subscription that has used every number
/// `Sequence` holds is ended rather than send a number twice, counted as a
/// feed too large to number. A snapshot's parts are copied one at a time, as
/// each is sent.
async fn send_events<Stream: TransportStream>(
    link: &mut PeerLink<Stream>,
    events: impl IntoIterator<Item = ChangesEventParams, IntoIter: Send> + Send,
    filter: Option<&SubscriptionFilter>,
    negotiated_minor: i64,
) -> bool {
    for event in events {
        let event = event_for_minor(event, negotiated_minor);
        let numbered = match filter {
            Some(filter) => filter.number(event),
            None => Ok(event),
        };
        let Ok(event) = numbered else {
            link.shared.refuse(RefusalCategory::SnapshotTooLarge);
            return false;
        };
        if !link.send(&changes_event(event)).await {
            return false;
        }
    }
    true
}
