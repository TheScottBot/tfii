//! The publishing rule (section 9): only windows with the standard window
//! subrole and a title, from an application with a bundle identifier and a
//! name, each within the schema's bounds. Experiment 1 found a Finder window
//! with neither, which is not a window anyone searches for.

use tfii_provider_macos_windows::provider_values::STANDARD_WINDOW_SUBROLE;
use tfii_provider_macos_windows::publishing_rule::Unpublishable;
use tfii_provider_macos_windows::window_system::RunningApplication;

use crate::fixtures::{
    ChangeSummary, EDITOR, EDITOR_BUNDLE, EDITOR_NAME, FILES, FILES_BUNDLE, FILES_NAME, TestClock,
    changes_in, editor_signalled, local_id_titled, provider_over, snapshot_in,
    started_with_snapshot, titles_of,
};
use crate::window_system_double::{DoubleWindowState, WindowSystemDouble};

fn window(window: u64, title: Option<&str>, subrole: Option<&str>) -> DoubleWindowState {
    DoubleWindowState {
        window,
        title: title.map(str::to_owned),
        subrole: subrole.map(str::to_owned),
        minimised: false,
        frame: None,
    }
}

fn published_titles(double: &WindowSystemDouble) -> Vec<String> {
    let mut provider = provider_over(double);
    titles_of(&snapshot_in(&provider.start(TestClock::new().at(0))).expect("snapshot"))
}

#[test]
fn an_untitled_window_without_a_standard_subrole_is_never_published() {
    let double = WindowSystemDouble::trusted();
    double.launch(FILES, FILES_BUNDLE, FILES_NAME);
    double.open_window(FILES, window(1, None, Some("AXUnknown")));
    double.open(FILES, 2, "Documents");
    assert_eq!(published_titles(&double), vec!["Documents"]);
}

#[test]
fn a_titled_window_without_the_standard_subrole_is_never_published() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    double.open_window(EDITOR, window(1, Some("Settings"), Some("AXDialog")));
    double.open_window(EDITOR, window(2, Some("Palette"), None));
    double.open(EDITOR, 3, "Plan of the week");
    assert_eq!(published_titles(&double), vec!["Plan of the week"]);
}

#[test]
fn a_standard_window_with_no_empty_or_blank_title_is_never_published() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    for (number, title) in [(1, None), (2, Some("")), (3, Some("  \t "))] {
        double.open_window(EDITOR, window(number, title, Some(STANDARD_WINDOW_SUBROLE)));
    }
    assert_eq!(published_titles(&double), Vec::<String>::new());
}

#[test]
fn a_window_that_gains_a_title_is_added_and_one_that_loses_it_is_removed() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    double.open_window(EDITOR, window(1, None, Some(STANDARD_WINDOW_SUBROLE)));
    double.open(EDITOR, 2, "Plan of the week");
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    let titled_id = local_id_titled(&snapshot, "Plan of the week");
    double.retitle(1, Some("Untitled draft, now named"));
    double.retitle(2, None);
    editor_signalled(&mut provider, clock.at(5_000));
    let changes = changes_in(&provider.due_work(clock.at(5_200)));
    assert!(
        matches!(changes.as_slice(), [ChangeSummary::Added { title, .. }] if title == "Untitled draft, now named"),
        "{changes:?}"
    );
    assert_eq!(
        changes_in(&provider.due_work(clock.at(6_200))),
        vec![ChangeSummary::Removed {
            local_id: titled_id
        }],
        "the removal waits the coalescing interval, in case the title returns"
    );
}

#[test]
fn a_title_of_only_invisible_characters_is_untitled_and_one_with_any_visible_character_is_kept() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    let invisible = [
        "\u{200b}\u{200c}\u{200d}",
        "\u{2060}\u{feff}\u{00ad}",
        "\u{202e}\u{2066}\u{2069}\u{200e}",
        "\u{3000}\u{00a0}\u{3164}\u{115f}",
        "\u{0007}\u{001b}\u{0085}",
    ];
    for (number, title) in (1_u64..).zip(invisible) {
        double.open_window(
            EDITOR,
            window(number, Some(title), Some(STANDARD_WINDOW_SUBROLE)),
        );
    }
    double.open(EDITOR, 9, "\u{200b}Plan\u{200b}");
    let (provider, _, snapshot) = started_with_snapshot(&double);
    assert_eq!(
        titles_of(&snapshot),
        vec!["\u{200b}Plan\u{200b}".to_owned()]
    );
    assert_eq!(
        provider
            .counters()
            .count(Unpublishable::Untitled.category()),
        5
    );
}

#[test]
fn an_application_without_a_bundle_identifier_or_a_name_publishes_no_windows_and_is_counted() {
    let double = WindowSystemDouble::trusted();
    double.launch_application(RunningApplication {
        process_id: 201,
        bundle_identifier: None,
        display_name: Some("No bundle".to_owned()),
        launch_identity: 1,
    });
    double.open(201, 1, "Unbundled window");
    double.launch_application(RunningApplication {
        process_id: 202,
        bundle_identifier: Some("org.example.nameless".to_owned()),
        display_name: None,
        launch_identity: 2,
    });
    double.open(202, 2, "Nameless window");
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    double.open(EDITOR, 3, "Plan of the week");
    let (provider, _, snapshot) = started_with_snapshot(&double);
    assert_eq!(titles_of(&snapshot), vec!["Plan of the week"]);
    assert_eq!(provider.counters().count("no_bundle_identifier"), 1);
    assert_eq!(provider.counters().count("no_application_name"), 1);
}

#[test]
fn values_past_the_schema_bounds_are_refused_not_truncated_and_counted() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    let at_bound = "t".repeat(1024);
    let past_bound = "t".repeat(1025);
    double.open(EDITOR, 1, &at_bound);
    double.open(EDITOR, 2, &past_bound);
    double.launch(301, &format!("org.{}", "b".repeat(252)), "Long bundle");
    double.open(301, 3, "Window of a long bundle");
    double.launch(302, "org.example.longname", &"n".repeat(129));
    double.open(302, 4, "Window of a long name");
    let (provider, _, snapshot) = started_with_snapshot(&double);
    assert_eq!(titles_of(&snapshot), vec![at_bound]);
    assert_eq!(provider.counters().count("title_past_bound"), 1);
    assert_eq!(provider.counters().count("bundle_identifier_past_bound"), 1);
    assert_eq!(provider.counters().count("application_name_past_bound"), 1);
}

#[test]
fn windows_left_unpublished_are_counted_by_reason() {
    let double = WindowSystemDouble::trusted();
    double.launch(FILES, FILES_BUNDLE, FILES_NAME);
    double.open_window(FILES, window(1, None, Some("AXUnknown")));
    double.open_window(FILES, window(2, None, Some(STANDARD_WINDOW_SUBROLE)));
    let mut provider = provider_over(&double);
    let _ = provider.start(TestClock::new().at(0));
    assert_eq!(provider.counters().count("not_a_standard_window"), 1);
    assert_eq!(provider.counters().count("untitled"), 1);
}
