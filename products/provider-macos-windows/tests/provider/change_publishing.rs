//! Change publishing (section 9): the observers' signals and application
//! launch and termination publish what changed, a burst of signals becomes
//! one read, and the periodic resync catches what no observer reported.

use std::time::Duration;

use tfii_protocol::generated::ProvidedThing;
use tfii_provider_macos_windows::observability::category;
use tfii_provider_macos_windows::provider_values::ProviderTimings;
use tfii_provider_macos_windows::window_provider::WindowProvider;
use tfii_provider_macos_windows::window_system::{PlatformSignal, RunningApplication};

use crate::fixtures::{
    CHAT, ChangeSummary, EDITOR, EDITOR_BUNDLE, EDITOR_NAME, FILES, FILES_BUNDLE, FILES_NAME,
    TestClock, changes_in, desk_with_three_windows, editor_signalled, local_id_titled,
    started_over, started_with_snapshot,
};
use crate::window_system_double::WindowSystemDouble;

const RESYNC_MILLISECONDS: u64 = 15_000;

/// What is published after the workspace reports a launch or termination
/// at one second and the settle time has passed.
fn changes_after_list_change(
    provider: &mut WindowProvider<WindowSystemDouble>,
    clock: &TestClock,
) -> Vec<ChangeSummary> {
    provider.note_signals(vec![PlatformSignal::ApplicationsChanged], clock.at(1_000));
    changes_in(&provider.due_work(clock.at(1_100)))
}

/// The window titled `removed` in the snapshot is removed, and one titled
/// `added` is added.
fn assert_replaced(
    changes: &[ChangeSummary],
    snapshot: &[ProvidedThing],
    removed: &str,
    added: &str,
) {
    assert!(
        changes.contains(&ChangeSummary::Removed {
            local_id: local_id_titled(snapshot, removed)
        }),
        "{changes:?}"
    );
    assert!(
        changes
            .iter()
            .any(|change| matches!(change, ChangeSummary::Added { title, .. } if title == added)),
        "{changes:?}"
    );
}

#[test]
fn the_standard_resync_interval_is_the_one_these_tests_assume() {
    assert_eq!(
        ProviderTimings::STANDARD.resync_interval,
        Duration::from_millis(RESYNC_MILLISECONDS)
    );
}

#[test]
fn a_new_window_is_published_once_its_application_s_signal_has_settled() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    double.open(EDITOR, 4, "New note");
    editor_signalled(&mut provider, clock.at(1_000));
    assert_eq!(
        changes_in(&provider.due_work(clock.at(1_000))),
        vec![],
        "read after the settle time, not at once"
    );
    let changes = changes_in(&provider.due_work(clock.at(1_100)));
    assert!(
        matches!(changes.as_slice(), [ChangeSummary::Added { title, .. }] if title == "New note"),
        "{changes:?}"
    );
}

#[test]
fn a_burst_of_signals_from_one_application_becomes_one_read() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    let reads_before = double.reads().len();
    for offset in 0..20 {
        editor_signalled(&mut provider, clock.at(1_000 + offset));
    }
    let _ = provider.due_work(clock.at(1_200));
    assert_eq!(double.reads()[reads_before..], [EDITOR]);
}

#[test]
fn a_closed_window_is_removed() {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    double.close(2);
    editor_signalled(&mut provider, clock.at(1_000));
    assert_eq!(
        changes_in(&provider.due_work(clock.at(1_100))),
        vec![ChangeSummary::Removed {
            local_id: local_id_titled(&snapshot, "Shopping list")
        }]
    );
}

#[test]
fn a_terminated_application_s_windows_are_removed_and_it_is_no_longer_watched() {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    double.terminate(EDITOR);
    let changes = changes_after_list_change(&mut provider, &clock);
    assert_eq!(
        changes,
        vec![
            ChangeSummary::Removed {
                local_id: local_id_titled(&snapshot, "Plan of the week")
            },
            ChangeSummary::Removed {
                local_id: local_id_titled(&snapshot, "Shopping list")
            },
        ]
    );
    assert!(!double.inspect(|state| state.watched.contains(&EDITOR)));
}

#[test]
fn a_launched_application_is_watched_and_its_windows_added() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    double.launch(FILES, FILES_BUNDLE, FILES_NAME);
    double.open(FILES, 5, "Documents");
    let changes = changes_after_list_change(&mut provider, &clock);
    assert!(
        matches!(changes.as_slice(), [ChangeSummary::Added { title, .. }] if title == "Documents"),
        "{changes:?}"
    );
    assert!(double.inspect(|state| state.watched.contains(&FILES)));
}

#[test]
fn the_periodic_resync_publishes_a_change_no_observer_reported() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    double.retitle(3, Some("General channel, 2 unread"));
    double.close(2);
    assert_eq!(
        changes_in(&provider.due_work(clock.at(RESYNC_MILLISECONDS - 1))),
        vec![]
    );
    let changes = changes_in(&provider.due_work(clock.at(RESYNC_MILLISECONDS)));
    assert_eq!(changes.len(), 2, "{changes:?}");
    assert_eq!(provider.counters().count("resyncs"), 1);
}

#[test]
fn the_resync_repeats_every_interval() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    let _ = provider.due_work(clock.at(RESYNC_MILLISECONDS));
    double.retitle(3, Some("General channel, 3 unread"));
    assert_eq!(
        changes_in(&provider.due_work(clock.at(2 * RESYNC_MILLISECONDS - 1))),
        vec![]
    );
    assert_eq!(
        changes_in(&provider.due_work(clock.at(2 * RESYNC_MILLISECONDS))).len(),
        1
    );
}

#[test]
fn an_application_that_cannot_be_watched_yet_is_watched_at_the_next_resync() {
    let double = desk_with_three_windows();
    double.change(|state| state.unwatchable.insert(CHAT));
    let (mut provider, clock, _) = started_over(&double);
    assert!(!double.inspect(|state| state.watched.contains(&CHAT)));
    assert_eq!(provider.counters().count("watch_failed"), 1);
    double.change(|state| state.unwatchable.remove(&CHAT));
    let _ = provider.due_work(clock.at(RESYNC_MILLISECONDS));
    assert!(double.inspect(|state| state.watched.contains(&CHAT)));
}

#[test]
fn an_unresponsive_application_keeps_its_windows_and_the_failure_is_counted() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    double.change(|state| {
        state
            .applications
            .iter_mut()
            .for_each(|application| application.unresponsive = true);
    });
    editor_signalled(&mut provider, clock.at(1_000));
    assert_eq!(changes_in(&provider.due_work(clock.at(1_100))), vec![]);
    assert_eq!(
        provider
            .counters()
            .count("read_failed_application_unresponsive"),
        1
    );
}

#[test]
fn nothing_is_published_when_nothing_changed() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    provider.note_signals(
        vec![
            PlatformSignal::WindowsChanged(EDITOR),
            PlatformSignal::ApplicationsChanged,
        ],
        clock.at(1_000),
    );
    let after = provider.due_work(clock.at(RESYNC_MILLISECONDS));
    assert!(after.is_empty(), "{after:?}");
}

#[test]
fn the_provider_never_sleeps_past_the_resync() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    assert!(provider.next_wake(clock.at(0)) <= ProviderTimings::STANDARD.resync_interval);
    assert_eq!(
        provider.next_wake(clock.at(RESYNC_MILLISECONDS + 5)),
        Duration::ZERO
    );
    editor_signalled(&mut provider, clock.at(1_000));
    assert!(provider.next_wake(clock.at(1_000)) <= ProviderTimings::STANDARD.signal_settle);
}

#[test]
fn reads_stop_for_a_waiting_focus_and_the_rest_follow_at_once() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    provider.note_signals(
        vec![
            PlatformSignal::WindowsChanged(EDITOR),
            PlatformSignal::WindowsChanged(CHAT),
        ],
        clock.at(1_000),
    );
    let reads_before = double.reads().len();
    // Asked before the editor and before each of its two windows; the focus
    // arrives before the chat application.
    let mut asked = 0;
    let _ = provider.due_work_until(clock.at(1_100), &mut || {
        asked += 1;
        asked > 3
    });
    assert_eq!(
        double.reads().len() - reads_before,
        1,
        "one read, then the focus"
    );
    assert_eq!(provider.next_wake(clock.at(1_100)), Duration::ZERO);
    let _ = provider.due_work(clock.at(1_100));
    assert_eq!(double.reads()[reads_before..], [EDITOR, CHAT]);
}

#[test]
fn an_application_relaunched_under_its_process_id_is_withdrawn_and_observed_afresh() {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    double.terminate(CHAT);
    double.launch(CHAT, FILES_BUNDLE, FILES_NAME);
    double.open(CHAT, 7, "Downloads");
    let changes = changes_after_list_change(&mut provider, &clock);
    assert_replaced(&changes, &snapshot, "General channel", "Downloads");
}

#[test]
fn a_platform_failure_is_counted_at_the_resync() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    double.change(|state| state.failures.push(category::MESSAGING_TIMEOUT_UNSET));
    let _ = provider.due_work(clock.at(RESYNC_MILLISECONDS));
    assert_eq!(
        provider.counters().count(category::MESSAGING_TIMEOUT_UNSET),
        1
    );
}

#[test]
fn a_read_given_up_between_windows_for_a_focus_publishes_none_of_it_and_is_read_whole_after() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    double.retitle(1, Some("Plan of the month"));
    double.retitle(2, Some("Shopping for Sunday"));
    editor_signalled(&mut provider, clock.at(5_000));
    // The first ask is before the application, the second before its first
    // window; the focus arrives before its second.
    let mut asked = 0;
    let sent = provider.due_work_until(clock.at(5_100), &mut || {
        asked += 1;
        asked > 2
    });
    assert_eq!(changes_in(&sent), vec![], "half a read publishes nothing");
    assert_eq!(
        provider.next_wake(clock.at(5_100)),
        Duration::ZERO,
        "the read given up is due again at once"
    );
    let changes = changes_in(&provider.due_work(clock.at(5_100)));
    assert_eq!(changes.len(), 2, "{changes:?}");
}

fn editor_without_launch_identity() -> RunningApplication {
    RunningApplication {
        process_id: EDITOR,
        bundle_identifier: Some(EDITOR_BUNDLE.to_owned()),
        display_name: Some(EDITOR_NAME.to_owned()),
        launch_identity: 0,
    }
}

#[test]
fn an_application_with_no_launch_identity_is_observed_afresh_at_each_list_change_keeping_its_windows()
 {
    let double = WindowSystemDouble::trusted();
    double.launch_application(editor_without_launch_identity());
    double.open(EDITOR, 1, "Plan of the week");
    let (mut provider, clock, _) = started_over(&double);
    let changes = changes_after_list_change(&mut provider, &clock);
    assert_eq!(changes, vec![], "a window still there is not churned");
    assert_eq!(
        double.inspect(|state| state.forgotten.clone()),
        vec![EDITOR]
    );
    assert!(double.inspect(|state| state.watched.contains(&EDITOR)));
}

#[test]
fn an_application_with_no_launch_identity_relaunched_under_its_process_id_shows_only_its_new_windows()
 {
    let double = WindowSystemDouble::trusted();
    double.launch_application(editor_without_launch_identity());
    double.open(EDITOR, 1, "Plan of the week");
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    double.terminate(EDITOR);
    double.launch_application(editor_without_launch_identity());
    double.open(EDITOR, 9, "Draft");
    let changes = changes_after_list_change(&mut provider, &clock);
    assert_replaced(&changes, &snapshot, "Plan of the week", "Draft");
}

#[test]
fn a_read_given_up_goes_behind_the_others_and_after_two_give_ups_runs_to_its_end() {
    let double = desk_with_three_windows();
    double.open(EDITOR, 4, "Notes");
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    double.retitle(1, Some("Plan of the month"));
    double.open(CHAT, 7, "Release planning");
    provider.note_signals(
        vec![
            PlatformSignal::WindowsChanged(EDITOR),
            PlatformSignal::WindowsChanged(CHAT),
        ],
        clock.at(5_000),
    );
    // Each pass, a focus arrives at the fourth ask: before the editor's
    // third window, or before the editor once the chat's two are read.
    let mut published = Vec::new();
    for pass in 0..4 {
        let mut asked = 0;
        let sent = provider.due_work_until(clock.at(5_100 + pass * 300), &mut || {
            asked += 1;
            asked > 3
        });
        published.push(changes_in(&sent));
    }
    assert_eq!(published[0], vec![], "the editor's read is given up");
    assert!(
        matches!(published[1].as_slice(), [ChangeSummary::Added { title, .. }] if title == "Release planning"),
        "the chat is read before the editor again: {:?}",
        published[1]
    );
    assert_eq!(published[2], vec![], "the editor's read is given up again");
    assert_eq!(
        published[3],
        vec![ChangeSummary::Changed {
            local_id: local_id_titled(&snapshot, "Plan of the week"),
            title: "Plan of the month".to_owned()
        }],
        "after two give ups the read runs to its end"
    );
}
