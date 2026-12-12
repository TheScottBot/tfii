//! A subscriber's copy of the registry, built only from the feed, compared
//! with the registry field by field rather than by a chosen few fields.

use std::collections::BTreeMap;

use tfii_protocol::generated::{ChangesEventParams, FeedChange, Thing, ThingId};
use tfiid_registry::{MutationOutcome, Registry};

/// The generated types do not derive `PartialEq`, so a Thing is compared
/// through its derived `Debug` text, which writes every field.
pub fn full_text(thing: &Thing) -> String {
    format!("{thing:?}")
}

pub fn registry_view(registry: &Registry) -> BTreeMap<ThingId, String> {
    registry
        .things()
        .map(|thing| (thing.id.clone(), full_text(thing)))
        .collect()
}

#[derive(Debug, Default)]
pub struct Subscriber {
    things: BTreeMap<ThingId, String>,
    /// Each held Thing's parent, to check that after every single event the
    /// subscriber never holds a parent id it lacks.
    parents: BTreeMap<ThingId, ThingId>,
    last_sequence: i64,
    /// Feed events seen out of sequence, or changes that named a Thing the
    /// subscriber did not hold in the way the change implies.
    pub inconsistencies: Vec<String>,
}

impl Subscriber {
    /// A subscriber that starts from the registry's feed snapshot now.
    pub fn starting_from(registry: &Registry) -> Self {
        let feed_snapshot = registry.feed_snapshot().expect("the snapshot fits");
        let mut subscriber = Self {
            last_sequence: feed_snapshot.last_sequence,
            ..Self::default()
        };
        for part in &feed_snapshot.parts {
            match part {
                FeedChange::Snapshot { things, .. } => {
                    for thing in things.iter() {
                        subscriber.hold(thing);
                    }
                }
                other => subscriber.inconsistencies.push(format!(
                    "a feed snapshot held a non snapshot entry: {other:?}"
                )),
            }
        }
        subscriber
    }

    fn hold(&mut self, thing: &Thing) -> bool {
        match &thing.parent {
            Some(parent) => self.parents.insert(thing.id.clone(), parent.clone()),
            None => self.parents.remove(&thing.id),
        };
        self.things
            .insert(thing.id.clone(), full_text(thing))
            .is_some()
    }

    fn note_parents_lacked(&mut self, sequence: i64) {
        let lacked: Vec<String> = self
            .parents
            .iter()
            .filter(|(_, parent)| !self.things.contains_key(*parent))
            .map(|(child, parent)| {
                format!("{} names lacked parent {}", child.as_str(), parent.as_str())
            })
            .collect();
        for description in lacked {
            self.inconsistencies
                .push(format!("after sequence {sequence}: {description}"));
        }
    }

    pub fn take(&mut self, outcome: &MutationOutcome) {
        for event in &outcome.feed_changes {
            self.apply(event);
        }
    }

    fn apply(&mut self, event: &ChangesEventParams) {
        let sequence = event.sequence.get();
        if sequence != self.last_sequence + 1 {
            self.inconsistencies.push(format!(
                "sequence {sequence} followed {}",
                self.last_sequence
            ));
        }
        self.last_sequence = sequence;
        match &event.change {
            FeedChange::Added { thing } => {
                if self.hold(thing) {
                    self.inconsistencies
                        .push(format!("added a Thing already held: {}", thing.id.as_str()));
                }
            }
            FeedChange::Changed { thing } => {
                if !self.hold(thing) {
                    self.inconsistencies
                        .push(format!("changed a Thing not held: {}", thing.id.as_str()));
                }
            }
            FeedChange::Removed { id } => {
                self.parents.remove(id);
                if self.things.remove(id).is_none() {
                    self.inconsistencies
                        .push(format!("removed a Thing not held: {}", id.as_str()));
                }
            }
            FeedChange::Snapshot { .. } => self
                .inconsistencies
                .push("a mutation published a snapshot entry".to_owned()),
        }
        self.note_parents_lacked(sequence);
    }

    pub fn view(&self) -> &BTreeMap<ThingId, String> {
        &self.things
    }
}
