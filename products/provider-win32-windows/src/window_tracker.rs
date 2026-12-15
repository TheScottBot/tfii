//! Every top level window the provider has seen, keyed by its handle, with
//! what the daemon was last told about it (sections 4 and 9).
//!
//! Coalescing lives here, per window: a window that appears is added at once
//! and one that is destroyed is removed at once; a published window whose
//! facts change is updated at once after a quiet interval, and otherwise its
//! latest facts wait for the interval to end, so a window retitled many
//! times a second is updated at most once per interval and its last title
//! always arrives. A window that stops being publishable while it still
//! exists, as a title cleared while a page loads, is removed only once the
//! interval has passed, so a title flickering between blank and set costs
//! nothing. Time is passed in, so the rule is tested without waiting.
//!
//! Local ids are never reused within a session (WR13), and a handle seen
//! again under another process is a new window with a new local id, since
//! Windows may give a destroyed window's handle to a later one.
//!
//! Parallel by intent to the macOS provider's coalescing
//! (`products/provider-macos-windows/src/change_coalescer.rs` and its
//! `window_tracker.rs`): the same rule, kept per product until a follow up
//! item moves both into a shared crate under `shared/rust`, which touches
//! the macOS provider and so is not this item's (T11, finding M3). Change
//! one, change the other.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use tfii_protocol::generated::LocalId;

use crate::observability::{Counts, category};
use crate::publishing_rule::{Unpublishable, WindowFacts, fixed_text};
use crate::window_system::{ProcessIdentifier, WindowHandle, WindowReading};

/// A change to send the daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Publication {
    Add(LocalId, WindowFacts),
    Change(LocalId, WindowFacts),
    Remove(LocalId),
}

/// What the daemon holds for one window.
#[derive(Debug, Clone)]
struct Told {
    facts: WindowFacts,
    at: Instant,
    /// When the window stopped being publishable while still existing.
    withdrawn_since: Option<Instant>,
}

#[derive(Debug, Clone)]
struct Seen {
    local_id: LocalId,
    /// The process that created the window.
    owner: ProcessIdentifier,
    /// For a Store application's frame, the hosted process last found in it.
    hosted: Option<ProcessIdentifier>,
    /// The verdict of the latest reading.
    latest: Result<WindowFacts, Unpublishable>,
    /// The reason last counted, so a window is counted once per reason it
    /// takes rather than once per reading.
    counted: Option<Unpublishable>,
    told: Option<Told>,
    /// Withheld only because the published bound was reached.
    past_published_bound: bool,
}

/// A published window, for focusing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublishedWindow {
    pub window: WindowHandle,
    /// The process that created the window, which focus checks it still
    /// belongs to.
    pub owner: ProcessIdentifier,
}

/// Every window seen, and the coalescing state of the published ones.
#[derive(Debug, Clone)]
pub struct WindowTracker {
    interval: Duration,
    maximum_published: usize,
    seen: BTreeMap<WindowHandle, Seen>,
    /// How many windows the daemon holds, kept as they are told and
    /// removed, so a full read checks the bound without a scan.
    published: usize,
    serial: u64,
}

impl WindowTracker {
    #[must_use]
    pub fn new(interval: Duration, maximum_published: usize) -> Self {
        Self {
            interval,
            maximum_published,
            seen: BTreeMap::new(),
            published: 0,
            serial: 0,
        }
    }

    /// The process to credit a window to: for a Store application's frame,
    /// the process it hosts, as found now or last found; otherwise, and for
    /// a frame whose hosted process was never found, the window's own, with
    /// true alongside to say the frame's hosted process is unresolved.
    #[must_use]
    pub fn credited_process(&self, reading: &WindowReading) -> (ProcessIdentifier, bool) {
        let Some(frame_host) = reading.frame_host else {
            return (reading.process_id, false);
        };
        let remembered = self
            .seen
            .get(&reading.window)
            .filter(|earlier| earlier.owner == reading.process_id)
            .and_then(|earlier| earlier.hosted);
        match frame_host.hosted_process_id.or(remembered) {
            Some(hosted) => (hosted, false),
            None => (reading.process_id, true),
        }
    }

    /// Records a fresh reading's verdict, and says what to publish at once.
    /// Each reason a window is withheld is counted when the window first
    /// takes it, not on every reading.
    pub fn record(
        &mut self,
        reading: &WindowReading,
        verdict: Result<WindowFacts, Unpublishable>,
        now: Instant,
        counts: &mut Counts,
    ) -> Vec<Publication> {
        let mut publications = Vec::new();
        if self
            .seen
            .get(&reading.window)
            .is_some_and(|earlier| earlier.owner != reading.process_id)
        {
            counts.bump(category::WINDOW_HANDLE_REUSED);
            publications.extend(self.vanished(reading.window));
        }
        let room = self.published < self.maximum_published;
        if !self.seen.contains_key(&reading.window) {
            let local_id = self.fresh_local_id();
            self.seen.insert(
                reading.window,
                Seen {
                    local_id,
                    owner: reading.process_id,
                    hosted: None,
                    // Replaced below, before anything reads it.
                    latest: Err(Unpublishable::Hidden),
                    counted: None,
                    told: None,
                    past_published_bound: false,
                },
            );
        }
        let interval = self.interval;
        let Some(entry) = self.seen.get_mut(&reading.window) else {
            return publications;
        };
        if let Some(hosted) = reading.frame_host.and_then(|host| host.hosted_process_id) {
            entry.hosted = Some(hosted);
        }
        let reason = verdict.as_ref().err().copied();
        if let Some(reason) = reason
            && entry.counted != Some(reason)
        {
            counts.bump(reason.category());
        }
        entry.counted = reason;
        entry.latest = verdict;
        let Ok(facts) = &entry.latest else {
            if let Some(told) = &mut entry.told {
                told.withdrawn_since.get_or_insert(now);
            }
            entry.past_published_bound = false;
            return publications;
        };
        match &mut entry.told {
            None if room => {
                entry.past_published_bound = false;
                entry.told = Some(Told {
                    facts: facts.clone(),
                    at: now,
                    withdrawn_since: None,
                });
                self.published += 1;
                publications.push(Publication::Add(entry.local_id.clone(), facts.clone()));
            }
            None => {
                if !entry.past_published_bound {
                    counts.bump(category::WINDOWS_PAST_PUBLISHED_BOUND);
                }
                entry.past_published_bound = true;
            }
            Some(told) => {
                told.withdrawn_since = None;
                if told.facts == *facts {
                    // Back to what the daemon holds: nothing waits.
                } else if now >= told.at + interval {
                    told.facts = facts.clone();
                    told.at = now;
                    publications.push(Publication::Change(entry.local_id.clone(), facts.clone()));
                } else {
                    counts.bump(category::UPDATES_COALESCED);
                }
            }
        }
        publications
    }

    /// A window that no longer exists: removed at once if the daemon holds
    /// it, and forgotten.
    pub fn vanished(&mut self, window: WindowHandle) -> Option<Publication> {
        let gone = self.seen.remove(&window)?;
        gone.told?;
        self.published -= 1;
        Some(Publication::Remove(gone.local_id))
    }

    /// What waited for its interval and is due by `now`.
    pub fn due(&mut self, now: Instant) -> Vec<Publication> {
        let interval = self.interval;
        let mut publications = Vec::new();
        for seen in self.seen.values_mut() {
            let Some(told) = &mut seen.told else {
                continue;
            };
            match &seen.latest {
                Err(_) => {
                    if told
                        .withdrawn_since
                        .is_some_and(|since| now >= since + interval)
                    {
                        seen.told = None;
                        self.published -= 1;
                        publications.push(Publication::Remove(seen.local_id.clone()));
                    }
                }
                Ok(facts) if *facts != told.facts && now >= told.at + interval => {
                    told.facts = facts.clone();
                    told.at = now;
                    publications.push(Publication::Change(seen.local_id.clone(), facts.clone()));
                }
                Ok(_) => {}
            }
        }
        publications
    }

    /// When the next waiting publication falls due, if one waits.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Instant> {
        self.seen
            .values()
            .filter_map(|seen| {
                let told = seen.told.as_ref()?;
                match &seen.latest {
                    Err(_) => told.withdrawn_since.map(|since| since + self.interval),
                    Ok(facts) if *facts != told.facts => Some(told.at + self.interval),
                    Ok(_) => None,
                }
            })
            .min()
    }

    /// Whether the window is tracked.
    #[must_use]
    pub fn tracks(&self, window: WindowHandle) -> bool {
        self.seen.contains_key(&window)
    }

    /// Every window seen, by handle.
    #[must_use]
    pub fn windows(&self) -> Vec<WindowHandle> {
        self.seen.keys().copied().collect()
    }

    /// Every process a seen window belongs to or is credited to.
    #[must_use]
    pub fn processes(&self) -> BTreeSet<ProcessIdentifier> {
        self.seen
            .values()
            .flat_map(|seen| [Some(seen.owner), seen.hosted])
            .flatten()
            .collect()
    }

    /// What the daemon holds, in handle order, for a snapshot.
    #[must_use]
    pub fn told(&self) -> Vec<(LocalId, WindowFacts)> {
        self.seen
            .values()
            .filter_map(|seen| {
                let told = seen.told.as_ref()?;
                Some((seen.local_id.clone(), told.facts.clone()))
            })
            .collect()
    }

    /// The published window with this local id.
    #[must_use]
    pub fn published(&self, local_id: &LocalId) -> Option<PublishedWindow> {
        self.seen.iter().find_map(|(window, seen)| {
            (seen.told.is_some() && seen.local_id == *local_id).then_some(PublishedWindow {
                window: *window,
                owner: seen.owner,
            })
        })
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.seen.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }

    fn fresh_local_id(&mut self) -> LocalId {
        self.serial += 1;
        fixed_text(&format!("window-{}", self.serial))
    }
}
