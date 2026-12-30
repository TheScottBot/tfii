//! What the daemon counts and logs (section 21, datum 0.15). Every event is
//! counted and written once, from one place, as a structured line. No event
//! carries a title, a URL, a path, a metadata value or a query: only
//! provider ids, epochs, reason categories and counts.

use std::collections::BTreeMap;
use std::io::Write;

use serde::Serialize;
use tfii_protocol::generated::{DegradedReason, FocusFailure, ProviderId};

use crate::configuration::ProviderLifecycle;

/// What a connection is for, once its hello is accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionRole {
    Consumer,
    Provider,
}

/// Why something was refused, by category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalCategory {
    PeerUserMismatch,
    PeerUserUnknown,
    /// The peer was gone before its credentials could be read.
    ConnectionClosedBeforeCheck,
    TooManyConnections,
    /// A consumer's hello when every place not held for providers is taken.
    ConsumerPlacesFull,
    /// A provider's hello, not an owned one, when every place but those held
    /// for owned providers is taken.
    ProviderPlacesFull,
    /// A subscription with a query when as many as allowed are open.
    FilteredSubscriptionsFull,
    /// A line begun after hello was not finished in time.
    LineNeverFinished,
    /// A provider session went on replacing its Things past the replacement
    /// window, holding more than a bound meanwhile.
    ReplacementNeverFinished,
    /// A Thing past its session's byte budget.
    SessionByteBudgetReached,
    /// A Thing past the bound across all sessions.
    TotalThingBoundReached,
    /// A Thing past the byte bound across all sessions.
    TotalThingBytesReached,
    /// A connection yet to say hello whose place went to a newer
    /// connection, when every place was taken; closed.
    PlaceTakenBeforeHello,
    /// A `changed` naming a local id the session does not hold; a provider
    /// reports a Thing before it changes it.
    ChangedThingNeverReported,
    HelloTimedOut,
    HelloRequired,
    HelloRepeated,
    UnsupportedVersion,
    ProviderNotEnabled,
    /// A provider's hello from a process that does not run the program tfii
    /// signs for that provider id, with the daemon's own certificate.
    ProviderProgramUnrecognised,
    /// A provider's hello from a program whose file was replaced or removed
    /// after it started, so macOS can no longer say what it is.
    ProviderProgramReplaced,
    TooManySessionsForProvider,
    SingleInstanceAlreadyLive,
    KindDeclaredTwice,
    EpochsExhausted,
    RoleNotPermitted,
    OversizedLine,
    UnparseableLine,
    InvalidRequest,
    MethodNotFound,
    InvalidParams,
    InvalidQuery,
    InvalidCursor,
    ThingNotFound,
    UnexpectedResponse,
    LateFocusResult,
    FocusQueueFull,
    WriteTimedOut,
    SnapshotTooLarge,
    SearchIndexRefused,
    ThingPastMessageBudget,
    AcceptFailed,
}

/// How a provider session ended (section 21).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionEndReason {
    /// The provider said goodbye.
    Goodbye,
    /// An owned provider's connection ended without a goodbye.
    UnexpectedEnd,
    /// A provider whose lifecycle belongs to another application ended
    /// without a goodbye: the application stopped it, which is no failure.
    EndedByOwningApplication,
}

/// A focus request's result, by category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FocusResultCategory {
    Focused,
    NotFound,
    Failed(FocusFailure),
}

/// One thing that happened.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum DaemonEvent {
    Connected {
        role: ConnectionRole,
    },
    Refused {
        category: RefusalCategory,
    },
    SessionStarted {
        provider_id: ProviderId,
        epoch: i64,
        lifecycle: ProviderLifecycle,
    },
    SessionEnded {
        provider_id: ProviderId,
        epoch: i64,
        reason: SessionEndReason,
        things_removed: usize,
    },
    /// An owned provider's new session after an unexpected end (WD2). The
    /// daemon started nothing; the provider's own supervisor did.
    ProviderRestarted {
        provider_id: ProviderId,
    },
    StatusChanged {
        provider_id: ProviderId,
        epoch: i64,
        /// `None` for healthy.
        degraded: Option<DegradedReason>,
    },
    Searched {
        latency_microseconds: u64,
        results: usize,
    },
    FocusAnswered {
        result: FocusResultCategory,
    },
    /// A lagging subscriber was sent a fresh snapshot instead of the changes
    /// it could not take.
    SubscriberResnapshot,
    /// The registry refused part of a provider's report; it counts each
    /// refusal by category itself.
    ReportPartlyRefused {
        provider_id: ProviderId,
        refusals: usize,
    },
}

/// Where events are written.
pub trait EventLog: Send + Sync + 'static {
    fn write(&self, event: &DaemonEvent);
}

/// One JSON object per line on standard error, which launchd keeps.
#[derive(Debug, Default, Clone, Copy)]
pub struct StandardErrorEventLog;

impl EventLog for StandardErrorEventLog {
    fn write(&self, event: &DaemonEvent) {
        if let Ok(mut line) = serde_json::to_vec(event) {
            line.push(b'\n');
            // Standard error that cannot be written has nowhere to report
            // to; the counters still hold the event.
            let _ = std::io::stderr().lock().write_all(&line);
        }
    }
}

/// Writes nothing, for tests, which read the counters instead.
#[derive(Debug, Default, Clone, Copy)]
pub struct QuietEventLog;

impl EventLog for QuietEventLog {
    fn write(&self, _event: &DaemonEvent) {}
}

/// Every count the daemon keeps. Counts stop at the largest value rather
/// than wrapping.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DaemonCounters {
    connections: BTreeMap<ConnectionRole, u64>,
    refusals: BTreeMap<RefusalCategory, u64>,
    sessions_started: u64,
    sessions_ended: BTreeMap<SessionEndReason, u64>,
    restarts: BTreeMap<ProviderId, u64>,
    status_changes: u64,
    searches: u64,
    search_latency_microseconds: u64,
    focus_results: BTreeMap<FocusResultCategory, u64>,
    resnapshots: u64,
    report_refusals: u64,
    events_dropped: u64,
}

fn increase(count: &mut u64, amount: u64) {
    *count = count.saturating_add(amount);
}

fn increase_entry<Key: Ord>(counts: &mut BTreeMap<Key, u64>, key: Key) {
    increase(counts.entry(key).or_insert(0), 1);
}

impl DaemonCounters {
    pub(crate) fn record(&mut self, event: &DaemonEvent) {
        match event {
            DaemonEvent::Connected { role } => increase_entry(&mut self.connections, *role),
            DaemonEvent::Refused { category } => increase_entry(&mut self.refusals, *category),
            DaemonEvent::SessionStarted { .. } => increase(&mut self.sessions_started, 1),
            DaemonEvent::SessionEnded { reason, .. } => {
                increase_entry(&mut self.sessions_ended, *reason);
            }
            DaemonEvent::ProviderRestarted { provider_id } => {
                increase_entry(&mut self.restarts, provider_id.clone());
            }
            DaemonEvent::StatusChanged { .. } => increase(&mut self.status_changes, 1),
            DaemonEvent::Searched {
                latency_microseconds,
                ..
            } => {
                increase(&mut self.searches, 1);
                increase(&mut self.search_latency_microseconds, *latency_microseconds);
            }
            DaemonEvent::FocusAnswered { result } => {
                increase_entry(&mut self.focus_results, *result);
            }
            DaemonEvent::SubscriberResnapshot => increase(&mut self.resnapshots, 1),
            DaemonEvent::ReportPartlyRefused { refusals, .. } => increase(
                &mut self.report_refusals,
                u64::try_from(*refusals).unwrap_or(u64::MAX),
            ),
        }
    }

    #[must_use]
    pub fn connections(&self, role: ConnectionRole) -> u64 {
        self.connections.get(&role).copied().unwrap_or(0)
    }

    #[must_use]
    pub fn refusals(&self, category: RefusalCategory) -> u64 {
        self.refusals.get(&category).copied().unwrap_or(0)
    }

    #[must_use]
    pub const fn sessions_started(&self) -> u64 {
        self.sessions_started
    }

    #[must_use]
    pub fn sessions_ended(&self, reason: SessionEndReason) -> u64 {
        self.sessions_ended.get(&reason).copied().unwrap_or(0)
    }

    #[must_use]
    pub fn restarts(&self, provider_id: &ProviderId) -> u64 {
        self.restarts.get(provider_id).copied().unwrap_or(0)
    }

    #[must_use]
    pub fn restarts_total(&self) -> u64 {
        self.restarts.values().copied().fold(0, u64::saturating_add)
    }

    #[must_use]
    pub const fn status_changes(&self) -> u64 {
        self.status_changes
    }

    #[must_use]
    pub const fn searches(&self) -> u64 {
        self.searches
    }

    #[must_use]
    pub const fn search_latency_microseconds(&self) -> u64 {
        self.search_latency_microseconds
    }

    #[must_use]
    pub fn focus_results(&self, result: FocusResultCategory) -> u64 {
        self.focus_results.get(&result).copied().unwrap_or(0)
    }

    #[must_use]
    pub const fn resnapshots(&self) -> u64 {
        self.resnapshots
    }

    #[must_use]
    pub const fn report_refusals(&self) -> u64 {
        self.report_refusals
    }

    /// Events the log's writer could not take in time, dropped from the log
    /// though counted here.
    #[must_use]
    pub const fn events_dropped(&self) -> u64 {
        self.events_dropped
    }

    pub(crate) fn count_event_dropped(&mut self) {
        increase(&mut self.events_dropped, 1);
    }
}

#[cfg(test)]
mod tests {
    use tfii_protocol::generated::ProviderId;

    use super::{DaemonEvent, SessionEndReason};

    #[test]
    fn an_event_is_written_as_one_structured_object_naming_its_category() {
        let event = DaemonEvent::SessionEnded {
            provider_id: ProviderId::try_from("browser-bridge").expect("short"),
            epoch: 3,
            reason: SessionEndReason::EndedByOwningApplication,
            things_removed: 12,
        };
        let written = serde_json::to_value(&event).expect("serialises");
        assert_eq!(
            written,
            serde_json::json!({"event":"session_ended","provider_id":"browser-bridge",
                "epoch":3,"reason":"ended_by_owning_application","things_removed":12})
        );
    }
}
