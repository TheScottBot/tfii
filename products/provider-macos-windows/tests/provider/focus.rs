//! Focus (sections 8 and 9): unminimise if needed, activate the application,
//! raise the window, and report a failure, with its reason, whenever the
//! application does not become active. Never a substitute (WR11).

use std::time::{Duration, Instant};

use tfii_client::contract_values::FOCUS_TIMEOUT;
use tfii_protocol::generated::{
    DegradedReason, FocusFailure, FocusOutcome, LocalId, ProvidedThing,
};
use tfii_provider_macos_windows::observability::category;
use tfii_provider_macos_windows::provider_values::{
    FOCUS_ANSWER_BUDGET, MESSAGES_BEFORE_ACTIVATION, ProviderTimings,
};
use tfii_provider_macos_windows::window_provider::WindowProvider;
use tfii_provider_macos_windows::window_system::PlatformSignal;

use crate::fixtures::{
    ChangeSummary, EDITOR, StatusSummary, TestClock, changes_in, desk_with_three_windows,
    local_id_titled, provider_over, started_with_snapshot, statuses_in,
};
use crate::window_system_double::{DoublePermission, FocusStep, WindowSystemDouble};

fn local_id(text: &str) -> LocalId {
    LocalId::try_from(text).expect("a short local id")
}

fn focus_titled(
    provider: &mut WindowProvider<WindowSystemDouble>,
    snapshot: &[ProvidedThing],
    title: &str,
) -> FocusOutcome {
    provider.focus(&local_id(&local_id_titled(snapshot, title)))
}

fn failure_reason(outcome: &FocusOutcome) -> Option<FocusFailure> {
    match outcome {
        FocusOutcome::Failed { reason, .. } => Some(*reason),
        _ => None,
    }
}

#[test]
fn focusing_a_minimised_window_unminimises_raises_then_activates_and_confirms() {
    let double = desk_with_three_windows();
    double.set_minimised(2, true);
    let (mut provider, _, snapshot) = started_with_snapshot(&double);
    let outcome = focus_titled(&mut provider, &snapshot, "Shopping list");
    assert!(matches!(outcome, FocusOutcome::Focused), "{outcome:?}");
    assert_eq!(
        double.focus_steps(),
        vec![
            FocusStep::Unminimised(2),
            FocusStep::Raised(2),
            FocusStep::Activated(EDITOR),
            FocusStep::AwaitedActivation(EDITOR),
        ],
        "the raise proves the window is still there before its application is activated"
    );
    assert!(!double.minimised(2), "the minimised window is restored");
}

#[test]
fn a_focus_with_too_little_time_left_is_answered_timed_out_touching_nothing_and_counted() {
    let double = desk_with_three_windows();
    let (mut provider, _, snapshot) = started_with_snapshot(&double);
    let target = local_id(&local_id_titled(&snapshot, "Plan of the week"));
    let too_soon = Instant::now() + ProviderTimings::STANDARD.focus_start_margin() / 2;
    let outcome = provider.focus_before(&target, too_soon);
    assert_eq!(
        failure_reason(&outcome),
        Some(FocusFailure::TimedOut),
        "{outcome:?}"
    );
    assert!(
        double.focus_steps().is_empty(),
        "{:?}",
        double.focus_steps()
    );
    assert_eq!(provider.counters().count(category::FOCUS_TIMED_OUT), 1);
}

#[test]
fn a_focus_given_its_whole_budget_is_performed() {
    let double = desk_with_three_windows();
    let (mut provider, _, snapshot) = started_with_snapshot(&double);
    let target = local_id(&local_id_titled(&snapshot, "Plan of the week"));
    let outcome = provider.focus_before(&target, Instant::now() + FOCUS_ANSWER_BUDGET);
    assert!(matches!(outcome, FocusOutcome::Focused), "{outcome:?}");
}

#[test]
fn the_focus_budget_leaves_room_inside_the_daemon_s_focus_timeout() {
    assert!(FOCUS_ANSWER_BUDGET < FOCUS_TIMEOUT);
    assert!(ProviderTimings::STANDARD.focus_start_margin() < FOCUS_ANSWER_BUDGET);
}

#[test]
fn the_start_margin_is_every_message_before_activation_at_the_messaging_timeout() {
    let timings = ProviderTimings::STANDARD;
    // Unminimising, the raise action, and making the window main.
    assert_eq!(MESSAGES_BEFORE_ACTIVATION, 3);
    assert_eq!(
        timings.focus_start_margin(),
        timings.messaging_timeout * MESSAGES_BEFORE_ACTIVATION
    );
    assert_eq!(timings.focus_start_margin(), Duration::from_millis(1_200));
    assert_eq!(
        timings.longest_focus(),
        timings.focus_start_margin() + timings.activation_wait
    );
    assert!(timings.longest_focus() < FOCUS_ANSWER_BUDGET);
}

#[test]
fn a_permission_loss_found_by_a_focus_is_reported_degraded_at_once() {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    double.change(|state| state.permission = DoublePermission::StaleGrant);
    let outcome = focus_titled(&mut provider, &snapshot, "Plan of the week");
    assert_eq!(
        failure_reason(&outcome),
        Some(FocusFailure::PermissionMissing),
        "{outcome:?}"
    );
    assert_eq!(
        statuses_in(&provider.due_work(clock.at(10))),
        vec![StatusSummary::Degraded(DegradedReason::PermissionMissing)]
    );
}

#[test]
fn a_window_that_is_not_minimised_is_raised_and_activated_without_unminimising() {
    let double = desk_with_three_windows();
    let (mut provider, _, snapshot) = started_with_snapshot(&double);
    let outcome = focus_titled(&mut provider, &snapshot, "Plan of the week");
    assert!(matches!(outcome, FocusOutcome::Focused), "{outcome:?}");
    assert_eq!(
        double.focus_steps(),
        vec![
            FocusStep::Raised(1),
            FocusStep::Activated(EDITOR),
            FocusStep::AwaitedActivation(EDITOR),
        ]
    );
}

#[test]
fn a_raise_whose_application_does_not_become_active_is_a_failed_focus_with_that_reason() {
    let double = desk_with_three_windows();
    double.change(|state| state.never_activate.insert(EDITOR));
    let (mut provider, _, snapshot) = started_with_snapshot(&double);
    let outcome = focus_titled(&mut provider, &snapshot, "Plan of the week");
    assert_eq!(
        failure_reason(&outcome),
        Some(FocusFailure::ApplicationNotActivated),
        "{outcome:?}"
    );
}

#[test]
fn a_local_id_never_published_is_not_found_and_nothing_is_touched() {
    let double = desk_with_three_windows();
    let mut provider = provider_over(&double);
    let _ = provider.start(TestClock::new().at(0));
    let outcome = provider.focus(&local_id("window-that-never-was"));
    assert!(matches!(outcome, FocusOutcome::NotFound), "{outcome:?}");
    assert_eq!(double.focus_steps(), vec![]);
}

#[test]
fn a_window_closed_since_it_was_published_is_not_found_and_its_removal_follows() {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    let closed_id = local_id_titled(&snapshot, "Shopping list");
    double.close(2);
    let outcome = provider.focus(&local_id(&closed_id));
    assert!(matches!(outcome, FocusOutcome::NotFound), "{outcome:?}");
    assert!(
        !double
            .focus_steps()
            .iter()
            .any(|step| matches!(step, FocusStep::Raised(_))),
        "no other window is raised in its place"
    );
    assert_eq!(
        changes_in(&provider.due_work(clock.at(1_000))),
        vec![ChangeSummary::Removed {
            local_id: closed_id
        }],
        "the provider rereads the application at once"
    );
}

#[test]
fn a_focus_after_the_permission_is_revoked_fails_with_permission_missing() {
    let double = desk_with_three_windows();
    let (mut provider, _, snapshot) = started_with_snapshot(&double);
    double.change(|state| state.permission = DoublePermission::Missing);
    let outcome = focus_titled(&mut provider, &snapshot, "Plan of the week");
    assert_eq!(
        failure_reason(&outcome),
        Some(FocusFailure::PermissionMissing),
        "{outcome:?}"
    );
}

#[test]
fn a_refused_raise_is_a_failed_focus_never_reported_focused() {
    let double = desk_with_three_windows();
    double.change(|state| state.refuse_raise = true);
    let (mut provider, _, snapshot) = started_with_snapshot(&double);
    let outcome = focus_titled(&mut provider, &snapshot, "Plan of the week");
    assert_eq!(
        failure_reason(&outcome),
        Some(FocusFailure::Other),
        "{outcome:?}"
    );
}

#[test]
fn a_window_of_an_application_that_has_quit_is_not_found() {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    double.terminate(EDITOR);
    let outcome = focus_titled(&mut provider, &snapshot, "Plan of the week");
    assert!(matches!(outcome, FocusOutcome::NotFound), "{outcome:?}");
    provider.note_signals(vec![PlatformSignal::ApplicationsChanged], clock.at(10));
    assert_eq!(changes_in(&provider.due_work(clock.at(200))).len(), 2);
}
