//! Coalescing (section 9): a burst of title changes on one window publishes
//! at most one update per coalescing interval, the last title always
//! arrives, and a title cleared and set again within the interval costs
//! nothing.

use std::time::Duration;

use tfii_provider_win32_windows::observability::category;
use tfii_provider_win32_windows::provider_values::ProviderTimings;
use tfii_provider_win32_windows::window_provider::WindowProvider;
use tfii_provider_win32_windows::window_system::PlatformSignal;

use crate::double::Win32Double;
use crate::fixtures::{Moments, change_lines, desk_of_three, started};

const INTERVAL: u64 = 1_000;
const SETTLE: u64 = 100;

#[test]
fn the_timings_are_the_ones_these_tests_assume() {
    assert_eq!(
        ProviderTimings::STANDARD.coalescing_interval,
        Duration::from_millis(INTERVAL)
    );
    assert_eq!(
        ProviderTimings::STANDARD.signal_settle,
        Duration::from_millis(SETTLE)
    );
}

/// Drives the provider every 10 milliseconds from `from` to `until`,
/// retitling window 11 as `retitle` says at each moment, signalling it as
/// the event hook would, and returns what was published with when.
fn drive(
    double: &Win32Double,
    provider: &mut WindowProvider<Win32Double>,
    moments: Moments,
    from: u64,
    until: u64,
    mut retitle: impl FnMut(u64) -> Option<Option<String>>,
) -> Vec<(u64, String)> {
    let mut published = Vec::new();
    for millisecond in (from..=until).step_by(10) {
        if let Some(title) = retitle(millisecond) {
            double.retitle(11, title.as_deref());
            provider.note_signal(
                PlatformSignal::WindowChanged(11),
                moments.after(millisecond),
            );
        }
        let due = provider.due_work(moments.after(millisecond));
        published.extend(
            change_lines(&due)
                .into_iter()
                .map(|line| (millisecond, line)),
        );
    }
    published
}

#[test]
fn a_burst_of_title_changes_publishes_one_update_per_interval_and_the_last_title() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    // Fifty retitles a second for three seconds, from 2 seconds in.
    let published = drive(
        &double,
        &mut provider,
        moments,
        2_000,
        6_000,
        |millisecond| {
            (millisecond < 5_000 && millisecond % 20 == 0)
                .then(|| Some(format!("Garden plan {millisecond}")))
        },
    );
    let times: Vec<u64> = published.iter().map(|(at, _)| *at).collect();
    for pair in times.windows(2) {
        assert!(
            pair[1] - pair[0] >= INTERVAL,
            "two updates within one interval: {published:?}"
        );
    }
    assert!(
        (3..=4).contains(&published.len()),
        "about one update a second over three seconds: {published:?}"
    );
    assert_eq!(
        published.last().map(|(_, line)| line.as_str()),
        Some("changed window-1 Garden plan 4980"),
        "the last title arrives"
    );
    // Signals within the settle time share one read, so the window is read
    // about ten times a second, and every read not published is counted.
    let coalesced = provider.counts().get(category::UPDATES_COALESCED);
    assert!((20..=30).contains(&coalesced), "{coalesced}");
}

#[test]
fn a_single_retitle_after_a_quiet_interval_is_published_after_the_settle_time_alone() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    let published = drive(
        &double,
        &mut provider,
        moments,
        5_000,
        5_500,
        |millisecond| (millisecond == 5_000).then(|| Some("Garden plan, revised".to_owned())),
    );
    assert_eq!(
        published,
        [(
            5_000 + SETTLE,
            "changed window-1 Garden plan, revised".to_owned()
        )]
    );
}

#[test]
fn a_burst_on_one_window_does_not_hold_back_another() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    let _ = drive(
        &double,
        &mut provider,
        moments,
        2_000,
        2_200,
        |millisecond| (millisecond % 20 == 0).then(|| Some(format!("Garden plan {millisecond}"))),
    );
    double.retitle(21, Some("Lunch thread, moved"));
    provider.note_signal(PlatformSignal::WindowChanged(21), moments.after(2_210));
    let due = provider.due_work(moments.after(2_210 + SETTLE));
    assert!(
        change_lines(&due).contains(&"changed window-3 Lunch thread, moved".to_owned()),
        "{:?}",
        change_lines(&due)
    );
}

#[test]
fn a_title_cleared_and_set_again_within_the_interval_publishes_nothing() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    let published = drive(
        &double,
        &mut provider,
        moments,
        3_000,
        5_000,
        |millisecond| match millisecond {
            3_000 => Some(None),
            3_300 => Some(Some("Garden plan".to_owned())),
            _ => None,
        },
    );
    assert!(published.is_empty(), "{published:?}");
}

#[test]
fn a_title_cleared_for_longer_than_the_interval_removes_the_window_once() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    let published = drive(
        &double,
        &mut provider,
        moments,
        3_000,
        6_000,
        |millisecond| (millisecond == 3_000).then_some(None),
    );
    assert_eq!(
        published,
        [(3_000 + SETTLE + INTERVAL, "removed window-1".to_owned())]
    );
}

#[test]
fn a_closed_window_is_removed_at_once_even_with_an_update_waiting() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    let _ = drive(
        &double,
        &mut provider,
        moments,
        2_000,
        2_300,
        |millisecond| (millisecond % 50 == 0).then(|| Some(format!("Garden plan {millisecond}"))),
    );
    double.close(11);
    provider.note_signal(PlatformSignal::WindowChanged(11), moments.after(2_310));
    let due = provider.due_work(moments.after(2_310 + SETTLE));
    assert_eq!(change_lines(&due), ["removed window-1"]);
    let later = provider.due_work(moments.after(4_000));
    assert!(
        change_lines(&later).is_empty(),
        "{:?}",
        change_lines(&later)
    );
}
