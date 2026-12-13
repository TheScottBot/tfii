//! Enumeration (section 9): every titled window of every regular
//! application that is a standard window or minimised, whatever its subrole
//! then (T7a), is published, with its title, application, minimised state
//! and anchors.

use std::collections::BTreeSet;

use serde_json::json;
use tfii_provider_macos_windows::provider_values::STANDARD_WINDOW_SUBROLE;
use tfii_provider_macos_windows::window_system::WindowFrame;

use crate::fixtures::{
    CHAT, CHAT_BUNDLE, CHAT_NAME, EDITOR, EDITOR_BUNDLE, EDITOR_NAME, TestClock, as_json,
    changes_in, desk_with_three_windows, editor_signalled, local_id_titled, provider_over,
    snapshot_in, started_over, started_with_snapshot, thing_titled, titles_of,
};
use crate::window_system_double::{DoubleWindowState, WindowSystemDouble};

#[test]
fn the_snapshot_lists_every_standard_titled_window_of_every_regular_application() {
    let double = desk_with_three_windows();
    let (_provider, _, started) = started_over(&double);
    let snapshot = snapshot_in(&started).expect("a snapshot is sent at the start");
    assert_eq!(
        titles_of(&snapshot),
        vec!["Plan of the week", "Shopping list", "General channel"]
    );
}

#[test]
fn each_window_is_published_with_its_title_application_minimised_state_and_anchors() {
    let double = desk_with_three_windows();
    let (_provider, _, snapshot) = started_with_snapshot(&double);
    let thing = thing_titled(&snapshot, "General channel");
    let published = as_json(thing);
    assert_eq!(
        published["details"],
        json!({
            "title": "General channel",
            "kind": "macos.window",
            "application": { "bundle_identifier": CHAT_BUNDLE, "display_name": CHAT_NAME },
            "focusable": { "state": "focusable" },
            "icon": { "source": "bundle", "bundle_identifier": CHAT_BUNDLE },
            "metadata": [{ "name": "minimised", "value": "no", "searchable": false }],
            "anchors": {
                "process_id": CHAT,
                "window_title": "General channel",
                "bounds": { "x": 10, "y": 20, "width": 800, "height": 600 }
            }
        })
    );
    assert!(
        published.get("parent_local_id").is_none(),
        "a window has no parent Thing"
    );
}

#[test]
fn a_minimised_window_is_published_and_says_so() {
    let double = desk_with_three_windows();
    double.set_minimised(2, true);
    let (_provider, _, snapshot) = started_with_snapshot(&double);
    let thing = thing_titled(&snapshot, "Shopping list");
    assert_eq!(
        as_json(thing)["details"]["metadata"],
        json!([{ "name": "minimised", "value": "yes", "searchable": false }])
    );
}

#[test]
fn local_ids_are_unique_and_a_window_keeps_its_local_id_across_reads() {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    let local_ids: BTreeSet<String> = snapshot
        .iter()
        .map(|thing| thing.local_id.to_string())
        .collect();
    assert_eq!(local_ids.len(), 3);
    editor_signalled(&mut provider, clock.at(10));
    let after_reread = provider.due_work(clock.at(20_000));
    assert_eq!(
        changes_in(&after_reread),
        vec![],
        "an unchanged window is the same Thing on every read"
    );
}

#[test]
fn a_closed_window_s_local_id_is_never_given_to_a_window_opened_later() {
    let double = desk_with_three_windows();
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    let closed_id = local_id_titled(&snapshot, "Shopping list");
    double.close(2);
    double.open(EDITOR, 4, "Shopping list");
    editor_signalled(&mut provider, clock.at(10));
    let changes = changes_in(&provider.due_work(clock.at(500)));
    assert_eq!(
        changes.len(),
        2,
        "one removal and one addition: {changes:?}"
    );
    let added_id = changes
        .iter()
        .find_map(|change| match change {
            crate::fixtures::ChangeSummary::Added { local_id, .. } => Some(local_id.clone()),
            _ => None,
        })
        .expect("the new window is added");
    assert_ne!(added_id, closed_id);
}

#[test]
fn fractional_frames_are_rounded_and_a_frame_past_the_schema_bounds_is_left_out() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    let standard = |window, title: &str, frame| DoubleWindowState {
        window,
        title: Some(title.to_owned()),
        subrole: Some(STANDARD_WINDOW_SUBROLE.to_owned()),
        minimised: false,
        frame: Some(frame),
    };
    double.open_window(
        EDITOR,
        standard(
            1,
            "Rounded",
            WindowFrame {
                left: -10.6,
                top: 20.4,
                width: 799.5,
                height: 600.49,
            },
        ),
    );
    double.open_window(
        EDITOR,
        standard(
            2,
            "Far away",
            WindowFrame {
                left: 2_000_000.0,
                top: 0.0,
                width: 100.0,
                height: 100.0,
            },
        ),
    );
    let (_provider, _, snapshot) = started_with_snapshot(&double);
    assert_eq!(
        as_json(&snapshot[0])["details"]["anchors"]["bounds"],
        json!({ "x": -11, "y": 20, "width": 800, "height": 600 })
    );
    assert_eq!(
        titles_of(&snapshot),
        vec!["Rounded", "Far away"],
        "a frame past the bounds leaves the window published"
    );
    assert!(
        as_json(&snapshot[1])["details"]["anchors"]
            .get("bounds")
            .is_none()
    );
}

#[test]
fn every_running_regular_application_is_watched_from_the_start() {
    let double = desk_with_three_windows();
    let mut provider = provider_over(&double);
    let _ = provider.start(TestClock::new().at(0));
    assert_eq!(
        double.inspect(|state| state.watched.clone()),
        BTreeSet::from([EDITOR, CHAT])
    );
}
