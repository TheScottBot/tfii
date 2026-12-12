//! The record of one mutation, from which its feed changes are derived.
//!
//! Every Thing a mutation touches is recorded as it was before the first
//! touch. When the mutation ends, each is compared with how it is now, so the
//! feed carries each Thing once, in its final state, and a Thing that ends as
//! it began (such as an unchanged Thing in a re-sent snapshot) publishes
//! nothing.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use tfii_protocol::generated::{FeedChange, LocalId, Thing, ThingId};

use super::{Refusal, StoredThing};
use crate::counters::RefusalCategory;

#[derive(Debug, Default)]
pub(super) struct MutationJournal {
    touched_in_order: Vec<ThingId>,
    before: BTreeMap<ThingId, Option<Thing>>,
    pub(super) refusals: Vec<Refusal>,
}

impl MutationJournal {
    /// Records a Thing's state before it is first changed. Call before every
    /// change to a stored Thing, including its removal.
    pub(super) fn touch(&mut self, things: &BTreeMap<ThingId, StoredThing>, id: &ThingId) {
        if !self.before.contains_key(id) {
            let previous = things.get(id).map(|stored| stored.thing.clone());
            self.before.insert(id.clone(), previous);
            self.touched_in_order.push(id.clone());
        }
    }

    pub(super) fn refuse(&mut self, local_id: Option<LocalId>, category: RefusalCategory) {
        self.refusals.push(Refusal { local_id, category });
    }

    /// Every Thing touched, as it was before.
    pub(super) fn states_before(&self) -> impl Iterator<Item = (&ThingId, Option<&Thing>)> {
        self.touched_in_order
            .iter()
            .map(|id| (id, self.before.get(id).and_then(Option::as_ref)))
    }

    /// The number of ancestors a Thing had before this mutation. A Thing the
    /// mutation touched is read from its recorded state; any other Thing is
    /// unchanged, so the store still holds its state from before.
    fn depth_before(&self, things: &BTreeMap<ThingId, StoredThing>, id: &ThingId) -> usize {
        let walk_limit = things.len() + self.before.len();
        ancestor_count(walk_limit, id, |thing_id| match self.before.get(thing_id) {
            Some(recorded) => recorded.as_ref().and_then(|thing| thing.parent.clone()),
            None => things
                .get(thing_id)
                .and_then(|stored| stored.thing.parent.clone()),
        })
    }

    /// The feed changes the mutation made.
    ///
    /// Ordered so a subscriber applying them one at a time never holds a
    /// parent id it lacks:
    ///
    /// - every added or changed Thing comes before every removal, so a child
    ///   whose parent goes is published without that parent first;
    /// - added or changed Things come in order of depth in the tree as it now
    ///   stands, so a parent comes before any child that names it;
    /// - removals come deepest first in the tree as it stood before the
    ///   mutation, which is the tree the subscriber holds, so a child that goes
    ///   with its parent is removed before the parent.
    ///
    /// A parent outside this mutation's changes is one the subscriber already
    /// holds. Otherwise the order is the order Things were first touched.
    pub(super) fn feed_changes(&self, things: &BTreeMap<ThingId, StoredThing>) -> Vec<FeedChange> {
        let mut ordered: Vec<(FeedOrder, FeedChange)> = self
            .states_before()
            .filter_map(|(id, before)| {
                let after = things.get(id).map(|stored| &stored.thing);
                match (before, after) {
                    (None, Some(added)) => Some((
                        FeedOrder::Present(depth_of(things, id)),
                        FeedChange::Added {
                            thing: added.clone(),
                        },
                    )),
                    (Some(_), None) => Some((
                        FeedOrder::Removed(Reverse(self.depth_before(things, id))),
                        FeedChange::Removed { id: id.clone() },
                    )),
                    (Some(previous), Some(current)) if !same_thing(previous, current) => Some((
                        FeedOrder::Present(depth_of(things, id)),
                        FeedChange::Changed {
                            thing: current.clone(),
                        },
                    )),
                    _ => None,
                }
            })
            .collect();
        // Stable, so equal keys keep the order Things were first touched.
        ordered.sort_by_key(|(order, _)| *order);
        ordered.into_iter().map(|(_, change)| change).collect()
    }
}

/// Where a feed change falls in a mutation's order: Things still present,
/// shallowest first, then removals, deepest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum FeedOrder {
    Present(usize),
    Removed(Reverse<usize>),
}

/// The number of ancestors a Thing has in the tree as it now stands.
fn depth_of(things: &BTreeMap<ThingId, StoredThing>, id: &ThingId) -> usize {
    ancestor_count(things.len(), id, |thing_id| {
        things
            .get(thing_id)
            .and_then(|stored| stored.thing.parent.clone())
    })
}

/// Counts ancestors by following `parent_of`. The tree never forms a cycle,
/// but the walk stops at `walk_limit` steps all the same, so it always ends.
fn ancestor_count(
    walk_limit: usize,
    id: &ThingId,
    parent_of: impl Fn(&ThingId) -> Option<ThingId>,
) -> usize {
    let mut depth = 0;
    let mut current = parent_of(id);
    while let Some(parent) = current {
        if depth >= walk_limit {
            break;
        }
        depth += 1;
        current = parent_of(&parent);
    }
    depth
}

/// The generated protocol types do not derive `PartialEq`, so two Things are
/// compared through their derived `Debug` text, which writes every field and
/// quotes every string, and so differs whenever any field differs. To be
/// replaced by `==` if the generator is asked to derive `PartialEq`.
fn same_thing(first: &Thing, second: &Thing) -> bool {
    format!("{first:?}") == format!("{second:?}")
}
