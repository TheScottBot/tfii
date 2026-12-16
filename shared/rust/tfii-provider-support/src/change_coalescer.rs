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
//! Time is passed in, so the rule is tested without waiting. Both window
//! providers use it, each keying windows its own way: the macOS provider by
//! local id, the Windows provider by window handle.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// What to publish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Publication<Key, Facts> {
    Add(Key, Facts),
    Change(Key, Facts),
    Remove(Key),
}

impl<Key, Facts> Publication<Key, Facts> {
    /// The window the publication is about.
    #[must_use]
    pub const fn key(&self) -> &Key {
        match self {
            Self::Add(key, _) | Self::Change(key, _) | Self::Remove(key) => key,
        }
    }

    /// The same publication about the window under another key, for a
    /// provider that coalesces by one key and publishes by another.
    #[must_use]
    pub fn with_key<Other>(self, key: Other) -> Publication<Other, Facts> {
        match self {
            Self::Add(_, facts) => Publication::Add(key, facts),
            Self::Change(_, facts) => Publication::Change(key, facts),
            Self::Remove(_) => Publication::Remove(key),
        }
    }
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

    /// What the daemon was last told about the window, if it holds it.
    #[must_use]
    pub fn published_facts(&self, key: &Key) -> Option<&Facts> {
        self.windows.get(key).map(|window| &window.published)
    }

    /// Every window the daemon holds, with what it was last told, in key
    /// order.
    pub fn published(&self) -> impl Iterator<Item = (&Key, &Facts)> {
        self.windows
            .iter()
            .map(|(key, window)| (key, &window.published))
    }

    /// How many windows the daemon holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.windows.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    fn published_now(facts: Facts, now: Instant) -> CoalescedWindow<Facts> {
        CoalescedWindow {
            published: facts,
            published_at: now,
            held: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{ChangeCoalescer, Publication};

    const INTERVAL: Duration = Duration::from_millis(200);

    fn after(start: Instant, milliseconds: u64) -> Instant {
        start + Duration::from_millis(milliseconds)
    }

    fn coalescer_holding(start: Instant) -> ChangeCoalescer<u32, &'static str> {
        let mut coalescer = ChangeCoalescer::new(INTERVAL);
        coalescer.reset(vec![(1, "Plan"), (2, "List")], start);
        coalescer
    }

    #[test]
    fn a_window_that_appears_is_added_at_once_and_one_that_closes_removed_at_once() {
        let start = Instant::now();
        let mut coalescer = ChangeCoalescer::new(INTERVAL);
        assert_eq!(
            coalescer.appeared(7, "Plan", start),
            Some(Publication::Add(7, "Plan"))
        );
        assert_eq!(coalescer.updated(7, "Plan 2", start), None);
        assert_eq!(coalescer.vanished(7), Some(Publication::Remove(7)));
        assert_eq!(coalescer.vanished(7), None);
        assert_eq!(coalescer.due(after(start, 1000)), Vec::new());
        assert_eq!(coalescer.next_deadline(), None);
    }

    #[test]
    fn an_update_of_a_window_not_yet_published_adds_it() {
        let start = Instant::now();
        let mut coalescer = ChangeCoalescer::new(INTERVAL);
        assert_eq!(
            coalescer.updated(3, "Plan", start),
            Some(Publication::Add(3, "Plan"))
        );
    }

    #[test]
    fn updates_inside_the_interval_are_held_and_only_the_latest_is_published() {
        let start = Instant::now();
        let mut coalescer = coalescer_holding(start);
        let quiet = after(start, 250);
        assert_eq!(
            coalescer.updated(1, "Plan 1", quiet),
            Some(Publication::Change(1, "Plan 1"))
        );
        assert_eq!(coalescer.updated(1, "Plan 2", after(start, 260)), None);
        assert_eq!(coalescer.updated(1, "Plan 3", after(start, 270)), None);
        assert_eq!(coalescer.next_deadline(), Some(quiet + INTERVAL));
        assert_eq!(coalescer.due(after(start, 449)), Vec::new());
        assert_eq!(
            coalescer.due(quiet + INTERVAL),
            vec![Publication::Change(1, "Plan 3")]
        );
        assert_eq!(coalescer.published_facts(&1), Some(&"Plan 3"));
        assert_eq!(coalescer.next_deadline(), None);
    }

    #[test]
    fn an_update_back_to_what_was_published_drops_what_was_held() {
        let start = Instant::now();
        let mut coalescer = coalescer_holding(start);
        assert_eq!(coalescer.updated(1, "Plan 2", after(start, 10)), None);
        assert_eq!(coalescer.updated(1, "Plan", after(start, 20)), None);
        assert_eq!(coalescer.next_deadline(), None);
        assert_eq!(coalescer.due(after(start, 1000)), Vec::new());
    }

    #[test]
    fn a_withdrawn_window_that_comes_back_as_it_was_publishes_nothing() {
        let start = Instant::now();
        let mut coalescer = coalescer_holding(start);
        coalescer.withdrawn(&2, after(start, 300));
        assert_eq!(coalescer.next_deadline(), Some(after(start, 500)));
        assert_eq!(coalescer.appeared(2, "List", after(start, 350)), None);
        assert_eq!(coalescer.next_deadline(), None);
        assert_eq!(coalescer.due(after(start, 1000)), Vec::new());
        assert_eq!(coalescer.len(), 2);
    }

    #[test]
    fn a_held_removal_keeps_the_time_it_was_first_held_and_then_falls_due() {
        let start = Instant::now();
        let mut coalescer = coalescer_holding(start);
        coalescer.withdrawn(&2, after(start, 300));
        coalescer.withdrawn(&2, after(start, 400));
        coalescer.withdrawn(&9, after(start, 400));
        assert_eq!(coalescer.next_deadline(), Some(after(start, 500)));
        assert_eq!(
            coalescer.due(after(start, 500)),
            vec![Publication::Remove(2)]
        );
        assert_eq!(coalescer.published_facts(&2), None);
        assert_eq!(coalescer.len(), 1);
    }

    #[test]
    fn a_due_batch_lists_changes_in_key_order_then_removals_in_key_order() {
        let start = Instant::now();
        let mut coalescer = ChangeCoalescer::new(INTERVAL);
        coalescer.reset(vec![(1, "One"), (2, "Two"), (3, "Three")], start);
        coalescer.withdrawn(&1, after(start, 10));
        assert_eq!(coalescer.updated(3, "Three 2", after(start, 20)), None);
        assert_eq!(coalescer.updated(2, "Two 2", after(start, 30)), None);
        assert_eq!(
            coalescer.due(after(start, 300)),
            vec![
                Publication::Change(2, "Two 2"),
                Publication::Change(3, "Three 2"),
                Publication::Remove(1),
            ]
        );
    }

    #[test]
    fn a_reset_starts_again_from_what_a_snapshot_published() {
        let start = Instant::now();
        let mut coalescer = coalescer_holding(start);
        assert_eq!(coalescer.updated(1, "Plan 2", after(start, 10)), None);
        coalescer.reset(vec![(5, "Notes")], after(start, 20));
        assert_eq!(coalescer.next_deadline(), None);
        assert_eq!(
            coalescer.published().collect::<Vec<_>>(),
            vec![(&5, &"Notes")]
        );
        assert!(!coalescer.is_empty());
        assert_eq!(coalescer.vanished(1), None);
    }

    #[test]
    fn a_publication_names_its_window() {
        assert_eq!(Publication::Add(1, "Plan").key(), &1);
        assert_eq!(Publication::Change(2, "Plan").key(), &2);
        assert_eq!(Publication::<u32, &str>::Remove(3).key(), &3);
        assert_eq!(
            Publication::Change(2, "Plan").with_key("window-2"),
            Publication::Change("window-2", "Plan")
        );
        assert_eq!(
            Publication::Add(1, "Plan").with_key('a'),
            Publication::Add('a', "Plan")
        );
        assert_eq!(
            Publication::<u32, &str>::Remove(3).with_key(()),
            Publication::Remove(())
        );
    }
}
