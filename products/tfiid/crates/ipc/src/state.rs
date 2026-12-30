//! The daemon's state, shared by every connection behind one lock that is
//! never held across a wait. The registry is the authority for Things and
//! sessions; this adds what only the transport knows: each session's hello
//! facts, status and focus route, the subscribers, the restart watch and the
//! counters.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use tfii_client::bounds::list_capacity;
use tfii_client::wire_budget::{list_byte_budget, split_by_count_and_size};
use tfii_protocol::generated::{
    ChangesEventParams, DisplayName, FeedChange, FocusOutcome, InstanceLabel, KindDeclaration,
    LocalId, ProcessId, ProviderId, ProviderStatus, Sequence, SnapshotPart, Thing, ThingId,
    ThingList,
};
use tfiid_registry::{
    FocusRoute, IdentityScope, MutationOutcome, Refusal, Registry, SessionEpoch, ThingIdentity,
};

use crate::replacement_window::ReplacementAllowance;
use crate::thing_accounting::{ThingAccounts, details_fingerprint};
use tfiid_search::{
    CollapsedAssociation, IndexInput, IndexRefusal, IndexedThing, KindLabels, ParsedQuery,
    RecencyRank, SearchIndex,
};
use tokio::sync::futures::Notified;
use tokio::sync::{Notify, mpsc, oneshot};

use crate::clock::DaemonClock;
use crate::configuration::{
    DaemonBounds, DaemonConfiguration, OwnedProviderTable, ProviderLifecycle,
};
use crate::daemon::DaemonSettings;
use crate::events::{DaemonCounters, DaemonEvent, EventLog, RefusalCategory};
use crate::filtered_feed::SubscriptionFilter;
use crate::peer::PeerUserCheck;
use crate::provider_program::ProviderPrograms;
use crate::subscription::{PushOutcome, SubscriberQueue};

/// The most recently focused Things remembered for recency ranking. Search
/// scores only the ten most recent (`tfiid-search`, ranking), so more would
/// never count. Held in memory only, never stored (WR8).
pub const RECENTLY_FOCUSED_REMEMBERED: usize = 10;

/// The Thing the registry keeps for this session under this local id,
/// under either kind of continuity: at most two lookups.
fn thing_kept<'registry>(
    registry: &'registry Registry,
    provider_id: &ProviderId,
    epoch: SessionEpoch,
    local_id: &LocalId,
) -> Option<&'registry Thing> {
    [IdentityScope::Session(epoch), IdentityScope::Durable]
        .into_iter()
        .find_map(|scope| {
            let id = ThingIdentity {
                provider_id: provider_id.clone(),
                scope,
                local_id: local_id.clone(),
            }
            .encode()
            .ok()?;
            match registry.route_focus(&id) {
                FocusRoute::Session { epoch: owner, .. } if owner == epoch => registry.thing(&id),
                _ => None,
            }
        })
}

/// A connection yet to say hello, whose place a newer connection may take.
pub(crate) struct AwaitingHello {
    pub(crate) ticket: u64,
    /// Tells the connection its place was taken.
    pub(crate) place_taken: tokio::sync::oneshot::Sender<()>,
    /// Set when the place passes to another connection, so the one leaving
    /// does not give it back as well.
    pub(crate) place_handed_on: Arc<AtomicBool>,
}

/// The bytes a value takes encoded, as it goes on the wire. A value that
/// cannot be encoded counts as past every budget.
pub(crate) fn encoded_bytes(value: &impl serde::Serialize) -> usize {
    serde_json::to_vec(value).map_or(usize::MAX, |encoded| encoded.len())
}

/// A focus request handed to a provider session's connection.
pub(crate) struct FocusAssignment {
    pub(crate) local_id: LocalId,
    pub(crate) reply: oneshot::Sender<FocusOutcome>,
}

/// What the transport keeps about one live provider session.
pub(crate) struct LiveProviderSession {
    pub(crate) provider_id: ProviderId,
    pub(crate) display_name: DisplayName,
    pub(crate) instance_label: InstanceLabel,
    pub(crate) kinds: Vec<KindDeclaration>,
    pub(crate) can_focus: bool,
    pub(crate) status: ProviderStatus,
    pub(crate) focus_route: mpsc::Sender<FocusAssignment>,
    /// The process id the transport read for the session's connection: on
    /// Windows only, so a consumer can lend it the foreground (WD23).
    pub(crate) process_id: Option<ProcessId>,
}

pub(crate) struct DaemonState {
    pub(crate) registry: Registry,
    pub(crate) sessions: BTreeMap<SessionEpoch, LiveProviderSession>,
    subscribers: Vec<Weak<SubscriberQueue>>,
    /// Owned provider ids with sessions that ended unexpectedly and have not
    /// yet been followed by a new session, each with how many.
    pub(crate) awaiting_restart: BTreeMap<ProviderId, usize>,
    /// What each provider id has spent of its replacement window. Only ids
    /// welcomed once are here, so no more than are enabled.
    pub(crate) replacement_allowances: BTreeMap<ProviderId, ReplacementAllowance>,
    pub(crate) counters: DaemonCounters,
    pub(crate) recently_focused: VecDeque<ThingId>,
    search_index: Option<SearchIndex>,
    pub(crate) open_connections: usize,
    /// Connections yet to say hello, oldest first: when every place is
    /// taken, a new connection takes the oldest one's place. Bounded by the
    /// open connections.
    pub(crate) awaiting_hello: VecDeque<AwaitingHello>,
    /// Names the next connection to wait for its hello.
    pub(crate) next_awaiting_ticket: u64,
    /// Connections whose consumer hello was accepted and that are open.
    pub(crate) open_consumers: usize,
    /// The Things counted against the bounds, per session and in all.
    pub(crate) thing_accounts: ThingAccounts,
    /// Moves on with every change to the Things, so a listing cursor names
    /// the state it was given for.
    pub(crate) generation: u64,
    /// The snapshot last made for a subscriber without a query, and the
    /// generation it shows, shared by every subscriber still being sent it.
    whole_snapshot: Weak<Vec<ChangesEventParams>>,
    whole_snapshot_generation: u64,
    /// The display name each enabled provider last gave, so one that is down
    /// is listed by name. Only enabled ids are kept, so it is bounded.
    pub(crate) display_names: BTreeMap<ProviderId, DisplayName>,
}

/// The state, locked. Letting go of it after a change tells whoever waits
/// for one ([`DaemonShared::changed`]).
pub(crate) struct LockedState<'shared> {
    state: MutexGuard<'shared, DaemonState>,
    changed: &'shared Notify,
    written: bool,
}

impl Deref for LockedState<'_> {
    type Target = DaemonState;

    fn deref(&self) -> &DaemonState {
        &self.state
    }
}

impl DerefMut for LockedState<'_> {
    fn deref_mut(&mut self) -> &mut DaemonState {
        self.written = true;
        &mut self.state
    }
}

impl Drop for LockedState<'_> {
    fn drop(&mut self) {
        if self.written {
            self.changed.notify_waiters();
        }
    }
}

/// Everything a connection needs.
pub(crate) struct DaemonShared {
    state: Mutex<DaemonState>,
    /// Told after each change to the state.
    changed: Notify,
    pub(crate) configuration: DaemonConfiguration,
    pub(crate) owned_providers: OwnedProviderTable,
    pub(crate) bounds: DaemonBounds,
    pub(crate) peer_check: PeerUserCheck,
    pub(crate) provider_programs: ProviderPrograms,
    pub(crate) clock: Arc<dyn DaemonClock>,
    /// Events on their way to the log's writer thread, which writes them off
    /// the state lock; a full queue drops events from the log, counted.
    event_sender: SyncSender<DaemonEvent>,
}

/// Starts the thread that writes events to the log. It ends when the daemon
/// does, as the sending side is dropped. A thread rather than a task, so a
/// blocked write, such as a stderr nobody reads, blocks nothing else.
fn start_event_writer(event_log: Arc<dyn EventLog>, capacity: usize) -> SyncSender<DaemonEvent> {
    let (event_sender, events) = sync_channel::<DaemonEvent>(capacity);
    // If the thread cannot start, the receiving side is dropped with it, and
    // every event is counted as dropped from the log.
    let _ = std::thread::Builder::new()
        .name("tfiid-event-log".to_owned())
        .spawn(move || {
            for event in events {
                event_log.write(&event);
            }
        });
    event_sender
}

impl DaemonShared {
    pub(crate) fn new(registry: Registry, settings: DaemonSettings) -> Self {
        Self {
            state: Mutex::new(DaemonState {
                registry,
                sessions: BTreeMap::new(),
                subscribers: Vec::new(),
                awaiting_restart: BTreeMap::new(),
                replacement_allowances: BTreeMap::new(),
                counters: DaemonCounters::default(),
                recently_focused: VecDeque::new(),
                search_index: None,
                open_connections: 0,
                awaiting_hello: VecDeque::new(),
                next_awaiting_ticket: 0,
                open_consumers: 0,
                thing_accounts: ThingAccounts::default(),
                generation: 0,
                whole_snapshot: Weak::new(),
                whole_snapshot_generation: 0,
                display_names: BTreeMap::new(),
            }),
            changed: Notify::new(),
            configuration: settings.configuration,
            owned_providers: settings.owned_providers,
            peer_check: PeerUserCheck::new(settings.daemon_user),
            provider_programs: settings.provider_programs,
            clock: settings.clock,
            event_sender: start_event_writer(
                settings.event_log,
                settings.bounds.event_log_queue_events,
            ),
            bounds: settings.bounds,
        }
    }

    /// The state. A poisoned lock means a connection task panicked mid
    /// change; the registry's own invariants are kept by its methods, so the
    /// state is still used rather than every later connection failing.
    pub(crate) fn lock(&self) -> LockedState<'_> {
        LockedState {
            state: self.state.lock().unwrap_or_else(PoisonError::into_inner),
            changed: &self.changed,
            written: false,
        }
    }

    /// Whether a place is open to a consumer, or to a provider tfii does not
    /// own: together they never take those held for the owned ones.
    pub(crate) fn has_place_beside_owned(&self, state: &DaemonState) -> bool {
        let not_owned = state
            .sessions
            .values()
            .filter(|session| {
                self.owned_providers.lifecycle_of(&session.provider_id)
                    == ProviderLifecycle::OwnedByAnotherApplication
            })
            .count();
        state.open_consumers + not_owned
            < self.bounds.maximum_connections - self.bounds.reserved_owned_connections
    }

    /// Ends at the first change to the state after this call.
    pub(crate) fn changed(&self) -> Notified<'_> {
        self.changed.notified()
    }

    /// Counts and logs an event, with the state already locked.
    pub(crate) fn note(&self, state: &mut DaemonState, event: &DaemonEvent) {
        state.counters.record(event);
        if self.event_sender.try_send(event.clone()).is_err() {
            state.counters.count_event_dropped();
        }
    }

    /// Counts and logs an event.
    pub(crate) fn note_unlocked(&self, event: &DaemonEvent) {
        let mut state = self.lock();
        self.note(&mut state, event);
    }

    pub(crate) fn refuse(&self, category: RefusalCategory) {
        self.note_unlocked(&DaemonEvent::Refused { category });
    }

    /// Publishes a mutation's feed changes to every subscriber, counts what
    /// the registry refused, and marks the search index stale.
    pub(crate) fn publish(
        &self,
        state: &mut DaemonState,
        provider_id: &ProviderId,
        outcome: &MutationOutcome,
    ) {
        if !outcome.refusals.is_empty() {
            self.note(
                state,
                &DaemonEvent::ReportPartlyRefused {
                    provider_id: provider_id.clone(),
                    refusals: outcome.refusals.len(),
                },
            );
        }
        if outcome.feed_changes.is_empty() {
            return;
        }
        state.search_index = None;
        state.generation = state.generation.wrapping_add(1);
        state
            .subscribers
            .retain(|subscriber| subscriber.strong_count() > 0);
        if state.subscribers.is_empty() {
            return;
        }
        // Each change's encoded size, measured once for every subscriber.
        let sized: Vec<(&ChangesEventParams, usize)> = outcome
            .feed_changes
            .iter()
            .map(|change| (change, encoded_bytes(change)))
            .collect();
        let subscribers: Vec<Arc<SubscriberQueue>> =
            state.subscribers.iter().filter_map(Weak::upgrade).collect();
        let mut became_lagging = 0;
        for subscriber in &subscribers {
            if subscriber.filter().is_some() {
                continue;
            }
            for (change, bytes) in &sized {
                if subscriber.push((*change).clone(), *bytes) == PushOutcome::BecameLagging {
                    became_lagging += 1;
                }
            }
        }
        became_lagging += Self::publish_filtered(state, &subscribers, &outcome.feed_changes);
        for _ in 0..became_lagging {
            self.note(state, &DaemonEvent::SubscriberResnapshot);
        }
    }

    /// Publishes a report's changes to each filtered subscriber, translated
    /// against what its query matches now; returns how many became lagging.
    /// When the search index cannot be built, nothing a query matches can
    /// be known, so each filtered subscriber falls behind instead, and its
    /// fresh snapshot, which needs the index too, then fails and ends its
    /// connection, counted (datum 0.15).
    fn publish_filtered(
        state: &mut DaemonState,
        subscribers: &[Arc<SubscriberQueue>],
        feed_changes: &[ChangesEventParams],
    ) -> usize {
        let mut became_lagging = 0;
        let filtered = subscribers
            .iter()
            .filter_map(|subscriber| subscriber.filter().map(|filter| (subscriber, filter)));
        for (subscriber, filter) in filtered {
            let Ok(matching) = state.matching_things(filter.query()) else {
                if subscriber.fall_behind() == PushOutcome::BecameLagging {
                    became_lagging += 1;
                }
                continue;
            };
            for event in filter.translate(feed_changes, &matching, &state.registry) {
                let bytes = encoded_bytes(&event);
                if subscriber.push(event, bytes) == PushOutcome::BecameLagging {
                    became_lagging += 1;
                }
            }
        }
        became_lagging
    }
}

impl DaemonState {
    pub(crate) fn add_subscriber(&mut self, queue: &Arc<SubscriberQueue>) {
        self.subscribers
            .retain(|subscriber| subscriber.strong_count() > 0);
        self.subscribers.push(Arc::downgrade(queue));
    }

    /// Live subscriptions with a query.
    pub(crate) fn filtered_subscribers(&self) -> usize {
        self.subscribers
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|queue| queue.filter().is_some())
            .count()
    }

    pub(crate) fn largest_subscriber_queue(&self) -> usize {
        self.subscribers
            .iter()
            .filter_map(Weak::upgrade)
            .map(|queue| queue.len())
            .max()
            .unwrap_or(0)
    }

    pub(crate) fn invalidate_search_index(&mut self) {
        self.search_index = None;
    }

    /// The Things `query` matches now, from the search index.
    pub(crate) fn matching_things(
        &mut self,
        query: &ParsedQuery,
    ) -> Result<HashSet<ThingId>, IndexRefusal> {
        Ok(self
            .search_index()?
            .matching_things(query)
            .into_iter()
            .collect())
    }

    /// The registry as change events for a new or lagging subscriber: the
    /// snapshot parts, each fitting a message, all at the snapshot's sequence.
    /// A filtered subscriber's snapshot holds only the Things its query
    /// matches, and from then on it is taken to hold exactly those. Without a
    /// filter, subscribers to the same state share one copy of it.
    pub(crate) fn subscription_snapshot(
        &mut self,
        filter: Option<&SubscriptionFilter>,
    ) -> Result<Arc<Vec<ChangesEventParams>>, RefusalCategory> {
        if filter.is_some() {
            return self.new_snapshot(filter).map(Arc::new);
        }
        if self.whole_snapshot_generation == self.generation
            && let Some(shared) = self.whole_snapshot.upgrade()
        {
            return Ok(shared);
        }
        let snapshot = Arc::new(self.new_snapshot(None)?);
        self.whole_snapshot = Arc::downgrade(&snapshot);
        self.whole_snapshot_generation = self.generation;
        Ok(snapshot)
    }

    fn new_snapshot(
        &mut self,
        filter: Option<&SubscriptionFilter>,
    ) -> Result<Vec<ChangesEventParams>, RefusalCategory> {
        let matching = match filter {
            Some(filter) => Some(
                self.matching_things(filter.query())
                    .map_err(|_| RefusalCategory::SearchIndexRefused)?,
            ),
            None => None,
        };
        let snapshot = self
            .registry
            .feed_snapshot()
            .map_err(|_| RefusalCategory::SnapshotTooLarge)?;
        let sequence =
            Sequence::new(snapshot.last_sequence).ok_or(RefusalCategory::SnapshotTooLarge)?;
        let things: Vec<Thing> = snapshot
            .parts
            .into_iter()
            .flat_map(|part| match part {
                FeedChange::Snapshot { things, .. } => things.into_vec(),
                _ => Vec::new(),
            })
            .filter(|thing| {
                matching
                    .as_ref()
                    .is_none_or(|matching| matching.contains(&thing.id))
            })
            .collect();
        if let Some(filter) = filter {
            filter.hold_exactly(&things);
        }
        let groups = split_by_count_and_size(
            things,
            list_capacity(PhantomData::<ThingList>),
            list_byte_budget(),
        )
        .map_err(|_| RefusalCategory::ThingPastMessageBudget)?;
        let part_count = groups.len();
        groups
            .into_iter()
            .enumerate()
            .map(|(index, group)| {
                let part = i64::try_from(index)
                    .ok()
                    .and_then(SnapshotPart::new)
                    .ok_or(RefusalCategory::SnapshotTooLarge)?;
                Ok(ChangesEventParams {
                    change: FeedChange::Snapshot {
                        last: index + 1 == part_count,
                        part,
                        things: ThingList::new(group).ok_or(RefusalCategory::SnapshotTooLarge)?,
                    },
                    sequence,
                })
            })
            .collect()
    }

    /// Kind labels from every live session's hello, the earliest session's
    /// label winning when two disagree, so the choice never depends on timing.
    pub(crate) fn kind_labels(&self) -> KindLabels {
        let mut labels = KindLabels::new();
        for session in self.sessions.values() {
            for declaration in &session.kinds {
                if let Some(label) = &declaration.display_name {
                    labels
                        .entry(declaration.kind.clone())
                        .or_insert_with(|| label.clone());
                }
            }
        }
        labels
    }

    /// The search index, rebuilt only after the registry or recency changed.
    pub(crate) fn search_index(&mut self) -> Result<&SearchIndex, IndexRefusal> {
        if self.search_index.is_none() {
            let things = self
                .registry
                .things()
                .map(|thing| IndexedThing {
                    alias_names: self.registry.aliases_of(&thing.id),
                    recency: self
                        .recently_focused
                        .iter()
                        .position(|focused| focused == &thing.id)
                        .and_then(|rank| u32::try_from(rank).ok())
                        .map(RecencyRank),
                    thing: thing.clone(),
                })
                .collect();
            let collapsed = self
                .registry
                .associations()
                .iter()
                .map(|association| CollapsedAssociation {
                    generic: association.collapsed.clone(),
                    richer: association.kept.clone(),
                })
                .collect();
            self.search_index = Some(SearchIndex::build(IndexInput {
                things,
                collapsed,
                kind_labels: self.kind_labels(),
            })?);
        }
        self.search_index
            .as_ref()
            .ok_or_else(|| unreachable!("the index was built just above"))
    }

    /// Settles a session's report once the registry has applied it, asking
    /// the registry only about the Things the report touched, or, when it
    /// completed a snapshot, about that session's Things.
    pub(crate) fn settle_report(
        &mut self,
        epoch: SessionEpoch,
        provider_id: &ProviderId,
        refusals: &[Refusal],
        completed_snapshot: bool,
    ) {
        let registry = &self.registry;
        self.thing_accounts.settle_report(
            epoch,
            refusals
                .iter()
                .filter_map(|refusal| refusal.local_id.clone()),
            |local_id| {
                thing_kept(registry, provider_id, epoch, local_id)
                    .map(|thing| details_fingerprint(&thing.details))
            },
            completed_snapshot,
        );
    }

    /// Notes a Thing the user focused, most recent first.
    pub(crate) fn note_focused(&mut self, id: ThingId) {
        self.recently_focused.retain(|focused| focused != &id);
        self.recently_focused.push_front(id);
        self.recently_focused.truncate(RECENTLY_FOCUSED_REMEMBERED);
        self.search_index = None;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use tfiid_registry::{AliasRuleSet, Registry, RegistryLimits};

    use super::DaemonShared;
    use crate::clock::ManualClock;
    use crate::configuration::{
        DaemonBounds, DaemonConfiguration, OwnedProviderTable, RecencyMode,
    };
    use crate::daemon::DaemonSettings;
    use crate::events::QuietEventLog;
    use crate::peer::current_user;
    use crate::provider_program::ProviderPrograms;

    fn shared() -> DaemonShared {
        let bounds = DaemonBounds::PROPOSED;
        DaemonShared::new(
            Registry::new(
                RegistryLimits {
                    maximum_sessions_per_provider: bounds.maximum_sessions_per_provider,
                    maximum_things_per_session: bounds.maximum_things_per_session,
                },
                AliasRuleSet::default(),
            ),
            DaemonSettings {
                configuration: DaemonConfiguration::new(BTreeSet::new(), RecencyMode::Off)
                    .expect("valid"),
                owned_providers: OwnedProviderTable::default(),
                bounds,
                daemon_user: current_user().expect("this process's user"),
                provider_programs: ProviderPrograms::AnyOfTheUser,
                clock: Arc::new(ManualClock::new()),
                event_log: Arc::new(QuietEventLog),
            },
        )
    }

    #[tokio::test]
    async fn subscribers_to_one_state_share_its_snapshot_and_a_change_makes_a_new_one() {
        let shared = shared();
        let mut state = shared.lock();
        let first = state.subscription_snapshot(None).expect("made");
        let second = state.subscription_snapshot(None).expect("made");
        assert!(Arc::ptr_eq(&first, &second));
        state.generation += 1;
        let changed = state.subscription_snapshot(None).expect("made");
        assert!(!Arc::ptr_eq(&first, &changed));
        // Only those being sent it keep a snapshot.
        drop(changed);
        assert_eq!(state.whole_snapshot.strong_count(), 0);
    }
}
