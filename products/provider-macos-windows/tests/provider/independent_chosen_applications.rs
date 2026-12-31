//! Independent probes of applications allowed one at a time (T84), by its
//! tester rather than its author: a read given up for a focus while the
//! refusals are being counted, what is left of a refusal once the whole
//! permission has gone, the bounds, and an application the platform cannot
//! date.

use tfii_provider_macos_windows::window_provider::{Outgoing, WindowProvider};
use tfii_provider_macos_windows::window_system::{PlatformSignal, RunningApplication};

use crate::bounds::bounds;
use crate::fixtures::{
    CHAT, EDITOR, EDITOR_BUNDLE, EDITOR_NAME, StatusSummary, TestClock, changes_in,
    desk_with_three_windows, provider_with_bounds, snapshot_in, started_over, statuses_in,
    titles_of,
};
use crate::window_system_double::{DoublePermission, WindowSystemDouble};

const RESYNC_MILLISECONDS: u64 = 15_000;

/// The number of applications each status says are refused, by its words.
fn counts_in(outgoing: &[Outgoing]) -> Vec<String> {
    outgoing
        .iter()
        .filter_map(|message| match message {
            Outgoing::Status(status) => Some(format!("{status:?}")),
            _ => None,
        })
        .map(|status| status.chars().filter(char::is_ascii_digit).collect())
        .collect()
}

/// The work due, given up for a focus once `asked` has been asked so often.
fn given_up_after(
    provider: &mut WindowProvider<WindowSystemDouble>,
    clock: TestClock,
    milliseconds: u64,
    mut asked: usize,
) -> Vec<Outgoing> {
    provider.due_work_until(clock.at(milliseconds), &mut || {
        let give_up = asked == 0;
        asked = asked.saturating_sub(1);
        give_up
    })
}

#[test]
fn a_count_of_refusals_half_made_for_a_focus_is_not_sent() {
    let double = desk_with_three_windows();
    double.choose_all_but(&[]);
    let (mut provider, clock, _) = started_over(&double);
    double.choose_all_but(&[EDITOR, CHAT]);
    let half = given_up_after(&mut provider, clock, RESYNC_MILLISECONDS, 1);
    assert_eq!(double.reads().last(), Some(&EDITOR), "only one was read");
    assert_eq!(statuses_in(&half), vec![]);
    let whole = provider.due_work(clock.at(RESYNC_MILLISECONDS));
    assert_eq!(counts_in(&whole), vec!["2"]);
}

#[test]
fn an_application_just_allowed_keeps_its_name_until_its_read_is_whole() {
    let double = desk_with_three_windows();
    double.choose_all_but(&[EDITOR]);
    let (mut provider, clock, _) = started_over(&double);
    double.choose_all_but(&[]);
    // Asked before the application, then between its windows.
    let half = given_up_after(&mut provider, clock, RESYNC_MILLISECONDS, 1);
    assert!(half.is_empty(), "{half:?}");
    let whole = provider.due_work(clock.at(RESYNC_MILLISECONDS));
    assert_eq!(statuses_in(&whole), vec![StatusSummary::Healthy]);
    assert_eq!(changes_in(&whole).len(), 3, "the name for two windows");
}

#[test]
fn an_application_that_quit_while_the_whole_permission_was_gone_is_not_counted() {
    let double = desk_with_three_windows();
    double.choose_all_but(&[EDITOR]);
    let (mut provider, clock, _) = started_over(&double);
    double.change(|state| state.permission = DoublePermission::Missing);
    let _ = provider.due_work(clock.at(RESYNC_MILLISECONDS));
    double.terminate(EDITOR);
    double.change(|state| state.permission = DoublePermission::Granted);
    let regained = provider.due_work(clock.at(2 * RESYNC_MILLISECONDS));
    assert_eq!(statuses_in(&regained), vec![StatusSummary::Healthy]);
}

#[test]
fn many_refused_applications_stay_within_both_bounds() {
    let double = WindowSystemDouble::trusted();
    let refused: Vec<u32> = (201..=209).collect();
    for process_id in &refused {
        double.launch(
            *process_id,
            "org.example.many",
            &format!("App {process_id}"),
        );
    }
    double.choose_all_but(&refused);
    let clock = TestClock::new();
    let mut provider = provider_with_bounds(&double, bounds(6, 8, 2));
    let started = provider.start(clock.at(0));
    assert_eq!(
        titles_of(&snapshot_in(&started).expect("a snapshot")),
        vec!["App 201", "App 202"]
    );
    assert_eq!(counts_in(&started), vec!["6"]);
    assert_eq!(provider.counters().count("applications_past_bound"), 3);
    assert_eq!(provider.counters().count("windows_past_published_bound"), 4);
    let resynced = provider.due_work(clock.at(RESYNC_MILLISECONDS));
    assert!(resynced.is_empty(), "{resynced:?}");
}

/// One the platform cannot date is taken afresh at each change of the list.
#[test]
fn a_refused_application_with_no_launch_identity_is_not_listed_again() {
    let double = desk_with_three_windows();
    double.terminate(EDITOR);
    double.launch_application(RunningApplication {
        process_id: EDITOR,
        bundle_identifier: Some(EDITOR_BUNDLE.to_owned()),
        display_name: Some(EDITOR_NAME.to_owned()),
        launch_identity: 0,
    });
    double.choose_all_but(&[EDITOR]);
    let (mut provider, clock, started) = started_over(&double);
    assert_eq!(
        titles_of(&snapshot_in(&started).expect("a snapshot")),
        vec![EDITOR_NAME, "General channel"]
    );
    provider.note_signals(vec![PlatformSignal::ApplicationsChanged], clock.at(0));
    let after = provider.due_work(clock.at(100));
    assert!(after.is_empty(), "{after:?}");
}
