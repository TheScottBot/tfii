//! Status (sections 5 and 9): what the platform cannot do is reported as
//! degraded with its reason, never by going quiet (datum 0.15), and healthy
//! again once it can.

use tfii_protocol::generated::{DegradedReason, ProviderStatus};
use tfii_provider_win32_windows::window_provider::Outgoing;
use tfii_provider_win32_windows::window_system::{DescribeFailure, PlatformLimitation};

use crate::double::Win32Double;
use crate::fixtures::{
    NOTES, NOTES_DESCRIPTION, NOTES_EXECUTABLE, assert_none, change_lines, desk_of_three, snapshot,
    started, statuses, titles,
};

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

fn degraded_details(outgoing: &[Outgoing]) -> Vec<String> {
    outgoing
        .iter()
        .filter_map(|message| match message {
            Outgoing::Status(ProviderStatus::Degraded { detail, .. }) => {
                detail.as_ref().map(|text| text.as_str().to_owned())
            }
            _ => None,
        })
        .collect()
}

/// Windows that cannot be listed are said, by how many programs they belong
/// to and never by name, until those programs have gone.
#[test]
fn a_program_that_cannot_be_read_is_degraded_until_its_windows_close() {
    let double = desk_with_unread_notes();
    let (mut provider, moments, opening) = started(&double);
    assert_eq!(statuses(&opening), [Some(DegradedReason::Other)]);
    assert_eq!(
        degraded_details(&opening),
        ["Windows does not let tfii read 1 program, whose windows are not listed"]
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

/// A desk of three whose notes program Windows does not let be read.
fn desk_with_unread_notes() -> Win32Double {
    let double = desk_of_three();
    double
        .desk()
        .processes
        .insert(NOTES, Err(DescribeFailure::Unreadable));
    double
}

#[test]
fn a_program_that_becomes_readable_is_listed_and_healthy_at_the_next_resync() {
    let double = desk_with_unread_notes();
    let (mut provider, moments, _) = started(&double);
    double.launch(NOTES, NOTES_EXECUTABLE, Some(NOTES_DESCRIPTION));
    let resynced = provider.due_work(moments.after(RESYNC));
    assert_eq!(statuses(&resynced), [None]);
    assert_eq!(change_lines(&resynced).len(), 2, "{resynced:?}");
}

#[test]
fn a_program_with_only_hidden_windows_is_not_said() {
    let double = desk_with_unread_notes();
    let (mut provider, moments, _) = started(&double);
    for window in &mut double.desk().windows {
        window.visible = window.visible && window.process_id != NOTES;
    }
    assert_eq!(statuses(&provider.due_work(moments.after(RESYNC))), [None]);
}

#[test]
fn a_limitation_and_an_unread_program_are_both_said() {
    let double = desk_with_unread_notes();
    double.desk().limitations = vec![PlatformLimitation::WindowEventsUnavailable];
    let (_, _, opening) = started(&double);
    assert_eq!(
        degraded_details(&opening),
        [
            "window events are unavailable, so changes arrive only at each resync; Windows does not let tfii read 1 program, whose windows are not listed"
        ]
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
