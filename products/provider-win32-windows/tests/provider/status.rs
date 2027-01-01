//! Status (sections 5 and 9): what the platform cannot do is reported as
//! degraded with its reason, never by going quiet (datum 0.15), and healthy
//! again once it can.

use tfii_protocol::generated::{DegradedReason, ProviderStatus};
use tfii_provider_win32_windows::window_provider::Outgoing;
use tfii_provider_win32_windows::window_system::{DescribeFailure, PlatformLimitation};

use crate::fixtures::{NOTES, assert_none, desk_of_three, snapshot, started, statuses, titles};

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

/// Windows that cannot be listed are said, by how many programs they belong
/// to and never by name, until those programs have gone.
#[test]
fn a_program_that_cannot_be_read_is_degraded_until_its_windows_close() {
    let double = desk_of_three();
    double
        .desk()
        .processes
        .insert(NOTES, Err(DescribeFailure::Unreadable));
    let (mut provider, moments, opening) = started(&double);
    let details: Vec<String> = opening
        .iter()
        .filter_map(|message| match message {
            Outgoing::Status(ProviderStatus::Degraded {
                detail: Some(detail),
                reason: DegradedReason::Other,
            }) => Some(detail.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(
        details,
        ["tfii works, but Windows does not let it read 1 program, whose windows are not listed"]
    );
    assert_none(&statuses(&provider.due_work(moments.after(RESYNC))));
    double
        .desk()
        .windows
        .retain(|window| window.process_id != NOTES);
    assert_eq!(
        statuses(&provider.due_work(moments.after(2 * RESYNC))),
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
