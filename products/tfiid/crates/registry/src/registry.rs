//! The store and every mutation of it.
//!
//! Each mutation records what it touches in a journal, settles the parent
//! tree and the associations once at its end, and only then derives its feed
//! changes, so a subscriber never sees a half applied report.

mod journal;
mod parent_tree;
mod reconciliation;

use std::collections::{BTreeMap, BTreeSet};

use tfii_protocol::generated::{
    AliasNameList, ChangesEventParams, Continuity, InstanceLabel, Kind, LocalId, ProvidedThing,
    ProviderChange, ProviderChangesParams, ProviderId, ProviderSnapshotParams, Thing, ThingId,
};

use self::journal::MutationJournal;
use self::reconciliation::SnapshotProgress;
use crate::alias::AliasRuleSet;
use crate::associator::{AnchoredThing, Association, AssociationDecisions, associate};
use crate::counters::{RefusalCategory, RegistryCounters, increase};
use crate::feed::{FeedSequencer, FeedSnapshot, SnapshotTooLarge, snapshot_parts};
use crate::identity::{IdentityScope, ThingIdentity};
use crate::limits::RegistryLimits;
use crate::session::{ProviderSessionHello, SessionEpoch, SessionRefusal, UnknownSession};

/// Something the registry refused while applying a provider's report. The rest
/// of the report is still applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The Thing refused, or `None` when the refusal concerns a whole snapshot
    /// part or the feed.
    pub local_id: Option<LocalId>,
    pub category: RefusalCategory,
}

/// What one mutation did.
#[derive(Debug, Clone, Default)]
pub struct MutationOutcome {
    /// The changes to publish, numbered in sequence, in the order made.
    pub feed_changes: Vec<ChangesEventParams>,
    /// What was refused, each also counted.
    pub refusals: Vec<Refusal>,
}

/// Where a focus request goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusRoute {
    /// To this live session, naming the provider's own local id.
    Session {
        epoch: SessionEpoch,
        local_id: LocalId,
    },
    /// No live Thing has this id. Answered without asking any provider
    /// (section 8).
    NotFound,
}

/// One live session, for the providers operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionDescription {
    pub epoch: SessionEpoch,
    pub provider_id: ProviderId,
    pub instance_label: InstanceLabel,
    pub thing_count: usize,
}

/// A live Thing and what the registry knows of it beyond the protocol's view.
#[derive(Debug)]
struct StoredThing {
    thing: Thing,
    epoch: SessionEpoch,
    local_id: LocalId,
    /// The parent the provider reported, which may be absent or refused; the
    /// link actually made is `thing.parent`.
    declared_parent: Option<LocalId>,
    /// Set once the link to `declared_parent` has been refused for forming a
    /// cycle, so the refusal is counted once rather than on every retry.
    cycle_refused: bool,
}

/// A live provider session. Ownership and removal are keyed on the session,
/// never on the provider id alone (section 5).
#[derive(Debug)]
struct LiveSession {
    provider_id: ProviderId,
    instance_label: InstanceLabel,
    continuity_by_kind: BTreeMap<Kind, Continuity>,
    things_by_local_id: BTreeMap<LocalId, ThingId>,
    /// Things with a declared parent that is not linked yet, because it is
    /// absent or the link would form a cycle. Retried at the end of every
    /// mutation of the session.
    awaiting_parent: BTreeSet<ThingId>,
    snapshot_progress: Option<SnapshotProgress>,
}

/// The registry.
#[derive(Debug)]
pub struct Registry {
    limits: RegistryLimits,
    alias_rules: AliasRuleSet,
    counters: RegistryCounters,
    things: BTreeMap<ThingId, StoredThing>,
    /// Linked children by parent. Kept beside `Thing::parent` so a removal
    /// finds its children without a search.
    children: BTreeMap<ThingId, BTreeSet<ThingId>>,
    sessions: BTreeMap<SessionEpoch, LiveSession>,
    /// The last epoch issued. Never decreases, so no epoch is reused.
    last_epoch: i64,
    feed: FeedSequencer,
    association_decisions: AssociationDecisions,
}

impl Registry {
    /// A registry whose first epoch is 1. For one that must never repeat an
    /// earlier run's epochs, see [`Registry::issuing_epochs_after`].
    #[must_use]
    pub fn new(limits: RegistryLimits, alias_rules: AliasRuleSet) -> Self {
        Self::issuing_epochs_after(limits, alias_rules, 0)
    }

    /// A registry whose epochs all lie above `epoch_base`, so a daemon run
    /// given a base no earlier run used never issues an earlier run's epoch,
    /// and a session continuity id kept across a restart never resolves to
    /// another session's Thing (section 4). A base outside the epoch bound
    /// is taken as 0.
    #[must_use]
    pub fn issuing_epochs_after(
        limits: RegistryLimits,
        alias_rules: AliasRuleSet,
        epoch_base: i64,
    ) -> Self {
        let last_epoch = if SessionEpoch::new(epoch_base).is_some() {
            epoch_base
        } else {
            0
        };
        Self {
            limits,
            alias_rules,
            counters: RegistryCounters::default(),
            things: BTreeMap::new(),
            children: BTreeMap::new(),
            sessions: BTreeMap::new(),
            last_epoch,
            feed: FeedSequencer::default(),
            association_decisions: AssociationDecisions::default(),
        }
    }

    /// Opens a session for a provider's hello, giving it a fresh epoch.
    ///
    /// # Errors
    ///
    /// When the provider id holds too many sessions, the hello declares a kind
    /// twice, or the epochs are exhausted. Each is counted.
    pub fn open_session(
        &mut self,
        hello: ProviderSessionHello,
    ) -> Result<SessionEpoch, SessionRefusal> {
        let ProviderSessionHello {
            provider_id,
            instance_label,
            kinds,
        } = hello;
        let mut continuity_by_kind = BTreeMap::new();
        for declaration in kinds {
            if continuity_by_kind
                .insert(declaration.kind, declaration.continuity)
                .is_some()
            {
                return Err(self.refuse_session(SessionRefusal::KindDeclaredTwice));
            }
        }
        let live_for_provider = self
            .sessions
            .values()
            .filter(|session| session.provider_id == provider_id)
            .count();
        if live_for_provider >= self.limits.maximum_sessions_per_provider {
            return Err(self.refuse_session(SessionRefusal::TooManySessionsForProvider));
        }
        let Some(epoch) = self.last_epoch.checked_add(1).and_then(SessionEpoch::new) else {
            return Err(self.refuse_session(SessionRefusal::EpochsExhausted));
        };
        self.last_epoch = epoch.get();
        self.sessions.insert(
            epoch,
            LiveSession {
                provider_id,
                instance_label,
                continuity_by_kind,
                things_by_local_id: BTreeMap::new(),
                awaiting_parent: BTreeSet::new(),
                snapshot_progress: None,
            },
        );
        increase(&mut self.counters.sessions_opened, 1);
        Ok(epoch)
    }

    /// Ends a session, removing exactly its Things at once (WR9). Nothing
    /// waits for a reconnect: a reconnecting provider is a new session.
    ///
    /// # Errors
    ///
    /// When the session is not live. Counted.
    pub fn end_session(&mut self, epoch: SessionEpoch) -> Result<MutationOutcome, UnknownSession> {
        let owned: Vec<ThingId> = self
            .live_session(epoch)?
            .things_by_local_id
            .values()
            .cloned()
            .collect();
        let mut journal = MutationJournal::default();
        for id in &owned {
            self.remove_thing(id, &mut journal);
        }
        self.sessions.remove(&epoch);
        increase(&mut self.counters.sessions_ended, 1);
        Ok(self.finish(None, journal))
    }

    /// Applies a provider's changes, in order. An added Thing the session
    /// already holds, or a changed Thing it does not, is taken as the
    /// provider's current report of it, since the provider establishes what
    /// exists (WR9).
    ///
    /// # Errors
    ///
    /// When the session is not live. Counted.
    pub fn apply_changes(
        &mut self,
        epoch: SessionEpoch,
        changes: ProviderChangesParams,
    ) -> Result<MutationOutcome, UnknownSession> {
        self.live_session(epoch)?;
        let mut journal = MutationJournal::default();
        for change in changes.changes.into_vec() {
            match change {
                ProviderChange::Added { thing } | ProviderChange::Changed { thing } => {
                    self.report_thing(epoch, thing, &mut journal);
                }
                ProviderChange::Removed { local_id } => {
                    self.remove_reported(epoch, local_id, &mut journal);
                }
            }
        }
        Ok(self.finish(Some(epoch), journal))
    }

    /// Applies one part of a provider's snapshot. See the `reconciliation`
    /// module for the rules on parts.
    ///
    /// # Errors
    ///
    /// When the session is not live. Counted.
    pub fn apply_snapshot_part(
        &mut self,
        epoch: SessionEpoch,
        part: ProviderSnapshotParams,
    ) -> Result<MutationOutcome, UnknownSession> {
        self.live_session(epoch)?;
        let mut journal = MutationJournal::default();
        self.reconcile_snapshot_part(epoch, part, &mut journal);
        Ok(self.finish(Some(epoch), journal))
    }

    /// The live Thing with this id. A stale epoch never resolves (WR13),
    /// because a session's Things leave the store when it ends and epochs are
    /// never reused.
    #[must_use]
    pub fn thing(&self, id: &ThingId) -> Option<&Thing> {
        self.things.get(id).map(|stored| &stored.thing)
    }

    /// Every live Thing, in id order.
    pub fn things(&self) -> impl Iterator<Item = &Thing> {
        self.things.values().map(|stored| &stored.thing)
    }

    /// The ids of the Things whose parent is this Thing, in id order.
    #[must_use]
    pub fn children_of(&self, id: &ThingId) -> Vec<&ThingId> {
        self.children
            .get(id)
            .map_or_else(Vec::new, |children| children.iter().collect())
    }

    /// The alias names the configured rules give this Thing now, in rule
    /// order, up to the `AliasNameList` bound. A Thing whose rules give more
    /// is counted under `AliasNamesPastBound` when it comes to be past it.
    #[must_use]
    pub fn aliases_of(&self, id: &ThingId) -> AliasNameList {
        self.things
            .get(id)
            .map_or_else(AliasNameList::default, |stored| {
                self.alias_rules.aliases_for(&stored.thing.details)
            })
    }

    /// Replaces the alias rules, as on a configuration reload. No Thing
    /// changes, because aliases are evaluated, never stored. Each Thing the
    /// new rules put past the alias list bound is counted.
    pub fn replace_alias_rules(&mut self, alias_rules: AliasRuleSet) {
        let newly_past_bound = self
            .things
            .values()
            .filter(|stored| {
                alias_rules.passes_list_bound(&stored.thing.details)
                    && !self.alias_rules.passes_list_bound(&stored.thing.details)
            })
            .count();
        for _ in 0..newly_past_bound {
            self.counters
                .count_refusal(RefusalCategory::AliasNamesPastBound);
        }
        self.alias_rules = alias_rules;
    }

    #[must_use]
    pub fn alias_rules(&self) -> &AliasRuleSet {
        &self.alias_rules
    }

    /// Every current association, in order.
    #[must_use]
    pub fn associations(&self) -> &[Association] {
        &self.association_decisions.associations
    }

    /// The association this Thing is part of, if any.
    #[must_use]
    pub fn association_of(&self, id: &ThingId) -> Option<&Association> {
        self.association_decisions
            .associations
            .iter()
            .find(|association| association.kept == *id || association.collapsed == *id)
    }

    /// Resolves a focus request without asking anyone (section 8).
    #[must_use]
    pub fn route_focus(&self, id: &ThingId) -> FocusRoute {
        self.things
            .get(id)
            .map_or(FocusRoute::NotFound, |stored| FocusRoute::Session {
                epoch: stored.epoch,
                local_id: stored.local_id.clone(),
            })
    }

    /// The whole registry, for a new subscriber.
    ///
    /// # Errors
    ///
    /// When the registry holds more Things than snapshot parts can carry.
    pub fn feed_snapshot(&self) -> Result<FeedSnapshot, SnapshotTooLarge> {
        let things: Vec<&Thing> = self.things().collect();
        Ok(FeedSnapshot {
            last_sequence: self.feed.last_issued(),
            parts: snapshot_parts(&things)?,
        })
    }

    /// Every live session, in epoch order.
    #[must_use]
    pub fn sessions(&self) -> Vec<SessionDescription> {
        self.sessions
            .iter()
            .map(|(epoch, session)| SessionDescription {
                epoch: *epoch,
                provider_id: session.provider_id.clone(),
                instance_label: session.instance_label.clone(),
                thing_count: session.things_by_local_id.len(),
            })
            .collect()
    }

    #[must_use]
    pub fn counters(&self) -> &RegistryCounters {
        &self.counters
    }

    #[must_use]
    pub fn limits(&self) -> RegistryLimits {
        self.limits
    }

    fn refuse_session(&mut self, reason: SessionRefusal) -> SessionRefusal {
        self.counters.count_session_refusal(reason);
        reason
    }

    fn live_session(&mut self, epoch: SessionEpoch) -> Result<&LiveSession, UnknownSession> {
        if self.sessions.contains_key(&epoch) {
            self.sessions.get(&epoch).ok_or(UnknownSession)
        } else {
            increase(&mut self.counters.unknown_session_calls, 1);
            Err(UnknownSession)
        }
    }

    /// Stores or updates one Thing a session reported, or refuses it.
    fn report_thing(
        &mut self,
        epoch: SessionEpoch,
        reported: ProvidedThing,
        journal: &mut MutationJournal,
    ) {
        let Some(session) = self.sessions.get(&epoch) else {
            return;
        };
        let refuse = |journal: &mut MutationJournal, category| {
            journal.refuse(Some(reported.local_id.clone()), category);
        };
        let Some(continuity) = session
            .continuity_by_kind
            .get(&reported.details.kind)
            .copied()
        else {
            refuse(journal, RefusalCategory::UndeclaredKind);
            return;
        };
        let scope = match continuity {
            Continuity::Session => IdentityScope::Session(epoch),
            Continuity::Durable => IdentityScope::Durable,
        };
        let identity = ThingIdentity {
            provider_id: session.provider_id.clone(),
            scope,
            local_id: reported.local_id.clone(),
        };
        let Ok(id) = identity.encode() else {
            refuse(journal, RefusalCategory::ThingIdTooLong);
            return;
        };
        if self
            .things
            .get(&id)
            .is_some_and(|stored| stored.epoch != epoch)
        {
            refuse(journal, RefusalCategory::DurableIdHeldByAnotherSession);
            return;
        }
        // A kind whose continuity differs gives the same local id another id;
        // the Thing under the old id is replaced, since a local id names one
        // Thing in its session.
        let replaced = session
            .things_by_local_id
            .get(&reported.local_id)
            .filter(|previous_id| **previous_id != id)
            .cloned();
        let is_new = !self.things.contains_key(&id);
        let held_after_replacement =
            session.things_by_local_id.len() - usize::from(replaced.is_some());
        let Ok(make_room_by_removing) = session.admit(
            &reported.local_id,
            is_new,
            held_after_replacement,
            self.limits.maximum_things_per_session,
        ) else {
            refuse(journal, RefusalCategory::TooManyThingsInSession);
            return;
        };
        let provider_id = session.provider_id.clone();
        if let Some(previous_id) = replaced {
            self.remove_thing(&previous_id, journal);
        }
        if let Some(unreported_id) = make_room_by_removing {
            let evicted_local_id = self
                .things
                .get(&unreported_id)
                .map(|stored| stored.local_id.clone());
            self.remove_thing(&unreported_id, journal);
            journal.refuse(evicted_local_id, RefusalCategory::EvictedAtBound);
        }

        journal.touch(&self.things, &id);
        let ProvidedThing {
            details,
            local_id,
            parent_local_id,
        } = reported;
        let parent_changed = if let Some(stored) = self.things.get_mut(&id) {
            stored.thing.details = details;
            stored.declared_parent != parent_local_id
        } else {
            self.things.insert(
                id.clone(),
                StoredThing {
                    thing: Thing {
                        details,
                        id: id.clone(),
                        parent: None,
                        provider: provider_id,
                    },
                    epoch,
                    local_id: local_id.clone(),
                    declared_parent: None,
                    cycle_refused: false,
                },
            );
            true
        };
        if parent_changed {
            self.declare_parent(epoch, &id, parent_local_id);
        }
        if let Some(session) = self.sessions.get_mut(&epoch) {
            if let Some(progress) = session.snapshot_progress.as_mut() {
                progress.note_reported(&local_id);
            }
            session.things_by_local_id.insert(local_id, id);
        }
    }

    /// Removes the Thing a session reported gone, or counts a removal of a
    /// local id the session does not hold.
    fn remove_reported(
        &mut self,
        epoch: SessionEpoch,
        local_id: LocalId,
        journal: &mut MutationJournal,
    ) {
        let held = self
            .sessions
            .get(&epoch)
            .and_then(|session| session.things_by_local_id.get(&local_id))
            .cloned();
        if let Some(progress) = self
            .sessions
            .get_mut(&epoch)
            .and_then(|session| session.snapshot_progress.as_mut())
        {
            progress.note_removed(&local_id);
        }
        match held {
            Some(id) => self.remove_thing(&id, journal),
            None => journal.refuse(Some(local_id), RefusalCategory::UnknownLocalIdRemoved),
        }
    }

    /// Removes a Thing. Its children are kept, without a parent (section 4).
    fn remove_thing(&mut self, id: &ThingId, journal: &mut MutationJournal) {
        journal.touch(&self.things, id);
        self.orphan_children(id, journal);
        self.unlink_from_parent(id);
        let Some(stored) = self.things.remove(id) else {
            return;
        };
        if let Some(session) = self.sessions.get_mut(&stored.epoch) {
            session.things_by_local_id.remove(&stored.local_id);
            session.awaiting_parent.remove(id);
        }
    }

    /// Settles the parent tree and associations, counts refusals, and numbers
    /// the feed changes.
    fn finish(
        &mut self,
        epoch: Option<SessionEpoch>,
        mut journal: MutationJournal,
    ) -> MutationOutcome {
        if let Some(mutated_epoch) = epoch {
            self.link_awaiting_parents(mutated_epoch, &mut journal);
        }
        if self.touches_anchored_things(&journal) {
            self.reassociate();
        }
        self.note_alias_names_past_bound(&mut journal);
        let mut feed_changes = Vec::new();
        for change in journal.feed_changes(&self.things) {
            match self.feed.publish(change) {
                Some(event) => feed_changes.push(event),
                None => journal.refuse(None, RefusalCategory::FeedSequenceExhausted),
            }
        }
        for refusal in &journal.refusals {
            self.counters.count_refusal(refusal.category);
        }
        MutationOutcome {
            feed_changes,
            refusals: journal.refusals,
        }
    }

    /// Reports each Thing this mutation put past the alias list bound. Aliases
    /// are evaluated, not stored, so this is where the drop is made visible
    /// rather than at query time (datum 0.15).
    fn note_alias_names_past_bound(&self, journal: &mut MutationJournal) {
        let newly_past_bound: Vec<LocalId> = journal
            .states_before()
            .filter_map(|(id, before)| {
                let stored = self.things.get(id)?;
                let was_past =
                    before.is_some_and(|thing| self.alias_rules.passes_list_bound(&thing.details));
                let is_past = self.alias_rules.passes_list_bound(&stored.thing.details);
                (is_past && !was_past).then(|| stored.local_id.clone())
            })
            .collect();
        for local_id in newly_past_bound {
            journal.refuse(Some(local_id), RefusalCategory::AliasNamesPastBound);
        }
    }

    /// Whether the mutation could have changed an association: it touched an
    /// anchored Thing, or a child of one, whose count decides which side is
    /// richer.
    fn touches_anchored_things(&self, journal: &MutationJournal) -> bool {
        let is_anchored = |thing: &Thing| thing.details.anchors.is_some();
        let parent_is_anchored = |thing: &Thing| {
            thing
                .parent
                .as_ref()
                .and_then(|parent| self.things.get(parent))
                .is_some_and(|parent| is_anchored(&parent.thing))
        };
        journal.states_before().any(|(id, before)| {
            let after = self.things.get(id).map(|stored| &stored.thing);
            [before, after]
                .into_iter()
                .flatten()
                .any(|thing| is_anchored(thing) || parent_is_anchored(thing))
        })
    }

    /// Recomputes every association and counts the decisions that are new.
    fn reassociate(&mut self) {
        let anchored: Vec<AnchoredThing<'_>> = self
            .things
            .values()
            .filter_map(|stored| {
                stored
                    .thing
                    .details
                    .anchors
                    .as_ref()
                    .map(|anchors| AnchoredThing {
                        id: &stored.thing.id,
                        provider_id: &stored.thing.provider,
                        anchors,
                        child_count: self.children.get(&stored.thing.id).map_or(0, BTreeSet::len),
                    })
            })
            .collect();
        let decisions = associate(&anchored);
        let previous = &self.association_decisions;
        let made = decisions
            .associations
            .iter()
            .filter(|association| !previous.associations.contains(association))
            .count();
        let ambiguous = decisions.ambiguous.difference(&previous.ambiguous).count();
        let without_richer_side = decisions
            .without_richer_side
            .difference(&previous.without_richer_side)
            .count();
        increase(&mut self.counters.associations_made, made);
        increase(
            &mut self.counters.associations_declined_ambiguous,
            ambiguous,
        );
        increase(
            &mut self.counters.associations_declined_without_richer_side,
            without_richer_side,
        );
        self.association_decisions = decisions;
    }
}
