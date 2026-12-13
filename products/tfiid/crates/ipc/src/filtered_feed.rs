//! A filtered subscription's view of the change feed (section 6, revision
//! 22). The subscriber's query is parsed once, when it subscribes; after
//! that, each report's feed changes are translated against the Things the
//! query matches now and the Things the subscriber holds:
//!
//! - a Thing that matches and was not held arrives as `added`;
//! - a Thing that matches and was held arrives as `changed` when the report
//!   touched it;
//! - a Thing that was held and no longer matches, or that the report
//!   removed, arrives as `removed`;
//! - a Thing that neither matches nor was held is not sent.
//!
//! A Thing the report did not touch can start or stop matching too, because
//! a query matches through the titles of a Thing's parents and through the
//! collapse of a generic window into a richer one (WD7). Every Thing held or
//! matching is compared, not only those the report touched.
//!
//! Order, as in the unfiltered feed: every `added` or `changed` first,
//! ordered by depth in the tree as it now stands, shallowest first, so a
//! parent comes before its child; then every `removed`, ordered by depth in
//! the tree as it stood before, deepest first. Both hold across Things the
//! report touched and Things it did not, and across Things that stop
//! matching and Things the report removed. Between Things of one depth the
//! order is the order the report touched them, then, for Things it did not
//! touch, the order of their ids. A removed Thing's depth before is read
//! from the parents the subscriber was last sent, where the registry no
//! longer holds them.
//!
//! A filtered subscription numbers its own events: its snapshot carries 0,
//! and each event sent carries the next number, rising by one per event
//! actually sent, as the schema's `Sequence` says. A fresh snapshot after a
//! lag carries the number of the last event sent, so the numbering never
//! jumps or falls. The numbers are given as the events are written to the
//! connection ([`SubscriptionFilter::number`]); until then a queued event
//! carries the daemon's own sequence, which no subscriber ever sees.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tfii_protocol::generated::{ChangesEventParams, FeedChange, Sequence, Thing, ThingId};
use tfiid_registry::Registry;
use tfiid_search::ParsedQuery;

/// The Things a subscriber holds, each with the parent it was last sent
/// with, so a removal can be ordered by the tree as the subscriber knew it.
type HeldThings = HashMap<ThingId, Option<ThingId>>;

/// A subscription's filter: the query, parsed once, and the Things the
/// subscriber holds now. The held Things are bounded by the registry's own
/// bound on Things, since only live Things are ever held.
pub struct SubscriptionFilter {
    query: ParsedQuery,
    held: Mutex<HeldThings>,
    /// The number the last event sent carried; 0 before any.
    last_number_sent: AtomicI64,
}

/// A filtered subscription has sent as many events as `Sequence` can number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumbersExhausted;

impl SubscriptionFilter {
    #[must_use]
    pub fn new(query: ParsedQuery) -> Self {
        Self {
            query,
            held: Mutex::new(HashMap::new()),
            last_number_sent: AtomicI64::new(0),
        }
    }

    /// Numbers an event about to be sent: a snapshot part carries the
    /// number of the last event sent, any other event the next number.
    ///
    /// # Errors
    ///
    /// [`NumbersExhausted`] past the largest `Sequence`, which at a million
    /// events a second takes some 285 years.
    pub fn number(
        &self,
        mut event: ChangesEventParams,
    ) -> Result<ChangesEventParams, NumbersExhausted> {
        let last = self.last_number_sent.load(Ordering::Relaxed);
        let number = if matches!(event.change, FeedChange::Snapshot { .. }) {
            last
        } else {
            last.checked_add(1).ok_or(NumbersExhausted)?
        };
        event.sequence = Sequence::new(number).ok_or(NumbersExhausted)?;
        self.last_number_sent.store(number, Ordering::Relaxed);
        Ok(event)
    }

    #[must_use]
    pub fn query(&self) -> &ParsedQuery {
        &self.query
    }

    /// Only ever taken with the daemon's state locked, so no two reports
    /// translate at once.
    fn held(&self) -> MutexGuard<'_, HeldThings> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Records that the subscriber holds exactly these Things: those of a
    /// snapshot about to be sent to it.
    pub fn hold_exactly<'things>(&self, things: impl IntoIterator<Item = &'things Thing>) {
        let mut held = self.held();
        held.clear();
        held.extend(
            things
                .into_iter()
                .map(|thing| (thing.id.clone(), thing.parent.clone())),
        );
    }

    /// Translates one report's feed changes for this subscriber, given the
    /// Things its query matches now, and updates what it holds.
    pub fn translate(
        &self,
        feed_changes: &[ChangesEventParams],
        matching: &HashSet<ThingId>,
        registry: &Registry,
    ) -> Vec<ChangesEventParams> {
        // Replaced by the subscription's own number as each event is sent.
        let Some(sequence) = feed_changes.last().map(|change| change.sequence) else {
            return Vec::new();
        };
        let mut held = self.held();
        let mut touched: HashSet<&ThingId> = HashSet::new();
        // In the order the report touched them, then untouched by id; each
        // sort below is stable, so this is the order within one depth.
        let mut present: Vec<FeedChange> = Vec::new();
        let mut removed: Vec<ThingId> = Vec::new();
        for feed_change in feed_changes {
            match &feed_change.change {
                FeedChange::Added { thing } | FeedChange::Changed { thing } => {
                    if !touched.insert(&thing.id) {
                        continue;
                    }
                    match (held.contains_key(&thing.id), matching.contains(&thing.id)) {
                        (false, true) => present.push(FeedChange::Added {
                            thing: thing.clone(),
                        }),
                        (true, true) => present.push(FeedChange::Changed {
                            thing: thing.clone(),
                        }),
                        (true, false) => removed.push(thing.id.clone()),
                        (false, false) => {}
                    }
                }
                FeedChange::Removed { id } => {
                    if touched.insert(id) && held.contains_key(id) {
                        removed.push(id.clone());
                    }
                }
                // A report's changes are never snapshot parts; a snapshot is
                // made for one subscriber, filtered as it is made.
                FeedChange::Snapshot { .. } => {}
            }
        }
        let mut started_untouched: Vec<&Thing> = matching
            .iter()
            .filter(|id| !touched.contains(id) && !held.contains_key(*id))
            .filter_map(|id| registry.thing(id))
            .collect();
        started_untouched.sort_by(|first, second| first.id.cmp(&second.id));
        present.extend(
            started_untouched
                .into_iter()
                .map(|thing| FeedChange::Added {
                    thing: thing.clone(),
                }),
        );
        let mut stopped_untouched: Vec<ThingId> = held
            .keys()
            .filter(|id| !touched.contains(id) && !matching.contains(*id))
            .cloned()
            .collect();
        stopped_untouched.sort();
        removed.append(&mut stopped_untouched);
        present.sort_by_key(|change| match change {
            FeedChange::Added { thing } | FeedChange::Changed { thing } => {
                depth_of(registry, thing)
            }
            _ => 0,
        });
        removed.sort_by_cached_key(|id| Reverse(depth_before(&held, registry, id)));
        for change in &present {
            if let FeedChange::Added { thing } | FeedChange::Changed { thing } = change {
                held.insert(thing.id.clone(), thing.parent.clone());
            }
        }
        for id in &removed {
            held.remove(id);
        }
        drop(held);
        present
            .into_iter()
            .chain(removed.into_iter().map(|id| FeedChange::Removed { id }))
            .map(|change| ChangesEventParams { change, sequence })
            .collect()
    }
}

/// A held Thing's depth in the tree as the subscriber last knew it: each
/// parent read from what the subscriber holds, or else from the registry.
/// Every parent is followed, past the 64 search follows, so that the order
/// holds in any chain.
fn depth_before(held: &HeldThings, registry: &Registry, id: &ThingId) -> usize {
    parents_above(id, |id| match held.get(id) {
        Some(parent) => parent.clone(),
        None => registry.thing(id).and_then(|thing| thing.parent.clone()),
    })
}

/// How many parents a Thing has in the registry, every one followed.
fn depth_of(registry: &Registry, thing: &Thing) -> usize {
    parents_above(&thing.id, |id| {
        registry.thing(id).and_then(|found| found.parent.clone())
    })
}

/// How many parents lie above `id`, following `parent_of`. Each Thing is
/// counted once: the registry refuses a cycle, but parents mixed from what
/// a subscriber holds and what the registry holds now could form one, so
/// the walk stops at a Thing already passed. The walk is bounded by the
/// Things held and in the registry.
fn parents_above(id: &ThingId, parent_of: impl Fn(&ThingId) -> Option<ThingId>) -> usize {
    let mut passed = HashSet::from([id.clone()]);
    let mut parent = parent_of(id);
    while let Some(parent_id) = parent {
        if !passed.insert(parent_id.clone()) {
            break;
        }
        parent = parent_of(&parent_id);
    }
    passed.len() - 1
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use tfii_protocol::generated::{ChangesEventParams, FeedChange, Sequence, ThingId, ThingList};
    use tfiid_search::parse_query;

    use super::{NumbersExhausted, SubscriptionFilter};

    /// The largest number `Sequence` holds.
    const LARGEST_SEQUENCE: i64 = 9_007_199_254_740_991;

    fn removal() -> ChangesEventParams {
        ChangesEventParams {
            change: FeedChange::Removed {
                id: ThingId::try_from("x").expect("short"),
            },
            sequence: Sequence::new(7).expect("small"),
        }
    }

    fn snapshot_part() -> ChangesEventParams {
        ChangesEventParams {
            change: FeedChange::Snapshot {
                last: true,
                part: tfii_protocol::generated::SnapshotPart::new(0).expect("small"),
                things: ThingList::new(Vec::new()).expect("empty"),
            },
            sequence: Sequence::new(7).expect("small"),
        }
    }

    fn filter() -> SubscriptionFilter {
        SubscriptionFilter::new(parse_query("x").expect("accepted"))
    }

    #[test]
    fn a_snapshot_carries_the_last_number_sent_and_each_other_event_the_next() {
        let filter = filter();
        let numbers: Vec<i64> = [
            snapshot_part(),
            removal(),
            removal(),
            snapshot_part(),
            removal(),
        ]
        .into_iter()
        .map(|event| filter.number(event).expect("numbered").sequence.get())
        .collect();
        assert_eq!(numbers, vec![0, 1, 2, 2, 3]);
    }

    #[test]
    fn numbering_stops_at_the_largest_sequence_rather_than_repeat_one() {
        let filter = filter();
        filter
            .last_number_sent
            .store(LARGEST_SEQUENCE - 1, Ordering::Relaxed);
        assert_eq!(
            filter.number(removal()).map(|event| event.sequence.get()),
            Ok(LARGEST_SEQUENCE)
        );
        assert_eq!(
            filter.number(removal()).map(|event| event.sequence.get()),
            Err(NumbersExhausted)
        );
        assert_eq!(
            filter
                .number(snapshot_part())
                .map(|event| event.sequence.get()),
            Ok(LARGEST_SEQUENCE)
        );
    }
}
