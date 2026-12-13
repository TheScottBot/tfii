//! Coalescing window updates before they are published (section 9): a window
//! whose title changes many times a second becomes at most one update per
//! window per interval. The first update after a quiet interval goes at once,
//! so a single retitle is not delayed; updates inside the interval are held,
//! and only the latest is published when the interval ends.
//!
//! A window that opens is added at once and one that closes is removed at
//! once. A window that is still open but stops being publishable, as a page
//! clearing its title while it loads, has its removal held for the interval:
//! if it comes back as it was, nothing is published at all, so a title
//! flickering between blank and set costs nothing.
//!
//! Time is passed in, so the rule is tested without waiting.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// What to publish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Publication<Key, Facts> {
    Add(Key, Facts),
    Change(Key, Facts),
    Remove(Key),
}

/// What is waiting to be published for one window.
#[derive(Debug, Clone)]
enum Held<Facts> {
    /// The latest facts, published when the interval since the last
    /// publication ends.
    Update(Facts),
    /// The window's removal, published once the interval since `since` ends.
    Removal { since: Instant },
}

#[derive(Debug, Clone)]
struct CoalescedWindow<Facts> {
    /// What the daemon was last told.
    published: Facts,
    published_at: Instant,
    held: Option<Held<Facts>>,
}

/// The coalescing state of every window the daemon holds.
#[derive(Debug, Clone)]
pub struct ChangeCoalescer<Key, Facts> {
    interval: Duration,
    windows: BTreeMap<Key, CoalescedWindow<Facts>>,
}

impl<Key: Ord + Clone, Facts: Clone + PartialEq> ChangeCoalescer<Key, Facts> {
    #[must_use]
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            windows: BTreeMap::new(),
        }
    }

    /// Starts again from a snapshot that published exactly these windows.
    pub fn reset(&mut self, published: Vec<(Key, Facts)>, now: Instant) {
        self.windows = published
            .into_iter()
            .map(|(key, facts)| (key, Self::published_now(facts, now)))
            .collect();
    }

    /// A window became publishable. Added at once, unless the daemon still
    /// holds it under a held removal, when it is an update.
    pub fn appeared(
        &mut self,
        key: Key,
        facts: Facts,
        now: Instant,
    ) -> Option<Publication<Key, Facts>> {
        if self.windows.contains_key(&key) {
            return self.updated(key, facts, now);
        }
        self.windows
            .insert(key.clone(), Self::published_now(facts.clone(), now));
        Some(Publication::Add(key, facts))
    }

    /// A window's facts changed: published at once after a quiet interval,
    /// otherwise held. `None` when held, or when the change brings the window
    /// back to what was last published, which also cancels a held removal.
    pub fn updated(
        &mut self,
        key: Key,
        facts: Facts,
        now: Instant,
    ) -> Option<Publication<Key, Facts>> {
        let Some(window) = self.windows.get_mut(&key) else {
            // Not published yet, so nothing to coalesce with: it is new.
            return self.appeared(key, facts, now);
        };
        if facts == window.published {
            window.held = None;
            return None;
        }
        if now >= window.published_at + self.interval {
            *window = Self::published_now(facts.clone(), now);
            return Some(Publication::Change(key, facts));
        }
        window.held = Some(Held::Update(facts));
        None
    }

    /// A window stopped being publishable while still open: its removal is
    /// held for the interval, keeping the time a removal was first held.
    pub fn withdrawn(&mut self, key: &Key, now: Instant) {
        if let Some(window) = self.windows.get_mut(key)
            && !matches!(window.held, Some(Held::Removal { .. }))
        {
            window.held = Some(Held::Removal { since: now });
        }
    }

    /// A window closed: removed at once if the daemon holds it, and anything
    /// held is dropped. `None` when its removal was already published.
    pub fn vanished(&mut self, key: Key) -> Option<Publication<Key, Facts>> {
        self.windows.remove(&key).map(|_| Publication::Remove(key))
    }

    /// What is held and due by `now`.
    pub fn due(&mut self, now: Instant) -> Vec<Publication<Key, Facts>> {
        let mut publications = Vec::new();
        let mut removed = Vec::new();
        for (key, window) in &mut self.windows {
            match &window.held {
                Some(Held::Update(facts)) if now >= window.published_at + self.interval => {
                    let facts = facts.clone();
                    window.published = facts.clone();
                    window.published_at = now;
                    window.held = None;
                    publications.push(Publication::Change(key.clone(), facts));
                }
                Some(Held::Removal { since }) if now >= *since + self.interval => {
                    removed.push(key.clone());
                }
                _ => {}
            }
        }
        for key in removed {
            self.windows.remove(&key);
            publications.push(Publication::Remove(key));
        }
        publications
    }

    /// When the next held publication falls due, if any is held.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Instant> {
        self.windows
            .values()
            .filter_map(|window| match &window.held {
                Some(Held::Update(_)) => Some(window.published_at + self.interval),
                Some(Held::Removal { since }) => Some(*since + self.interval),
                None => None,
            })
            .min()
    }

    fn published_now(facts: Facts, now: Instant) -> CoalescedWindow<Facts> {
        CoalescedWindow {
            published: facts,
            published_at: now,
            held: None,
        }
    }
}
