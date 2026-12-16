//! Every top level window the provider has seen, keyed by its handle, with
//! what the daemon was last told about it (sections 4 and 9).
//!
//! Coalescing is per window: a window that appears is added at once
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
//! The coalescing rule is the one every provider shares
//! (`tfii_provider_support::change_coalescer`), keyed here by window handle,
//! so a batch of due publications lists windows in handle order. What is
//! this provider's stays here: local ids, the processes a window is credited
//! to, the published bound, and counting each withheld reason once.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use tfii_protocol::generated::LocalId;
use tfii_provider_support::change_coalescer::{self, ChangeCoalescer};

use crate::observability::{Counts, category};
use crate::publishing_rule::{Unpublishable, WindowFacts, fixed_text};
use crate::window_system::{ProcessIdentifier, WindowHandle, WindowReading};

/// A change to send the daemon, by local id.
pub type Publication = change_coalescer::Publication<LocalId, WindowFacts>;

#[derive(Debug, Clone)]
struct Seen {
    local_id: LocalId,
    /// The process that created the window.
    owner: ProcessIdentifier,
    /// For a Store application's frame, the hosted process last found in it.
    hosted: Option<ProcessIdentifier>,
    /// The reason last counted, so a window is counted once per reason it
    /// takes rather than once per reading.
    counted: Option<Unpublishable>,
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
    maximum_published: usize,
    seen: BTreeMap<WindowHandle, Seen>,
    /// What the daemon holds, by handle, with what waits to be published.
    coalescer: ChangeCoalescer<WindowHandle, WindowFacts>,
    serial: u64,
}

impl WindowTracker {
    #[must_use]
    pub fn new(interval: Duration, maximum_published: usize) -> Self {
        Self {
            maximum_published,
            seen: BTreeMap::new(),
            coalescer: ChangeCoalescer::new(interval),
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
        let room = self.coalescer.len() < self.maximum_published;
        if !self.seen.contains_key(&reading.window) {
            let local_id = self.fresh_local_id();
            self.seen.insert(
                reading.window,
                Seen {
                    local_id,
                    owner: reading.process_id,
                    hosted: None,
                    counted: None,
                    past_published_bound: false,
                },
            );
        }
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
        let Ok(facts) = verdict else {
            self.coalescer.withdrawn(&reading.window, now);
            entry.past_published_bound = false;
            return publications;
        };
        let publication = match self.coalescer.published_facts(&reading.window) {
            None if room => {
                entry.past_published_bound = false;
                self.coalescer.appeared(reading.window, facts, now)
            }
            None => {
                if !entry.past_published_bound {
                    counts.bump(category::WINDOWS_PAST_PUBLISHED_BOUND);
                }
                entry.past_published_bound = true;
                None
            }
            Some(published) => {
                let back_to_published = *published == facts;
                let publication = self.coalescer.updated(reading.window, facts, now);
                if publication.is_none() && !back_to_published {
                    counts.bump(category::UPDATES_COALESCED);
                }
                publication
            }
        };
        publications
            .extend(publication.map(|publication| publication.with_key(entry.local_id.clone())));
        publications
    }

    /// A window that no longer exists: removed at once if the daemon holds
    /// it, and forgotten.
    pub fn vanished(&mut self, window: WindowHandle) -> Option<Publication> {
        let gone = self.seen.remove(&window)?;
        let publication = self.coalescer.vanished(window)?;
        Some(publication.with_key(gone.local_id))
    }

    /// What waited for its interval and is due by `now`, in handle order.
    pub fn due(&mut self, now: Instant) -> Vec<Publication> {
        let mut due = self.coalescer.due(now);
        due.sort_by_key(|publication| *publication.key());
        due.into_iter()
            .filter_map(|publication| {
                let seen = self.seen.get(publication.key())?;
                Some(publication.with_key(seen.local_id.clone()))
            })
            .collect()
    }

    /// When the next waiting publication falls due, if one waits.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Instant> {
        self.coalescer.next_deadline()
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
        self.coalescer
            .published()
            .filter_map(|(window, facts)| {
                let seen = self.seen.get(window)?;
                Some((seen.local_id.clone(), facts.clone()))
            })
            .collect()
    }

    /// The published window with this local id.
    #[must_use]
    pub fn published(&self, local_id: &LocalId) -> Option<PublishedWindow> {
        self.seen.iter().find_map(|(window, seen)| {
            (self.coalescer.published_facts(window).is_some() && seen.local_id == *local_id)
                .then_some(PublishedWindow {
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
