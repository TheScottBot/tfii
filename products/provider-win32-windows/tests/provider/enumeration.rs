//! Enumeration, the event hook's signals and the periodic resync (section
//! 9): the snapshot, windows read after their signal settles, everything
//! read at each resync, handles reused by another process, the bounds, and
//! lost signals.

use tfii_provider_win32_windows::observability::category;
use tfii_provider_win32_windows::provider_values::{ProviderBounds, ProviderTimings};
use tfii_provider_win32_windows::window_provider::WindowProvider;
use tfii_provider_win32_windows::window_system::PlatformSignal;

use crate::double::Win32Double;
use crate::fixtures::{
    CHAT, Moments, NOTES, assert_none, change_lines, desk_of_three, snapshot, started, statuses,
    titles,
};

const SETTLE: u64 = 100;

/// The desk of three started with room to publish two: "Garden plan" and
/// "Reading list" are published, "Lunch thread" waits for room.
fn started_with_room_for_two(double: &Win32Double) -> (WindowProvider<Win32Double>, Moments) {
    let (mut provider, moments) = bounded(
        double,
        ProviderBounds {
            maximum_published_windows: 2,
            ..ProviderBounds::STANDARD
        },
    );
    let opening = provider.start(moments.after(0));
    assert_eq!(titles(&snapshot(&opening)), ["Garden plan", "Reading list"]);
    (provider, moments)
}

/// A provider over the double with `bounds`, not yet started, and moment
/// zero.
fn bounded(double: &Win32Double, bounds: ProviderBounds) -> (WindowProvider<Win32Double>, Moments) {
    (
        WindowProvider::new(double.clone(), ProviderTimings::STANDARD, bounds),
        Moments::now(),
    )
}
const RESYNC: u64 = 30_000;

#[test]
fn the_start_sends_healthy_status_then_every_published_window_in_enumeration_order() {
    let double = desk_of_three();
    let (_, _, opening) = started(&double);
    assert_eq!(statuses(&opening), [None], "one healthy status");
    assert_eq!(
        titles(&snapshot(&opening)),
        ["Garden plan", "Reading list", "Lunch thread"]
    );
}

#[test]
fn a_window_opened_and_signalled_is_added_once_its_signal_settles() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    double.open(13, NOTES, "Seed order");
    provider.note_signal(PlatformSignal::WindowChanged(13), moments.after(500));
    assert_none(&change_lines(&provider.due_work(moments.after(550))));
    assert_eq!(
        change_lines(&provider.due_work(moments.after(500 + SETTLE))),
        ["added window-4 Seed order"]
    );
}

#[test]
fn many_signals_for_one_window_before_it_settles_read_it_once() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    let reads_before = double.desk().window_reads;
    for millisecond in 0..20 {
        provider.note_signal(
            PlatformSignal::WindowChanged(12),
            moments.after(500 + millisecond),
        );
    }
    let _ = provider.due_work(moments.after(500 + SETTLE));
    assert_eq!(double.desk().window_reads - reads_before, 1);
}

#[test]
fn a_window_closed_without_a_signal_is_removed_at_the_next_resync() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    double.close(12);
    assert_none(&change_lines(&provider.due_work(moments.after(RESYNC - 1))));
    assert_eq!(
        change_lines(&provider.due_work(moments.after(RESYNC))),
        ["removed window-2"]
    );
    assert_eq!(provider.counts().get(category::RESYNCS), 1);
}

#[test]
fn a_window_opened_without_a_signal_is_added_at_the_next_resync() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    double.open(22, CHAT, "Weekend thread");
    assert_eq!(
        change_lines(&provider.due_work(moments.after(RESYNC))),
        ["added window-4 Weekend thread"]
    );
}

#[test]
fn the_provider_wakes_for_the_resync_when_nothing_else_waits() {
    let double = desk_of_three();
    let (provider, moments, _) = started(&double);
    assert_eq!(provider.next_deadline(), Some(moments.after(RESYNC)));
}

#[test]
fn a_handle_seen_again_under_another_process_is_a_new_window() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    double.close(12);
    double.open(12, CHAT, "Reading list");
    provider.note_signal(PlatformSignal::WindowChanged(12), moments.after(500));
    assert_eq!(
        change_lines(&provider.due_work(moments.after(500 + SETTLE))),
        ["removed window-2", "added window-4 Reading list"]
    );
    assert_eq!(provider.counts().get(category::WINDOW_HANDLE_REUSED), 1);
}

#[test]
fn lost_signals_make_the_provider_read_everything() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    double.close(12);
    double.retitle(21, Some("Lunch thread, later"));
    provider.note_signal(PlatformSignal::SignalsLost, moments.after(1_700));
    let enumerations_before = double.desk().enumerations;
    let published = change_lines(&provider.due_work(moments.after(1_700 + SETTLE)));
    assert_eq!(double.desk().enumerations, enumerations_before + 1);
    assert_eq!(
        published,
        ["removed window-2", "changed window-3 Lunch thread, later"]
    );
    assert_eq!(provider.counts().get(category::SIGNALS_LOST), 1);
}

#[test]
fn signals_past_their_bound_make_the_provider_read_everything_once_counted_once() {
    let double = desk_of_three();
    let (mut provider, moments) = bounded(
        &double,
        ProviderBounds {
            maximum_waiting_signals: 2,
            ..ProviderBounds::STANDARD
        },
    );
    let _ = provider.start(moments.after(0));
    for window in 100..110 {
        provider.note_signal(PlatformSignal::WindowChanged(window), moments.after(400));
    }
    let enumerations_before = double.desk().enumerations;
    let _ = provider.due_work(moments.after(400 + SETTLE));
    assert_eq!(double.desk().enumerations, enumerations_before + 1);
    assert_eq!(provider.counts().get(category::SIGNALS_PAST_BOUND), 1);
}

#[test]
fn windows_past_the_tracked_bound_are_left_out_and_counted() {
    let double = desk_of_three();
    let (mut provider, moments) = bounded(
        &double,
        ProviderBounds {
            maximum_tracked_windows: 2,
            ..ProviderBounds::STANDARD
        },
    );
    let opening = provider.start(moments.after(0));
    assert_eq!(titles(&snapshot(&opening)), ["Garden plan", "Reading list"]);
    assert_eq!(
        provider.counts().get(category::WINDOWS_PAST_TRACKED_BOUND),
        1
    );
}

#[test]
fn windows_past_the_published_bound_are_left_out_counted_once_and_added_when_room_frees() {
    let double = desk_of_three();
    let (mut provider, moments) = started_with_room_for_two(&double);
    double.close(11);
    let first = change_lines(&provider.due_work(moments.after(RESYNC)));
    assert_eq!(first, ["removed window-1", "added window-3 Lunch thread"]);
    assert_eq!(
        provider
            .counts()
            .get(category::WINDOWS_PAST_PUBLISHED_BOUND),
        1
    );
}

#[test]
fn a_process_is_described_once_while_its_windows_stay() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    let _ = provider.due_work(moments.after(RESYNC));
    let described = double.desk().described.clone();
    assert_eq!(described, [NOTES, CHAT]);
}

#[test]
fn a_process_whose_windows_have_all_gone_is_described_afresh_if_its_id_returns() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    double.close(21);
    let _ = provider.due_work(moments.after(RESYNC));
    double.launch(CHAT, "otherchat.exe", Some("Other chat"));
    double.open(23, CHAT, "New thread");
    let published = provider.due_work(moments.after(2 * RESYNC));
    let added = change_lines(&published);
    assert_eq!(added, ["added window-4 New thread"]);
    assert_eq!(double.desk().described, [NOTES, CHAT, CHAT]);
}

#[test]
fn a_window_that_gains_its_title_after_its_create_event_is_published_then() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    double.open(13, NOTES, "");
    double.retitle(13, None);
    // The create event, for a window with no title yet.
    provider.note_signal(PlatformSignal::WindowChanged(13), moments.after(500));
    assert_none(&change_lines(
        &provider.due_work(moments.after(500 + SETTLE)),
    ));
    // Its name change event, once it has one.
    double.retitle(13, Some("Seed order"));
    provider.note_signal(PlatformSignal::WindowChanged(13), moments.after(800));
    assert_eq!(
        change_lines(&provider.due_work(moments.after(800 + SETTLE))),
        ["added window-4 Seed order"]
    );
}

#[test]
fn a_foreground_event_for_a_window_never_seen_evaluates_it() {
    let double = desk_of_three();
    let (mut provider, moments, _) = started(&double);
    // Its create event was missed; the first heard of it is the foreground.
    double.open(13, NOTES, "Seed order");
    double.desk().foreground = Some(13);
    provider.note_signal(PlatformSignal::WindowChanged(13), moments.after(500));
    assert_eq!(
        change_lines(&provider.due_work(moments.after(500 + SETTLE))),
        ["added window-4 Seed order"]
    );
}

#[test]
fn a_withdrawn_window_removed_at_the_published_bound_makes_room_for_another() {
    let double = desk_of_three();
    let (mut provider, moments) = started_with_room_for_two(&double);
    // Its title cleared, it is withdrawn once the interval has passed.
    double.retitle(11, None);
    provider.note_signal(PlatformSignal::WindowChanged(11), moments.after(500));
    assert_none(&change_lines(
        &provider.due_work(moments.after(500 + SETTLE)),
    ));
    assert_eq!(
        change_lines(&provider.due_work(moments.after(1_600))),
        ["removed window-1"]
    );
    provider.note_signal(PlatformSignal::WindowChanged(21), moments.after(2_000));
    assert_eq!(
        change_lines(&provider.due_work(moments.after(2_000 + SETTLE))),
        ["added window-3 Lunch thread"]
    );
}

#[test]
fn a_tracked_window_at_the_tracked_bound_is_still_read() {
    let double = desk_of_three();
    let (mut provider, moments) = bounded(
        &double,
        ProviderBounds {
            maximum_tracked_windows: 3,
            ..ProviderBounds::STANDARD
        },
    );
    let _ = provider.start(moments.after(0));
    double.retitle(12, Some("Reading list, autumn"));
    provider.note_signal(PlatformSignal::WindowChanged(12), moments.after(2_000));
    assert_eq!(
        change_lines(&provider.due_work(moments.after(2_000 + SETTLE))),
        ["changed window-2 Reading list, autumn"]
    );
    assert_eq!(
        provider.counts().get(category::WINDOWS_PAST_TRACKED_BOUND),
        0
    );
}
