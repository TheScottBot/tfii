//! Independent probes of the macOS window provider (WE7, section 9), written
//! by its tester rather than its author. They drive the provider's logic and
//! its session through the same window system double and fixtures as the
//! provider's own tests (datum 0.7), with a wrapper that adds the hazards a
//! real desktop brings: an application that hangs for the messaging timeout,
//! one that quits while still listed, an activation that never comes, and a
//! process id reused by another application. Every name is invented (datum
//! 0.17 item 17).
//!
//! Unix only: many probes run the session against the provider contract's
//! daemon double or a stalled daemon on a Unix domain socket, and the double
//! is built on Unix alone until the Windows transport of WD15 exists.
#![cfg(unix)]

#[allow(
    dead_code,
    reason = "shared with the provider's own tests; these probes use part of it"
)]
#[path = "provider/fixtures.rs"]
mod fixtures;
#[allow(
    dead_code,
    reason = "shared with the provider's own tests; these probes use part of it"
)]
#[path = "provider/window_system_double.rs"]
mod window_system_double;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use tfii_client::DaemonEndpoint;
use tfii_client::contract_values::FOCUS_TIMEOUT;
use tfii_protocol::codec::ProtocolMessage;
use tfii_protocol::generated::{
    FocusFailure, FocusOutcome, LocalId, Notification, ProvidedThing, ProviderSnapshotParams,
};
use tfii_provider_contract::daemon_double::{
    DaemonDouble, DoubleRecord, HelloAnswer, ObservedLine, timed_out,
};
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::waits::{HeldTime, within_backstop};
use tfii_provider_macos_windows::observability::category;
use tfii_provider_macos_windows::provider_session::{SessionEnd, link_pair, serve_session_until};
use tfii_provider_macos_windows::provider_values::{
    FOCUS_ANSWER_BUDGET, FOCUS_QUEUE_BOUND, ProviderBounds, ProviderTimings,
    READS_GIVEN_UP_BEFORE_FINISHING,
};
use tfii_provider_macos_windows::publishing_rule::Unpublishable;
use tfii_provider_macos_windows::window_provider::{Outgoing, WindowProvider};
use tfii_provider_macos_windows::window_system::{
    PlatformSignal, ProcessIdentifier, ProviderWaker, ReadFailure, RunningApplication, StepFailure,
    WindowReading, WindowSystem,
};
use tokio::net::UnixListener;

use fixtures::{
    CHAT_BUNDLE, CHAT_NAME, ChangeSummary, EDITOR, EDITOR_BUNDLE, EDITOR_NAME, TestClock,
    changes_in, desk_with_three_windows, drive_on_its_own_thread, local_id_titled, snapshot_in,
    started_with_snapshot, statuses_in, titles_of,
};
use window_system_double::{DoubleWindow, FocusStep, WindowSystemDouble};

// The hazardous window system.

/// What the wrapper adds to the double, and what it saw.
#[derive(Debug, Default)]
struct Hazards {
    /// Applications whose reads take `hang` and then report the messaging
    /// timeout, as a hung or still launching application does.
    hung: BTreeSet<ProcessIdentifier>,
    hang: Duration,
    /// Applications that have quit but are still in the workspace's list.
    gone_while_listed: BTreeSet<ProcessIdentifier>,
    /// Activation never comes, and waiting for it takes the whole wait.
    activation_never_comes: bool,
    watch_requests: Vec<ProcessIdentifier>,
    forget_requests: Vec<ProcessIdentifier>,
    raises: Vec<Instant>,
    /// How long unminimising takes: one message, answered just inside the
    /// messaging timeout by a slow application.
    unminimise_takes: Duration,
    /// When each unminimising finished.
    unminimisations: Vec<Instant>,
    /// How long raising takes: the raise action and making the window main,
    /// two messages.
    raise_takes: Duration,
    activations: Vec<Instant>,
    /// How long asking an application to activate takes, as a window server
    /// call stalled on a busy machine can.
    activation_takes: Duration,
    /// When each activation request returned.
    activations_ended: Vec<Instant>,
    /// The bound each wait for activation was given.
    activation_waits: Vec<Duration>,
    /// How far each wait for activation runs past its bound, as a run loop
    /// turn returning late can make it; the activation then comes.
    activation_wait_overshoot: Duration,
    /// Applications that answer every message, slowly: each window of a read
    /// takes this long, and the read is given up between windows when asked.
    per_window: BTreeMap<ProcessIdentifier, Duration>,
    /// Reads given up for a focus, by application.
    given_up: Vec<ProcessIdentifier>,
}

/// The double with hazards. Clones share both.
#[derive(Clone)]
struct HazardousSystem {
    double: WindowSystemDouble,
    hazards: Arc<Mutex<Hazards>>,
}

impl HazardousSystem {
    fn over(double: &WindowSystemDouble) -> Self {
        Self {
            double: double.clone(),
            hazards: Arc::new(Mutex::new(Hazards::default())),
        }
    }

    fn hazards(&self) -> MutexGuard<'_, Hazards> {
        self.hazards.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl WindowSystem for HazardousSystem {
    type Window = DoubleWindow;

    fn accessibility_trusted(&mut self) -> bool {
        self.double.accessibility_trusted()
    }

    fn regular_applications(&mut self) -> Vec<RunningApplication> {
        self.double.regular_applications()
    }

    fn windows_of(
        &mut self,
        process_id: ProcessIdentifier,
        limit: usize,
    ) -> Result<Vec<WindowReading<DoubleWindow>>, ReadFailure> {
        let (is_hung, hang_length, is_gone) = {
            let hazards = self.hazards();
            (
                hazards.hung.contains(&process_id),
                hazards.hang,
                hazards.gone_while_listed.contains(&process_id),
            )
        };
        if is_hung {
            self.double.begin_read();
            self.double.advance(hang_length);
            return Err(ReadFailure::ApplicationUnresponsive);
        }
        if is_gone {
            return Err(ReadFailure::ApplicationGone);
        }
        self.double.windows_of(process_id, limit)
    }

    fn windows_of_until(
        &mut self,
        process_id: ProcessIdentifier,
        limit: usize,
        interrupted: &mut dyn FnMut() -> bool,
    ) -> Option<Result<Vec<WindowReading<DoubleWindow>>, ReadFailure>> {
        let Some(each) = self.hazards().per_window.get(&process_id).copied() else {
            return Some(self.windows_of(process_id, limit));
        };
        let read = self.windows_of(process_id, limit);
        if let Ok(readings) = &read {
            for _ in readings {
                if interrupted() {
                    self.hazards().given_up.push(process_id);
                    return None;
                }
                self.double.advance(each);
            }
        }
        Some(read)
    }

    fn watch_application(&mut self, process_id: ProcessIdentifier) -> Result<(), ReadFailure> {
        self.hazards().watch_requests.push(process_id);
        self.double.watch_application(process_id)
    }

    fn forget_application(&mut self, process_id: ProcessIdentifier) {
        self.hazards().forget_requests.push(process_id);
        self.double.forget_application(process_id);
    }

    fn unminimise(&mut self, window: &DoubleWindow) -> Result<(), StepFailure> {
        let takes = self.hazards().unminimise_takes;
        self.double.advance(takes);
        self.hazards().unminimisations.push(self.double.now());
        self.double.unminimise(window)
    }

    fn activate(&mut self, process_id: ProcessIdentifier) -> bool {
        self.hazards().activations.push(self.double.now());
        let takes = self.hazards().activation_takes;
        self.double.advance(takes);
        let sent = self.double.activate(process_id);
        self.hazards().activations_ended.push(self.double.now());
        sent
    }

    fn raise(&mut self, window: &DoubleWindow) -> Result<(), StepFailure> {
        let takes = self.hazards().raise_takes;
        self.double.advance(takes);
        self.hazards().raises.push(self.double.now());
        self.double.raise(window)
    }

    fn wait_until_active(&mut self, process_id: ProcessIdentifier, within: Duration) -> bool {
        let (never_comes, overshoot) = {
            let mut hazards = self.hazards();
            hazards.activation_waits.push(within);
            (
                hazards.activation_never_comes,
                hazards.activation_wait_overshoot,
            )
        };
        if never_comes {
            self.double.advance(within);
            return false;
        }
        if !overshoot.is_zero() {
            self.double.advance(within + overshoot);
        }
        self.double.wait_until_active(process_id, within)
    }

    fn wait_for_signals(&mut self, timeout: Duration) -> Vec<PlatformSignal> {
        self.double.wait_for_signals(timeout)
    }

    fn waker(&self) -> Arc<dyn ProviderWaker> {
        self.double.waker()
    }
}

fn hazardous_provider(system: &HazardousSystem) -> WindowProvider<HazardousSystem> {
    WindowProvider::new(
        system.clone(),
        system.double.clock(),
        ProviderTimings::STANDARD,
        ProviderBounds::STANDARD,
    )
}

/// The hazardous provider started at time zero, with its clock and snapshot.
fn started_hazardous(
    system: &HazardousSystem,
) -> (
    WindowProvider<HazardousSystem>,
    TestClock,
    Vec<ProvidedThing>,
) {
    let mut provider = hazardous_provider(system);
    let clock = TestClock::new();
    let snapshot = snapshot_in(&provider.start(clock.at(0))).expect("a snapshot");
    (provider, clock, snapshot)
}

fn local_id(text: &str) -> LocalId {
    LocalId::try_from(text).expect("a short local id")
}

fn published_titled<'things>(
    things: &'things [ProvidedThing],
    title: &str,
) -> Option<&'things ProvidedThing> {
    things
        .iter()
        .find(|thing| thing.details.title.as_str() == title)
}

/// The changes published for one window, in order.
fn changes_for(sent: &[Outgoing], window: &str) -> Vec<ChangeSummary> {
    changes_in(sent)
        .into_iter()
        .filter(|change| match change {
            ChangeSummary::Added { local_id, .. }
            | ChangeSummary::Changed { local_id, .. }
            | ChangeSummary::Removed { local_id } => local_id == window,
        })
        .collect()
}

/// Every Thing added or changed in the messages, in order.
fn added_or_changed(outgoing: &[Outgoing]) -> Vec<ProvidedThing> {
    use tfii_protocol::generated::ProviderChange;
    outgoing
        .iter()
        .filter_map(|message| match message {
            Outgoing::Changes(changes) => Some(changes),
            _ => None,
        })
        .flatten()
        .filter_map(|change| match change {
            ProviderChange::Added { thing } | ProviderChange::Changed { thing } => {
                Some(thing.clone())
            }
            ProviderChange::Removed { .. } => None,
        })
        .collect()
}

// Titles.

#[test]
fn control_characters_and_bidirectional_overrides_in_a_title_are_published_verbatim() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    let hostile = "\u{202e}txt.daer\u{202c} \u{0007}bell\u{0000}nul\ttab\u{001b}[31mred\u{2066}x";
    double.open(EDITOR, 1, hostile);
    let (_, _, snapshot) = started_with_snapshot(&double);
    assert_eq!(titles_of(&snapshot), vec![hostile.to_owned()]);
}

#[test]
fn a_title_of_exactly_the_bound_in_characters_is_published_whatever_its_bytes() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    // 1,024 characters of four bytes each: the bound is in characters.
    let at_bound = "\u{1f600}".repeat(1024);
    double.open(EDITOR, 1, &at_bound);
    let (_, _, snapshot) = started_with_snapshot(&double);
    assert_eq!(titles_of(&snapshot), vec![at_bound]);
}

#[test]
fn titles_one_past_the_bound_and_of_4096_or_more_characters_are_refused_and_counted_once() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    double.open(EDITOR, 1, &"a".repeat(1025));
    double.open(EDITOR, 2, &"b".repeat(4096));
    double.open(EDITOR, 3, &"c".repeat(1_000_000));
    double.open(EDITOR, 4, "Short title");
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    assert_eq!(titles_of(&snapshot), vec!["Short title".to_owned()]);
    let category = Unpublishable::TitlePastBound.category();
    assert_eq!(provider.counters().count(category), 3);
    provider.due_work(clock.at(15_000));
    provider.due_work(clock.at(30_000));
    assert_eq!(
        provider.counters().count(category),
        3,
        "each window is counted once while it stays past the bound"
    );
}

#[test]
fn a_title_of_only_zero_width_characters_is_treated_as_untitled() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    double.open(EDITOR, 1, "\u{200b}\u{2060}\u{feff}");
    let (_, _, snapshot) = started_with_snapshot(&double);
    assert!(snapshot.is_empty(), "{:?}", titles_of(&snapshot));
}

// Process id reuse.

/// The editor quits and, before the provider reads again, a different
/// application starts under the same process id: the workspace reports a
/// launch and a termination, and the new application's observer reports its
/// window.
fn editor_replaced_by_chat_under_the_same_process_id() -> (
    HazardousSystem,
    WindowProvider<HazardousSystem>,
    Vec<Outgoing>,
) {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    double.open(EDITOR, 1, "Plan of the week");
    let system = HazardousSystem::over(&double);
    let mut provider = hazardous_provider(&system);
    let clock = TestClock::new();
    let mut sent = provider.start(clock.at(0));
    double.terminate(EDITOR);
    double.launch(EDITOR, CHAT_BUNDLE, CHAT_NAME);
    double.open(EDITOR, 9, "General channel");
    provider.note_signals(
        vec![
            PlatformSignal::ApplicationsChanged,
            PlatformSignal::WindowsChanged(EDITOR),
        ],
        clock.at(1_000),
    );
    sent.extend(provider.due_work(clock.at(1_200)));
    sent.extend(provider.due_work(clock.at(15_000)));
    sent.extend(provider.due_work(clock.at(30_000)));
    (system, provider, sent)
}

#[test]
fn a_process_id_reused_by_another_application_publishes_the_new_application_s_identity() {
    let (_, _, sent) = editor_replaced_by_chat_under_the_same_process_id();
    let published = added_or_changed(&sent);
    let thing = published_titled(&published, "General channel")
        .expect("the new application's window is published");
    assert_eq!(
        (
            thing.details.application.bundle_identifier.as_str(),
            thing.details.application.display_name.as_str()
        ),
        (CHAT_BUNDLE, CHAT_NAME),
        "the window is published under the application that quit"
    );
}

#[test]
fn a_process_id_reused_by_another_application_is_observed_afresh() {
    let (system, _, _) = editor_replaced_by_chat_under_the_same_process_id();
    let hazards = system.hazards();
    assert!(
        hazards.forget_requests.contains(&EDITOR)
            && hazards
                .watch_requests
                .iter()
                .filter(|process_id| **process_id == EDITOR)
                .count()
                >= 2,
        "the observer made for the process that quit is kept for its successor: forgotten {:?}, watched {:?}",
        hazards.forget_requests,
        hazards.watch_requests
    );
}

// An application that quits or hangs mid enumeration.

#[test]
fn an_application_that_quits_while_still_listed_has_its_windows_withdrawn_at_once() {
    let double = desk_with_three_windows();
    let system = HazardousSystem::over(&double);
    let (mut provider, clock, snapshot) = started_hazardous(&system);
    system.hazards().gone_while_listed.insert(EDITOR);
    provider.note_signals(vec![PlatformSignal::WindowsChanged(EDITOR)], clock.at(500));
    let changes = changes_in(&provider.due_work(clock.at(700)));
    let mut removed: Vec<String> = changes
        .iter()
        .filter_map(|change| match change {
            ChangeSummary::Removed { local_id } => Some(local_id.clone()),
            _ => None,
        })
        .collect();
    removed.sort();
    let mut expected = vec![
        local_id_titled(&snapshot, "Plan of the week"),
        local_id_titled(&snapshot, "Shopping list"),
    ];
    expected.sort();
    assert_eq!(removed, expected);
    assert!(system.hazards().forget_requests.contains(&EDITOR));
    // Still listed at the resync, still gone: nothing flaps back.
    let resync = changes_in(&provider.due_work(clock.at(15_000)));
    assert!(resync.is_empty(), "{resync:?}");
}

#[test]
fn a_hung_application_keeps_its_windows_through_resyncs_and_the_others_stay_current() {
    let double = desk_with_three_windows();
    let system = HazardousSystem::over(&double);
    let (mut provider, clock, _) = started_hazardous(&system);
    {
        let mut hazards = system.hazards();
        hazards.hung.insert(EDITOR);
        hazards.hang = Duration::from_millis(5);
    }
    double.retitle(3, Some("Renamed channel"));
    let changes = changes_in(&provider.due_work(clock.at(15_000)));
    assert!(
        changes
            .iter()
            .all(|change| !matches!(change, ChangeSummary::Removed { .. })),
        "{changes:?}"
    );
    assert!(changes.iter().any(
        |change| matches!(change, ChangeSummary::Changed { title, .. } if title == "Renamed channel")
    ));
    assert!(provider.counters().count(category::READ_UNRESPONSIVE) >= 1);
}

// Bounds at the edges.

fn bundle_for(index: u32) -> String {
    format!("org.example.application-{index}")
}

#[test]
fn the_257th_application_waits_counted_once_and_is_taken_up_when_another_quits() {
    let double = WindowSystemDouble::trusted();
    for index in 0..257_u32 {
        let process_id = 1_000 + index;
        double.launch(
            process_id,
            &bundle_for(index),
            &format!("Application {index}"),
        );
        double.open(
            process_id,
            u64::from(process_id),
            &format!("Window of {index}"),
        );
    }
    let system = HazardousSystem::over(&double);
    let (mut provider, clock, snapshot) = started_hazardous(&system);
    assert_eq!(snapshot.len(), 256);
    assert!(published_titled(&snapshot, "Window of 256").is_none());
    provider.due_work(clock.at(15_000));
    assert_eq!(
        provider.counters().count(category::APPLICATIONS_PAST_BOUND),
        1,
        "counted once while it stays past the bound"
    );
    double.terminate(1_000);
    provider.note_signals(vec![PlatformSignal::ApplicationsChanged], clock.at(16_000));
    let changes = changes_in(&provider.due_work(clock.at(16_200)));
    assert!(
        changes.iter().any(
            |change| matches!(change, ChangeSummary::Added { title, .. } if title == "Window of 256")
        ),
        "{changes:?}"
    );
    assert!(
        changes
            .iter()
            .any(|change| matches!(change, ChangeSummary::Removed { .. }))
    );
}

#[test]
fn the_257th_window_of_one_application_is_published_when_another_closes() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    for window in 1..=257_u64 {
        double.open(EDITOR, window, &format!("Document {window}"));
    }
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    assert_eq!(snapshot.len(), 256);
    assert!(published_titled(&snapshot, "Document 257").is_none());
    double.close(1);
    provider.note_signals(vec![PlatformSignal::WindowsChanged(EDITOR)], clock.at(500));
    let changes = changes_in(&provider.due_work(clock.at(700)));
    assert!(
        changes.iter().any(
            |change| matches!(change, ChangeSummary::Added { title, .. } if title == "Document 257")
        ),
        "{changes:?}"
    );
}

#[test]
fn of_2001_publishable_windows_2000_are_published_and_the_last_waits_for_room() {
    let double = eight_applications_of_250_windows(2_000, |number| format!("Window {number}"));
    double.launch(3_000, &bundle_for(99), "Late application");
    double.open(3_000, 99_999_999, "The window past the bound");
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    assert_eq!(snapshot.len(), 2_000);
    assert!(published_titled(&snapshot, "The window past the bound").is_none());
    assert_eq!(
        provider
            .counters()
            .count(category::WINDOWS_PAST_PUBLISHED_BOUND),
        1
    );
    double.close(2_000_000);
    provider.note_signals(vec![PlatformSignal::WindowsChanged(2_000)], clock.at(500));
    let closed = changes_in(&provider.due_work(clock.at(700)));
    assert_eq!(closed.len(), 1, "{closed:?}");
    let resync = changes_in(&provider.due_work(clock.at(15_000)));
    assert!(
        resync.iter().any(|change| matches!(
            change,
            ChangeSummary::Added { title, .. } if title == "The window past the bound"
        )),
        "{resync:?}"
    );
}

// Coalescing.

#[test]
fn a_title_that_flickers_between_blank_and_set_many_times_a_second_is_coalesced() {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    let flickering = local_id_titled(&snapshot, "Plan of the week");
    let mut sent = Vec::new();
    // Ten reads a second for two seconds, as a page clearing and setting its
    // title while it loads.
    for step in 0..20_u64 {
        let title = if step % 2 == 0 {
            None
        } else {
            Some("Plan of the week")
        };
        double.retitle(1, title);
        let at = 1_000 + step * 100;
        provider.note_signals(vec![PlatformSignal::WindowsChanged(EDITOR)], clock.at(at));
        sent.extend(provider.due_work(clock.at(at + 100)));
    }
    let publications = changes_for(&sent, &flickering).len();
    assert!(
        publications <= 3,
        "{publications} publications for one window in two seconds"
    );
}

// Focus.

#[test]
fn focusing_a_window_that_has_closed_brings_no_other_window_of_its_application_forward() {
    let double = desk_with_three_windows();
    let (mut provider, _, snapshot) = started_with_snapshot(&double);
    let closed = local_id(&local_id_titled(&snapshot, "Plan of the week"));
    double.close(1);
    let outcome = provider.focus(&closed);
    assert!(matches!(outcome, FocusOutcome::NotFound), "{outcome:?}");
    assert!(
        !double.focus_steps().contains(&FocusStep::Activated(EDITOR)),
        "the application was activated, bringing its other window forward: {:?}",
        double.focus_steps()
    );
}

#[test]
fn focusing_a_minimised_window_that_has_closed_is_not_found_and_touches_nothing() {
    let double = desk_with_three_windows();
    double.set_minimised(2, true);
    let (mut provider, _, snapshot) = started_with_snapshot(&double);
    let closed = local_id(&local_id_titled(&snapshot, "Shopping list"));
    double.close(2);
    let outcome = provider.focus(&closed);
    assert!(matches!(outcome, FocusOutcome::NotFound), "{outcome:?}");
    assert!(
        double.focus_steps().is_empty(),
        "{:?}",
        double.focus_steps()
    );
}

// Permission.

#[test]
fn after_a_revoked_and_restored_grant_no_local_id_names_a_different_window() {
    let double = desk_with_three_windows();
    let (mut provider, clock, before) = started_with_snapshot(&double);
    double.change(|state| {
        state.permission = window_system_double::DoublePermission::Missing;
    });
    let lost = provider.due_work(clock.at(15_000));
    assert_eq!(
        snapshot_in(&lost).map(|things| things.len()),
        Some(0),
        "every window withdrawn"
    );
    double.change(|state| {
        state.permission = window_system_double::DoublePermission::Granted;
    });
    let recovered = provider.due_work(clock.at(30_000));
    let after = snapshot_in(&recovered).expect("a fresh snapshot on recovery");
    assert_eq!(after.len(), 3);
    let earlier_ids: BTreeSet<String> = before
        .iter()
        .map(|thing| thing.local_id.to_string())
        .collect();
    for thing in &after {
        assert!(
            !earlier_ids.contains(thing.local_id.as_str()),
            "local id {} reused after recovery (WR13)",
            thing.local_id.as_str()
        );
    }
}

#[test]
fn a_grant_revoked_mid_run_is_degraded_within_one_resync_with_signals_still_arriving() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_with_snapshot(&double);
    double.change(|state| {
        state.permission = window_system_double::DoublePermission::Missing;
    });
    let mut sent = Vec::new();
    for second in 1..=15_u64 {
        provider.note_signals(
            vec![PlatformSignal::ApplicationsChanged],
            clock.at(second * 1_000 - 500),
        );
        sent.extend(provider.due_work(clock.at(second * 1_000)));
    }
    assert!(
        statuses_in(&sent).contains(&fixtures::StatusSummary::Degraded(
            tfii_protocol::generated::DegradedReason::PermissionMissing
        )),
        "{:?}",
        statuses_in(&sent)
    );
    assert_eq!(snapshot_in(&sent).map(|things| things.len()), Some(0));
}

// The session: focus timing and the bounded queues.

/// One session of the hazardous provider over a real socket, with the same
/// session code and driver as the executable. The double keeps the lines the
/// driver writes and is told when it returns.
struct RunningSession {
    /// The daemon's and the client's timeouts never pass while a test runs,
    /// unless it says so; the provider's time is the double's. So the test
    /// must start with its clock paused.
    daemon_time: HeldTime,
    session: tokio::task::JoinHandle<SessionEnd>,
}

fn start_session(
    system: &HazardousSystem,
    endpoint: DaemonEndpoint,
    timings: ProviderTimings,
) -> RunningSession {
    start_session_until(system, endpoint, timings, std::future::pending())
}

/// As [`start_session`], asked to stop, as by `SIGTERM`, when `shutdown`
/// completes.
fn start_session_until(
    system: &HazardousSystem,
    endpoint: DaemonEndpoint,
    timings: ProviderTimings,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> RunningSession {
    let daemon_time = HeldTime::hold();
    let (session_link, engine_link) = link_pair(system.waker(), system.double.clock());
    let provider = WindowProvider::new(
        system.clone(),
        system.double.clock(),
        timings,
        ProviderBounds::STANDARD,
    );
    drive_on_its_own_thread(&system.double, provider, engine_link);
    let session =
        tokio::spawn(async move { serve_session_until(&endpoint, session_link, shutdown).await });
    RunningSession {
        daemon_time,
        session,
    }
}

fn snapshot_things(record: &DoubleRecord) -> Vec<ProvidedThing> {
    from_snapshots(record, |params| params.things.to_vec())
        .into_iter()
        .flatten()
        .collect()
}

/// Something from each snapshot part the double saw, in order.
fn from_snapshots<Value>(
    record: &DoubleRecord,
    pick: impl Fn(&ProviderSnapshotParams) -> Value,
) -> Vec<Value> {
    record
        .observed
        .iter()
        .filter_map(|observed| match observed {
            ObservedLine::Message(ProtocolMessage::Notification(
                Notification::ProviderSnapshot { params, .. },
            )) => Some(pick(params)),
            _ => None,
        })
        .collect()
}

async fn welcomed(
    system: &HazardousSystem,
    scratch: &ScratchDirectory,
    timings: ProviderTimings,
) -> (DaemonDouble, RunningSession, Vec<ProvidedThing>) {
    let daemon = DaemonDouble::listen(scratch.path(), HelloAnswer::Welcome).expect("binds");
    let running = start_session(system, daemon.endpoint().clone(), timings);
    daemon
        .wait_for("the first snapshot", |record| {
            !snapshot_things(record).is_empty()
        })
        .await;
    let snapshot = snapshot_things(&daemon.record());
    (daemon, running, snapshot)
}

type FocusAnswer = Option<(FocusOutcome, Duration)>;

/// Asks for several focuses at once.
fn ask_many(
    daemon: &Arc<DaemonDouble>,
    target: &LocalId,
    count: usize,
) -> Vec<tokio::task::JoinHandle<FocusAnswer>> {
    (0..count)
        .map(|_| {
            let daemon = Arc::clone(daemon);
            let target = target.clone();
            tokio::spawn(async move { daemon.request_focus(target).await })
        })
        .collect()
}

/// As [`ask_many`], returning once the session has handed each to the
/// provider's thread or found the queue full.
async fn ask_many_and_see_them_handed_over(
    double: &WindowSystemDouble,
    daemon: &Arc<DaemonDouble>,
    target: &LocalId,
    count: usize,
) -> Vec<tokio::task::JoinHandle<FocusAnswer>> {
    let wakes = double.inspect(|state| state.wakes);
    let asked = ask_many(daemon, target, count);
    double
        .wait_for("every focus to be handed over", |state| {
            state.wakes >= wakes + count
        })
        .await;
    asked
}

async fn answers_to(asked: Vec<tokio::task::JoinHandle<FocusAnswer>>) -> Vec<FocusAnswer> {
    let mut answers = Vec::with_capacity(asked.len());
    for request in asked {
        answers.push(
            within_backstop("an answer to each focus", request)
                .await
                .expect("the request task ends"),
        );
    }
    answers
}

/// A welcomed session over a hazardous desk, with the local id of the window
/// titled Plan of the week.
struct FocusDesk {
    double: WindowSystemDouble,
    system: HazardousSystem,
    daemon: Arc<DaemonDouble>,
    running: RunningSession,
    target: LocalId,
    _scratch: ScratchDirectory,
}

async fn focus_desk() -> FocusDesk {
    let double = desk_with_three_windows();
    let system = HazardousSystem::over(&double);
    let scratch = ScratchDirectory::new();
    let (daemon, running, snapshot) = welcomed(&system, &scratch, ProviderTimings::STANDARD).await;
    let target = local_id(&local_id_titled(&snapshot, "Plan of the week"));
    FocusDesk {
        double,
        system,
        daemon: Arc::new(daemon),
        running,
        target,
        _scratch: scratch,
    }
}

/// A focus desk on which `count` applications launch whose reads each take
/// `read_takes` and cannot be given up, the first read begun and held there.
async fn launching_desk(count: u32, read_takes: Duration) -> FocusDesk {
    let desk = focus_desk().await;
    {
        let mut hazards = desk.system.hazards();
        hazards.hang = read_takes;
        for index in 0..count {
            let process_id = 5_000 + index;
            desk.double
                .launch(process_id, &bundle_for(index), &format!("Starting {index}"));
            hazards.hung.insert(process_id);
        }
    }
    desk.double
        .hold_the_read_after(PlatformSignal::ApplicationsChanged)
        .await;
    desk
}

#[tokio::test(start_paused = true)]
async fn a_focus_requested_while_launched_applications_are_read_is_answered_within_the_focus_timeout()
 {
    // Six applications launch together, as at login, and each is still busy
    // starting: every read takes the messaging timeout, 2.4 seconds in all.
    let messaging_timeout = ProviderTimings::STANDARD.messaging_timeout;
    let desk = launching_desk(6, messaging_timeout).await;
    let asked_at = desk.double.now();
    let asked =
        ask_many_and_see_them_handed_over(&desk.double, &desk.daemon, &desk.target, 1).await;
    desk.double.let_reads_go();
    let answers = answers_to(asked).await;
    desk.running.session.abort();
    assert!(
        matches!(answers[..], [Some((FocusOutcome::Focused, _))]),
        "{answers:?}"
    );
    assert_eq!(
        desk.system.hazards().raises,
        vec![asked_at + messaging_timeout],
        "the focus is performed after the read in hand, before the others"
    );
}

#[tokio::test(start_paused = true)]
async fn queued_focus_requests_are_each_answered_within_the_focus_timeout_and_none_is_performed_after_it()
 {
    let FocusDesk {
        double,
        system,
        daemon,
        running,
        target,
        _scratch,
    } = focus_desk().await;
    system.hazards().activation_never_comes = true;
    // The provider's thread is held until all six are asked.
    double
        .hold_the_read_after(PlatformSignal::WindowsChanged(EDITOR))
        .await;
    let asked_at = double.now();
    let asked = ask_many_and_see_them_handed_over(&double, &daemon, &target, 6).await;
    double.let_reads_go();
    let answers = answers_to(asked).await;
    assert!(double.wait_until_idle().await, "the provider goes on");
    running.session.abort();
    let activation_wait = ProviderTimings::STANDARD.activation_wait;
    // Each waits out the activation. The third would start 1 second in, with
    // less than the start margin left of its 1.8.
    assert_eq!(
        system.hazards().raises,
        vec![asked_at, asked_at + activation_wait],
        "a window was raised with too little time left to answer"
    );
    let timed = answers
        .iter()
        .filter(|answer| timed_out(answer.as_ref()))
        .count();
    assert_eq!(
        (answers.iter().flatten().count(), timed),
        (6, 4),
        "{answers:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_full_focus_queue_is_answered_busy_at_once_and_counted() {
    let FocusDesk {
        double,
        daemon,
        running,
        target,
        _scratch,
        ..
    } = focus_desk().await;
    // Held in a read, the provider takes nothing from the queue.
    double
        .hold_the_read_after(PlatformSignal::WindowsChanged(EDITOR))
        .await;
    let past_the_bound = 8;
    let asked = ask_many_and_see_them_handed_over(
        &double,
        &daemon,
        &target,
        FOCUS_QUEUE_BOUND + past_the_bound,
    )
    .await;
    daemon
        .wait_for("the busy answers, the queue still full", |record| {
            focus_responses(record) >= past_the_bound
        })
        .await;
    double.let_reads_go();
    let answers = answers_to(asked).await;
    let busy = answers
        .iter()
        .filter(|answer| {
            matches!(
                answer,
                Some((
                    FocusOutcome::Failed {
                        reason: FocusFailure::ProviderUnavailable,
                        ..
                    },
                    _
                ))
            )
        })
        .count();
    assert!(double.wait_until_idle().await, "the provider goes on");
    running.session.abort();
    assert_eq!(busy, past_the_bound, "{answers:?}");
    let lines = double.inspect(|state| state.lines.clone());
    assert!(
        lines
            .iter()
            .any(|line| line.contains(category::FOCUS_QUEUE_FULL)),
        "{busy} requests were answered busy, and no line counts {}: {lines:?}",
        category::FOCUS_QUEUE_FULL
    );
}

/// A daemon that welcomes the provider and then never reads again, as a
/// daemon wedged in a deadlock would, keeping the connection open. It speaks
/// the wire form directly, since the daemon double always reads.
async fn welcome_then_stop_reading(listener: UnixListener) {
    let (lines_read, _) = tokio::sync::mpsc::unbounded_channel();
    welcome_then_pause_reading(listener, std::future::pending(), lines_read).await;
}

/// As [`welcome_then_stop_reading`], reading again once `resumed` completes,
/// sending each line read to `lines_read`.
async fn welcome_then_pause_reading(
    listener: UnixListener,
    resumed: impl std::future::Future<Output = ()>,
    lines_read: tokio::sync::mpsc::UnboundedSender<String>,
) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let Ok((stream, _)) = listener.accept().await else {
        return;
    };
    let mut stream = tokio::io::BufReader::new(stream);
    let mut hello = String::new();
    if stream.read_line(&mut hello).await.is_err() {
        return;
    }
    let request_id = serde_json::from_str::<serde_json::Value>(&hello)
        .ok()
        .and_then(|request| request.get("id").cloned())
        .unwrap_or(serde_json::Value::Null);
    let welcome = serde_json::json!({
        "id": request_id,
        "jsonrpc": "2.0",
        "result": {
            "method": "hello",
            "filter_fields": [],
            "kinds": [],
            "operations": [],
            "protocol": {"major": 0, "minor": 1},
            "session": {"role": "provider", "epoch": 1},
        },
    });
    let line = format!("{welcome}\n");
    if stream.get_mut().write_all(line.as_bytes()).await.is_err() {
        return;
    }
    resumed.await;
    let mut read = String::new();
    while stream
        .read_line(&mut read)
        .await
        .is_ok_and(|bytes| bytes > 0)
    {
        // A test that has seen enough no longer listens.
        let _ = lines_read.send(std::mem::take(&mut read));
    }
}

/// An editor with 200 long titled windows, its provider publishing every
/// change at once, in session with a daemon that has stopped reading.
fn session_with_a_stalled_daemon(
    scratch: &ScratchDirectory,
) -> (WindowSystemDouble, HazardousSystem, RunningSession) {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    for window in 1..=200_u64 {
        double.open(
            EDITOR,
            window,
            &format!("{window} {}", "long title ".repeat(80)),
        );
    }
    let system = HazardousSystem::over(&double);
    let socket_path = scratch.path().join("stalled.sock");
    let listener = UnixListener::bind(&socket_path).expect("binds");
    tokio::spawn(welcome_then_stop_reading(listener));
    let endpoint = DaemonEndpoint::at_socket_path(socket_path).expect("a short path");
    let timings = ProviderTimings {
        coalescing_interval: Duration::ZERO,
        signal_settle: Duration::from_millis(1),
        ..ProviderTimings::STANDARD
    };
    let running = start_session(&system, endpoint, timings);
    (double, system, running)
}

/// Changes window after window, each read as soon as it is reported, until
/// the provider's driver returns or `rounds` have passed. True when it
/// returned. That the provider's thread comes back between two changes is
/// itself checked: a thread that blocks fails at the backstop.
async fn retitle_until_the_driver_returns(double: &WindowSystemDouble, rounds: u64) -> bool {
    for round in 0..rounds {
        if !double.wait_until_idle().await {
            return true;
        }
        double.retitle(1 + round % 200, Some(&format!("Retitled {round}")));
        double.signal(PlatformSignal::WindowsChanged(EDITOR));
        double.run_to_next_deadline().await;
    }
    !double.wait_until_idle().await
}

#[tokio::test(start_paused = true)]
async fn a_daemon_that_stops_reading_does_not_hold_the_provider_s_thread_forever() {
    let scratch = ScratchDirectory::new();
    let (double, _, running) = session_with_a_stalled_daemon(&scratch);
    // Far more change messages than the outgoing queue holds. Either the
    // provider ends its session, so launchd starts it afresh, or it still
    // reads what its observers report.
    if retitle_until_the_driver_returns(&double, 200).await {
        within_backstop("the session to end with the logic", running.session)
            .await
            .expect("the session task ends");
        return;
    }
    let reads_before = double.reads().len();
    double.signal(PlatformSignal::WindowsChanged(EDITOR));
    double.run_to_next_deadline().await;
    double
        .wait_for("the provider to read again", |state| {
            state.reads.len() > reads_before
        })
        .await;
    running.session.abort();
}

// Retest of the fixes (test-T7, 13 December 2026).

/// The hazardous provider over `double`, started, with the local id of the
/// window titled Plan of the week.
fn focus_target(
    double: &WindowSystemDouble,
) -> (HazardousSystem, WindowProvider<HazardousSystem>, LocalId) {
    let system = HazardousSystem::over(double);
    let (provider, _, snapshot) = started_hazardous(&system);
    let target = local_id(&local_id_titled(&snapshot, "Plan of the week"));
    (system, provider, target)
}

fn focus_start_margin() -> Duration {
    ProviderTimings::STANDARD.focus_start_margin()
}

fn assert_timed_out_and_untouched(double: &WindowSystemDouble, outcome: &FocusOutcome) {
    assert!(
        matches!(
            outcome,
            FocusOutcome::Failed {
                reason: FocusFailure::TimedOut,
                ..
            }
        ),
        "{outcome:?}"
    );
    assert!(
        double.focus_steps().is_empty(),
        "{:?}",
        double.focus_steps()
    );
}

#[test]
fn a_focus_with_just_more_than_its_start_margin_left_is_performed() {
    let double = desk_with_three_windows();
    let (_, mut provider, target) = focus_target(&double);
    let deadline = double.now() + focus_start_margin() + Duration::from_millis(100);
    let outcome = provider.focus_before(&target, deadline);
    assert!(matches!(outcome, FocusOutcome::Focused), "{outcome:?}");
}

#[test]
fn a_focus_with_just_less_than_its_start_margin_left_is_timed_out_counted_and_never_performed() {
    let double = desk_with_three_windows();
    double.set_minimised(1, true);
    let (_, mut provider, target) = focus_target(&double);
    let deadline = double.now() + focus_start_margin().saturating_sub(Duration::from_millis(100));
    let outcome = provider.focus_before(&target, deadline);
    assert_timed_out_and_untouched(&double, &outcome);
    assert!(double.minimised(1));
    assert_eq!(provider.counters().count(category::FOCUS_TIMED_OUT), 1);
}

#[test]
fn a_focus_whose_deadline_has_passed_is_timed_out_and_touches_nothing() {
    let double = desk_with_three_windows();
    let (_, mut provider, target) = focus_target(&double);
    let deadline = double.now();
    double.advance(Duration::from_millis(5));
    let outcome = provider.focus_before(&target, deadline);
    assert_timed_out_and_untouched(&double, &outcome);
}

#[test]
fn an_unknown_window_is_not_found_even_after_its_deadline() {
    let double = desk_with_three_windows();
    let system = HazardousSystem::over(&double);
    let (mut provider, _, _) = started_hazardous(&system);
    let outcome = provider.focus_before(&local_id("window-999"), double.now());
    assert!(matches!(outcome, FocusOutcome::NotFound), "{outcome:?}");
}

#[test]
fn a_minimised_window_of_a_slow_application_focused_at_its_start_margin_is_answered_by_its_deadline()
 {
    // Each message answered just inside the messaging timeout: unminimising
    // is one, raising is two (the raise action, then making the window
    // main), so the steps before activation take three timeouts, not the two
    // the start margin allows.
    let double = desk_with_three_windows();
    double.set_minimised(1, true);
    let (system, mut provider, target) = focus_target(&double);
    let message = ProviderTimings::STANDARD
        .messaging_timeout
        .saturating_sub(Duration::from_millis(20));
    {
        let mut hazards = system.hazards();
        hazards.unminimise_takes = message;
        hazards.raise_takes = message * 2;
    }
    let deadline = double.now() + focus_start_margin() + Duration::from_millis(20);
    let outcome = provider.focus_before(&target, deadline);
    let answered = double.now();
    let hazards = system.hazards();
    assert!(
        hazards
            .activations
            .iter()
            .all(|activated| *activated <= deadline),
        "an activation was sent after the deadline ({outcome:?})"
    );
    assert!(
        answered <= deadline,
        "answered {:?} past its deadline ({outcome:?})",
        answered.saturating_duration_since(deadline)
    );
    assert!(matches!(outcome, FocusOutcome::Focused), "{outcome:?}");
}

#[test]
fn a_raise_that_ends_past_the_deadline_is_answered_timed_out_and_its_application_is_never_activated()
 {
    // The raise answers only after the deadline, as a busy machine's
    // scheduling can make it.
    let double = desk_with_three_windows();
    let (system, mut provider, target) = focus_target(&double);
    let left_at_start = focus_start_margin() + Duration::from_millis(20);
    let overrun = Duration::from_millis(100);
    system.hazards().raise_takes = left_at_start + overrun;
    let deadline = double.now() + left_at_start;
    let outcome = provider.focus_before(&target, deadline);
    assert!(
        matches!(
            outcome,
            FocusOutcome::Failed {
                reason: FocusFailure::TimedOut,
                ..
            }
        ),
        "the raise ended past the deadline, yet the focus was answered {outcome:?}"
    );
    assert!(
        system.hazards().activations.is_empty(),
        "an activation was sent after the deadline"
    );
    assert!(
        !double
            .focus_steps()
            .iter()
            .any(|step| matches!(step, FocusStep::Activated(_))),
        "{:?}",
        double.focus_steps()
    );
    assert_eq!(provider.counters().count(category::FOCUS_TIMED_OUT), 1);
}

#[test]
fn a_minimised_window_whose_unminimising_leaves_too_little_time_to_raise_is_answered_timed_out_at_once_and_never_raised()
 {
    // Unminimising is slow but ends well before the deadline, leaving less
    // than the two messages of the raise may take: the provider answers at
    // once rather than raise and activate past its deadline. The time left
    // after unminimising is 700 ms, short of the raise's 800 ms by 100 ms.
    let double = desk_with_three_windows();
    double.set_minimised(1, true);
    let (system, mut provider, target) = focus_target(&double);
    let messaging_timeout = ProviderTimings::STANDARD.messaging_timeout;
    let left_at_start = focus_start_margin() + Duration::from_millis(20);
    let left_after_unminimising =
        (messaging_timeout * 2).saturating_sub(Duration::from_millis(100));
    system.hazards().unminimise_takes = left_at_start.saturating_sub(left_after_unminimising);
    let deadline = double.now() + left_at_start;
    let outcome = provider.focus_before(&target, deadline);
    let answered = double.now();
    assert_eq!(answered + left_after_unminimising, deadline, "waited");
    assert!(
        matches!(
            outcome,
            FocusOutcome::Failed {
                reason: FocusFailure::TimedOut,
                ..
            }
        ),
        "too little time was left to raise, yet the focus was answered {outcome:?}"
    );
    let hazards = system.hazards();
    assert!(hazards.raises.is_empty(), "the window was raised");
    assert!(
        hazards.activations.is_empty(),
        "the application was activated"
    );
    assert_eq!(provider.counters().count(category::FOCUS_TIMED_OUT), 1);
}

fn is_timed_out(outcome: &FocusOutcome) -> bool {
    matches!(
        outcome,
        FocusOutcome::Failed {
            reason: FocusFailure::TimedOut,
            ..
        }
    )
}

#[test]
fn a_slow_activation_never_confirmed_is_waited_for_only_in_the_time_left_after_it() {
    // Asking the application to activate stalls for a second, leaving about
    // 220 ms before the deadline, and the activation never comes. The wait
    // must be bounded by what is left once the request returns, not by what
    // was left before it, or the answer comes after the deadline.
    let double = desk_with_three_windows();
    let (system, mut provider, target) = focus_target(&double);
    {
        let mut hazards = system.hazards();
        hazards.activation_never_comes = true;
        hazards.activation_takes = Duration::from_secs(1);
    }
    let deadline = double.now() + focus_start_margin() + Duration::from_millis(20);
    let outcome = provider.focus_before(&target, deadline);
    assert!(
        !matches!(outcome, FocusOutcome::Focused),
        "an activation never confirmed was answered {outcome:?}"
    );
    let hazards = system.hazards();
    let activation_ended = *hazards
        .activations_ended
        .first()
        .expect("the application was asked to activate");
    let left_after_activation = deadline.saturating_duration_since(activation_ended);
    assert_eq!(left_after_activation, Duration::from_millis(220));
    assert_eq!(
        hazards.activation_waits,
        vec![left_after_activation],
        "the wait for activation is what was left once the request returned"
    );
}

#[test]
fn an_activation_request_returning_past_the_deadline_is_answered_timed_out_and_never_waited_for() {
    let double = desk_with_three_windows();
    let (system, mut provider, target) = focus_target(&double);
    let left_at_start = focus_start_margin() + Duration::from_millis(20);
    // The request returns 100 ms past the deadline; the activation itself
    // comes.
    system.hazards().activation_takes = left_at_start + Duration::from_millis(100);
    let deadline = double.now() + left_at_start;
    let outcome = provider.focus_before(&target, deadline);
    assert!(
        is_timed_out(&outcome),
        "the activation request returned past the deadline, yet the focus was answered {outcome:?}"
    );
    assert!(
        system.hazards().activation_waits.is_empty(),
        "the provider waited for activation past its deadline"
    );
    assert_eq!(provider.counters().count(category::FOCUS_TIMED_OUT), 1);
}

#[test]
fn an_activation_confirmed_only_after_the_deadline_is_answered_timed_out_not_focused() {
    // The request takes 900 ms, leaving about 320 ms, less than the 500 ms
    // activation wait, so the wait is bounded by the deadline; it then runs
    // 100 ms past its bound before the activation is seen, as a run loop turn
    // returning late can.
    let double = desk_with_three_windows();
    let (system, mut provider, target) = focus_target(&double);
    {
        let mut hazards = system.hazards();
        hazards.activation_takes = Duration::from_millis(900);
        hazards.activation_wait_overshoot = Duration::from_millis(100);
    }
    let deadline = double.now() + focus_start_margin() + Duration::from_millis(20);
    let outcome = provider.focus_before(&target, deadline);
    assert!(
        is_timed_out(&outcome),
        "the activation was confirmed only after the deadline, yet the focus was answered {outcome:?}"
    );
    assert_eq!(provider.counters().count(category::FOCUS_TIMED_OUT), 1);
}

#[tokio::test(start_paused = true)]
async fn a_focus_requested_while_one_slow_application_is_read_is_answered_within_the_focus_timeout()
{
    // One application with many windows that answers every message, slowly:
    // its one read is a message per attribute of every window, each within
    // the messaging timeout, so the read as a whole has no such bound.
    let (answers, ..) = focuses_behind_an_unstoppable_read(1).await;
    assert!(
        answers[0].is_some() && FOCUS_ANSWER_BUDGET < FOCUS_TIMEOUT,
        "no focus answer within {FOCUS_TIMEOUT:?} while one application was read"
    );
}

/// The editor runs as `first` with one window, quits, and `second` starts
/// under the same process id with another; the workspace reports it, and
/// what is sent after the settle time is returned.
fn relaunched(
    first: RunningApplication,
    second: RunningApplication,
) -> (HazardousSystem, Vec<Outgoing>) {
    let double = WindowSystemDouble::trusted();
    double.launch_application(first);
    double.open(EDITOR, 1, "Plan of the week");
    let system = HazardousSystem::over(&double);
    let (mut provider, clock, _) = started_hazardous(&system);
    double.terminate(EDITOR);
    double.launch_application(second);
    double.open(EDITOR, 9, "Draft");
    provider.note_signals(vec![PlatformSignal::ApplicationsChanged], clock.at(1_000));
    let sent = provider.due_work(clock.at(1_200));
    (system, sent)
}

fn editor_launch(name: &str, launch_identity: u64) -> RunningApplication {
    RunningApplication {
        process_id: EDITOR,
        bundle_identifier: Some(EDITOR_BUNDLE.to_owned()),
        display_name: Some(name.to_owned()),
        launch_identity,
    }
}

#[test]
fn a_reused_process_id_with_a_new_launch_identity_is_observed_afresh_under_its_new_name() {
    let (system, sent) = relaunched(
        editor_launch(EDITOR_NAME, 1),
        editor_launch("Editor Beta", 2),
    );
    let published = added_or_changed(&sent);
    let thing = published_titled(&published, "Draft").expect("published");
    assert_eq!(
        thing.details.application.display_name.as_str(),
        "Editor Beta"
    );
    let hazards = system.hazards();
    assert!(hazards.forget_requests.contains(&EDITOR));
    assert_eq!(
        hazards
            .watch_requests
            .iter()
            .filter(|process_id| **process_id == EDITOR)
            .count(),
        2
    );
}

#[test]
fn a_reused_process_id_with_the_same_launch_identity_and_bundle_is_observed_afresh() {
    // The workspace gives no launch date to an application that Launch
    // Services did not start, so its launch identity is zero every time.
    let (system, _) = relaunched(editor_launch(EDITOR_NAME, 0), editor_launch(EDITOR_NAME, 0));
    let hazards = system.hazards();
    assert!(
        hazards.forget_requests.contains(&EDITOR),
        "the observer of the process that quit is kept for its successor: watched {:?}",
        hazards.watch_requests
    );
}

/// The desk with window 1's title blanked at one second and signalled, with
/// the window's local id.
fn editor_window_blanked_at_one_second() -> (
    WindowSystemDouble,
    WindowProvider<WindowSystemDouble>,
    TestClock,
    String,
) {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    let window = local_id_titled(&snapshot, "Plan of the week");
    double.retitle(1, None);
    provider.note_signals(
        vec![PlatformSignal::WindowsChanged(EDITOR)],
        clock.at(1_000),
    );
    (double, provider, clock, window)
}

/// Blanks window 1's title at one second, signals, and reads after the
/// settle time, then restores it after `blank_for`, collecting what is sent
/// until two intervals later.
fn blank_for(blank_for: u64) -> (Vec<ChangeSummary>, String) {
    let (double, mut provider, clock, window) = editor_window_blanked_at_one_second();
    let mut sent = Vec::new();
    let restore_at = 1_000 + blank_for;
    let mut at = 1_100;
    let mut restored = false;
    while at <= restore_at + 2_000 {
        if !restored && at >= restore_at {
            double.retitle(1, Some("Plan of the week"));
            provider.note_signals(vec![PlatformSignal::WindowsChanged(EDITOR)], clock.at(at));
            restored = true;
        }
        sent.extend(provider.due_work(clock.at(at)));
        at += 50;
    }
    let for_window = changes_for(&sent, &window);
    (for_window, window)
}

#[test]
fn a_title_blank_for_less_than_the_interval_publishes_nothing() {
    let (changes, _) = blank_for(950);
    assert!(changes.is_empty(), "{changes:?}");
}

#[test]
fn a_title_blank_for_longer_than_the_interval_is_removed_once_then_added_back_under_its_id() {
    let (changes, window) = blank_for(1_500);
    assert_eq!(
        changes,
        vec![
            ChangeSummary::Removed {
                local_id: window.clone()
            },
            ChangeSummary::Added {
                local_id: window,
                title: "Plan of the week".to_owned()
            },
        ]
    );
}

#[test]
fn a_window_closed_while_its_removal_is_held_is_removed_exactly_once() {
    let (double, mut provider, clock, window) = editor_window_blanked_at_one_second();
    let mut sent = provider.due_work(clock.at(1_100));
    double.close(1);
    provider.note_signals(
        vec![PlatformSignal::WindowsChanged(EDITOR)],
        clock.at(1_300),
    );
    sent.extend(provider.due_work(clock.at(1_400)));
    sent.extend(provider.due_work(clock.at(3_000)));
    sent.extend(provider.due_work(clock.at(15_000)));
    let removals = changes_in(&sent)
        .into_iter()
        .filter(
            |change| matches!(change, ChangeSummary::Removed { local_id } if *local_id == window),
        )
        .count();
    assert_eq!(removals, 1);
}

#[test]
fn a_title_blanked_then_set_to_a_new_one_inside_the_interval_is_one_change_and_no_removal() {
    let (double, mut provider, clock, window) = editor_window_blanked_at_one_second();
    let mut sent = Vec::new();
    sent.extend(provider.due_work(clock.at(1_100)));
    double.retitle(1, Some("Plan of next week"));
    provider.note_signals(
        vec![PlatformSignal::WindowsChanged(EDITOR)],
        clock.at(1_400),
    );
    sent.extend(provider.due_work(clock.at(1_500)));
    sent.extend(provider.due_work(clock.at(3_000)));
    let for_window = changes_for(&sent, &window);
    assert_eq!(
        for_window,
        vec![ChangeSummary::Changed {
            local_id: window,
            title: "Plan of next week".to_owned()
        }]
    );
}

fn desk_of_2000_long_titles() -> WindowSystemDouble {
    eight_applications_of_250_windows(7_000, |number| {
        format!("{number} {}", "a long title ".repeat(75))
    })
}

/// Eight applications from `first_process_id`, each with 250 windows, every
/// window numbered and titled by `title`.
fn eight_applications_of_250_windows(
    first_process_id: u32,
    title: impl Fn(u64) -> String,
) -> WindowSystemDouble {
    let double = WindowSystemDouble::trusted();
    for index in 0..8_u32 {
        let process_id = first_process_id + index;
        double.launch(
            process_id,
            &bundle_for(index),
            &format!("Application {index}"),
        );
        for window in 0..250_u64 {
            let number = u64::from(process_id) * 1_000 + window;
            double.open(process_id, number, &title(number));
        }
    }
    double
}

fn snapshot_parts(record: &DoubleRecord) -> Vec<bool> {
    from_snapshots(record, |params| params.last)
}

#[tokio::test(start_paused = true)]
async fn a_stop_requested_during_a_snapshot_finishes_the_snapshot_then_says_goodbye() {
    let double = desk_of_2000_long_titles();
    let system = HazardousSystem::over(&double);
    let scratch = ScratchDirectory::new();
    let daemon = DaemonDouble::listen(scratch.path(), HelloAnswer::Welcome).expect("binds");
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let running = start_session_until(
        &system,
        daemon.endpoint().clone(),
        ProviderTimings::STANDARD,
        async move {
            let _ = stopped.await;
        },
    );
    daemon
        .wait_for("the snapshot's first part", |record| {
            !snapshot_parts(record).is_empty()
        })
        .await;
    let parts_when_stopped = snapshot_parts(&daemon.record());
    let _ = stop.send(());
    let session_end = within_backstop("the session to end", running.session)
        .await
        .expect("the session task ends");
    daemon
        .wait_for("the connection to end", |record| record.connection_ended)
        .await;
    let record = daemon.record();
    let lines: Vec<String> = record
        .observed
        .iter()
        .map(|observed| match observed {
            ObservedLine::Message(ProtocolMessage::Notification(Notification::Goodbye {
                ..
            })) => "goodbye".to_owned(),
            ObservedLine::Message(ProtocolMessage::Notification(
                Notification::ProviderSnapshot { params, .. },
            )) => format!("snapshot last {}", params.last),
            _ => "other".to_owned(),
        })
        .collect();
    let last_part = lines.iter().position(|line| line == "snapshot last true");
    let goodbye = lines.iter().position(|line| line == "goodbye");
    assert!(
        parts_when_stopped.len() < snapshot_parts(&record).len()
            || parts_when_stopped.contains(&true),
        "the stop came during the snapshot"
    );
    assert_eq!(session_end, SessionEnd::Terminated);
    assert!(
        matches!((last_part, goodbye), (Some(last), Some(bye)) if last < bye),
        "{lines:?}"
    );
    double
        .wait_for("the logic to stop with the session", |state| {
            state.driver_ended
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn a_full_outgoing_queue_ends_the_session_counted_and_a_new_session_starts_clean() {
    let scratch = ScratchDirectory::new();
    let (double, system, running) = session_with_a_stalled_daemon(&scratch);
    assert!(
        retitle_until_the_driver_returns(&double, 200).await,
        "the provider still waits for room"
    );
    let session_end = within_backstop(
        "the session to end with the logic, even mid write",
        running.session,
    )
    .await
    .expect("the session task ends");
    assert_eq!(session_end, SessionEnd::EngineStopped);
    let lines = double.inspect(|state| state.lines.clone());
    assert!(
        lines
            .iter()
            .any(|line| line.contains(category::OUTGOING_QUEUE_FULL)),
        "{lines:?}"
    );
    // As launchd would: a fresh provider over the same desktop, to a daemon
    // that reads.
    let fresh_scratch = ScratchDirectory::new();
    let (daemon, restarted, snapshot) =
        welcomed(&system, &fresh_scratch, ProviderTimings::STANDARD).await;
    restarted.session.abort();
    drop(daemon);
    assert_eq!(snapshot.len(), 200);
}

#[tokio::test(start_paused = true)]
async fn a_daemon_that_pauses_reading_for_three_seconds_does_not_end_the_session() {
    let double = desk_with_three_windows();
    let system = HazardousSystem::over(&double);
    let scratch = ScratchDirectory::new();
    let socket_path = scratch.path().join("paused.sock");
    let listener = UnixListener::bind(&socket_path).expect("binds");
    let (resume, resumed) = tokio::sync::oneshot::channel::<()>();
    let (line_sender, mut lines_read) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(welcome_then_pause_reading(
        listener,
        async move {
            let _ = resumed.await;
        },
        line_sender,
    ));
    let endpoint = DaemonEndpoint::at_socket_path(socket_path).expect("a short path");
    let running = start_session(&system, endpoint, ProviderTimings::STANDARD);
    // A retitle each 50 ms of the provider's time, through the pause and a
    // second past it.
    let mut resume = Some(resume);
    for round in 0..80_u64 {
        assert!(
            double.wait_until_idle().await,
            "the session ended {} ms into the pause",
            round * 50
        );
        if round == 60 {
            running.daemon_time.advance(Duration::from_secs(3)).await;
            let _ = resume.take().map(|resume| resume.send(()));
        }
        double.retitle(1 + round % 3, Some(&format!("Retitled {round}")));
        double.signal(PlatformSignal::WindowsChanged(if round % 3 == 2 {
            fixtures::CHAT
        } else {
            EDITOR
        }));
        assert!(double.wait_until_idle().await, "the provider goes on");
        double.advance(Duration::from_millis(50));
    }
    // The last read, then what the coalescing interval still holds.
    for _ in 0..3 {
        assert!(double.run_to_next_deadline().await, "the provider goes on");
    }
    within_backstop("the last title to be read by the daemon", async {
        while let Some(line) = lines_read.recv().await {
            if line.contains("Retitled 79") {
                return;
            }
        }
        panic!("the connection ended before the last title");
    })
    .await;
    assert!(
        double.wait_until_idle().await && !running.session.is_finished(),
        "a three second pause ended the session"
    );
    running.session.abort();
}

// Third retest (test-T7, 13 December 2026): the claim between session and
// logic, a read given up again and again, and applications with no launch
// identity.

/// Focus responses the daemon double received, of any outcome.
fn focus_responses(record: &DoubleRecord) -> usize {
    record
        .observed
        .iter()
        .filter(|observed| {
            matches!(
                observed,
                ObservedLine::Message(ProtocolMessage::Response(_))
            )
        })
        .count()
}

/// A welcomed session in which one application launches whose read takes
/// longer than a focus may and cannot be given up, then `count` focuses of a
/// published window asked together while it is read. Returns the answers,
/// the daemon's record after the provider has come back from the read and
/// gone through every request, the system and the logic's lines.
async fn focuses_behind_an_unstoppable_read(
    count: usize,
) -> (Vec<FocusAnswer>, DoubleRecord, HazardousSystem, Vec<String>) {
    let desk = launching_desk(1, Duration::from_millis(800)).await;
    let asked =
        ask_many_and_see_them_handed_over(&desk.double, &desk.daemon, &desk.target, count).await;
    // The read is still held when each request falls due.
    desk.double.advance(FOCUS_ANSWER_BUDGET);
    let answers = answers_to(asked).await;
    desk.double.let_reads_go();
    assert!(desk.double.wait_until_idle().await, "the provider goes on");
    // A last focus, answered after anything more said of the others.
    let last = ask_many(&desk.daemon, &desk.target, 1);
    assert!(
        matches!(
            answers_to(last).await[..],
            [Some((FocusOutcome::Focused, _))]
        ),
        "the provider takes focuses again"
    );
    desk.running.session.abort();
    let lines = desk.double.inspect(|state| state.lines.clone());
    (answers, desk.daemon.record(), desk.system, lines)
}

#[tokio::test(start_paused = true)]
async fn a_focus_the_session_answered_timed_out_is_answered_once_and_never_performed() {
    let (answers, record, system, lines) = focuses_behind_an_unstoppable_read(1).await;
    let raises = system.hazards().raises.len();
    assert!(timed_out(answers[0].as_ref()), "{answers:?}");
    assert_eq!(
        (focus_responses(&record), raises),
        (2, 1),
        "a focus answered timed_out at its deadline was answered again or performed, beside the one asked last"
    );
    assert!(
        lines
            .iter()
            .any(|line| line.contains(category::FOCUS_TIMED_OUT)),
        "the logic did not count the focus the session answered: {lines:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn many_focuses_behind_an_unstoppable_read_are_each_answered_once_by_the_deadline() {
    // As many as the daemon keeps outstanding for one session (16, section
    // 8), which is as many as the queue holds.
    let asked = FOCUS_QUEUE_BOUND;
    assert_eq!(asked, 16);
    let (answers, record, system, _) = focuses_behind_an_unstoppable_read(asked).await;
    let timed = answers
        .iter()
        .filter(|answer| timed_out(answer.as_ref()))
        .count();
    let raises = system.hazards().raises.len();
    assert_eq!(
        (timed, focus_responses(&record), raises),
        (asked, asked + 1, 1),
        "(timed out, responses, raises), the last two with the one asked last: {answers:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_focus_the_logic_claimed_and_took_past_the_deadline_is_answered_once() {
    // The logic claims at once and its steps run long: the session must not
    // also answer it timed_out at the deadline.
    let FocusDesk {
        system,
        daemon,
        running,
        target,
        _scratch,
        ..
    } = focus_desk().await;
    system.hazards().raise_takes = Duration::from_millis(1_900);
    let first = answers_to(ask_many(&daemon, &target, 1)).await;
    assert!(timed_out(first[0].as_ref()), "{first:?}");
    // The session answers in order, so a second answer to the first would
    // come before the answer to another focus.
    system.hazards().raise_takes = Duration::ZERO;
    let second = answers_to(ask_many(&daemon, &target, 1)).await;
    running.session.abort();
    assert_eq!(
        focus_responses(&daemon.record()),
        2,
        "a claimed focus was answered twice: {first:?}, then {second:?}"
    );
}

/// An editor whose every window takes 50 ms to read, with twenty windows,
/// and a chat application after it with one; both change, and each pass of
/// due work is interrupted by a focus after `messages_before_focus`
/// questions. Returns whether the chat's new window was ever published in
/// `passes` passes, with the reads given up.
fn starved_by_focuses(messages_before_focus: Option<usize>, passes: u64) -> (bool, usize) {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    for window in 1..=20 {
        double.open(EDITOR, window, &format!("Chapter {window}"));
    }
    double.launch(fixtures::CHAT, CHAT_BUNDLE, CHAT_NAME);
    double.open(fixtures::CHAT, 30, "General channel");
    let system = HazardousSystem::over(&double);
    let (mut provider, clock, _) = started_hazardous(&system);
    system
        .hazards()
        .per_window
        .insert(EDITOR, Duration::from_millis(50));
    double.retitle(1, Some("Chapter one, revised"));
    double.open(fixtures::CHAT, 31, "Release planning");
    provider.note_signals(
        vec![
            PlatformSignal::WindowsChanged(EDITOR),
            PlatformSignal::WindowsChanged(fixtures::CHAT),
        ],
        clock.at(1_000),
    );
    let mut published = false;
    for pass in 0..passes {
        let mut asked = 0;
        let mut interrupted = || {
            asked += 1;
            messages_before_focus.is_some_and(|before| asked > before)
        };
        let sent = provider.due_work_until(clock.at(1_200 + pass * 300), &mut interrupted);
        published |= published_titled(&added_or_changed(&sent), "Release planning").is_some();
    }
    let given_up = system.hazards().given_up.len();
    (published, given_up)
}

#[test]
fn a_slow_application_read_without_focuses_publishes_the_next_application_s_window() {
    let (published, given_up) = starved_by_focuses(None, 5);
    assert!(published && given_up == 0, "{published} {given_up}");
}

#[test]
fn a_stream_of_focuses_does_not_starve_the_applications_read_after_a_slow_one() {
    // A focus about every 300 ms, as a person clicking through the panel
    // would ask, over the twelve seconds before the next resync.
    let (published, given_up) = starved_by_focuses(Some(5), 40);
    assert!(
        published,
        "the chat's new window was never published: the editor's read was given up {given_up} times and read first again each time"
    );
}

/// The editor, with no launch identity, has two windows; ten other
/// applications launch and quit one after another, each a change of the
/// list. Returns the editor's windows' changes and the system.
fn list_changes_beside_an_undated_application(
    editor_hung: bool,
) -> (Vec<ChangeSummary>, HazardousSystem) {
    let double = WindowSystemDouble::trusted();
    double.launch_application(editor_launch(EDITOR_NAME, 0));
    double.open(EDITOR, 1, "Plan of the week");
    double.open(EDITOR, 2, "Shopping list");
    let system = HazardousSystem::over(&double);
    let (mut provider, clock, snapshot) = started_hazardous(&system);
    if editor_hung {
        let mut hazards = system.hazards();
        hazards.hung.insert(EDITOR);
        hazards.hang = Duration::from_millis(1);
    }
    let mut sent = Vec::new();
    for round in 0..10_u32 {
        let at = 1_000 + u64::from(round) * 2_000;
        let process_id = 7_000 + round;
        double.launch(process_id, &bundle_for(round), "Passing");
        provider.note_signals(vec![PlatformSignal::ApplicationsChanged], clock.at(at));
        sent.extend(provider.due_work(clock.at(at + 200)));
        double.terminate(process_id);
        provider.note_signals(
            vec![PlatformSignal::ApplicationsChanged],
            clock.at(at + 1_000),
        );
        sent.extend(provider.due_work(clock.at(at + 1_200)));
    }
    sent.extend(provider.due_work(clock.at(22_000)));
    let mut changes = Vec::new();
    for title in ["Plan of the week", "Shopping list"] {
        changes.extend(changes_for(&sent, &local_id_titled(&snapshot, title)));
    }
    (changes, system)
}

#[test]
fn an_application_with_no_launch_identity_keeps_its_windows_steady_through_list_changes() {
    let (changes, system) = list_changes_beside_an_undated_application(false);
    let watched = system
        .hazards()
        .watch_requests
        .iter()
        .filter(|process_id| **process_id == EDITOR)
        .count();
    assert!(
        changes.is_empty(),
        "{changes:?} after re-observing the editor {watched} times"
    );
}

#[test]
fn a_hung_application_with_no_launch_identity_keeps_its_windows_through_list_changes() {
    let (changes, _) = list_changes_beside_an_undated_application(true);
    assert!(changes.is_empty(), "{changes:?}");
}

// Fourth retest (test-T7, 13 December 2026): the read queue, the bound on
// reads given up, and dropped requests.

/// The first slow application's process id; the others follow it.
const FIRST_SLOW: ProcessIdentifier = 300;

/// `count` applications of twenty windows, each window taking 5 ms to read,
/// and the chat application after them with one window, started.
struct SlowDesk {
    double: WindowSystemDouble,
    system: HazardousSystem,
    provider: WindowProvider<HazardousSystem>,
    clock: TestClock,
}

impl SlowDesk {
    fn new(count: u32) -> Self {
        let double = WindowSystemDouble::trusted();
        for index in 0..count {
            let process_id = FIRST_SLOW + index;
            double.launch(process_id, &bundle_for(index), &format!("Slow {index}"));
            for window in 1..=20 {
                double.open(
                    process_id,
                    u64::from(process_id) * 100 + window,
                    &format!("Slow {index} window {window}"),
                );
            }
        }
        double.launch(fixtures::CHAT, CHAT_BUNDLE, CHAT_NAME);
        double.open(fixtures::CHAT, 30, "General channel");
        let system = HazardousSystem::over(&double);
        let (provider, clock, _) = started_hazardous(&system);
        for index in 0..count {
            system
                .hazards()
                .per_window
                .insert(FIRST_SLOW + index, Duration::from_millis(5));
        }
        Self {
            double,
            system,
            provider,
            clock,
        }
    }

    /// Opens a window titled `title` in the application and reports it.
    fn open_new(
        &mut self,
        process_id: ProcessIdentifier,
        window: DoubleWindow,
        title: &str,
        at: u64,
    ) {
        self.double.open(process_id, window, title);
        self.provider.note_signals(
            vec![PlatformSignal::WindowsChanged(process_id)],
            self.clock.at(at),
        );
    }

    /// One pass of due work at `at`, a focus arriving after `before` of the
    /// logic's questions, or none.
    fn pass(&mut self, at: u64, before: Option<usize>) -> Vec<Outgoing> {
        let mut asked = 0;
        let mut interrupted = || {
            asked += 1;
            before.is_some_and(|before| asked > before)
        };
        self.provider
            .due_work_until(self.clock.at(at), &mut interrupted)
    }

    fn given_up(&self, process_id: ProcessIdentifier) -> usize {
        self.system
            .hazards()
            .given_up
            .iter()
            .filter(|given_up| **given_up == process_id)
            .count()
    }

    fn reads_of(&self, process_id: ProcessIdentifier) -> usize {
        self.double
            .reads()
            .iter()
            .filter(|read| **read == process_id)
            .count()
    }
}

/// Passes `a` focus every pass would give, until every title is published
/// or `passes` run out; the pass each was first published in.
fn passes_until_published(
    desk: &mut SlowDesk,
    titles: &[String],
    first_at: u64,
    passes: u64,
) -> BTreeMap<String, u64> {
    let mut published = BTreeMap::new();
    for pass in 0..passes {
        let sent = desk.pass(first_at + pass * 300, Some(5));
        let things = added_or_changed(&sent);
        for title in titles {
            if published_titled(&things, title).is_some() {
                published.entry(title.clone()).or_insert(pass);
            }
        }
        if published.len() == titles.len() {
            break;
        }
    }
    published
}

/// Three slow applications and the chat, each with a new window, under a
/// focus every pass.
fn three_slow_with_new_windows() -> (SlowDesk, Vec<String>, BTreeMap<String, u64>) {
    let mut desk = SlowDesk::new(3);
    let mut titles = Vec::new();
    for index in 0..3 {
        let title = format!("News {index}");
        desk.open_new(FIRST_SLOW + index, 9_000 + u64::from(index), &title, 1_000);
        titles.push(title);
    }
    desk.open_new(fixtures::CHAT, 31, "Release planning", 1_000);
    titles.push("Release planning".to_owned());
    let published = passes_until_published(&mut desk, &titles, 1_200, 30);
    (desk, titles, published)
}

#[test]
fn several_slow_applications_under_a_focus_stream_each_finish_within_a_bounded_number_of_passes() {
    let (desk, titles, published) = three_slow_with_new_windows();
    let waiting = u64::try_from(titles.len()).expect("a few");
    let bound = (u64::from(READS_GIVEN_UP_BEFORE_FINISHING) + 1) * waiting + 1;
    let given_up: Vec<usize> = (0..3)
        .map(|index| desk.given_up(FIRST_SLOW + index))
        .collect();
    assert!(
        published.len() == titles.len() && published.values().all(|pass| *pass < bound),
        "published by pass {published:?} (bound {bound}), reads given up {given_up:?}"
    );
    assert!(
        given_up
            .iter()
            .all(|count| *count <= usize::try_from(READS_GIVEN_UP_BEFORE_FINISHING).expect("small")),
        "{given_up:?}"
    );
}

#[test]
fn a_completed_read_resets_the_count_so_the_next_read_can_be_given_up_again() {
    let (mut desk, _, _) = three_slow_with_new_windows();
    let before = desk.given_up(FIRST_SLOW);
    desk.open_new(FIRST_SLOW, 9_100, "Later news", 11_000);
    desk.pass(11_200, Some(5));
    assert_eq!(
        desk.given_up(FIRST_SLOW),
        before + 1,
        "the read after a completed one ran to its end with a focus waiting"
    );
}

#[test]
fn a_relaunch_under_the_same_process_id_starts_its_count_afresh() {
    let mut desk = SlowDesk::new(2);
    desk.open_new(FIRST_SLOW, 9_000, "News 0", 1_000);
    desk.pass(1_200, Some(5));
    desk.pass(1_500, Some(5));
    // Given up as often as allowed: its next read would run to its end.
    let given_up_before = desk.given_up(FIRST_SLOW);
    desk.double.terminate(FIRST_SLOW);
    desk.double
        .launch(FIRST_SLOW, &bundle_for(7), "Slow relaunched");
    for window in 1..=20 {
        desk.double
            .open(FIRST_SLOW, 50_000 + window, &format!("Relaunched {window}"));
    }
    desk.provider.note_signals(
        vec![PlatformSignal::ApplicationsChanged],
        desk.clock.at(2_000),
    );
    for pass in 0..2 {
        desk.pass(2_200 + pass * 300, Some(5));
    }
    assert!(
        given_up_before == usize::try_from(READS_GIVEN_UP_BEFORE_FINISHING).expect("small")
            && desk.given_up(FIRST_SLOW) > given_up_before,
        "the relaunched application's first read ran to its end with a focus waiting: given up {given_up_before} then {}",
        desk.given_up(FIRST_SLOW)
    );
}

#[test]
fn an_application_that_falls_due_again_while_queued_is_read_once() {
    let mut desk = SlowDesk::new(2);
    desk.open_new(FIRST_SLOW, 9_000, "News 0", 1_000);
    desk.open_new(FIRST_SLOW + 1, 9_001, "News 1", 1_000);
    desk.pass(1_200, Some(5));
    assert_eq!(desk.given_up(FIRST_SLOW), 1);
    for repeat in 0..5_u64 {
        desk.provider.note_signals(
            vec![
                PlatformSignal::WindowsChanged(FIRST_SLOW),
                PlatformSignal::WindowsChanged(FIRST_SLOW + 1),
            ],
            desk.clock.at(1_300 + repeat * 10),
        );
    }
    let before = (desk.reads_of(FIRST_SLOW), desk.reads_of(FIRST_SLOW + 1));
    desk.pass(1_600, None);
    let after = (desk.reads_of(FIRST_SLOW), desk.reads_of(FIRST_SLOW + 1));
    assert_eq!(
        (after.0 - before.0, after.1 - before.1),
        (1, 1),
        "reads in one uninterrupted pass after repeated signals"
    );
}

#[tokio::test(start_paused = true)]
async fn focuses_waiting_behind_a_read_that_runs_to_its_end_are_answered_timed_out_once_and_never_performed()
 {
    let FocusDesk {
        double,
        system,
        daemon,
        running,
        target,
        _scratch,
    } = focus_desk().await;
    // Thirty windows at 100 ms each: three seconds a read.
    system
        .hazards()
        .per_window
        .insert(FIRST_SLOW, Duration::from_millis(100));
    double.launch(FIRST_SLOW, &bundle_for(0), "Slow 0");
    for window in 1..=30 {
        double.open(
            FIRST_SLOW,
            30_000 + window,
            &format!("Slow window {window}"),
        );
    }
    double
        .hold_the_read_after(PlatformSignal::ApplicationsChanged)
        .await;
    let mut answers = Vec::new();
    // Two focuses each give the read up; the third read runs to its end.
    for _ in 0..2 {
        let begun = double.inspect(|state| state.reads_begun);
        let asked = ask_many_and_see_them_handed_over(&double, &daemon, &target, 1).await;
        double.change(|state| state.reads_held_but_for = Some(1));
        answers.extend(answers_to(asked).await);
        double
            .wait_for("the read given up to begin again", |state| {
                state.reads_begun > begun
            })
            .await;
    }
    let asked = ask_many_and_see_them_handed_over(&double, &daemon, &target, 3).await;
    // The third read is under way when the three fall due.
    double.advance(FOCUS_ANSWER_BUDGET);
    answers.extend(answers_to(asked).await);
    double.let_reads_go();
    assert!(double.wait_until_idle().await, "the provider goes on");
    let record = daemon.record();
    running.session.abort();
    let hazards = system.hazards();
    let focused = answers
        .iter()
        .filter(|answer| matches!(answer, Some((FocusOutcome::Focused, _))))
        .count();
    let timed = answers
        .iter()
        .filter(|answer| timed_out(answer.as_ref()))
        .count();
    assert_eq!(
        (
            hazards.given_up.len(),
            focused,
            timed,
            focus_responses(&record),
            hazards.raises.len()
        ),
        (2, 2, 3, 5, 2),
        "(reads given up, focused, timed out, responses, raises): {answers:?}"
    );
}

/// The dropped focus requests as last counted in the lines.
fn dropped_in(lines: &[String]) -> Option<usize> {
    lines
        .iter()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|line| line["counts"][category::FOCUS_REQUESTS_DROPPED].as_u64())
        .filter_map(|dropped| usize::try_from(dropped).ok())
        .max()
}

#[tokio::test(start_paused = true)]
async fn a_burst_dropped_by_the_client_is_logged_with_its_count_and_no_text() {
    let asked = 120;
    let desk = launching_desk(1, Duration::from_millis(2_600)).await;
    let requests = ask_many(&desk.daemon, &desk.target, asked);
    // Every request is either answered or counted as dropped, in the end.
    // Whichever is told last, the daemon or the double, sees them all.
    let accounted_for = |record: &DoubleRecord, lines: &[String]| {
        focus_responses(record) + dropped_in(lines).unwrap_or(0) >= asked
    };
    desk.double.let_reads_go();
    tokio::select! {
        () = desk.daemon.wait_for("each request to be answered or dropped", |record| {
            let lines = desk.double.inspect(|state| state.lines.clone());
            accounted_for(record, &lines)
        }) => {}
        () = desk.double.wait_for("each request to be answered or dropped", |state| {
            accounted_for(&desk.daemon.record(), &state.lines)
        }) => {}
    }
    for request in requests {
        request.abort();
    }
    desk.running.session.abort();
    let record = desk.daemon.record();
    let lines = desk.double.inspect(|state| state.lines.clone());
    let unanswered = asked - focus_responses(&record);
    assert!(unanswered > 0, "nothing was dropped");
    assert_eq!(dropped_in(&lines), Some(unanswered), "{lines:?}");
    let snapshot = snapshot_things(&record);
    let leaked: Vec<&String> = lines
        .iter()
        .filter(|line| {
            snapshot.iter().any(|thing| {
                line.contains(thing.details.title.as_str())
                    || line.contains(thing.local_id.as_str())
            })
        })
        .collect();
    assert!(leaked.is_empty(), "{leaked:?}");
}
