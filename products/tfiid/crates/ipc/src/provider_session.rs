//! A provider session through the registry (section 5): the hello's checks,
//! snapshot, changes, status, focus routing and goodbye, and what its end
//! means for restarts (WD2).

use std::collections::BTreeMap;
use std::sync::Arc;

use tfii_client::envelope::{INVALID_PARAMS, success_response};
use tfii_client::transport::TransportStream;
use tfii_program_identity::ProgramDoubt;
use tfii_protocol::bounded::BoundedVec;
use tfii_protocol::codec::ProtocolMessage;
use tfii_protocol::generated::{
    Detail, FeedChange, FocusFailure, FocusOutcome, HelloParams, MethodName, Notification,
    ProcessId, ProtocolVersion, ProvidedThing, ProviderChange, ProviderChangesParams,
    ProviderFocusParams, ProviderId, ProviderSnapshotParams, ProviderStatus, RefusalReason,
    Request, RequestId, RequestJsonrpc, Response, ResultBody,
};
use tfiid_registry::{ProviderSessionHello, SessionEpoch, SessionRefusal};
use tokio::sync::{mpsc, oneshot};

use crate::configuration::ProviderLifecycle;
use crate::connection::{
    Incoming, LineDeadline, PeerLink, next_line, refuse_repeated_hello, request_id_of,
};
use crate::events::{DaemonEvent, RefusalCategory, SessionEndReason};
use crate::replacement_window::ReplacementWindow;
use crate::state::{
    DaemonShared, DaemonState, FocusAssignment, LiveProviderSession, encoded_bytes,
};
use crate::thing_accounting::{Admission, Offering, PartOrder, details_fingerprint};

/// What a provider may send once welcomed, offered in its welcome for
/// capability discovery (section 11). It answers `provider.focus` requests
/// too, which the daemon sends.
pub const PROVIDER_OPERATIONS: [&str; 4] = [
    "provider.snapshot",
    "provider.changes",
    "provider.status",
    "goodbye",
];

/// A provider session the daemon has welcomed.
pub(crate) struct OpenedSession {
    epoch: SessionEpoch,
    provider_id: ProviderId,
    lifecycle: ProviderLifecycle,
    focus_assignments: mpsc::Receiver<FocusAssignment>,
}

/// Why a provider's hello is refused.
struct HelloRefusal {
    category: RefusalCategory,
    reason: Option<RefusalReason>,
    message: &'static str,
}

impl HelloRefusal {
    const fn with_reason(
        category: RefusalCategory,
        reason: RefusalReason,
        message: &'static str,
    ) -> Self {
        Self {
            category,
            reason: Some(reason),
            message,
        }
    }
}

/// Checks a provider's hello and opens its session, or refuses it. What its
/// program is comes first, off this thread. The other
/// checks and the opening happen under one lock, so two hellos of a single
/// instance provider can never both pass. `None` means the connection is to
/// close.
pub(crate) async fn open_provider_session<Stream: TransportStream>(
    link: &mut PeerLink<Stream>,
    request_id: RequestId,
    protocol: ProtocolVersion,
    hello: HelloParams,
) -> Option<OpenedSession> {
    let opened = match check_program(link, &hello).await {
        Ok(()) => admit(link, &hello),
        Err(refusal) => Err(refusal),
    };
    let declared_kinds = match &hello {
        HelloParams::Provider { kinds, .. } => kinds.clone(),
        HelloParams::Consumer { .. } => BoundedVec::default(),
    };
    match opened {
        Ok(session) => {
            let welcome = success_response(
                request_id,
                ResultBody::Hello {
                    filter_fields: BoundedVec::new(tfiid_search::filter_fields())
                        .unwrap_or_default(),
                    kinds: declared_kinds,
                    operations: BoundedVec::new(
                        PROVIDER_OPERATIONS
                            .iter()
                            .filter_map(|operation| MethodName::try_from(*operation).ok())
                            .collect(),
                    )
                    .unwrap_or_default(),
                    protocol,
                    session: session.epoch.grant(),
                },
            );
            if link.send(&welcome).await {
                Some(session)
            } else {
                end_session(link, &session, false);
                None
            }
        }
        Err(refusal) => {
            link.shared.refuse(refusal.category);
            let answer = match refusal.reason {
                Some(reason) => {
                    tfii_client::envelope::refusal_response(request_id, reason, refusal.message)
                }
                None => tfii_client::envelope::error_response(
                    tfii_protocol::generated::NullableRequestId(Some(request_id)),
                    INVALID_PARAMS,
                    refusal.message,
                    None,
                ),
            };
            // The connection closes after a refusal whether or not it arrives.
            let _ = link.send(&answer).await;
            None
        }
    }
}

/// Whether the peer may give this provider id at all: it is enabled, and the
/// peer runs its program where the daemon checks that.
async fn check_program<Stream>(
    link: &PeerLink<Stream>,
    hello: &HelloParams,
) -> Result<(), HelloRefusal> {
    let HelloParams::Provider { provider_id, .. } = hello else {
        unreachable!("only a provider hello is checked here")
    };
    let shared = &link.shared;
    if !shared.configuration.is_enabled(provider_id) {
        return Err(HelloRefusal::with_reason(
            RefusalCategory::ProviderNotEnabled,
            RefusalReason::ProviderNotEnabled,
            "this provider is not enabled",
        ));
    }
    shared
        .provider_programs
        .check(provider_id, link.peer_program)
        .await
        .map_err(refusal_of_program)
}

fn refusal_of_program(doubt: ProgramDoubt) -> HelloRefusal {
    let (category, message) = match doubt {
        ProgramDoubt::AnotherProgram => (
            RefusalCategory::ProviderProgramUnrecognised,
            "only tfii's own signed program may be this provider",
        ),
        ProgramDoubt::Replaced => (
            RefusalCategory::ProviderProgramReplaced,
            "this program's file was replaced after it started; start it again",
        ),
        ProgramDoubt::Gone => (
            RefusalCategory::ConnectionClosedBeforeCheck,
            "the program that connected has ended",
        ),
    };
    HelloRefusal::with_reason(category, RefusalReason::RoleNotPermitted, message)
}

fn admit<Stream>(
    link: &PeerLink<Stream>,
    hello: &HelloParams,
) -> Result<OpenedSession, HelloRefusal> {
    let HelloParams::Provider {
        can_focus,
        display_name,
        instance_label,
        kinds,
        provider_id,
        ..
    } = hello
    else {
        unreachable!("only a provider hello is admitted here")
    };
    let shared = &link.shared;
    // Ownership comes only from the table built into the daemon; nothing a
    // provider says in its hello can make it owned (section 15).
    let lifecycle = shared.owned_providers.lifecycle_of(provider_id);
    let mut state = shared.lock();
    if lifecycle == ProviderLifecycle::OwnedSingleInstance
        && state
            .sessions
            .values()
            .any(|session| &session.provider_id == provider_id)
    {
        return Err(HelloRefusal::with_reason(
            RefusalCategory::SingleInstanceAlreadyLive,
            RefusalReason::TooManySessions,
            "this provider runs as a single instance, and one is live",
        ));
    }
    if lifecycle == ProviderLifecycle::OwnedByAnotherApplication
        && !shared.has_place_beside_owned(&state)
    {
        return Err(HelloRefusal::with_reason(
            RefusalCategory::ProviderPlacesFull,
            RefusalReason::TooManySessions,
            "every place not held for the providers tfii owns is taken",
        ));
    }
    let session_hello = ProviderSessionHello::try_from(hello.clone())
        .unwrap_or_else(|_| unreachable!("the hello is a provider's"));
    let epoch = state
        .registry
        .open_session(session_hello)
        .map_err(refusal_of_session)?;
    let (focus_route, focus_assignments) =
        mpsc::channel(shared.bounds.pending_focus_requests_per_session);
    state.sessions.insert(
        epoch,
        LiveProviderSession {
            provider_id: provider_id.clone(),
            display_name: display_name.clone(),
            instance_label: instance_label.clone(),
            kinds: kinds.to_vec(),
            can_focus: *can_focus,
            status: ProviderStatus::Healthy,
            focus_route,
            // Every u32 is within the ProcessId bound.
            process_id: link
                .peer_process_id
                .and_then(|process_id| ProcessId::new(i64::from(process_id))),
        },
    );
    state.thing_accounts.open(
        epoch,
        lifecycle != ProviderLifecycle::OwnedByAnotherApplication,
    );
    state
        .display_names
        .insert(provider_id.clone(), display_name.clone());
    // The kind labels search shows come from live sessions' hellos.
    state.invalidate_search_index();
    shared.note(
        &mut state,
        &DaemonEvent::Connected {
            role: crate::events::ConnectionRole::Provider,
        },
    );
    shared.note(
        &mut state,
        &DaemonEvent::SessionStarted {
            provider_id: provider_id.clone(),
            epoch: epoch.get(),
            lifecycle,
        },
    );
    note_any_restart(shared, &mut state, provider_id);
    Ok(OpenedSession {
        epoch,
        provider_id: provider_id.clone(),
        lifecycle,
        focus_assignments,
    })
}

fn refusal_of_session(refusal: SessionRefusal) -> HelloRefusal {
    match refusal {
        SessionRefusal::TooManySessionsForProvider => HelloRefusal::with_reason(
            RefusalCategory::TooManySessionsForProvider,
            RefusalReason::TooManySessions,
            "this provider already holds the most sessions allowed",
        ),
        SessionRefusal::KindDeclaredTwice => HelloRefusal {
            category: RefusalCategory::KindDeclaredTwice,
            reason: None,
            message: "a kind is declared more than once",
        },
        SessionRefusal::EpochsExhausted => HelloRefusal::with_reason(
            RefusalCategory::EpochsExhausted,
            RefusalReason::InternalError,
            "the daemon has no session epochs left; restart it",
        ),
    }
}

/// An owned provider back after an unexpected end was restarted by its
/// supervisor; the daemon started nothing (WD2). Counted once per end.
fn note_any_restart(shared: &DaemonShared, state: &mut DaemonState, provider_id: &ProviderId) {
    let Some(waiting) = state.awaiting_restart.get_mut(provider_id) else {
        return;
    };
    *waiting = waiting.saturating_sub(1);
    if *waiting == 0 {
        state.awaiting_restart.remove(provider_id);
    }
    shared.note(
        state,
        &DaemonEvent::ProviderRestarted {
            provider_id: provider_id.clone(),
        },
    );
}

/// Focus requests sent to the provider and not yet answered, by request id.
struct PendingFocus {
    capacity: usize,
    next_request_id: i64,
    waiting: BTreeMap<i64, oneshot::Sender<FocusOutcome>>,
}

impl PendingFocus {
    /// Allocates a request id for a new focus request, or `None` when the
    /// session already has as many outstanding as it may.
    fn admit(
        &mut self,
        reply: oneshot::Sender<FocusOutcome>,
    ) -> Result<RequestId, oneshot::Sender<FocusOutcome>> {
        // A consumer that has stopped waiting, at its timeout, has closed
        // its side; its entry is spent.
        self.waiting
            .retain(|_, waiting_reply| !waiting_reply.is_closed());
        if self.waiting.len() >= self.capacity {
            return Err(reply);
        }
        let Some(request_id) = RequestId::new(self.next_request_id) else {
            return Err(reply);
        };
        self.waiting.insert(self.next_request_id, reply);
        self.next_request_id += 1;
        Ok(request_id)
    }

    fn take(&mut self, request_id: RequestId) -> Option<oneshot::Sender<FocusOutcome>> {
        self.waiting.remove(&request_id.get())
    }
}

/// Serves a welcomed provider until its session ends.
pub(crate) async fn serve_provider<Stream: TransportStream>(
    mut link: PeerLink<Stream>,
    mut session: OpenedSession,
) {
    let mut pending = PendingFocus {
        capacity: link.shared.bounds.pending_focus_requests_per_session,
        next_request_id: 1,
        waiting: BTreeMap::new(),
    };
    let mut line_deadline: LineDeadline = None;
    let mut window = ReplacementWindow::default();
    let said_goodbye = loop {
        let step = tokio::select! {
            // First, so a peer that always has a line ready, or that leaves
            // an answer unread, cannot hold the window open. What is dropped
            // half done is this connection's alone, and it is closing.
            biased;
            () = window.closed() => {
                link.shared.refuse(RefusalCategory::ReplacementNeverFinished);
                break false;
            }
            step = serve_next(&mut link, &mut session, &mut pending, &mut line_deadline) => step,
        };
        match step {
            ProviderStep::Continue => {}
            ProviderStep::Goodbye => break true,
            ProviderStep::Close => break false,
        }
        follow_replacement(&link.shared, &session, &mut window, true);
    };
    follow_replacement(&link.shared, &session, &mut window, false);
    end_session(&link, &session, said_goodbye);
    // Waiting consumers learn the provider is gone when their replies drop.
    drop(pending);
    link.close().await;
}

/// Keeps the session's window, and its provider id's allowance, in step with
/// whether the session, while it is open, is replacing its Things.
fn follow_replacement(
    shared: &DaemonShared,
    session: &OpenedSession,
    window: &mut ReplacementWindow,
    is_open: bool,
) {
    let mut state = shared.lock();
    let is_replacing = is_open && state.thing_accounts.is_replacing(session.epoch);
    window.follow(
        is_replacing,
        state
            .replacement_allowances
            .entry(session.provider_id.clone())
            .or_default(),
        shared.bounds.replacement_window,
        shared.clock.as_ref(),
    );
}

/// Serves the provider's next message, or the next focus asked of it.
async fn serve_next<Stream: TransportStream>(
    link: &mut PeerLink<Stream>,
    session: &mut OpenedSession,
    pending: &mut PendingFocus,
    line_deadline: &mut LineDeadline,
) -> ProviderStep {
    tokio::select! {
        next = next_line(&mut link.lines, line_deadline, &link.shared) => {
            match link.after_hello(next).await {
                Incoming::Message(message) => {
                    handle_provider_message(link, session, pending, message).await
                }
                Incoming::Refused => ProviderStep::Continue,
                Incoming::Finished => ProviderStep::Close,
            }
        }
        assignment = session.focus_assignments.recv() => {
            let Some(FocusAssignment { local_id, reply }) = assignment else {
                return ProviderStep::Continue;
            };
            match pending.admit(reply) {
                Ok(request_id) => {
                    let request = ProtocolMessage::Request(Request::ProviderFocus {
                        id: request_id,
                        jsonrpc: RequestJsonrpc::X20,
                        params: ProviderFocusParams { local_id },
                    });
                    if !link.send(&request).await {
                        return ProviderStep::Close;
                    }
                }
                Err(reply) => {
                    link.shared.refuse(RefusalCategory::FocusQueueFull);
                    let _ = reply.send(provider_unavailable());
                }
            }
            ProviderStep::Continue
        }
    }
}

fn provider_unavailable() -> FocusOutcome {
    FocusOutcome::Failed {
        detail: None,
        reason: FocusFailure::ProviderUnavailable,
    }
}

enum ProviderStep {
    Continue,
    Goodbye,
    Close,
}

async fn handle_provider_message<Stream: TransportStream>(
    link: &mut PeerLink<Stream>,
    session: &OpenedSession,
    pending: &mut PendingFocus,
    message: ProtocolMessage,
) -> ProviderStep {
    let shared = Arc::clone(&link.shared);
    match message {
        ProtocolMessage::Notification(Notification::ProviderSnapshot { params, .. }) => {
            apply_snapshot_part(&shared, session, params);
        }
        ProtocolMessage::Notification(Notification::ProviderChanges { params, .. }) => {
            apply_changes(&shared, session, params);
        }
        ProtocolMessage::Notification(Notification::ProviderStatus { params, .. }) => {
            // Every report is counted; a provider reports on change (section
            // 5), so a repeat is rare and still worth seeing in the counts.
            let degraded = match &params.status {
                ProviderStatus::Healthy => None,
                ProviderStatus::Degraded { reason, .. } => Some(*reason),
            };
            let mut state = shared.lock();
            if let Some(live) = state.sessions.get_mut(&session.epoch) {
                live.status = params.status;
            }
            shared.note(
                &mut state,
                &DaemonEvent::StatusChanged {
                    provider_id: session.provider_id.clone(),
                    epoch: session.epoch.get(),
                    degraded,
                },
            );
        }
        ProtocolMessage::Notification(Notification::Goodbye { .. }) => {
            return ProviderStep::Goodbye;
        }
        ProtocolMessage::Notification(Notification::ChangesEvent { .. }) => {
            shared.refuse(RefusalCategory::RoleNotPermitted);
        }
        ProtocolMessage::Request(Request::Hello { id, .. }) => {
            if !refuse_repeated_hello(link, id).await {
                return ProviderStep::Close;
            }
        }
        ProtocolMessage::Request(request) => {
            let refused = link
                .refuse_request(
                    request_id_of(&request),
                    RefusalCategory::RoleNotPermitted,
                    RefusalReason::RoleNotPermitted,
                    "a provider session may not make this request",
                )
                .await;
            if !refused {
                return ProviderStep::Close;
            }
        }
        ProtocolMessage::Response(Response::Success {
            id,
            result: ResultBody::ProviderFocus { outcome },
            ..
        }) => {
            // A consumer that stopped waiting at the timeout has closed its
            // side, so a result for it is late, and counted as such.
            let delivered = pending
                .take(id)
                .is_some_and(|reply| reply.send(outcome).is_ok());
            if !delivered {
                shared.refuse(RefusalCategory::LateFocusResult);
            }
        }
        ProtocolMessage::Response(Response::Failure { id, .. }) => {
            // A provider that answers a focus request with an error has
            // failed to focus; the error's text is its own and not passed on.
            match id.0.and_then(|request_id| pending.take(request_id)) {
                Some(reply) => {
                    let _ = reply.send(FocusOutcome::Failed {
                        detail: Detail::try_from("the provider answered with an error").ok(),
                        reason: FocusFailure::Other,
                    });
                }
                None => shared.refuse(RefusalCategory::UnexpectedResponse),
            }
        }
        ProtocolMessage::Response(Response::Success { .. }) => {
            shared.refuse(RefusalCategory::UnexpectedResponse);
        }
    }
    ProviderStep::Continue
}

/// Applies a snapshot part, without the Things past the byte and total
/// bounds. A part out of order goes to the registry as it came, which
/// refuses and counts it.
fn apply_snapshot_part(
    shared: &DaemonShared,
    session: &OpenedSession,
    mut params: ProviderSnapshotParams,
) {
    let mut state = shared.lock();
    state.thing_accounts.begin_report(session.epoch);
    let in_order = state
        .thing_accounts
        .begin_snapshot_part(session.epoch, params.part.get())
        == PartOrder::InOrder;
    if in_order {
        let things = std::mem::take(&mut params.things).into_vec();
        let admitted: Vec<ProvidedThing> = things
            .into_iter()
            .filter(|thing| admit_or_count(shared, &mut state, session.epoch, thing))
            .collect();
        params.things = BoundedVec::new(admitted)
            .unwrap_or_else(|| unreachable!("filtering never lengthens the list"));
    }
    let completes = in_order && params.last;
    if let Ok(outcome) = state.registry.apply_snapshot_part(session.epoch, params) {
        shared.publish(&mut state, &session.provider_id, &outcome);
        state.settle_report(
            session.epoch,
            &session.provider_id,
            &outcome.refusals,
            completes,
        );
    }
}

/// Applies changes, without additions past the byte and total bounds, and
/// without changes to Things the session never reported.
fn apply_changes(
    shared: &DaemonShared,
    session: &OpenedSession,
    mut params: ProviderChangesParams,
) {
    let mut state = shared.lock();
    state.thing_accounts.begin_report(session.epoch);
    let changes = std::mem::take(&mut params.changes).into_vec();
    let admitted: Vec<ProviderChange> = changes
        .into_iter()
        .filter(|change| match change {
            ProviderChange::Changed { thing }
                if !state.thing_accounts.holds(session.epoch, &thing.local_id) =>
            {
                shared.note(
                    &mut state,
                    &DaemonEvent::Refused {
                        category: RefusalCategory::ChangedThingNeverReported,
                    },
                );
                false
            }
            ProviderChange::Added { thing } | ProviderChange::Changed { thing } => {
                admit_or_count(shared, &mut state, session.epoch, thing)
            }
            ProviderChange::Removed { local_id } => {
                state.thing_accounts.remove(session.epoch, local_id);
                true
            }
        })
        .collect();
    params.changes = BoundedVec::new(admitted)
        .unwrap_or_else(|| unreachable!("filtering never lengthens the list"));
    if let Ok(outcome) = state.registry.apply_changes(session.epoch, params) {
        shared.publish(&mut state, &session.provider_id, &outcome);
        state.settle_report(
            session.epoch,
            &session.provider_id,
            &outcome.refusals,
            false,
        );
    }
}

/// Admits a Thing under the byte and total bounds, or counts its refusal.
fn admit_or_count(
    shared: &DaemonShared,
    state: &mut DaemonState,
    epoch: SessionEpoch,
    thing: &ProvidedThing,
) -> bool {
    match state.thing_accounts.admit(
        epoch,
        &thing.local_id,
        Offering {
            bytes: encoded_bytes(thing),
            fingerprint: details_fingerprint(&thing.details),
        },
        &shared.bounds,
    ) {
        Admission::Counted | Admission::LeftToRegistry => true,
        Admission::Refused(category) => {
            shared.note(state, &DaemonEvent::Refused { category });
            false
        }
    }
}

/// Ends a session in the registry, removing its Things at once (WR9), and
/// records how it ended. An owned provider's end without a goodbye is
/// unexpected, and its next session counts as a restart; a provider whose
/// lifecycle belongs to another application simply ended.
fn end_session<Stream>(link: &PeerLink<Stream>, session: &OpenedSession, said_goodbye: bool) {
    let shared = &link.shared;
    let mut state = shared.lock();
    state.thing_accounts.close(session.epoch);
    state.sessions.remove(&session.epoch);
    state.invalidate_search_index();
    let things_removed = match state.registry.end_session(session.epoch) {
        Ok(outcome) => {
            let removed = outcome
                .feed_changes
                .iter()
                .filter(|event| matches!(event.change, FeedChange::Removed { .. }))
                .count();
            shared.publish(&mut state, &session.provider_id, &outcome);
            removed
        }
        Err(_) => 0,
    };
    let reason = if said_goodbye {
        SessionEndReason::Goodbye
    } else if session.lifecycle == ProviderLifecycle::OwnedByAnotherApplication {
        SessionEndReason::EndedByOwningApplication
    } else {
        *state
            .awaiting_restart
            .entry(session.provider_id.clone())
            .or_insert(0) += 1;
        SessionEndReason::UnexpectedEnd
    };
    shared.note(
        &mut state,
        &DaemonEvent::SessionEnded {
            provider_id: session.provider_id.clone(),
            epoch: session.epoch.get(),
            reason,
            things_removed,
        },
    );
}
