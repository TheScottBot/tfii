//! Coalescing (section 9): a window retitled many times a second becomes at
//! most one update per window per interval, and the last title always
//! arrives.

use std::time::Duration;

use tfii_provider_macos_windows::provider_values::ProviderTimings;
use tfii_provider_macos_windows::window_provider::WindowProvider;
use tfii_provider_macos_windows::window_system::PlatformSignal;

use crate::fixtures::{
    CHAT, ChangeSummary, EDITOR, TestClock, changes_in, desk_with_three_windows, editor_signalled,
    local_id_titled, started_over, started_with_snapshot,
};
use crate::window_system_double::WindowSystemDouble;

const INTERVAL_MILLISECONDS: u64 = 1_000;

#[test]
fn the_standard_coalescing_interval_is_the_one_these_tests_assume() {
    assert_eq!(
        ProviderTimings::STANDARD.coalescing_interval,
        Duration::from_millis(INTERVAL_MILLISECONDS)
    );
}

/// Retitles window 1, which its observer reports at `signalled`, and returns
/// what the provider publishes when it reads 100 milliseconds later.
fn retitle_plan(
    double: &WindowSystemDouble,
    provider: &mut WindowProvider<WindowSystemDouble>,
    clock: TestClock,
    title: &str,
    signalled: u64,
) -> Vec<ChangeSummary> {
    double.retitle(1, Some(title));
    editor_signalled(provider, clock.at(signalled));
    changes_in(&provider.due_work(clock.at(signalled + 100)))
}

/// Clears window 1's title, which its observer reports at `signalled`, and
/// returns what the provider publishes when it reads 100 milliseconds later.
fn clear_plan_title(
    double: &WindowSystemDouble,
    provider: &mut WindowProvider<WindowSystemDouble>,
    clock: TestClock,
    signalled: u64,
) -> Vec<ChangeSummary> {
    double.retitle(1, None);
    editor_signalled(provider, clock.at(signalled));
    changes_in(&provider.due_work(clock.at(signalled + 100)))
}

/// Retitles window 1 every `step` milliseconds from `from` for `count`
/// changes, letting the provider read after each, and returns every change
/// published with the time it was published, up to `until`.
fn burst(
    double: &WindowSystemDouble,
    provider: &mut WindowProvider<WindowSystemDouble>,
    clock: TestClock,
    from: u64,
    step: u64,
    count: u64,
    until: u64,
) -> Vec<(u64, ChangeSummary)> {
    let mut published = Vec::new();
    let mut now = from;
    let mut next_change = 0;
    while now <= until {
        if next_change < count && now == from + next_change * step {
            double.retitle(1, Some(&format!("Loading {next_change}")));
            editor_signalled(provider, clock.at(now));
            next_change += 1;
        }
        for change in changes_in(&provider.due_work(clock.at(now))) {
            published.push((now, change));
        }
        now += 10;
    }
    published
}

#[test]
fn a_burst_of_title_changes_on_one_window_publishes_one_update_per_coalescing_interval() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    // Fifty retitles, one every 50 milliseconds, over two and a half
    // intervals, starting well after the snapshot.
    let published = burst(&double, &mut provider, clock, 5_000, 50, 50, 9_000);
    let times: Vec<u64> = published.iter().map(|(time, _)| *time).collect();
    assert!(
        times.len() <= 4,
        "50 retitles over 2.5 intervals gave {} updates",
        times.len()
    );
    for pair in times.windows(2) {
        assert!(
            pair[1] - pair[0] >= INTERVAL_MILLISECONDS,
            "two updates of one window {} ms apart",
            pair[1] - pair[0]
        );
    }
}

#[test]
fn the_last_title_of_a_burst_is_published_when_its_interval_ends() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    let published = burst(&double, &mut provider, clock, 5_000, 50, 10, 8_000);
    let (_, last) = published.last().expect("the burst is published");
    assert!(
        matches!(last, ChangeSummary::Changed { title, .. } if title == "Loading 9"),
        "{last:?}"
    );
}

#[test]
fn a_single_retitle_after_a_quiet_interval_is_published_at_once() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    double.retitle(1, Some("Plan of the month"));
    editor_signalled(&mut provider, clock.at(5_000));
    let settle = ProviderTimings::STANDARD.signal_settle;
    let at_settle = 5_000 + u64::try_from(settle.as_millis()).expect("small");
    let changes = changes_in(&provider.due_work(clock.at(at_settle)));
    assert!(
        matches!(changes.as_slice(), [ChangeSummary::Changed { title, .. }] if title == "Plan of the month"),
        "{changes:?}"
    );
}

#[test]
fn a_title_changed_and_changed_back_within_the_interval_publishes_nothing_more() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    let published = retitle_plan(&double, &mut provider, clock, "Plan of the month", 5_000);
    assert_eq!(published.len(), 1);
    let _ = retitle_plan(&double, &mut provider, clock, "Plan of the week", 5_200);
    let _ = retitle_plan(&double, &mut provider, clock, "Plan of the month", 5_400);
    assert_eq!(
        changes_in(&provider.due_work(clock.at(7_000))),
        vec![],
        "the daemon already holds the title the window ended with"
    );
}

#[test]
fn bursts_on_two_windows_are_coalesced_for_each_window_separately() {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    let chat_id = local_id_titled(&snapshot, "General channel");
    double.retitle(1, Some("Plan, edited"));
    double.retitle(3, Some("General channel, 1 unread"));
    provider.note_signals(
        vec![
            PlatformSignal::WindowsChanged(EDITOR),
            PlatformSignal::WindowsChanged(CHAT),
        ],
        clock.at(5_000),
    );
    let changes = changes_in(&provider.due_work(clock.at(5_100)));
    assert_eq!(changes.len(), 2, "each window's first update goes at once");
    assert!(changes.iter().any(|change| matches!(
        change,
        ChangeSummary::Changed { local_id, .. } if *local_id == chat_id
    )));
}

#[test]
fn a_window_closed_while_an_update_is_held_is_removed_at_once_and_the_update_dropped() {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    let plan_id = local_id_titled(&snapshot, "Plan of the week");
    let _ = retitle_plan(&double, &mut provider, clock, "Plan, edited", 5_000);
    let _ = retitle_plan(&double, &mut provider, clock, "Plan, edited again", 5_200);
    double.close(1);
    editor_signalled(&mut provider, clock.at(5_400));
    assert_eq!(
        changes_in(&provider.due_work(clock.at(5_500))),
        vec![ChangeSummary::Removed { local_id: plan_id }]
    );
    assert_eq!(changes_in(&provider.due_work(clock.at(7_000))), vec![]);
}

#[test]
fn the_provider_wakes_no_later_than_a_held_update_falls_due() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    let _ = retitle_plan(&double, &mut provider, clock, "Plan, edited", 5_000);
    let _ = retitle_plan(&double, &mut provider, clock, "Plan, edited again", 5_200);
    assert!(provider.next_wake(clock.at(5_300)) <= Duration::from_millis(800));
}

#[test]
fn a_window_that_goes_untitled_is_removed_only_once_the_interval_has_passed() {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    let plan_id = local_id_titled(&snapshot, "Plan of the week");
    assert_eq!(
        clear_plan_title(&double, &mut provider, clock, 5_000),
        vec![]
    );
    assert!(provider.next_wake(clock.at(5_100)) <= Duration::from_millis(INTERVAL_MILLISECONDS));
    assert_eq!(
        changes_in(&provider.due_work(clock.at(6_100))),
        vec![ChangeSummary::Removed { local_id: plan_id }]
    );
}

#[test]
fn a_window_titled_again_within_the_interval_publishes_nothing() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    let _ = clear_plan_title(&double, &mut provider, clock, 5_000);
    let titled_again = retitle_plan(&double, &mut provider, clock, "Plan of the week", 5_500);
    assert_eq!(titled_again, vec![]);
    assert_eq!(changes_in(&provider.due_work(clock.at(7_000))), vec![]);
}

#[test]
fn a_window_closed_while_its_removal_is_held_is_removed_at_once() {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    let plan_id = local_id_titled(&snapshot, "Plan of the week");
    let _ = clear_plan_title(&double, &mut provider, clock, 5_000);
    double.close(1);
    editor_signalled(&mut provider, clock.at(5_200));
    assert_eq!(
        changes_in(&provider.due_work(clock.at(5_300))),
        vec![ChangeSummary::Removed { local_id: plan_id }]
    );
    assert_eq!(changes_in(&provider.due_work(clock.at(7_000))), vec![]);
}
