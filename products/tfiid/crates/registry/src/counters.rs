//! Counts of what the registry refused or decided (section 21, datum 0.15).
//! Counts only: never a title, a URL or any other value a Thing carries.

use std::collections::BTreeMap;

use crate::session::SessionRefusal;

/// Why a Thing, a part of a snapshot or a parent link was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RefusalCategory {
    /// The Thing's kind was not declared in its session's hello.
    UndeclaredKind,
    /// A durable id already held by another live session of the provider id.
    DurableIdHeldByAnotherSession,
    /// The composed id would not fit the `ThingId` bound.
    ThingIdTooLong,
    /// The session already holds the most Things allowed.
    TooManyThingsInSession,
    /// A removal named a local id the session does not hold.
    UnknownLocalIdRemoved,
    /// A snapshot part arrived out of order or after a missing part.
    SnapshotPartOutOfOrder,
    /// Linking a Thing to its parent would have formed a cycle. The Thing is
    /// kept without a parent.
    ParentWouldFormCycle,
    /// A Thing removed to make room during a snapshot, because a new Thing
    /// would have brought the session to twice its bound. It is the evicted
    /// Thing that is named, and it stays gone until the provider reports it
    /// again (see the `reconciliation` module).
    EvictedAtBound,
    /// The alias rules give a Thing more distinct names than the schema's
    /// `AliasNameList` holds, so the names past it, in rule order, are dropped.
    /// Counted once each time a Thing comes to be past the bound, by a report
    /// or by a rule reload, not on every report while it stays there.
    AliasNamesPastBound,
    /// The feed's sequence numbers are exhausted, so a change could not be
    /// published.
    FeedSequenceExhausted,
}

/// Everything the registry counts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegistryCounters {
    pub(crate) refusals: BTreeMap<RefusalCategory, u64>,
    pub(crate) session_refusals: BTreeMap<SessionRefusal, u64>,
    pub(crate) sessions_opened: u64,
    pub(crate) sessions_ended: u64,
    pub(crate) unknown_session_calls: u64,
    pub(crate) associations_made: u64,
    pub(crate) associations_declined_ambiguous: u64,
    pub(crate) associations_declined_without_richer_side: u64,
}

/// Adds to a count, stopping at the largest value rather than wrapping, so a
/// count never reads as fewer than it was.
pub(crate) fn increase(count: &mut u64, amount: usize) {
    let amount = u64::try_from(amount).unwrap_or(u64::MAX);
    *count = count.saturating_add(amount);
}

impl RegistryCounters {
    pub(crate) fn count_refusal(&mut self, category: RefusalCategory) {
        increase(self.refusals.entry(category).or_insert(0), 1);
    }

    pub(crate) fn count_session_refusal(&mut self, reason: SessionRefusal) {
        increase(self.session_refusals.entry(reason).or_insert(0), 1);
    }

    #[must_use]
    pub fn refusals(&self, category: RefusalCategory) -> u64 {
        self.refusals.get(&category).copied().unwrap_or(0)
    }

    #[must_use]
    pub fn session_refusals(&self, reason: SessionRefusal) -> u64 {
        self.session_refusals.get(&reason).copied().unwrap_or(0)
    }

    #[must_use]
    pub const fn sessions_opened(&self) -> u64 {
        self.sessions_opened
    }

    #[must_use]
    pub const fn sessions_ended(&self) -> u64 {
        self.sessions_ended
    }

    /// Calls that named a session which is not live.
    #[must_use]
    pub const fn unknown_session_calls(&self) -> u64 {
        self.unknown_session_calls
    }

    /// Associations formed, each counted once when it first appears.
    #[must_use]
    pub const fn associations_made(&self) -> u64 {
        self.associations_made
    }

    /// Times a Thing became ambiguous: it matched more than one Thing, or its
    /// one match also matched another.
    #[must_use]
    pub const fn associations_declined_ambiguous(&self) -> u64 {
        self.associations_declined_ambiguous
    }

    /// Unambiguous matches declined because neither Thing is richer, so WD7
    /// has no direction to collapse in.
    #[must_use]
    pub const fn associations_declined_without_richer_side(&self) -> u64 {
        self.associations_declined_without_richer_side
    }
}
