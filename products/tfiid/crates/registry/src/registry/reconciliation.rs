//! Snapshot reconciliation (section 5). A provider may send a full snapshot,
//! in parts, at any time, and the registry reconciles it with what the session
//! already holds.
//!
//! The rules:
//!
//! - Part 0 starts a new snapshot, abandoning any snapshot in progress.
//! - Every other part must be the next in order. A part out of order, repeated
//!   or after a missing part is refused and counted, nothing in it is applied,
//!   and the snapshot in progress is abandoned, so later parts are refused too
//!   until a fresh part 0. Completing it would remove whatever the missing part
//!   held, which the provider still says exists.
//! - The Things in each accepted part are added or changed at once.
//! - Only the part marked last removes anything: every Thing of the session
//!   that no part of this snapshot reported, and that no change reported while
//!   it was in progress, is removed.
//! - Abandoning a snapshot removes nothing itself: what its parts added stays,
//!   since the provider reported it. A Thing removed to make room while it was
//!   in progress (below) stays gone, though, until the provider reports it
//!   again, so an abandoned snapshot can leave a session without Things it
//!   held before.
//!
//! The session's Thing bound, while a snapshot is in progress, applies to the
//! set the snapshot will leave: the distinct local ids its parts and the
//! changes alongside it have reported, less any those changes removed. The
//! Things it is replacing do not count, so a full session can replace every
//! Thing it holds. A snapshot that as a whole reports more Things than the
//! bound keeps the first ones reported, up to the bound, and refuses and
//! counts each one after; when its last part arrives, it leaves exactly the
//! Things it kept.
//!
//! A session never holds more than twice its bound, whatever the provider
//! does. While a snapshot is in progress, a new Thing that would bring the
//! session to twice its bound first makes room: the registry removes one
//! Thing of the session that this snapshot has not reported, the first in
//! local id order, and reports and counts the removal under `EvictedAtBound`,
//! naming the removed Thing. The snapshot's completion would remove it anyway
//! unless a later part reports it, and then it is simply added again, so the
//! snapshot still ends holding exactly what it reported. Such a Thing always
//! exists: the snapshot has reported fewer than the bound, so of twice the
//! bound held, more than the bound are unreported. This is what stops
//! repeated restarts or abandoned snapshots, each keeping what its parts
//! added, from growing a session without limit. With no snapshot in progress,
//! a new Thing is accepted only while the session holds fewer than its bound.

use std::collections::{BTreeMap, BTreeSet};

use tfii_protocol::generated::{LocalId, ProviderSnapshotParams, ThingId};

use super::journal::MutationJournal;
use super::{LiveSession, Registry};
use crate::counters::RefusalCategory;
use crate::session::SessionEpoch;

/// A snapshot whose last part has not arrived.
#[derive(Debug)]
pub(super) struct SnapshotProgress {
    next_part: i64,
    reported: BTreeSet<LocalId>,
}

impl SnapshotProgress {
    /// A Thing reported during the snapshot, by a part or by a change, is
    /// current, so the snapshot's completion keeps it.
    pub(super) fn note_reported(&mut self, local_id: &LocalId) {
        self.reported.insert(local_id.clone());
    }

    /// A Thing a change removed during the snapshot no longer counts toward
    /// the bound, and is not current unless reported again.
    pub(super) fn note_removed(&mut self, local_id: &LocalId) {
        self.reported.remove(local_id);
    }

    /// A Thing of the session this snapshot has not reported, other than the
    /// one being reported now, to remove to make room.
    fn unreported_thing(
        &self,
        things_by_local_id: &BTreeMap<LocalId, ThingId>,
        reporting: &LocalId,
    ) -> Option<ThingId> {
        things_by_local_id
            .iter()
            .find(|(local_id, _)| *local_id != reporting && !self.reported.contains(*local_id))
            .map(|(_, id)| id.clone())
    }

    /// Whether reporting this local id would take the snapshot's resulting
    /// set past the bound. A local id already reported takes no new room.
    fn would_pass_bound(&self, local_id: &LocalId, maximum_things: usize) -> bool {
        !self.reported.contains(local_id) && self.reported.len() >= maximum_things
    }
}

/// The session is at its bound, so a Thing is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BoundReached;

impl LiveSession {
    /// Decides whether the session may take a Thing under the rules above:
    /// refused, accepted, or accepted once the returned Thing is removed to
    /// make room. `held` is what the session holds once any Thing this one
    /// replaces is gone.
    pub(super) fn admit(
        &self,
        local_id: &LocalId,
        is_new: bool,
        held: usize,
        maximum_things: usize,
    ) -> Result<Option<ThingId>, BoundReached> {
        let Some(progress) = &self.snapshot_progress else {
            return if is_new && held >= maximum_things {
                Err(BoundReached)
            } else {
                Ok(None)
            };
        };
        if progress.would_pass_bound(local_id, maximum_things) {
            return Err(BoundReached);
        }
        if is_new && held >= maximum_things.saturating_mul(2) {
            return Ok(progress.unreported_thing(&self.things_by_local_id, local_id));
        }
        Ok(None)
    }
}

impl Registry {
    pub(super) fn reconcile_snapshot_part(
        &mut self,
        epoch: SessionEpoch,
        part: ProviderSnapshotParams,
        journal: &mut MutationJournal,
    ) {
        let ProviderSnapshotParams { last, part, things } = part;
        let Some(session) = self.sessions.get_mut(&epoch) else {
            return;
        };
        let part_index = part.get();
        let in_order = if part_index == 0 {
            session.snapshot_progress = Some(SnapshotProgress {
                next_part: 1,
                reported: BTreeSet::new(),
            });
            true
        } else {
            match session.snapshot_progress.as_mut() {
                Some(progress) if progress.next_part == part_index => {
                    progress.next_part += 1;
                    true
                }
                _ => false,
            }
        };
        if !in_order {
            session.snapshot_progress = None;
            journal.refuse(None, RefusalCategory::SnapshotPartOutOfOrder);
            return;
        }

        for thing in things.into_vec() {
            self.report_thing(epoch, thing, journal);
        }
        if !last {
            return;
        }
        let Some(session) = self.sessions.get_mut(&epoch) else {
            return;
        };
        let Some(progress) = session.snapshot_progress.take() else {
            return;
        };
        let absent: Vec<ThingId> = session
            .things_by_local_id
            .iter()
            .filter(|(local_id, _)| !progress.reported.contains(*local_id))
            .map(|(_, id)| id.clone())
            .collect();
        for id in &absent {
            self.remove_thing(id, journal);
        }
    }
}
