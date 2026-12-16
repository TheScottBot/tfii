//! The window tracker's own rules over the shared coalescer (T22): a due
//! batch lists windows in handle order, as before the coalescer was shared,
//! and only an update held back counts as coalesced, never one back to what
//! the daemon holds (the macOS provider counts both).

use std::time::{Duration, Instant};

use tfii_protocol::generated::LocalId;
use tfii_provider_win32_windows::observability::{Counts, category};
use tfii_provider_win32_windows::publishing_rule::{
    Unpublishable, WindowFacts, published_application, window_facts,
};
use tfii_provider_win32_windows::window_system::{
    Cloaking, ProcessDescription, WindowHandle, WindowReading, WindowRectangle, WindowStyles,
};
use tfii_provider_win32_windows::window_tracker::{Publication, WindowTracker};

const INTERVAL: Duration = Duration::from_millis(100);
const NOTES_PROCESS: u32 = 7;

fn reading(window: WindowHandle, title: &str) -> WindowReading {
    WindowReading {
        window,
        process_id: NOTES_PROCESS,
        title: Some(title.to_owned()),
        visible: true,
        styles: WindowStyles::default(),
        owned: false,
        minimised: false,
        rectangle: Some(WindowRectangle {
            left: 0,
            top: 0,
            right: 200,
            bottom: 100,
        }),
        cloaking: Cloaking::NotCloaked,
        frame_host: None,
    }
}

fn facts(reading: &WindowReading) -> WindowFacts {
    let description = ProcessDescription {
        executable_name: "notes.exe".to_owned(),
        file_description: None,
    };
    let application = published_application(NOTES_PROCESS, &description).expect("an application");
    window_facts(&application, reading).expect("publishable")
}

/// Records `title` for `window` as publishable at `now`.
fn show(
    tracker: &mut WindowTracker,
    counts: &mut Counts,
    window: WindowHandle,
    title: &str,
    now: Instant,
) -> Vec<Publication> {
    let read = reading(window, title);
    let verdict = Ok(facts(&read));
    tracker.record(&read, verdict, now, counts)
}

fn local_id(text: &str) -> LocalId {
    LocalId::try_from(text.to_owned()).expect("a local id")
}

#[test]
fn a_due_batch_lists_windows_in_handle_order() {
    let start = Instant::now();
    let mut tracker = WindowTracker::new(INTERVAL, 10);
    let mut counts = Counts::default();
    assert_eq!(
        show(&mut tracker, &mut counts, 1, "Garden plan", start).len(),
        1
    );
    assert_eq!(
        show(&mut tracker, &mut counts, 2, "Lunch thread", start).len(),
        1
    );

    let hidden = reading(1, "Garden plan");
    let withdrawn = start + Duration::from_millis(10);
    let held = tracker.record(&hidden, Err(Unpublishable::Hidden), withdrawn, &mut counts);
    assert_eq!(held, vec![]);
    let changed = start + Duration::from_millis(20);
    assert_eq!(
        show(&mut tracker, &mut counts, 2, "Lunch thread, 2", changed),
        vec![]
    );

    let due = tracker.due(withdrawn + INTERVAL);
    assert_eq!(
        due,
        vec![
            Publication::Remove(local_id("window-1")),
            Publication::Change(local_id("window-2"), facts(&reading(2, "Lunch thread, 2"))),
        ]
    );
}

#[test]
fn an_update_back_to_what_was_published_is_not_counted_as_coalesced() {
    let start = Instant::now();
    let mut tracker = WindowTracker::new(INTERVAL, 10);
    let mut counts = Counts::default();
    let _ = show(&mut tracker, &mut counts, 1, "Garden plan", start);
    let soon = start + Duration::from_millis(10);
    assert_eq!(
        show(&mut tracker, &mut counts, 1, "Garden plan, 2", soon),
        vec![]
    );
    assert_eq!(counts.get(category::UPDATES_COALESCED), 1);
    let sooner = start + Duration::from_millis(20);
    assert_eq!(
        show(&mut tracker, &mut counts, 1, "Garden plan", sooner),
        vec![]
    );
    assert_eq!(counts.get(category::UPDATES_COALESCED), 1);
    assert_eq!(tracker.due(start + INTERVAL), vec![]);
}
