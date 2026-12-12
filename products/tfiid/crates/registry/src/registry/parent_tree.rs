//! The parent tree (section 4). Parents form a tree: a Thing whose parent is
//! unknown or gone is kept without one, never dropped, and a link that would
//! close a cycle is refused, so the tree can never hold one.
//!
//! Why the tree stays acyclic: a link from a child to a parent is made only
//! after walking up from the parent and not meeting the child. The links
//! before it formed a forest, so the walk ends, and the new link joins the
//! child's subtree under a node outside it, which leaves a forest. Every other
//! change only removes links.

use tfii_protocol::generated::{LocalId, ThingId};

use super::Registry;
use super::journal::MutationJournal;
use crate::counters::RefusalCategory;
use crate::session::SessionEpoch;

impl Registry {
    /// Records the parent a provider reported for a Thing, dropping any link
    /// to an earlier parent. The new link is made, if it can be, when the
    /// mutation ends, so a parent reported later in the same report counts.
    pub(super) fn declare_parent(
        &mut self,
        epoch: SessionEpoch,
        id: &ThingId,
        declared_parent: Option<LocalId>,
    ) {
        self.unlink_from_parent(id);
        let awaits_parent = declared_parent.is_some();
        if let Some(stored) = self.things.get_mut(id) {
            stored.declared_parent = declared_parent;
            stored.cycle_refused = false;
        }
        if let Some(session) = self.sessions.get_mut(&epoch) {
            if awaits_parent {
                session.awaiting_parent.insert(id.clone());
            } else {
                session.awaiting_parent.remove(id);
            }
        }
    }

    /// Drops a Thing's link to its parent. The caller has touched the Thing.
    pub(super) fn unlink_from_parent(&mut self, id: &ThingId) {
        let Some(parent) = self
            .things
            .get_mut(id)
            .and_then(|stored| stored.thing.parent.take())
        else {
            return;
        };
        if let Some(siblings) = self.children.get_mut(&parent) {
            siblings.remove(id);
            if siblings.is_empty() {
                self.children.remove(&parent);
            }
        }
    }

    /// Unlinks every child of a Thing that is going, keeping each, and leaves
    /// them waiting in case the parent is reported again.
    pub(super) fn orphan_children(&mut self, id: &ThingId, journal: &mut MutationJournal) {
        let Some(children) = self.children.remove(id) else {
            return;
        };
        for child in children {
            journal.touch(&self.things, &child);
            let Some(stored) = self.things.get_mut(&child) else {
                continue;
            };
            stored.thing.parent = None;
            stored.cycle_refused = false;
            if let Some(session) = self.sessions.get_mut(&stored.epoch) {
                session.awaiting_parent.insert(child);
            }
        }
    }

    /// Links every waiting Thing of the session whose parent is now present,
    /// unless the link would close a cycle.
    ///
    /// One pass is enough. Making a link never makes another link possible,
    /// it can only make one form a cycle, so a Thing passed over here could
    /// not have been linked by retrying it later in the pass.
    pub(super) fn link_awaiting_parents(
        &mut self,
        epoch: SessionEpoch,
        journal: &mut MutationJournal,
    ) {
        let Some(session) = self.sessions.get(&epoch) else {
            return;
        };
        let waiting: Vec<(ThingId, ThingId, LocalId)> = session
            .awaiting_parent
            .iter()
            .filter_map(|child| {
                let stored = self.things.get(child)?;
                let parent = session
                    .things_by_local_id
                    .get(stored.declared_parent.as_ref()?)?;
                Some((child.clone(), parent.clone(), stored.local_id.clone()))
            })
            .collect();
        for (child, parent, child_local_id) in waiting {
            if self.is_ancestor_or_self(&child, &parent) {
                if let Some(stored) = self.things.get_mut(&child)
                    && !stored.cycle_refused
                {
                    stored.cycle_refused = true;
                    journal.refuse(Some(child_local_id), RefusalCategory::ParentWouldFormCycle);
                }
                continue;
            }
            journal.touch(&self.things, &child);
            if let Some(stored) = self.things.get_mut(&child) {
                stored.thing.parent = Some(parent.clone());
                stored.cycle_refused = false;
            }
            self.children
                .entry(parent)
                .or_default()
                .insert(child.clone());
            if let Some(session) = self.sessions.get_mut(&epoch) {
                session.awaiting_parent.remove(&child);
            }
        }
    }

    /// Whether `candidate` is `start` or one of its ancestors. The walk is
    /// bounded by the number of Things, so even a broken invariant could not
    /// make it loop; reaching the bound is treated as a cycle, which refuses
    /// the link and keeps the tree safe.
    fn is_ancestor_or_self(&self, candidate: &ThingId, start: &ThingId) -> bool {
        let mut current = Some(start);
        for _ in 0..=self.things.len() {
            match current {
                None => return false,
                Some(ancestor) if ancestor == candidate => return true,
                Some(ancestor) => {
                    current = self
                        .things
                        .get(ancestor)
                        .and_then(|stored| stored.thing.parent.as_ref());
                }
            }
        }
        true
    }
}
