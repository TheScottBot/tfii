//! Degraded status (section 9): a missing Accessibility permission is
//! reported as degraded with that reason, never a silent failure (datum
//! 0.15), and the provider recovers on its own once the permission is given.

use tfii_protocol::generated::{DegradedReason, ProviderStatus};
use tfii_provider_macos_windows::observability::{
    ProviderCounters, category, start_failed_line, started_line, status_line,
};
use tfii_provider_macos_windows::window_provider::Outgoing;

use crate::fixtures::{
    EDITOR, EDITOR_BUNDLE, StatusSummary, TestClock, desk_with_three_windows, editor_signalled,
    provider_over, snapshot_in, started_over, statuses_in, titles_of,
};
use crate::window_system_double::DoublePermission;

const RESYNC_MILLISECONDS: u64 = 15_000;

/// Degraded for the missing permission, with a snapshot still sent, empty,
/// so the session is complete.
fn assert_degraded_with_an_empty_snapshot(started: &[Outgoing]) {
    assert_eq!(
        statuses_in(started),
        vec![StatusSummary::Degraded(DegradedReason::PermissionMissing)]
    );
    assert_eq!(snapshot_in(started).map(|things| things.len()), Some(0));
}

#[test]
fn without_the_permission_the_provider_reports_permission_missing_and_publishes_nothing() {
    let double = desk_with_three_windows();
    double.change(|state| state.permission = DoublePermission::Missing);
    let (_provider, _, started) = started_over(&double);
    assert_degraded_with_an_empty_snapshot(&started);
}

#[test]
fn with_the_permission_the_first_status_is_healthy() {
    let double = desk_with_three_windows();
    let (_provider, _, started) = started_over(&double);
    assert_eq!(statuses_in(&started), vec![StatusSummary::Healthy]);
}

#[test]
fn a_permission_granted_later_turns_healthy_and_publishes_every_window_at_the_next_resync() {
    let double = desk_with_three_windows();
    double.change(|state| state.permission = DoublePermission::Missing);
    let (mut provider, clock, _) = started_over(&double);
    double.change(|state| state.permission = DoublePermission::Granted);
    let resynced = provider.due_work(clock.at(RESYNC_MILLISECONDS));
    assert_eq!(statuses_in(&resynced), vec![StatusSummary::Healthy]);
    assert_eq!(
        titles_of(&snapshot_in(&resynced).expect("a full snapshot once healthy")),
        vec!["Plan of the week", "Shopping list", "General channel"]
    );
    assert!(double.inspect(|state| state.watched.contains(&EDITOR)));
}

#[test]
fn a_revoked_permission_turns_degraded_and_withdraws_every_window() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    double.change(|state| state.permission = DoublePermission::Missing);
    let resynced = provider.due_work(clock.at(RESYNC_MILLISECONDS));
    assert_eq!(
        statuses_in(&resynced),
        vec![StatusSummary::Degraded(DegradedReason::PermissionMissing)]
    );
    assert_eq!(
        snapshot_in(&resynced).map(|things| things.len()),
        Some(0),
        "a window the provider can no longer read is not vouched for"
    );
}

#[test]
fn reads_refused_while_the_process_reports_itself_trusted_are_degraded_too() {
    let double = desk_with_three_windows();
    double.change(|state| state.permission = DoublePermission::StaleGrant);
    let (_provider, _, started) = started_over(&double);
    assert_degraded_with_an_empty_snapshot(&started);
}

#[test]
fn a_refusal_noticed_on_a_signalled_read_turns_degraded_at_once() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    double.change(|state| state.permission = DoublePermission::Missing);
    editor_signalled(&mut provider, clock.at(1_000));
    let after = provider.due_work(clock.at(1_100));
    assert_eq!(
        statuses_in(&after),
        vec![StatusSummary::Degraded(DegradedReason::PermissionMissing)]
    );
}

#[test]
fn a_status_is_sent_only_when_it_changes() {
    let double = desk_with_three_windows();
    double.change(|state| state.permission = DoublePermission::Missing);
    let (mut provider, clock, _) = started_over(&double);
    let later = provider.due_work(clock.at(RESYNC_MILLISECONDS));
    let much_later = provider.due_work(clock.at(2 * RESYNC_MILLISECONDS));
    assert_eq!(statuses_in(&later), vec![]);
    assert_eq!(statuses_in(&much_later), vec![]);
}

#[test]
fn the_degraded_status_is_written_as_a_structured_line_naming_the_reason() {
    let line = status_line(&ProviderStatus::Degraded {
        detail: None,
        reason: DegradedReason::PermissionMissing,
    });
    let parsed: serde_json::Value = serde_json::from_str(&line).expect("a JSON line");
    assert_eq!(parsed["event"], "provider_status");
    assert_eq!(parsed["state"], "degraded");
    assert_eq!(parsed["reason"], "permission_missing");
    let started: serde_json::Value =
        serde_json::from_str(&started_line(false)).expect("a JSON line");
    assert_eq!(started["accessibility_trusted"], false);
}

#[test]
fn no_line_names_a_title_or_an_application() {
    let double = desk_with_three_windows();
    let mut provider = provider_over(&double);
    let _ = provider.start(TestClock::new().at(0));
    let counts_line = provider.counters().line();
    for private in ["Plan of the week", "Shopping list", EDITOR_BUNDLE] {
        assert!(!counts_line.contains(private), "{counts_line}");
    }
    assert!(
        ProviderCounters::default()
            .line()
            .contains("provider_counts")
    );
}

#[test]
fn a_resync_alone_does_not_count_as_a_change_worth_a_line() {
    let mut earlier = ProviderCounters::default();
    earlier.add(category::RESYNCS);
    let mut later = earlier.clone();
    later.add(category::RESYNCS);
    assert!(!later.changed_apart_from(&earlier, &category::ROUTINE));
    later.add(category::READ_UNRESPONSIVE);
    assert!(later.changed_apart_from(&earlier, &category::ROUTINE));
}

#[test]
fn a_provider_that_cannot_start_says_why_in_a_structured_line() {
    let parsed: serde_json::Value =
        serde_json::from_str(&start_failed_line("endpoint_unknown")).expect("a JSON line");
    assert_eq!(parsed["event"], "provider_start_failed");
    assert_eq!(parsed["reason"], "endpoint_unknown");
}
