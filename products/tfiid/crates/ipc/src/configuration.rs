//! What the daemon is told at start: which providers are enabled, which it
//! owns, and every bound it enforces (section 15, WD6, Appendix A).
//!
//! # Seam
//!
//! Section 15 names one configuration file in the user's Application Support
//! folder, but its format and the key names are not settled yet. Until they
//! are, the composition root builds [`DaemonConfiguration`] in memory. The
//! file reader, when it comes, produces this same type and nothing else
//! changes. The owned provider table is not configuration at all: section 15
//! builds it into the daemon, so a provider can never describe itself as
//! owned.

use std::collections::BTreeSet;
use std::marker::PhantomData;
use std::time::Duration;

use tfii_client::bounds::list_capacity;
use tfii_client::connection::EVENT_QUEUE_CAPACITY;
use tfii_client::contract_values::FOCUS_TIMEOUT;
use tfii_protocol::generated::{
    MAX_MESSAGE_BYTES, ProviderId, ProviderSummaryList, SessionSummaryList,
};

pub use tfiid_search::RecencyMode;

/// The user's settings that the daemon reads (section 15).
#[derive(Debug, Clone)]
pub struct DaemonConfiguration {
    enabled_providers: BTreeSet<ProviderId>,
    recency: RecencyMode,
}

impl DaemonConfiguration {
    /// # Errors
    ///
    /// When more provider ids are enabled than the providers operation can
    /// list.
    pub fn new(
        enabled_providers: BTreeSet<ProviderId>,
        recency: RecencyMode,
    ) -> Result<Self, ConfigurationError> {
        if enabled_providers.len() > list_capacity(PhantomData::<ProviderSummaryList>) {
            return Err(ConfigurationError::TooManyEnabledProviders);
        }
        Ok(Self {
            enabled_providers,
            recency,
        })
    }

    #[must_use]
    pub fn is_enabled(&self, provider_id: &ProviderId) -> bool {
        self.enabled_providers.contains(provider_id)
    }

    /// Every enabled provider id, in order.
    pub fn enabled_providers(&self) -> impl Iterator<Item = &ProviderId> {
        self.enabled_providers.iter()
    }

    #[must_use]
    pub fn recency(&self) -> RecencyMode {
        self.recency
    }
}

/// One provider whose lifecycle tfii owns: it runs under its own `LaunchAgent`,
/// which restarts it (WD2). The daemon never starts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedProvider {
    pub provider_id: ProviderId,
    /// A second concurrent session of this id is refused, so nothing can run
    /// beside the real provider claiming to be it (section 15).
    pub single_instance: bool,
}

/// The table of owned providers, built into the daemon (section 15).
#[derive(Debug, Clone, Default)]
pub struct OwnedProviderTable {
    entries: Vec<OwnedProvider>,
}

/// Who keeps a provider running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderLifecycle {
    /// Owned by tfii, at most one session at a time.
    OwnedSingleInstance,
    /// Owned by tfii, several sessions allowed.
    OwnedMultipleInstances,
    /// Started and stopped by another application, such as the browser for
    /// its native host. Never restarted, and its end is never a failure.
    OwnedByAnotherApplication,
}

impl OwnedProviderTable {
    /// # Errors
    ///
    /// When one provider id appears twice, since its two rows could disagree.
    pub fn new(entries: Vec<OwnedProvider>) -> Result<Self, ConfigurationError> {
        let mut seen = BTreeSet::new();
        for entry in &entries {
            if !seen.insert(entry.provider_id.clone()) {
                return Err(ConfigurationError::OwnedProviderListedTwice);
            }
        }
        Ok(Self { entries })
    }

    #[must_use]
    pub fn lifecycle_of(&self, provider_id: &ProviderId) -> ProviderLifecycle {
        match self
            .entries
            .iter()
            .find(|entry| &entry.provider_id == provider_id)
        {
            Some(OwnedProvider {
                single_instance: true,
                ..
            }) => ProviderLifecycle::OwnedSingleInstance,
            Some(_) => ProviderLifecycle::OwnedMultipleInstances,
            None => ProviderLifecycle::OwnedByAnotherApplication,
        }
    }
}

/// Every bound the daemon enforces (datum 0.10). Each is a value for the
/// author's gate; [`DaemonBounds::PROPOSED`] gives the proposal with its
/// reasoning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DaemonBounds {
    /// Concurrent sessions one provider id may hold (section 5; Appendix A).
    pub maximum_sessions_per_provider: usize,
    /// Things one session may hold (the registry's own bound).
    pub maximum_things_per_session: usize,
    /// Connections open at once, of either role.
    pub maximum_connections: usize,
    /// How long a provider has to answer a focus request (section 8).
    pub focus_timeout: Duration,
    /// How long a new connection has to say hello.
    pub hello_timeout: Duration,
    /// How long one line may take to write before the peer is deemed stuck
    /// and its connection closed.
    pub write_timeout: Duration,
    /// Change events held for one subscriber before it is lagging.
    pub subscriber_queue_events: usize,
    /// Focus requests outstanding at once for one provider session.
    pub pending_focus_requests_per_session: usize,
    /// Places among `maximum_connections` that consumers may never take, so
    /// a restarting provider always finds one.
    pub reserved_provider_connections: usize,
    /// Places among those that only the providers tfii owns may take, so
    /// however many consumers and other providers are open, the window
    /// provider finds one.
    pub reserved_owned_connections: usize,
    /// How long a line begun after hello may take to finish before the
    /// connection is closed as stuck (a peer trickling bytes holds a place).
    pub line_completion_timeout: Duration,
    /// How long the sessions of one provider id may spend replacing the
    /// Things they hold, while more than a bound may be held, before the one
    /// doing so is ended.
    pub replacement_window: Duration,
    /// Encoded bytes of change events held for one subscriber; past this it
    /// is lagging, as past `subscriber_queue_events`.
    pub subscriber_queue_bytes: usize,
    /// Encoded bytes of the Things one provider session may hold; further
    /// Things are refused and counted.
    pub session_thing_bytes: usize,
    /// Things held across every session; further Things are refused and
    /// counted.
    pub maximum_things_total: usize,
    /// Encoded bytes of the Things held across every session; further
    /// Things are refused and counted.
    pub maximum_thing_bytes_total: usize,
    /// Things among `maximum_things_total` that only owned providers may
    /// hold.
    pub reserved_owned_things: usize,
    /// Bytes among `maximum_thing_bytes_total` that only owned providers may
    /// hold.
    pub reserved_owned_thing_bytes: usize,
    /// Subscriptions with a query open at once: each costs a search for
    /// every report that changes anything.
    pub maximum_filtered_subscriptions: usize,
    /// Events waiting for the event log's writer; past this, events are
    /// dropped from the log (never from the counters) and the drops counted.
    pub event_log_queue_events: usize,
}

impl DaemonBounds {
    /// The proposed values, each awaiting the author.
    ///
    /// - Eight sessions per provider id: each browser profile and each split
    ///   incognito window starts its own native host (Plan record, section
    ///   6), so three browsers with two profiles each is six; eight leaves
    ///   room and stays inside the 16 sessions the providers operation can
    ///   report for one id.
    /// - 5,000 Things per session: the search target is set at 5,000 Things
    ///   in all (Appendix A), and a single browser with a few thousand tabs
    ///   fits; a provider reporting without end is stopped well before memory
    ///   matters.
    /// - 64 connections: the panel, a few command line calls, a handful of
    ///   providers and their browser instances need about twenty.
    /// - The focus timeout is the contract's own, two seconds.
    /// - Five seconds to say hello, and to write one line: a local peer that
    ///   takes longer is hung, and holding its connection costs a slot.
    /// - 1,024 queued events per subscriber, the same as a client holds, so
    ///   neither side lags before the other.
    /// - 16 outstanding focus requests per session: a user cannot press
    ///   Return faster than a provider answers sixteen times over, and the
    ///   client queue on the provider's side holds twice that.
    /// - 8 of the 64 places held for providers: the window provider and a
    ///   few browser hosts restarting at once must always get in, while
    ///   consumers keep 56, far more than the panel and command line need.
    /// - 10 seconds to finish a line begun after hello: a local peer writes a
    ///   4 MiB line in milliseconds, so ten seconds is only ever a stuck or
    ///   hostile peer, and it is twice the write timeout.
    /// - 2 seconds of replacing Things: a provider sends the parts of a
    ///   snapshot straight after one another, which takes milliseconds even
    ///   for thousands of Things. A session ended for it starts again holding
    ///   nothing, so its first snapshot replaces nothing and has no window.
    /// - 4 MiB of queued events per subscriber, one largest message, the
    ///   least that always holds one event (validated); with 64 connections
    ///   the worst case is 256 MiB, and a subscriber that falls that far
    ///   behind is better served by a fresh snapshot.
    /// - 16 MiB of Things per session: 5,000 Things of about 3 KiB each, a
    ///   generous size for a title, path and metadata.
    /// - 7,500 Things across all sessions: the search target is 5,000
    ///   (Appendix A), and half again leaves room for several browsers
    ///   without letting providers together grow the index without end.
    ///   With 5,000 per session, one session can hold two thirds of the
    ///   total; the author decides both.
    /// - 64 MiB of Things across all sessions: 7,500 Things of about 3 KiB
    ///   is 22 MiB, so a typical load uses a third of it, while four sessions
    ///   at their 16 MiB budget fill it and no more.
    /// - One of the 8 places, 500 Things and 4 MiB for owned providers
    ///   alone: the window provider is the only one and holds a few hundred
    ///   windows, so browsers with thousands of tabs never keep it out.
    /// - 8 subscriptions with a query: each `tfii watch` with a
    ///   filter holds one, and the panels none.
    /// - 4,096 events waiting for the log writer: a burst of a few thousand
    ///   events is absorbed, and a stderr that blocks costs only dropped log
    ///   lines, each counted.
    pub const PROPOSED: Self = Self {
        maximum_sessions_per_provider: 8,
        maximum_things_per_session: 5_000,
        maximum_connections: 64,
        focus_timeout: FOCUS_TIMEOUT,
        hello_timeout: Duration::from_secs(5),
        write_timeout: Duration::from_secs(5),
        subscriber_queue_events: EVENT_QUEUE_CAPACITY,
        pending_focus_requests_per_session: 16,
        reserved_provider_connections: 8,
        reserved_owned_connections: 1,
        line_completion_timeout: Duration::from_secs(10),
        replacement_window: Duration::from_secs(2),
        subscriber_queue_bytes: MAX_MESSAGE_BYTES,
        session_thing_bytes: 16 * 1024 * 1024,
        maximum_things_total: 7_500,
        maximum_thing_bytes_total: 64 * 1024 * 1024,
        reserved_owned_things: 500,
        reserved_owned_thing_bytes: 4 * 1024 * 1024,
        maximum_filtered_subscriptions: 8,
        event_log_queue_events: 4_096,
    };

    /// # Errors
    ///
    /// When a bound is zero, the session bound is past what the providers
    /// operation can report, the places held for providers leave none for
    /// consumers, what is held for owned providers leaves none for others, or
    /// a subscriber's queue cannot hold one largest message.
    pub fn validate(&self) -> Result<(), ConfigurationError> {
        let counts = [
            self.maximum_sessions_per_provider,
            self.maximum_things_per_session,
            self.maximum_connections,
            self.subscriber_queue_events,
            self.pending_focus_requests_per_session,
            self.subscriber_queue_bytes,
            self.session_thing_bytes,
            self.maximum_things_total,
            self.maximum_thing_bytes_total,
            self.maximum_filtered_subscriptions,
            self.event_log_queue_events,
        ];
        let durations = [
            self.focus_timeout,
            self.hello_timeout,
            self.write_timeout,
            self.line_completion_timeout,
            self.replacement_window,
        ];
        if counts.contains(&0) || durations.contains(&Duration::ZERO) {
            return Err(ConfigurationError::ZeroBound);
        }
        if self.maximum_sessions_per_provider > list_capacity(PhantomData::<SessionSummaryList>) {
            return Err(ConfigurationError::SessionBoundPastReportable);
        }
        if self.reserved_provider_connections >= self.maximum_connections {
            return Err(ConfigurationError::NoPlaceForConsumers);
        }
        if self.reserved_owned_connections >= self.maximum_connections
            || self.reserved_owned_things >= self.maximum_things_total
            || self.reserved_owned_thing_bytes >= self.maximum_thing_bytes_total
        {
            return Err(ConfigurationError::NoRoomBesideOwnedProviders);
        }
        if self.subscriber_queue_bytes < MAX_MESSAGE_BYTES {
            return Err(ConfigurationError::SubscriberQueueBelowOneMessage);
        }
        Ok(())
    }
}

/// Why a configuration or table was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigurationError {
    TooManyEnabledProviders,
    OwnedProviderListedTwice,
    SessionBoundPastReportable,
    ZeroBound,
    NoPlaceForConsumers,
    NoRoomBesideOwnedProviders,
    SubscriberQueueBelowOneMessage,
}

impl std::fmt::Display for ConfigurationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::TooManyEnabledProviders => {
                "more providers are enabled than the providers operation can list"
            }
            Self::OwnedProviderListedTwice => "a provider id is listed twice as owned",
            Self::SessionBoundPastReportable => {
                "the session bound is past what the providers operation can report"
            }
            Self::ZeroBound => "a bound is zero",
            Self::NoPlaceForConsumers => "the places held for providers leave none for consumers",
            Self::NoRoomBesideOwnedProviders => {
                "what is held for owned providers leaves nothing for others"
            }
            Self::SubscriberQueueBelowOneMessage => {
                "a subscriber's queue cannot hold one event of the largest message"
            }
        };
        formatter.write_str(text)
    }
}

impl std::error::Error for ConfigurationError {}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::time::Duration;

    use tfii_protocol::generated::ProviderId;

    use super::{
        ConfigurationError, DaemonBounds, DaemonConfiguration, OwnedProvider, OwnedProviderTable,
        ProviderLifecycle, RecencyMode,
    };

    fn id(text: &str) -> ProviderId {
        ProviderId::try_from(text).expect("short")
    }

    #[test]
    fn the_proposed_bounds_are_valid() {
        assert_eq!(DaemonBounds::PROPOSED.validate(), Ok(()));
    }

    #[test]
    fn a_session_bound_past_the_reportable_sixteen_is_refused() {
        let at_limit = DaemonBounds {
            maximum_sessions_per_provider: 16,
            ..DaemonBounds::PROPOSED
        };
        assert_eq!(at_limit.validate(), Ok(()));
        let past = DaemonBounds {
            maximum_sessions_per_provider: 17,
            ..DaemonBounds::PROPOSED
        };
        assert_eq!(
            past.validate(),
            Err(ConfigurationError::SessionBoundPastReportable)
        );
    }

    #[test]
    fn a_zero_bound_is_refused() {
        for zeroed in [
            DaemonBounds {
                maximum_sessions_per_provider: 0,
                ..DaemonBounds::PROPOSED
            },
            DaemonBounds {
                subscriber_queue_events: 0,
                ..DaemonBounds::PROPOSED
            },
            DaemonBounds {
                focus_timeout: Duration::ZERO,
                ..DaemonBounds::PROPOSED
            },
            DaemonBounds {
                maximum_connections: 0,
                ..DaemonBounds::PROPOSED
            },
        ] {
            assert_eq!(zeroed.validate(), Err(ConfigurationError::ZeroBound));
        }
    }

    #[test]
    fn more_enabled_providers_than_a_listing_holds_are_refused() {
        let at_limit: BTreeSet<ProviderId> = (0..64)
            .map(|index| id(&format!("provider-{index}")))
            .collect();
        assert!(DaemonConfiguration::new(at_limit.clone(), RecencyMode::Off).is_ok());
        let mut past = at_limit;
        past.insert(id("one-more"));
        assert!(matches!(
            DaemonConfiguration::new(past, RecencyMode::Off),
            Err(ConfigurationError::TooManyEnabledProviders)
        ));
    }

    #[test]
    fn an_owned_provider_listed_twice_is_refused() {
        let row = OwnedProvider {
            provider_id: id("windows"),
            single_instance: true,
        };
        assert!(matches!(
            OwnedProviderTable::new(vec![row.clone(), row]),
            Err(ConfigurationError::OwnedProviderListedTwice)
        ));
    }

    #[test]
    fn a_provider_not_in_the_table_belongs_to_another_application() {
        let table = OwnedProviderTable::new(vec![
            OwnedProvider {
                provider_id: id("windows"),
                single_instance: true,
            },
            OwnedProvider {
                provider_id: id("helpers"),
                single_instance: false,
            },
        ])
        .expect("distinct");
        assert_eq!(
            table.lifecycle_of(&id("windows")),
            ProviderLifecycle::OwnedSingleInstance
        );
        assert_eq!(
            table.lifecycle_of(&id("helpers")),
            ProviderLifecycle::OwnedMultipleInstances
        );
        assert_eq!(
            table.lifecycle_of(&id("browser-bridge")),
            ProviderLifecycle::OwnedByAnotherApplication
        );
    }
}
