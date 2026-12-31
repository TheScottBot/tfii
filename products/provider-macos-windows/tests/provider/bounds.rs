//! Bounds (datum 0.10): no application can make the provider read, hold or
//! publish without limit, whatever is past a bound is counted, and the
//! provider's own timings fit the contract values both sides rely on.

use tfii_client::contract_values::FOCUS_TIMEOUT;
use tfii_provider_macos_windows::provider_values::{ProviderBounds, ProviderTimings};
use tfii_provider_macos_windows::window_system::PlatformSignal;

use crate::fixtures::{
    CHAT, EDITOR, EDITOR_BUNDLE, EDITOR_NAME, TestClock, changes_in, desk_with_three_windows,
    editor_signalled, provider_with_bounds, snapshot_in, titles_of,
};
use crate::window_system_double::WindowSystemDouble;

pub fn bounds(applications: usize, per_application: usize, published: usize) -> ProviderBounds {
    ProviderBounds {
        maximum_applications: applications,
        maximum_windows_per_application: per_application,
        maximum_published_windows: published,
    }
}

#[test]
fn an_application_s_windows_are_read_up_to_its_bound_and_the_excess_is_counted() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    for window in 1..=5 {
        double.open(EDITOR, window, &format!("Note {window}"));
    }
    let mut provider = provider_with_bounds(&double, bounds(8, 3, 100));
    let snapshot = snapshot_in(&provider.start(TestClock::new().at(0))).expect("snapshot");
    assert_eq!(titles_of(&snapshot), vec!["Note 1", "Note 2", "Note 3"]);
    assert!(
        double.inspect(|state| state.largest_read_limit) <= 4,
        "never more read than the bound and one to notice the excess"
    );
    assert_eq!(
        provider.counters().count("windows_past_application_bound"),
        1
    );
}

#[test]
fn published_windows_stop_at_their_bound_and_the_rest_wait_for_room() {
    let double = desk_with_three_windows();
    let clock = TestClock::new();
    let mut provider = provider_with_bounds(&double, bounds(8, 8, 2));
    let snapshot = snapshot_in(&provider.start(clock.at(0))).expect("snapshot");
    assert_eq!(
        titles_of(&snapshot),
        vec!["Plan of the week", "Shopping list"]
    );
    assert_eq!(provider.counters().count("windows_past_published_bound"), 1);
    double.close(2);
    editor_signalled(&mut provider, clock.at(1_000));
    let _ = provider.due_work(clock.at(1_100));
    provider.note_signals(vec![PlatformSignal::WindowsChanged(CHAT)], clock.at(2_000));
    let changes = changes_in(&provider.due_work(clock.at(2_100)));
    assert!(
        changes.iter().any(|change| matches!(
            change,
            crate::fixtures::ChangeSummary::Added { title, .. } if title == "General channel"
        )),
        "{changes:?}"
    );
}

#[test]
fn applications_past_their_bound_are_not_tracked_and_are_counted() {
    let double = desk_with_three_windows();
    let mut provider = provider_with_bounds(&double, bounds(1, 8, 100));
    let snapshot = snapshot_in(&provider.start(TestClock::new().at(0))).expect("snapshot");
    assert_eq!(
        titles_of(&snapshot),
        vec!["Plan of the week", "Shopping list"]
    );
    assert_eq!(provider.counters().count("applications_past_bound"), 1);
    assert!(!double.inspect(|state| state.watched.contains(&CHAT)));
}

#[test]
fn the_longest_focus_fits_inside_the_daemon_s_focus_timeout() {
    let timings = ProviderTimings::STANDARD;
    assert!(
        timings.longest_focus() < FOCUS_TIMEOUT,
        "{:?} is not inside {FOCUS_TIMEOUT:?}",
        timings.longest_focus()
    );
}

#[test]
fn the_standard_timings_keep_their_order() {
    let timings = ProviderTimings::STANDARD;
    assert!(timings.signal_settle < timings.coalescing_interval);
    assert!(timings.coalescing_interval < timings.resync_interval);
    assert!(!timings.messaging_timeout.is_zero());
}
