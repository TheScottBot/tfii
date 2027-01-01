//! The provider's logic (section 9's Windows part, specification revision
//! 27), over the
//! [`WindowSystem`] trait. It enumerates top level windows, publishes those
//! the rule admits, reads a window again shortly after the event hook
//! signals it and everything at each periodic resync, coalesces updates per
//! window, reports what the platform cannot do as degraded status, and
//! focuses: restore if minimised, ask for the foreground, then confirm by
//! looking, within a short bounded wait, that the window or one it owns is
//! in front and the window is not minimised. A focus that does not take is
//! a failure with its reason, never assumed to have worked (WF17, WF18,
//! WF24). Each published window's process has its elevation read once, when
//! its first window is published, so a failed focus can say why.
//!
//! It holds no socket, no thread and no clock: the caller passes the time in
//! and sends what it returns, so every rule is tested synchronously against
//! the double.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use tfii_protocol::generated::{
    DegradedReason, FocusFailure, FocusOutcome, LocalId, ProvidedThing, ProviderChange,
    ProviderStatus,
};

use crate::observability::{Counts, category};
use crate::provider_values::{FOCUS_START_MARGIN, ProviderBounds, ProviderTimings};
use crate::publishing_rule::{
    PublishedApplication, Unpublishable, WindowFacts, exclusion, fixed_text, provided_thing,
    published_application, window_facts,
};
use crate::window_system::{
    DescribeFailure, Elevation, InFront, PlatformLimitation, PlatformSignal, ProcessIdentifier,
    WindowHandle, WindowReading, WindowSystem,
};
use crate::window_tracker::{Publication, PublishedWindow, WindowTracker};

/// A message for the daemon.
#[derive(Debug, Clone)]
pub enum Outgoing {
    Status(ProviderStatus),
    /// Every published window, replacing whatever was published before.
    Snapshot(Vec<ProvidedThing>),
    Changes(Vec<ProviderChange>),
}

/// Where a focus stands.
#[derive(Debug, Clone)]
pub enum FocusProgress {
    Answered(FocusOutcome),
    /// The foreground was asked for; look again at this time with
    /// [`WindowProvider::continue_focus`].
    LookAgainAt(Instant),
}

/// A focus waiting to be confirmed.
#[derive(Debug, Clone, Copy)]
struct PendingFocus {
    target: PublishedWindow,
    /// When the focus stops waiting and reports failure.
    confirm_by: Instant,
}

/// The provider's state over one session.
pub struct WindowProvider<System: WindowSystem> {
    system: System,
    timings: ProviderTimings,
    bounds: ProviderBounds,
    tracker: WindowTracker,
    counts: Counts,
    /// Each process's application as described, kept while any window it
    /// owns or hosts is tracked.
    applications: BTreeMap<ProcessIdentifier, Result<PublishedApplication, Unpublishable>>,
    /// The elevated mark (section 9): each process's elevation, read when
    /// its first window is published and kept while any window it owns is
    /// tracked.
    elevations: BTreeMap<ProcessIdentifier, Elevation>,
    /// Windows signalled and waiting to be read.
    waiting: BTreeSet<WindowHandle>,
    /// Everything is to be read rather than the waiting windows alone.
    read_everything: bool,
    read_due: Option<Instant>,
    next_resync: Option<Instant>,
    /// The limitations the daemon was last told of, `None` before the start.
    reported: Option<Vec<PlatformLimitation>>,
    /// How many processes the last status said could not be read.
    reported_unreadable: usize,
    focus: Option<PendingFocus>,
}

impl<System: WindowSystem> WindowProvider<System> {
    #[must_use]
    pub fn new(system: System, timings: ProviderTimings, bounds: ProviderBounds) -> Self {
        Self {
            tracker: WindowTracker::new(
                timings.coalescing_interval,
                bounds.maximum_published_windows,
            ),
            system,
            timings,
            bounds,
            counts: Counts::default(),
            applications: BTreeMap::new(),
            elevations: BTreeMap::new(),
            waiting: BTreeSet::new(),
            read_everything: false,
            read_due: None,
            next_resync: None,
            reported: None,
            reported_unreadable: 0,
            focus: None,
        }
    }

    /// The session's first status and snapshot.
    pub fn start(&mut self, now: Instant) -> Vec<Outgoing> {
        let limitations = self.system.limitations();
        self.next_resync = Some(now + self.timings.resync_interval);
        let _ = self.read_all(now);
        let things = self
            .tracker
            .told()
            .iter()
            .map(|(local_id, facts)| provided_thing(local_id, facts))
            .collect();
        let unreadable = self.unreadable_processes();
        let status = status_for(&limitations, unreadable);
        self.reported = Some(limitations);
        self.reported_unreadable = unreadable;
        vec![Outgoing::Status(status), Outgoing::Snapshot(things)]
    }

    /// The limitations the platform reported at the start, by category, for
    /// the started line.
    #[must_use]
    pub fn limitation_categories(&self) -> Vec<&'static str> {
        self.reported
            .iter()
            .flatten()
            .map(|limitation| limitation_category(*limitation))
            .collect()
    }

    /// Notes what the event hook reported. Windows are read after the settle
    /// time, so a burst of signals for a window is one read.
    pub fn note_signal(&mut self, signal: PlatformSignal, now: Instant) {
        match signal {
            PlatformSignal::WindowChanged(window) => {
                if self.waiting.len() >= self.bounds.maximum_waiting_signals {
                    if !self.read_everything {
                        self.counts.bump(category::SIGNALS_PAST_BOUND);
                    }
                    self.read_everything = true;
                } else {
                    self.waiting.insert(window);
                }
            }
            PlatformSignal::SignalsLost => {
                self.counts.bump(category::SIGNALS_LOST);
                self.read_everything = true;
            }
        }
        let due = now + self.timings.signal_settle;
        self.read_due = Some(self.read_due.map_or(due, |earlier| earlier.min(due)));
    }

    /// Whatever has fallen due by `now`: the periodic resync, reads after
    /// signals, and updates that waited for their interval.
    pub fn due_work(&mut self, now: Instant) -> Vec<Outgoing> {
        let mut outgoing = Vec::new();
        let mut publications = Vec::new();
        if self.next_resync.is_none_or(|resync| now >= resync) {
            self.next_resync = Some(now + self.timings.resync_interval);
            self.counts.bump(category::RESYNCS);
            let limitations = self.system.limitations();
            publications.extend(self.read_all(now));
            let unreadable = self.unreadable_processes();
            if self.reported.as_ref() != Some(&limitations)
                || self.reported_unreadable != unreadable
            {
                outgoing.push(Outgoing::Status(status_for(&limitations, unreadable)));
                self.reported = Some(limitations);
                self.reported_unreadable = unreadable;
            }
        } else if self.read_due.is_some_and(|due| now >= due) {
            if self.read_everything {
                publications.extend(self.read_all(now));
            } else {
                for window in std::mem::take(&mut self.waiting) {
                    publications.extend(self.read_one(window, now));
                }
                self.forget_unused_applications();
                self.read_due = None;
            }
        }
        publications.extend(self.tracker.due(now));
        if !publications.is_empty() {
            self.counts
                .add(category::CHANGES_PUBLISHED, publications.len() as u64);
            outgoing.push(Outgoing::Changes(
                publications.iter().map(provider_change).collect(),
            ));
        }
        outgoing
    }

    /// When something next falls due.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Instant> {
        [
            self.next_resync,
            self.read_due,
            self.tracker.next_deadline(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Starts focusing a published window, to be answered by `deadline`:
    /// restore it if it is minimised, ask for the foreground, then look. A
    /// window gone, or whose handle now belongs to another process, is not
    /// found, and nothing else is brought forward in its place (WR11).
    pub fn begin_focus(
        &mut self,
        local_id: &LocalId,
        now: Instant,
        deadline: Instant,
    ) -> FocusProgress {
        self.focus = None;
        let Some(target) = self.tracker.published(local_id) else {
            return FocusProgress::Answered(FocusOutcome::NotFound);
        };
        if now + FOCUS_START_MARGIN > deadline {
            self.counts.bump(category::FOCUS_TIMED_OUT);
            return FocusProgress::Answered(timed_out());
        }
        let seen = self.system.observe(target.window);
        if !seen.exists || seen.process_id != target.owner {
            return FocusProgress::Answered(self.gone(target.window, now));
        }
        if seen.minimised {
            self.system.restore(target.window);
        }
        if !self.system.bring_to_foreground(target.window) {
            self.counts.bump(category::FOREGROUND_REQUEST_REFUSED);
        }
        let confirm_by = (now + self.timings.focus_confirmation).min(deadline);
        self.focus = Some(PendingFocus { target, confirm_by });
        self.continue_focus(now)
    }

    /// Looks again at the focus in progress: focused once the window, or a
    /// window it owns, is in front and the window is not minimised; failed,
    /// with its reason, once the wait is over. A window in front but still
    /// minimised, or restored but behind another, has not been focused.
    pub fn continue_focus(&mut self, now: Instant) -> FocusProgress {
        let Some(pending) = self.focus else {
            return FocusProgress::Answered(FocusOutcome::NotFound);
        };
        let target = pending.target;
        let seen = self.system.observe(target.window);
        if !seen.exists || seen.process_id != target.owner {
            self.focus = None;
            return FocusProgress::Answered(self.gone(target.window, now));
        }
        let in_front = matches!(seen.in_front, InFront::Target | InFront::OwnedByTarget);
        if in_front && !seen.minimised {
            self.focus = None;
            return FocusProgress::Answered(FocusOutcome::Focused);
        }
        if now < pending.confirm_by {
            return FocusProgress::LookAgainAt(
                (now + self.timings.focus_poll).min(pending.confirm_by),
            );
        }
        self.focus = None;
        let elevation = match self.elevations.get(&target.owner) {
            Some(marked) => *marked,
            None => self.system.elevation(target.owner),
        };
        let outcome = if elevation == Elevation::Elevated {
            FocusOutcome::Failed {
                detail: Some(fixed_text(
                    "the window belongs to an elevated process, which a process without elevation cannot bring forward",
                )),
                reason: FocusFailure::ElevatedTarget,
            }
        } else {
            let detail = if seen.minimised {
                "Windows was asked for the foreground but the window stayed minimised"
            } else {
                "Windows was asked for the foreground but kept another window in front"
            };
            FocusOutcome::Failed {
                detail: Some(fixed_text(detail)),
                reason: FocusFailure::ForegroundRefused,
            }
        };
        FocusProgress::Answered(outcome)
    }

    /// The elevated mark of a published window's process, as read when its
    /// first window was published.
    #[must_use]
    pub fn elevation_mark(&self, local_id: &LocalId) -> Option<Elevation> {
        let published = self.tracker.published(local_id)?;
        self.elevations.get(&published.owner).copied()
    }

    #[must_use]
    pub fn counts(&self) -> &Counts {
        &self.counts
    }

    /// Adds counts found outside the logic, as by the session.
    pub fn count(&mut self, category: &'static str) {
        self.counts.bump(category);
    }

    /// Adds `amount` counts found outside the logic.
    pub fn count_many(&mut self, category: &'static str, amount: u64) {
        self.counts.add(category, amount);
    }

    /// A focus target that has gone: not found, and read again soon so the
    /// daemon learns it has gone.
    fn gone(&mut self, window: WindowHandle, now: Instant) -> FocusOutcome {
        self.note_signal(PlatformSignal::WindowChanged(window), now);
        FocusOutcome::NotFound
    }

    /// Reads every top level window: those no longer listed have gone.
    fn read_all(&mut self, now: Instant) -> Vec<Publication> {
        self.read_everything = false;
        self.waiting.clear();
        self.read_due = None;
        // A process that could not be read is tried again, since it may be
        // readable by now.
        self.applications
            .retain(|_, described| !matches!(described, Err(Unpublishable::ProcessUnreadable)));
        let limit = self.bounds.maximum_tracked_windows;
        let mut listed = self.system.top_level_windows(limit.saturating_add(1));
        if listed.len() > limit {
            listed.truncate(limit);
            self.counts.bump(category::WINDOWS_PAST_TRACKED_BOUND);
        }
        let still_listed: BTreeSet<WindowHandle> = listed.iter().copied().collect();
        let mut publications: Vec<Publication> = self
            .tracker
            .windows()
            .into_iter()
            .filter(|window| !still_listed.contains(window))
            .filter_map(|window| self.tracker.vanished(window))
            .collect();
        for window in listed {
            publications.extend(self.read_one(window, now));
        }
        self.forget_unused_applications();
        publications
    }

    /// Reads one window and records its verdict. A window not tracked yet is
    /// taken on only while the tracked bound leaves room.
    fn read_one(&mut self, window: WindowHandle, now: Instant) -> Vec<Publication> {
        let Some(reading) = self.system.read_window(window) else {
            return self.tracker.vanished(window).into_iter().collect();
        };
        let untracked = !self.tracker.tracks(window);
        if untracked && self.tracker.len() >= self.bounds.maximum_tracked_windows {
            self.counts.bump(category::WINDOWS_PAST_TRACKED_BOUND);
            return Vec::new();
        }
        let verdict = self.verdict(&reading);
        let publications = self
            .tracker
            .record(&reading, verdict, now, &mut self.counts);
        if publications
            .iter()
            .any(|publication| matches!(publication, Publication::Add(..)))
            && !self.elevations.contains_key(&reading.process_id)
        {
            let elevation = self.system.elevation(reading.process_id);
            self.elevations.insert(reading.process_id, elevation);
        }
        publications
    }

    /// The window's verdict. The rule's own exclusions come first, so the
    /// process of a hidden or child window, most of those listed, is never
    /// described.
    fn verdict(&mut self, reading: &WindowReading) -> Result<WindowFacts, Unpublishable> {
        if let Some(reason) = exclusion(reading) {
            return Err(reason);
        }
        let (credited, unresolved) = self.tracker.credited_process(reading);
        if unresolved {
            self.counts.bump(category::FRAME_HOST_UNRESOLVED);
        }
        let application = self.application(credited)?;
        window_facts(&application, reading)
    }

    /// The application for a process, described once while its windows are
    /// tracked. A process found gone is not remembered.
    fn application(
        &mut self,
        process_id: ProcessIdentifier,
    ) -> Result<PublishedApplication, Unpublishable> {
        if let Some(known) = self.applications.get(&process_id) {
            return known.clone();
        }
        let described = match self.system.describe_process(process_id) {
            Ok(description) => published_application(process_id, &description),
            Err(DescribeFailure::Gone) => return Err(Unpublishable::ProcessUnreadable),
            Err(DescribeFailure::Unreadable) => Err(Unpublishable::ProcessUnreadable),
        };
        self.applications.insert(process_id, described.clone());
        described
    }

    /// How many processes have windows that would be listed, had Windows let
    /// the provider read which application they belong to.
    fn unreadable_processes(&self) -> usize {
        self.applications
            .values()
            .filter(|described| matches!(described, Err(Unpublishable::ProcessUnreadable)))
            .count()
    }

    /// Forgets the descriptions of processes no tracked window belongs to:
    /// such a process has ended, or has no window, and its id may be reused.
    fn forget_unused_applications(&mut self) {
        let in_use = self.tracker.processes();
        self.applications
            .retain(|process_id, _| in_use.contains(process_id));
        self.elevations
            .retain(|process_id, _| in_use.contains(process_id));
    }
}

/// Healthy with no limitation and every process readable; otherwise degraded,
/// naming the first limitation and how many processes are not readable: a
/// count, never a name.
fn status_for(limitations: &[PlatformLimitation], unreadable: usize) -> ProviderStatus {
    let limitation = limitations.first().map(|first| match first {
        PlatformLimitation::WindowEventsUnavailable => {
            "window events are unavailable, so changes arrive only at each resync"
        }
        PlatformLimitation::VirtualDesktopsUnknown => {
            "virtual desktops cannot be read, so windows on other desktops are not listed"
        }
    });
    let unread = match unreadable {
        0 => None,
        1 => Some(
            "Windows does not let tfii read 1 program, whose windows are not listed".to_owned(),
        ),
        _ => Some(format!(
            "Windows does not let tfii read {unreadable} programs, whose windows are not listed"
        )),
    };
    let (detail, reason) = match (limitation, unread) {
        (None, None) => return ProviderStatus::Healthy,
        (Some(limitation), None) => (limitation.to_owned(), DegradedReason::ApiUnavailable),
        (None, Some(unread)) => (unread, DegradedReason::Other),
        (Some(limitation), Some(unread)) => (
            format!("{limitation}; {unread}"),
            DegradedReason::ApiUnavailable,
        ),
    };
    ProviderStatus::Degraded {
        detail: Some(fixed_text(&detail)),
        reason,
    }
}

/// A limitation's category, for lines.
#[must_use]
pub const fn limitation_category(limitation: PlatformLimitation) -> &'static str {
    match limitation {
        PlatformLimitation::WindowEventsUnavailable => "window_events_unavailable",
        PlatformLimitation::VirtualDesktopsUnknown => "virtual_desktops_unknown",
    }
}

/// The answer to a focus that could not be answered in time.
#[must_use]
pub fn timed_out() -> FocusOutcome {
    FocusOutcome::Failed {
        detail: Some(fixed_text(
            "the focus could not be confirmed before the daemon's timeout",
        )),
        reason: FocusFailure::TimedOut,
    }
}

fn provider_change(publication: &Publication) -> ProviderChange {
    let (local_id, facts, added) = match publication {
        Publication::Remove(local_id) => {
            return ProviderChange::Removed {
                local_id: local_id.clone(),
            };
        }
        Publication::Add(local_id, facts) => (local_id, facts, true),
        Publication::Change(local_id, facts) => (local_id, facts, false),
    };
    let thing = provided_thing(local_id, facts);
    if added {
        ProviderChange::Added { thing }
    } else {
        ProviderChange::Changed { thing }
    }
}
