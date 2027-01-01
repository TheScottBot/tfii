//! The provider's logic (section 9), over the [`WindowSystem`] trait: it
//! enumerates regular applications' windows, publishes the ones the rule
//! admits, follows the observers' signals and the periodic resync, coalesces
//! updates, focuses on request, and reports a missing permission, whole or
//! for some applications, as degraded status. It holds no socket and no thread: the caller passes the time in and
//! sends what it returns, so every rule is tested synchronously against the
//! double.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tfii_protocol::generated::{
    DegradedReason, FocusFailure, FocusOutcome, LocalId, ProvidedThing, ProviderChange,
    ProviderStatus,
};
use tfii_provider_support::change_coalescer::{ChangeCoalescer, Publication};

use crate::clock::Clock;
use crate::observability::{ProviderCounters, category};
use crate::provider_values::{
    FOCUS_ANSWER_BUDGET, MESSAGES_TO_RAISE, ProviderBounds, ProviderTimings,
    READS_GIVEN_UP_BEFORE_FINISHING,
};
use crate::publishing_rule::{WindowFacts, constant_text, provided_thing};
use crate::read_queue::ReadQueue;
use crate::window_system::{
    PlatformSignal, ProcessIdentifier, ReadFailure, RunningApplication, StepFailure, WindowReading,
    WindowSystem,
};
use crate::window_tracker::{WindowEvent, WindowTracker};

/// A message for the daemon.
#[derive(Debug, Clone)]
pub enum Outgoing {
    Status(ProviderStatus),
    /// Every published window, replacing whatever was published before.
    Snapshot(Vec<ProvidedThing>),
    Changes(Vec<ProviderChange>),
}

/// What the daemon was last told about the provider's status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReportedStatus {
    Healthy,
    /// macOS refuses this many applications and allows the others.
    SomeRefused(usize),
    /// macOS refuses every application running, this many, though the person
    /// allows at least one that is not.
    AllRefused(usize),
    PermissionMissing,
    /// Some applications have not answered since they were first seen, and
    /// macOS refuses so many more.
    SomeUnread {
        unread: usize,
        refused: usize,
    },
}

impl ReportedStatus {
    /// The status as sent: its detail holds a count at most, never the name
    /// of an application or a window.
    fn message(self) -> ProviderStatus {
        let detail = match self {
            Self::Healthy => return ProviderStatus::Healthy,
            Self::SomeUnread { unread, refused } => return unread_status(unread, refused),
            Self::SomeRefused(refused) => format!(
                "tfii works, but macOS does not let it see the windows of {}",
                counted_applications(refused)
            ),
            Self::AllRefused(refused) => format!(
                "macOS does not let tfii see the windows of any application open now ({})",
                counted_applications(refused)
            ),
            Self::PermissionMissing => PERMISSION_MISSING_DETAIL.to_owned(),
        };
        ProviderStatus::Degraded {
            detail: Some(constant_text(&detail)),
            reason: DegradedReason::PermissionMissing,
        }
    }
}

/// Applications that do not answer, with those refused, if any: a permission
/// can be given, so it is the reason where both hold.
fn unread_status(unread: usize, refused: usize) -> ProviderStatus {
    let does_not_answer = if unread == 1 {
        "1 application does not answer, so its windows are not listed".to_owned()
    } else {
        format!("{unread} applications do not answer, so their windows are not listed")
    };
    let (detail, reason) = if refused == 0 {
        (
            format!("tfii works, but {does_not_answer}"),
            DegradedReason::Other,
        )
    } else {
        (
            format!(
                "tfii works, but macOS does not let it see the windows of {}, and {does_not_answer}",
                counted_applications(refused)
            ),
            DegradedReason::PermissionMissing,
        )
    };
    ProviderStatus::Degraded {
        detail: Some(constant_text(&detail)),
        reason,
    }
}

fn counted_applications(count: usize) -> String {
    if count == 1 {
        "1 application".to_owned()
    } else {
        format!("{count} applications")
    }
}

/// A read found the whole permission gone.
struct PermissionLost;

/// The detail sent when the whole permission is missing, by both of the
/// names System Settings has for it: the second from macOS 27.3.
const PERMISSION_MISSING_DETAIL: &str = "the window provider is not allowed in System Settings, \
     under Accessibility or System & App Protection Override";

/// The detail of a focus refused where the permission is given application
/// by application.
const APPLICATION_REFUSED_DETAIL: &str = "macOS does not let tfii control this application";

/// The provider's state over one session.
pub struct WindowProvider<System: WindowSystem> {
    system: System,
    /// Read by a focus, between one step and the next.
    clock: Arc<dyn Clock>,
    timings: ProviderTimings,
    bounds: ProviderBounds,
    tracker: WindowTracker<System::Window>,
    coalescer: ChangeCoalescer<LocalId, WindowFacts>,
    counters: ProviderCounters,
    reported: Option<ReportedStatus>,
    /// Applications an observer reported, waiting to be read, in order.
    dirty: ReadQueue,
    /// How many times in a row each application's read was given up.
    reads_given_up: BTreeMap<ProcessIdentifier, u32>,
    /// The workspace reported a launch or termination, waiting to be read.
    applications_changed: bool,
    /// When the waiting reads fall due.
    read_due: Option<Instant>,
    next_resync: Option<Instant>,
    /// Tracked applications whose observers could not be created yet,
    /// retried at each resync.
    unwatched: BTreeSet<ProcessIdentifier>,
    /// Tracked applications to be watched at their next read.
    watch_due: BTreeSet<ProcessIdentifier>,
    /// Tracked applications macOS refuses while it allows others, each
    /// listed by its name alone and tried again at each resync.
    refused: BTreeSet<ProcessIdentifier>,
    /// Tracked applications whose windows have been read at least once. Their
    /// windows are kept while they do not answer, so none goes missing.
    read_before: BTreeSet<ProcessIdentifier>,
    /// Tracked applications whose every read so far has failed, so none of
    /// their windows is listed.
    unread: BTreeSet<ProcessIdentifier>,
    /// Those of them that were unread at the last resync already. Only these
    /// are reported, since one still starting soon answers.
    still_unread: BTreeSet<ProcessIdentifier>,
    /// To ask macOS for the permission, if it is missing, once.
    ask_for_permission: bool,
    /// A focus found the permission gone; reported at the next step.
    permission_lost_by_focus: bool,
    /// Applications at their read bound, or past the application bound, so
    /// each is counted once while it stays there rather than on every read.
    at_window_bound: BTreeSet<ProcessIdentifier>,
    past_application_bound: BTreeSet<ProcessIdentifier>,
    /// The latest time passed in, for work a focus schedules.
    latest: Option<Instant>,
}

impl<System: WindowSystem> WindowProvider<System> {
    #[must_use]
    pub fn new(
        system: System,
        clock: Arc<dyn Clock>,
        timings: ProviderTimings,
        bounds: ProviderBounds,
    ) -> Self {
        Self {
            system,
            clock,
            timings,
            bounds,
            tracker: WindowTracker::new(bounds),
            coalescer: ChangeCoalescer::new(timings.coalescing_interval),
            counters: ProviderCounters::default(),
            reported: None,
            dirty: ReadQueue::default(),
            reads_given_up: BTreeMap::new(),
            applications_changed: false,
            read_due: None,
            next_resync: None,
            unwatched: BTreeSet::new(),
            watch_due: BTreeSet::new(),
            refused: BTreeSet::new(),
            read_before: BTreeSet::new(),
            unread: BTreeSet::new(),
            still_unread: BTreeSet::new(),
            ask_for_permission: false,
            permission_lost_by_focus: false,
            at_window_bound: BTreeSet::new(),
            past_application_bound: BTreeSet::new(),
            latest: None,
        }
    }

    /// Whether [`Self::ask_once_if_missing`] asks. It does not by default.
    #[must_use]
    pub fn asking_for_permission(mut self, asking: bool) -> Self {
        self.ask_for_permission = asking;
        self
    }

    /// Asks macOS for the permission if the provider was told to and has none
    /// at all. Only the first call does anything, so a permission taken away
    /// later is never asked for again in the same run.
    pub fn ask_once_if_missing(&mut self) {
        if std::mem::take(&mut self.ask_for_permission) && !self.system.accessibility_trusted() {
            self.counters.add(category::PERMISSION_ASKED);
            self.system.ask_for_permission();
        }
    }

    /// The clock a focus is timed by, for the driver's passes.
    #[must_use]
    pub fn clock(&self) -> Arc<dyn Clock> {
        Arc::clone(&self.clock)
    }

    /// The first status and snapshot of the session.
    pub fn start(&mut self, now: Instant) -> Vec<Outgoing> {
        self.latest = Some(now);
        self.read_everything(now)
    }

    /// Notes what the platform reported. Reads happen in [`Self::due_work`],
    /// after the settle time, so a burst of signals becomes one read.
    pub fn note_signals(&mut self, signals: Vec<PlatformSignal>, now: Instant) {
        self.latest = Some(now);
        let mut noted = false;
        for signal in signals {
            match signal {
                PlatformSignal::ApplicationsChanged => {
                    self.applications_changed = true;
                    noted = true;
                }
                PlatformSignal::WindowsChanged(process_id) => {
                    if self.tracker.application(process_id).is_some() {
                        self.dirty.insert(process_id);
                        noted = true;
                    }
                }
            }
        }
        if noted {
            self.read_by(now + self.timings.signal_settle);
        }
    }

    /// Whatever has fallen due by `now`: reads after signals, the periodic
    /// resync, and held publications.
    pub fn due_work(&mut self, now: Instant) -> Vec<Outgoing> {
        self.due_work_until(now, &mut || false)
    }

    /// As [`Self::due_work`], stopping whenever `interrupted` says a focus is
    /// waiting: between one application's read and the next, and within a
    /// read between one window's messages and the next, so a focus is never
    /// queued behind a slow application. A read given up publishes nothing
    /// and is read whole later; what was not read stays due at once.
    pub fn due_work_until(
        &mut self,
        now: Instant,
        interrupted: &mut dyn FnMut() -> bool,
    ) -> Vec<Outgoing> {
        self.latest = Some(now);
        if std::mem::take(&mut self.permission_lost_by_focus) {
            return self.lose_permission(now);
        }
        let mut events = Vec::new();
        if self.next_resync.is_none_or(|resync| now >= resync) {
            self.counters.add(category::RESYNCS);
            self.counters.add_each(self.system.drain_failures());
            if !self.reads_windows() {
                return self.read_everything(now);
            }
            match self.begin_resync(now) {
                Ok(read) => events = read,
                Err(PermissionLost) => return self.lose_permission(now),
            }
        }
        if !self.reads_windows() {
            return Vec::new();
        }
        if self.read_due.is_some_and(|due| now >= due) {
            match self.read_waiting(interrupted) {
                Ok(read) => events.extend(read),
                Err(PermissionLost) => return self.lose_permission(now),
            }
        }
        let mut outgoing = self.changed_status();
        outgoing.extend(self.due_changes(events, now));
        outgoing
    }

    /// Whether the daemon was last told of a permission to read at least
    /// something.
    fn reads_windows(&self) -> bool {
        self.reported
            .is_some_and(|reported| reported != ReportedStatus::PermissionMissing)
    }

    /// The status, when it is not the one last sent. Nothing while
    /// applications wait to be read, since the count is then half made.
    fn changed_status(&mut self) -> Vec<Outgoing> {
        if !self.dirty.is_empty() {
            return Vec::new();
        }
        let refused = self.refused.len();
        let unread = self.still_unread.len();
        let status = if unread > 0 {
            ReportedStatus::SomeUnread { unread, refused }
        } else if refused == 0 {
            ReportedStatus::Healthy
        } else if refused == self.tracker.tracked_applications().len() {
            ReportedStatus::AllRefused(refused)
        } else {
            ReportedStatus::SomeRefused(refused)
        };
        self.report(status)
    }

    fn report(&mut self, status: ReportedStatus) -> Vec<Outgoing> {
        if self.reported == Some(status) {
            return Vec::new();
        }
        self.reported = Some(status);
        vec![Outgoing::Status(status.message())]
    }

    /// Focuses a published window, answered within [`FOCUS_ANSWER_BUDGET`]
    /// from now.
    pub fn focus(&mut self, local_id: &LocalId) -> FocusOutcome {
        self.focus_before(local_id, self.clock.now() + FOCUS_ANSWER_BUDGET)
    }

    /// Focuses a published window: unminimise it if needed, raise it, which
    /// also proves it is still there, then activate its application and
    /// confirm it became active. A window gone is not found and its
    /// application is never activated, since that would bring another of its
    /// windows forward (WR11). A focus that cannot start with time to finish
    /// by `deadline` is answered `timed_out` and never performed, and the
    /// wait for activation never runs past it.
    ///
    /// A step can still overrun, as on a busy machine, so the time is checked
    /// again around each one: the raise is sent only while the messaging
    /// timeout for each of its messages is left, the activation only before
    /// the deadline, and the wait for it only for what is left once the
    /// request returns. Otherwise the focus stops there, answered `timed_out`
    /// at once, and nothing more is performed. A platform call that itself
    /// returns past the deadline makes the answer late, which nothing here
    /// can prevent; that answer is then always `timed_out`, never focused nor
    /// another reason, as the daemon will have told the consumer.
    ///
    /// An application macOS does not let the provider read has no window to
    /// raise: it is only activated, which needs no permission.
    pub fn focus_before(&mut self, local_id: &LocalId, deadline: Instant) -> FocusOutcome {
        let Some((process_id, window, facts)) = self.tracker.published_window(local_id) else {
            return FocusOutcome::NotFound;
        };
        let not_activated = if let Some(window) = window {
            let minimised = facts.minimised == Some(true);
            if let Err(outcome) = self.raise_before(process_id, &window, minimised, deadline) {
                return outcome;
            }
            "the window was raised but its application did not become active"
        } else {
            if !self.still_running(process_id) {
                self.applications_changed = true;
                self.read_at_once();
                return FocusOutcome::NotFound;
            }
            "the application did not become active"
        };
        if self.clock.now() >= deadline {
            self.counters.add(category::FOCUS_TIMED_OUT);
            return focus_ran_out_of_time();
        }
        let sent = self.system.activate(process_id);
        // The wait is bounded by what is left once the request returns: a
        // request stalled in the window server would otherwise push it past
        // the deadline.
        let left = deadline.saturating_duration_since(self.clock.now());
        let active = sent
            && !left.is_zero()
            && self
                .system
                .wait_until_active(process_id, self.timings.activation_wait.min(left));
        if self.clock.now() > deadline {
            self.counters.add(category::FOCUS_TIMED_OUT);
            return focus_unconfirmed_by_the_deadline();
        }
        if !active {
            return FocusOutcome::Failed {
                detail: Some(constant_text(not_activated)),
                reason: FocusFailure::ApplicationNotActivated,
            };
        }
        FocusOutcome::Focused
    }

    /// Unminimises a window if needed and raises it, each step only with time
    /// left for it before `deadline`; otherwise the focus's answer.
    fn raise_before(
        &mut self,
        process_id: ProcessIdentifier,
        window: &System::Window,
        minimised: bool,
        deadline: Instant,
    ) -> Result<(), FocusOutcome> {
        if self.clock.now() + self.timings.focus_start_margin() > deadline {
            self.counters.add(category::FOCUS_TIMED_OUT);
            return Err(focus_timed_out());
        }
        if minimised && let Err(failure) = self.system.unminimise(window) {
            return Err(self.step_failed(process_id, failure));
        }
        if self.clock.now() + self.timings.messaging_timeout * MESSAGES_TO_RAISE > deadline {
            self.counters.add(category::FOCUS_TIMED_OUT);
            return Err(focus_ran_out_of_time());
        }
        self.system
            .raise(window)
            .map_err(|failure| self.step_failed(process_id, failure))
    }

    /// Whether the process is still the launch that was listed. No raise
    /// proves it for an application whose windows cannot be read, and another
    /// application may have its process id by now (WR13).
    fn still_running(&mut self, process_id: ProcessIdentifier) -> bool {
        let running = self.system.regular_applications();
        self.tracker
            .application(process_id)
            .is_some_and(|tracked| running.iter().any(|listed| same_launch(tracked, listed)))
    }

    /// How long until something falls due.
    #[must_use]
    pub fn next_wake(&self, now: Instant) -> Duration {
        if self.permission_lost_by_focus {
            return Duration::ZERO;
        }
        let mut deadlines = vec![self.next_resync];
        if self.reads_windows() {
            deadlines.push(self.read_due);
            deadlines.push(self.coalescer.next_deadline());
        }
        deadlines
            .into_iter()
            .flatten()
            .min()
            .map_or(Duration::ZERO, |deadline| {
                deadline.saturating_duration_since(now)
            })
    }

    #[must_use]
    pub fn counters(&self) -> &ProviderCounters {
        &self.counters
    }

    /// Adds counts found outside the logic, as by the session.
    pub fn count(&mut self, category: &'static str, amount: u64) {
        self.counters.add_many(category, amount);
    }

    /// The platform, for the driver's waits.
    pub fn system_mut(&mut self) -> &mut System {
        &mut self.system
    }

    /// Makes what waits to be read due now, as after a focus found something
    /// changed.
    fn read_at_once(&mut self) {
        if let Some(latest) = self.latest {
            self.read_by(latest);
        }
    }

    fn read_by(&mut self, due: Instant) {
        self.read_due = Some(self.read_due.map_or(due, |earlier| earlier.min(due)));
    }

    /// The periodic resync while healthy (section 9): checks the permission,
    /// retries observers that could not be made, follows the application
    /// list, and makes every application due to be read again, one at a time.
    fn begin_resync(&mut self, now: Instant) -> Result<Vec<WindowEvent>, PermissionLost> {
        self.next_resync = Some(now + self.timings.resync_interval);
        if !self.system.accessibility_trusted() {
            return Err(PermissionLost);
        }
        self.watch_due.append(&mut self.unwatched);
        self.applications_changed = false;
        self.still_unread.clone_from(&self.unread);
        let events = self.synchronise_applications();
        self.dirty.extend(self.tracker.tracked_applications());
        self.read_by(now);
        Ok(events)
    }

    /// Reads everything at once: a session's first read, and the read that
    /// finds the permission granted again. Either sends status and a full
    /// snapshot.
    fn read_everything(&mut self, now: Instant) -> Vec<Outgoing> {
        self.next_resync = Some(now + self.timings.resync_interval);
        if !self.system.accessibility_trusted() {
            return self.lose_permission(now);
        }
        self.watch_due.append(&mut self.unwatched);
        self.applications_changed = true;
        self.read_by(now);
        if self.read_waiting(&mut || false).is_err() {
            return self.lose_permission(now);
        }
        let mut outgoing = self.changed_status();
        let published = self.tracker.published();
        let things = published
            .iter()
            .map(|(local_id, facts)| provided_thing(local_id, facts))
            .collect();
        self.coalescer.reset(published, now);
        outgoing.push(Outgoing::Snapshot(things));
        outgoing
    }

    /// The changes read, with any held publications now due.
    fn due_changes(&mut self, events: Vec<WindowEvent>, now: Instant) -> Vec<Outgoing> {
        let mut changes = self.publish(events, now);
        changes.extend(
            self.coalescer
                .due(now)
                .into_iter()
                .map(|publication| provider_change(&publication)),
        );
        if changes.is_empty() {
            return Vec::new();
        }
        self.counters
            .add_many(category::CHANGES_PUBLISHED, changes.len() as u64);
        vec![Outgoing::Changes(changes)]
    }

    /// Reports the permission missing, once, and withdraws every window:
    /// a window the provider can no longer read is not one it can vouch for
    /// (WR9), and one it cannot raise would only fail to focus.
    fn lose_permission(&mut self, now: Instant) -> Vec<Outgoing> {
        for process_id in self.tracker.tracked_applications() {
            self.system.forget_application(process_id);
        }
        self.tracker.forget_everything();
        self.coalescer.reset(Vec::new(), now);
        self.unwatched.clear();
        self.watch_due.clear();
        self.refused.clear();
        self.read_before.clear();
        self.unread.clear();
        self.still_unread.clear();
        self.at_window_bound.clear();
        self.past_application_bound.clear();
        self.dirty.clear();
        self.reads_given_up.clear();
        self.applications_changed = false;
        self.read_due = None;
        let mut outgoing = self.report(ReportedStatus::PermissionMissing);
        if !outgoing.is_empty() {
            outgoing.push(Outgoing::Snapshot(Vec::new()));
        }
        outgoing
    }

    /// The application list if it changed, then each application due, one at
    /// a time in the order they fell due, until done or interrupted. A read
    /// given up goes behind the others; after
    /// [`READS_GIVEN_UP_BEFORE_FINISHING`] in a row, it runs to its end.
    fn read_waiting(
        &mut self,
        interrupted: &mut dyn FnMut() -> bool,
    ) -> Result<Vec<WindowEvent>, PermissionLost> {
        let mut events = Vec::new();
        if std::mem::take(&mut self.applications_changed) {
            events.extend(self.synchronise_applications());
        }
        while !self.dirty.is_empty() {
            if interrupted() {
                return Ok(events);
            }
            let Some(process_id) = self.dirty.pop_front() else {
                break;
            };
            let given_up = self.reads_given_up.get(&process_id).copied().unwrap_or(0);
            let read = if given_up >= READS_GIVEN_UP_BEFORE_FINISHING {
                self.watch_and_read(process_id, &mut || false)?
            } else {
                self.watch_and_read(process_id, interrupted)?
            };
            let Some(read) = read else {
                // Behind every application already waiting.
                self.reads_given_up.insert(process_id, given_up + 1);
                self.dirty.insert(process_id);
                return Ok(events);
            };
            self.reads_given_up.remove(&process_id);
            events.extend(read);
        }
        self.read_due = None;
        Ok(events)
    }

    /// Follows launches and terminations, which reads only the list: an
    /// application that has gone, or whose process id now belongs to another
    /// launch, is forgotten with its windows and observer; a new one is
    /// tracked, up to the application bound, and made due to be watched and
    /// read. One with no launch identity cannot be shown to be the launch it
    /// was, so it is observed afresh and read again, its windows kept for
    /// the read to confirm or remove.
    fn synchronise_applications(&mut self) -> Vec<WindowEvent> {
        let running = self.system.regular_applications();
        let mut events = Vec::new();
        for process_id in self.tracker.tracked_applications() {
            let still_running = self
                .tracker
                .application(process_id)
                .is_some_and(|tracked| running.iter().any(|listed| same_launch(tracked, listed)));
            if !still_running {
                events.extend(self.forget(process_id));
            }
        }
        self.past_application_bound.retain(|process_id| {
            running
                .iter()
                .any(|listed| listed.process_id == *process_id)
        });
        for application in running {
            let process_id = application.process_id;
            if self.tracker.application(process_id).is_some() {
                if application.launch_identity == UNKNOWN_LAUNCH {
                    self.system.forget_application(process_id);
                    self.unwatched.remove(&process_id);
                    self.watch_due.insert(process_id);
                    self.dirty.insert(process_id);
                }
                self.tracker.refresh_application(&application);
                continue;
            }
            if self.tracker.tracked_applications().len() >= self.bounds.maximum_applications {
                if self.past_application_bound.insert(process_id) {
                    self.counters.add(category::APPLICATIONS_PAST_BOUND);
                }
                continue;
            }
            self.past_application_bound.remove(&process_id);
            // Tracked before it is read, so a read that fails still leaves it
            // known, to be read again on its next signal or resync.
            events.extend(self.tracker.reconcile_application(
                &application,
                Vec::new(),
                &mut self.counters,
            ));
            self.watch_due.insert(process_id);
            self.dirty.insert(process_id);
        }
        events
    }

    /// Forgets one application: its windows, its observer and its state.
    fn forget(&mut self, process_id: ProcessIdentifier) -> Vec<WindowEvent> {
        self.system.forget_application(process_id);
        self.unwatched.remove(&process_id);
        self.watch_due.remove(&process_id);
        self.refused.remove(&process_id);
        self.no_longer_unread(process_id);
        self.read_before.remove(&process_id);
        self.at_window_bound.remove(&process_id);
        self.dirty.remove(process_id);
        self.reads_given_up.remove(&process_id);
        self.tracker.forget_application(process_id)
    }

    /// The application answered, was refused or has gone.
    fn no_longer_unread(&mut self, process_id: ProcessIdentifier) {
        self.unread.remove(&process_id);
        self.still_unread.remove(&process_id);
    }

    /// A read failed for a reason of the application's own. Its windows are
    /// kept as last read: an application busy for a moment has not closed
    /// them. The next signal or resync reads it again.
    fn note_failed_read(&mut self, process_id: ProcessIdentifier) {
        // Sent a read at all, so macOS allows it, whatever it did before.
        self.refused.remove(&process_id);
        if !self.read_before.contains(&process_id) {
            self.unread.insert(process_id);
        }
    }

    /// One application's step: its observer if it is due one, then its read.
    /// `None` when the read was given up for a focus. One that macOS refuses
    /// is sent nothing until macOS says it is allowed.
    fn watch_and_read(
        &mut self,
        process_id: ProcessIdentifier,
        interrupted: &mut dyn FnMut() -> bool,
    ) -> Result<Option<Vec<WindowEvent>>, PermissionLost> {
        let Some(application) = self.tracker.application(process_id).cloned() else {
            return Ok(Some(Vec::new()));
        };
        if self.refused.contains(&process_id) && !self.system.application_allowed(&application) {
            // Named again, since its name may have changed.
            let events = self
                .tracker
                .refuse_application(&application, &mut self.counters);
            return Ok(Some(events));
        }
        if self.watch_due.remove(&process_id) {
            match self.system.watch_application(process_id) {
                Ok(()) => {}
                Err(ReadFailure::PermissionMissing) => {
                    return self.refuse(&application).map(Some);
                }
                Err(_) => {
                    // Retried at the next resync.
                    self.counters.add(category::WATCH_FAILED);
                    self.unwatched.insert(process_id);
                }
            }
        }
        self.read_application(&application, interrupted)
    }

    /// Takes one application's refusal: its own while the process is still
    /// trusted for others, otherwise the loss of the whole permission. A
    /// refused application is unwatched, and watched again once allowed.
    fn refuse(
        &mut self,
        application: &RunningApplication,
    ) -> Result<Vec<WindowEvent>, PermissionLost> {
        if !self.system.permission_is_per_application() || !self.system.accessibility_trusted() {
            return Err(PermissionLost);
        }
        let process_id = application.process_id;
        if self.refused.insert(process_id) {
            self.counters.add(category::APPLICATIONS_REFUSED);
        }
        self.no_longer_unread(process_id);
        self.read_before.remove(&process_id);
        self.system.forget_application(process_id);
        self.unwatched.remove(&process_id);
        self.watch_due.insert(process_id);
        self.at_window_bound.remove(&process_id);
        Ok(self
            .tracker
            .refuse_application(application, &mut self.counters))
    }

    /// Reads one tracked application's windows, up to its bound, reading one
    /// more only to notice an application past it. `None` when the read was
    /// given up for a focus, with nothing of it kept.
    fn read_application(
        &mut self,
        application: &RunningApplication,
        interrupted: &mut dyn FnMut() -> bool,
    ) -> Result<Option<Vec<WindowEvent>>, PermissionLost> {
        let limit = self.bounds.maximum_windows_per_application;
        let Some(read) = self.system.windows_of_until(
            application.process_id,
            limit.saturating_add(1),
            interrupted,
        ) else {
            return Ok(None);
        };
        self.reconcile_read(application, read).map(Some)
    }

    /// Takes one application's completed read into the tracker.
    fn reconcile_read(
        &mut self,
        application: &RunningApplication,
        read: Result<Vec<WindowReading<System::Window>>, ReadFailure>,
    ) -> Result<Vec<WindowEvent>, PermissionLost> {
        let process_id = application.process_id;
        let limit = self.bounds.maximum_windows_per_application;
        match read {
            Ok(mut readings) => {
                self.refused.remove(&process_id);
                self.no_longer_unread(process_id);
                self.read_before.insert(process_id);
                if readings.len() > limit {
                    readings.truncate(limit);
                    if self.at_window_bound.insert(process_id) {
                        self.counters.add(category::WINDOWS_PAST_APPLICATION_BOUND);
                    }
                } else {
                    self.at_window_bound.remove(&process_id);
                }
                Ok(self
                    .tracker
                    .reconcile_application(application, readings, &mut self.counters))
            }
            Err(ReadFailure::PermissionMissing) => self.refuse(application),
            Err(ReadFailure::ApplicationUnresponsive) => {
                self.counters.add(category::READ_UNRESPONSIVE);
                self.note_failed_read(process_id);
                Ok(Vec::new())
            }
            Err(ReadFailure::ApplicationGone) => {
                self.counters.add(category::READ_GONE);
                Ok(self.forget(process_id))
            }
            Err(ReadFailure::Other) => {
                self.counters.add(category::READ_OTHER);
                self.note_failed_read(process_id);
                Ok(Vec::new())
            }
        }
    }

    /// Passes window events through the coalescer.
    fn publish(&mut self, events: Vec<WindowEvent>, now: Instant) -> Vec<ProviderChange> {
        let mut changes = Vec::with_capacity(events.len());
        for event in events {
            let publication = match event {
                WindowEvent::Appeared { local_id, facts } => {
                    self.coalescer.appeared(local_id, facts, now)
                }
                WindowEvent::Updated { local_id, facts } => {
                    let published = self.coalescer.updated(local_id, facts, now);
                    if published.is_none() {
                        self.counters.add(category::UPDATES_COALESCED);
                    }
                    published
                }
                WindowEvent::Vanished { local_id } => self.coalescer.vanished(local_id),
                WindowEvent::Withdrawn { local_id } => {
                    self.coalescer.withdrawn(&local_id, now);
                    None
                }
            };
            changes.extend(publication.as_ref().map(provider_change));
        }
        changes
    }

    /// The answer for a focus step that failed. A window gone is not found,
    /// never another window in its place (WR11), and its application is read
    /// again at once so the daemon learns it has gone.
    fn step_failed(&mut self, process_id: ProcessIdentifier, failure: StepFailure) -> FocusOutcome {
        match failure {
            StepFailure::WindowGone => {
                self.dirty.insert(process_id);
                self.read_at_once();
                FocusOutcome::NotFound
            }
            StepFailure::PermissionMissing if self.system.permission_is_per_application() => {
                // Its read, at once, finds whether this application alone is
                // refused or the whole permission has gone.
                self.dirty.insert(process_id);
                self.read_at_once();
                FocusOutcome::Failed {
                    detail: Some(constant_text(APPLICATION_REFUSED_DETAIL)),
                    reason: FocusFailure::PermissionMissing,
                }
            }
            StepFailure::PermissionMissing => {
                // Reported at once, not at the next resync.
                self.permission_lost_by_focus = true;
                FocusOutcome::Failed {
                    detail: Some(constant_text(PERMISSION_MISSING_DETAIL)),
                    reason: FocusFailure::PermissionMissing,
                }
            }
            StepFailure::Refused => FocusOutcome::Failed {
                detail: Some(constant_text("the application refused to raise the window")),
                reason: FocusFailure::Other,
            },
        }
    }
}

/// The launch identity of an application the platform could not date.
const UNKNOWN_LAUNCH: u64 = 0;

/// The answer to a focus that could not start in time, from the provider or,
/// at the deadline, from the session.
#[must_use]
pub fn focus_timed_out() -> FocusOutcome {
    FocusOutcome::Failed {
        detail: Some(constant_text(
            "the focus could not start in time to answer before the daemon's timeout",
        )),
        reason: FocusFailure::TimedOut,
    }
}

/// The answer to a focus whose earlier steps took so long that the next could
/// not finish before the deadline: the window may have been unminimised or
/// raised, but its application was not activated.
fn focus_ran_out_of_time() -> FocusOutcome {
    FocusOutcome::Failed {
        detail: Some(constant_text(
            "the focus ran out of time before its application could be activated",
        )),
        reason: FocusFailure::TimedOut,
    }
}

/// The answer to a focus whose application was asked to activate but whose
/// activation could not be confirmed, or refused, before the deadline.
fn focus_unconfirmed_by_the_deadline() -> FocusOutcome {
    FocusOutcome::Failed {
        detail: Some(constant_text(
            "the focus could not confirm its application active before the daemon's timeout",
        )),
        reason: FocusFailure::TimedOut,
    }
}

/// Whether a listed application is the same launch as a tracked one: the same
/// process id, launch identity and bundle identifier. A process id reused by
/// a later process is a different application.
fn same_launch(tracked: &RunningApplication, listed: &RunningApplication) -> bool {
    tracked.process_id == listed.process_id
        && tracked.launch_identity == listed.launch_identity
        && tracked.bundle_identifier == listed.bundle_identifier
}

/// The protocol change for a publication.
fn provider_change(publication: &Publication<LocalId, WindowFacts>) -> ProviderChange {
    match publication {
        Publication::Add(local_id, facts) => ProviderChange::Added {
            thing: provided_thing(local_id, facts),
        },
        Publication::Change(local_id, facts) => ProviderChange::Changed {
            thing: provided_thing(local_id, facts),
        },
        Publication::Remove(local_id) => ProviderChange::Removed {
            local_id: local_id.clone(),
        },
    }
}
