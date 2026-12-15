//! Focus (sections 8 and 9, specification revision 27): restore a minimised
//! window, ask for the foreground, then confirm by looking that the window,
//! or a window it owns, is in front and the window is not minimised. A foreground change Windows refuses, and an elevated target,
//! each fail with that reason; a call that claims success but leaves the
//! window minimised or behind another is a failure too. Never a substitute
//! (WR11).

use std::time::{Duration, Instant};

use tfii_protocol::generated::{FocusFailure, FocusOutcome, LocalId};
use tfii_provider_win32_windows::observability::category;
use tfii_provider_win32_windows::provider_values::{FOCUS_ANSWER_BUDGET, ProviderTimings};
use tfii_provider_win32_windows::window_provider::{FocusProgress, WindowProvider};

use crate::double::{ForegroundAnswer, Win32Double};
use crate::fixtures::{
    CHAT, Moments, assert_none, change_lines, desk_of_three, id_of, snapshot, started,
};

/// A focus driven to its answer as the session drives it, looking again
/// whenever the provider asks, with time passed in rather than slept.
/// Returns the answer and when it came.
fn focus_until_answered(
    provider: &mut WindowProvider<Win32Double>,
    local_id: &LocalId,
    from: Instant,
    deadline: Instant,
) -> (FocusOutcome, Instant) {
    let mut now = from;
    let mut progress = provider.begin_focus(local_id, now, deadline);
    for _ in 0..1_000 {
        match progress {
            FocusProgress::Answered(outcome) => return (outcome, now),
            FocusProgress::LookAgainAt(when) => {
                assert!(when > now, "the provider asks to look again later");
                now = when;
                progress = provider.continue_focus(now);
            }
        }
    }
    panic!("the focus never answered");
}

/// A provider started at moment zero over the desk, the local id of the
/// window titled `title`, and moment 2000, when the focus is asked for.
fn ready_to_focus(
    double: &Win32Double,
    title: &str,
) -> (WindowProvider<Win32Double>, Moments, LocalId, Instant) {
    let (provider, moments, opening) = started(double);
    let local_id = id_of(&snapshot(&opening), title);
    (provider, moments, local_id, moments.after(2_000))
}

/// [`focus_until_answered`] with the session's whole answer budget.
fn focus_within_budget(
    provider: &mut WindowProvider<Win32Double>,
    local_id: &LocalId,
    from: Instant,
) -> (FocusOutcome, Instant) {
    focus_until_answered(provider, local_id, from, from + FOCUS_ANSWER_BUDGET)
}

/// Focuses the window titled `title` on the desk, started at moment zero and
/// focused at moment 2000 with the full answer budget.
fn focus_titled(double: &Win32Double, title: &str) -> (FocusOutcome, Duration) {
    let (mut provider, _, local_id, from) = ready_to_focus(double, title);
    let (outcome, answered) = focus_within_budget(&mut provider, &local_id, from);
    (outcome, answered - from)
}

/// The three windows, with "Lunch thread" in an elevated process, "Garden
/// plan" in front, and Windows refusing to change the foreground.
fn elevated_chat_refused() -> Win32Double {
    let double = desk_of_three();
    double.desk().elevated.insert(CHAT);
    double.desk().foreground = Some(11);
    double.desk().foreground_answer = ForegroundAnswer::Refuse;
    double
}

/// A focus of "Garden plan" that Windows claims to have made while
/// "Lunch thread" stays in front, waiting to look again at the time given.
fn waiting_for_garden_plan(double: &Win32Double) -> (WindowProvider<Win32Double>, Instant) {
    double.desk().foreground = Some(21);
    double.desk().foreground_answer = ForegroundAnswer::ClaimButKeepAnother;
    let (mut provider, _, local_id, from) = ready_to_focus(double, "Garden plan");
    let progress = provider.begin_focus(&local_id, from, from + FOCUS_ANSWER_BUDGET);
    let FocusProgress::LookAgainAt(when) = progress else {
        panic!("still waiting: {progress:?}");
    };
    (provider, when)
}

/// The three windows, with "Lunch thread" in front and Windows refusing to
/// change the foreground.
fn refusing_desk() -> Win32Double {
    let double = desk_of_three();
    double.desk().foreground = Some(21);
    double.desk().foreground_answer = ForegroundAnswer::Refuse;
    double
}

fn reason_of(outcome: &FocusOutcome) -> Option<FocusFailure> {
    match outcome {
        FocusOutcome::Failed { reason, .. } => Some(*reason),
        FocusOutcome::Focused | FocusOutcome::NotFound => None,
    }
}

#[test]
fn a_window_brought_to_the_front_is_focused_at_once_without_a_restore() {
    let double = desk_of_three();
    let (outcome, took) = focus_titled(&double, "Reading list");
    assert!(matches!(outcome, FocusOutcome::Focused), "{outcome:?}");
    assert_eq!(took, Duration::ZERO);
    assert_eq!(double.desk().foreground_requests, [12]);
    assert!(
        double.desk().restored.is_empty(),
        "a window not minimised is not restored"
    );
}

#[test]
fn a_minimised_window_is_restored_then_brought_forward_then_focused() {
    let double = desk_of_three();
    double.change(12, |reading| reading.minimised = true);
    let (outcome, _) = focus_titled(&double, "Reading list");
    assert!(matches!(outcome, FocusOutcome::Focused), "{outcome:?}");
    assert_eq!(double.desk().restored, [12]);
    assert_eq!(double.desk().foreground_requests, [12]);
    assert!(!double.minimised(12));
}

#[test]
fn a_foreground_change_windows_refuses_is_a_failed_focus_with_that_reason() {
    let double = refusing_desk();
    let (mut provider, _, local_id, from) = ready_to_focus(&double, "Garden plan");
    let (outcome, answered) = focus_within_budget(&mut provider, &local_id, from);
    assert_eq!(
        reason_of(&outcome),
        Some(FocusFailure::ForegroundRefused),
        "{outcome:?}"
    );
    assert_eq!(
        answered - from,
        ProviderTimings::STANDARD.focus_confirmation,
        "it waits the confirmation time, then answers"
    );
    assert_eq!(
        provider.counts().get(category::FOREGROUND_REQUEST_REFUSED),
        1
    );
}

#[test]
fn a_foreground_change_that_claims_success_but_leaves_another_window_in_front_fails() {
    let double = desk_of_three();
    double.desk().foreground = Some(21);
    double.desk().foreground_answer = ForegroundAnswer::ClaimButKeepAnother;
    let (outcome, _) = focus_titled(&double, "Garden plan");
    assert_eq!(
        reason_of(&outcome),
        Some(FocusFailure::ForegroundRefused),
        "{outcome:?}"
    );
}

#[test]
fn a_window_in_front_but_still_minimised_is_not_focused() {
    let double = desk_of_three();
    double.change(11, |reading| reading.minimised = true);
    double.desk().restore_ignored = true;
    let (outcome, _) = focus_titled(&double, "Garden plan");
    assert_eq!(
        reason_of(&outcome),
        Some(FocusFailure::ForegroundRefused),
        "{outcome:?}"
    );
    assert_eq!(
        double.desk().foreground,
        Some(11),
        "Windows did bring it forward"
    );
    let FocusOutcome::Failed { detail, .. } = &outcome else {
        unreachable!("a failure");
    };
    assert!(
        detail
            .as_ref()
            .is_some_and(|detail| detail.as_str().contains("minimised")),
        "{detail:?}"
    );
}

#[test]
fn an_elevated_target_that_does_not_come_forward_fails_as_elevated() {
    let double = elevated_chat_refused();
    let (outcome, _) = focus_titled(&double, "Lunch thread");
    assert_eq!(
        reason_of(&outcome),
        Some(FocusFailure::ElevatedTarget),
        "{outcome:?}"
    );
}

#[test]
fn an_elevated_target_that_does_come_forward_is_focused() {
    let double = desk_of_three();
    double.desk().elevated.insert(CHAT);
    let (outcome, _) = focus_titled(&double, "Lunch thread");
    assert!(matches!(outcome, FocusOutcome::Focused), "{outcome:?}");
}

#[test]
fn a_window_that_comes_forward_late_within_the_wait_is_focused() {
    let double = desk_of_three();
    let (mut provider, when) = waiting_for_garden_plan(&double);
    double.desk().foreground = Some(11);
    let progress = provider.continue_focus(when);
    assert!(
        matches!(progress, FocusProgress::Answered(FocusOutcome::Focused)),
        "{progress:?}"
    );
}

#[test]
fn a_local_id_never_published_is_not_found_and_nothing_is_brought_forward() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    let unknown = LocalId::try_from("window-999").expect("short");
    let from = moments.after(2_000);
    let (outcome, _) = focus_within_budget(&mut provider, &unknown, from);
    assert!(matches!(outcome, FocusOutcome::NotFound), "{outcome:?}");
    assert_none(&double.desk().foreground_requests);
}

#[test]
fn a_window_closed_since_it_was_published_is_not_found_and_then_removed() {
    let double = desk_of_three();
    let (mut provider, moments, local_id, from) = ready_to_focus(&double, "Reading list");
    double.close(12);
    let (outcome, _) = focus_within_budget(&mut provider, &local_id, from);
    assert!(matches!(outcome, FocusOutcome::NotFound), "{outcome:?}");
    assert!(
        double.desk().foreground_requests.is_empty(),
        "nothing else comes forward"
    );
    let due = provider.due_work(moments.after(2_200));
    assert_eq!(change_lines(&due), ["removed window-2"]);
}

#[test]
fn a_handle_now_belonging_to_another_process_is_not_found() {
    let double = desk_of_three();
    let (mut provider, _, local_id, from) = ready_to_focus(&double, "Reading list");
    double.change(12, |reading| reading.process_id = CHAT);
    let (outcome, _) = focus_within_budget(&mut provider, &local_id, from);
    assert!(matches!(outcome, FocusOutcome::NotFound), "{outcome:?}");
    assert_none(&double.desk().foreground_requests);
}

#[test]
fn a_focus_with_too_little_time_left_is_timed_out_touching_nothing_and_counted() {
    let double = desk_of_three();
    let (mut provider, _, local_id, from) = ready_to_focus(&double, "Garden plan");
    let (outcome, _) = focus_until_answered(
        &mut provider,
        &local_id,
        from,
        from + Duration::from_millis(10),
    );
    assert_eq!(
        reason_of(&outcome),
        Some(FocusFailure::TimedOut),
        "{outcome:?}"
    );
    assert_none(&double.desk().foreground_requests);
    assert_eq!(provider.counts().get(category::FOCUS_TIMED_OUT), 1);
}

#[test]
fn the_wait_for_confirmation_never_runs_past_the_deadline() {
    let double = refusing_desk();
    let (mut provider, _, local_id, from) = ready_to_focus(&double, "Garden plan");
    let deadline = from + Duration::from_millis(120);
    let (outcome, answered) = focus_until_answered(&mut provider, &local_id, from, deadline);
    assert_eq!(reason_of(&outcome), Some(FocusFailure::ForegroundRefused));
    assert!(answered <= deadline);
}

#[test]
fn the_longest_wait_for_confirmation_fits_inside_the_answer_budget() {
    let timings = ProviderTimings::STANDARD;
    assert!(timings.focus_confirmation + timings.focus_poll < FOCUS_ANSWER_BUDGET);
}

#[test]
fn focus_is_reported_when_the_foreground_is_a_window_the_target_owns() {
    let double = desk_of_three();
    double.desk().foreground = Some(21);
    // A modal dialog over "Garden plan" takes the foreground in its place.
    double.desk().owners.insert(41, 11);
    double.desk().foreground_answer = ForegroundAnswer::FrontInstead(41);
    let (outcome, _) = focus_titled(&double, "Garden plan");
    assert!(matches!(outcome, FocusOutcome::Focused), "{outcome:?}");
}

#[test]
fn a_window_owned_through_another_window_the_target_owns_counts_too() {
    let double = desk_of_three();
    double.desk().foreground = Some(21);
    double.desk().owners.insert(41, 11);
    double.desk().owners.insert(42, 41);
    double.desk().foreground_answer = ForegroundAnswer::FrontInstead(42);
    let (outcome, _) = focus_titled(&double, "Garden plan");
    assert!(matches!(outcome, FocusOutcome::Focused), "{outcome:?}");
}

#[test]
fn a_window_in_front_owned_by_another_window_is_a_refused_focus() {
    let double = desk_of_three();
    double.desk().owners.insert(41, 21);
    double.desk().foreground_answer = ForegroundAnswer::FrontInstead(41);
    let (outcome, _) = focus_titled(&double, "Garden plan");
    assert_eq!(
        reason_of(&outcome),
        Some(FocusFailure::ForegroundRefused),
        "{outcome:?}"
    );
}

#[test]
fn a_handle_given_to_another_process_while_the_focus_waits_is_not_found() {
    let double = desk_of_three();
    let (mut provider, when) = waiting_for_garden_plan(&double);
    // The window closed and its handle went to another process's window,
    // which is now in front.
    double.change(11, |reading| reading.process_id = CHAT);
    double.desk().foreground = Some(11);
    let progress = provider.continue_focus(when);
    assert!(
        matches!(progress, FocusProgress::Answered(FocusOutcome::NotFound)),
        "{progress:?}"
    );
}

#[test]
fn an_elevated_targets_failure_is_told_by_the_mark_read_at_publication() {
    let double = elevated_chat_refused();
    let (mut provider, _, local_id, from) = ready_to_focus(&double, "Lunch thread");
    double.desk().elevation_reads.clear();
    let (outcome, _) = focus_within_budget(&mut provider, &local_id, from);
    assert_eq!(
        reason_of(&outcome),
        Some(FocusFailure::ElevatedTarget),
        "{outcome:?}"
    );
    assert_none(&double.desk().elevation_reads);
}
