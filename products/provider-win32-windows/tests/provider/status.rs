//! Status (sections 5 and 9): what the platform cannot do is reported as
//! degraded with its reason, never by going quiet (datum 0.15), and healthy
//! again once it can.

use tfii_protocol::generated::DegradedReason;
use tfii_provider_win32_windows::window_system::PlatformLimitation;

use crate::fixtures::{assert_none, desk_of_three, snapshot, started, statuses, titles};

const RESYNC: u64 = 30_000;

#[test]
fn window_events_unavailable_is_degraded_and_windows_are_still_published() {
    let double = desk_of_three();
    double.desk().limitations = vec![PlatformLimitation::WindowEventsUnavailable];
    let (_, _, opening) = started(&double);
    assert_eq!(statuses(&opening), [Some(DegradedReason::ApiUnavailable)]);
    assert_eq!(titles(&snapshot(&opening)).len(), 3);
}

#[test]
fn virtual_desktops_unknown_is_degraded() {
    let double = desk_of_three();
    double.desk().limitations = vec![PlatformLimitation::VirtualDesktopsUnknown];
    let (_, _, opening) = started(&double);
    assert_eq!(statuses(&opening), [Some(DegradedReason::ApiUnavailable)]);
}

#[test]
fn a_limitation_found_and_mended_at_resyncs_changes_the_status_each_time_once() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    double.desk().limitations = vec![PlatformLimitation::WindowEventsUnavailable];
    assert_eq!(
        statuses(&provider.due_work(moments.after(RESYNC))),
        [Some(DegradedReason::ApiUnavailable)]
    );
    assert_none(&statuses(&provider.due_work(moments.after(2 * RESYNC))));
    double.desk().limitations.clear();
    assert_eq!(
        statuses(&provider.due_work(moments.after(3 * RESYNC))),
        [None]
    );
}

#[test]
fn the_limitations_at_the_start_are_named_for_the_started_line() {
    let double = desk_of_three();
    double.desk().limitations = vec![
        PlatformLimitation::WindowEventsUnavailable,
        PlatformLimitation::VirtualDesktopsUnknown,
    ];
    let (provider, _, _) = started(&double);
    assert_eq!(
        provider.limitation_categories(),
        ["window_events_unavailable", "virtual_desktops_unknown"]
    );
}
