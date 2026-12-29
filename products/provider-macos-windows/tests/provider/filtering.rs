//! The publishing rule (section 9): only titled windows with the standard
//! window subrole, or that report themselves minimised whatever their subrole
//! (T7a), from an application with a bundle identifier and a name, each
//! within the schema's bounds. Experiment 1 found a Finder window with
//! neither a standard subrole nor a title, which is not a window anyone
//! searches for; experiment 16 found a minimised Firefox window reporting
//! `AXDialog`.

use tfii_protocol::generated::{FocusOutcome, LocalId, ProvidedThing, ProviderChange};
use tfii_provider_macos_windows::provider_values::{
    BROWSER_BUNDLE_IDENTIFIERS, STANDARD_WINDOW_SUBROLE,
};
use tfii_provider_macos_windows::publishing_rule::Unpublishable;
use tfii_provider_macos_windows::window_provider::{Outgoing, WindowProvider};
use tfii_provider_macos_windows::window_system::{PlatformSignal, RunningApplication};

use crate::fixtures::{
    ChangeSummary, EDITOR, EDITOR_BUNDLE, EDITOR_NAME, FILES, FILES_BUNDLE, FILES_NAME, TestClock,
    as_json, changes_in, editor_signalled, local_id_titled, provider_over, snapshot_in,
    started_with_snapshot, titles_of,
};
use crate::window_system_double::{DoubleWindowState, FocusStep, WindowSystemDouble};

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

/// The blank title test is the shared rule plus white space
/// (`tfii-displayable-text`, F1): tag characters, the soft hyphen, the
/// Mongolian vowel separator, the interlinear annotation characters, the
/// deprecated format characters, and joiners or selectors with nothing to
/// modify are all blank; a joined emoji or a subdivision flag shows.
#[test]
fn a_title_of_only_shared_invisible_characters_is_untitled_and_joined_emoji_are_kept() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, EDITOR_BUNDLE, EDITOR_NAME);
    let invisible = [
        "\u{e0001}\u{e0065}\u{e006e}\u{e007f}",
        "\u{ad}\u{180e}\u{fff9}\u{fffa}\u{fffb}",
        "\u{206a}\u{206b}\u{206c}\u{206d}\u{206e}\u{206f}",
        "\u{fe0f}\u{200d}\u{e0100} \u{180b}",
        "\u{13430}\u{1bca0}\u{1d173}\u{2028}",
    ];
    for (number, title) in (1_u64..).zip(invisible) {
        double.open_window(
            EDITOR,
            window(number, Some(title), Some(STANDARD_WINDOW_SUBROLE)),
        );
    }
    let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
    let wales = "\u{1f3f4}\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f}";
    double.open(EDITOR, 8, family);
    double.open(EDITOR, 9, wales);
    let (provider, _, snapshot) = started_with_snapshot(&double);
    let mut titles = titles_of(&snapshot);
    titles.sort();
    let mut expected = vec![family.to_owned(), wales.to_owned()];
    expected.sort();
    assert_eq!(titles, expected, "published exactly as read");
    assert_eq!(
        provider
            .counters()
            .count(Unpublishable::Untitled.category()),
        5
    );
}

/// The provider's blank test agrees with every case the command line and
/// the panel share.
#[test]
fn the_blank_title_test_agrees_with_every_shared_case() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../shared/rust/tfii-displayable-text/testdata/displayable-cases.json");
    let cases: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("cases readable"))
            .expect("cases are JSON");
    let cases = cases.as_array().expect("a list of cases");
    assert!(cases.len() >= 40);
    for case in cases {
        let text = case["text"].as_str().expect("text");
        let shows = case["shows_anything"].as_bool().expect("shows_anything");
        assert_eq!(
            tfii_provider_macos_windows::publishing_rule::shows_anything(text),
            shows,
            "{}",
            case["why"]
        );
    }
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

// A titled window that reports itself minimised is published whatever its
// subrole (T7a, the author's decision of 13 December 2026): experiment 16
// found a minimised Firefox window reporting `AXDialog`, which the standard
// subrole alone would drop from search while minimised. Every name below is
// invented; the browser stands for any application that changes a window's
// subrole as it minimises it.

const BROWSER: u32 = 104;
const BROWSER_BUNDLE: &str = "org.example.browser";
const BROWSER_NAME: &str = "Browser";
const DIALOG_SUBROLE: &str = "AXDialog";

fn window_reporting(
    number: u64,
    title: Option<&str>,
    subrole: Option<&str>,
    minimised: bool,
) -> DoubleWindowState {
    DoubleWindowState {
        minimised,
        ..window(number, title, subrole)
    }
}

fn browser_with(windows: Vec<DoubleWindowState>) -> WindowSystemDouble {
    let double = WindowSystemDouble::trusted();
    double.launch(BROWSER, BROWSER_BUNDLE, BROWSER_NAME);
    for state in windows {
        double.open_window(BROWSER, state);
    }
    double
}

fn set_subrole(double: &WindowSystemDouble, window: u64, subrole: Option<&str>) {
    double.change(|state| {
        for candidate in state
            .applications
            .iter_mut()
            .flat_map(|application| application.windows.iter_mut())
            .filter(|candidate| candidate.window == window)
        {
            candidate.subrole = subrole.map(str::to_owned);
        }
    });
}

/// Minimises a window as experiment 16 saw Firefox do it: minimised, and
/// reporting the dialog subrole while it is.
fn minimise_as_the_browser_does(double: &WindowSystemDouble, window: u64) {
    double.set_minimised(window, true);
    set_subrole(double, window, Some(DIALOG_SUBROLE));
}

/// Restores a window minimised by [`minimise_as_the_browser_does`] to the
/// standard window it was.
fn restore_as_the_browser_does(double: &WindowSystemDouble, window: u64) {
    double.set_minimised(window, false);
    set_subrole(double, window, Some(STANDARD_WINDOW_SUBROLE));
}

/// The browser's observer reports a change at `signalled`; returns what the
/// provider publishes when it reads 100 milliseconds later.
fn browser_read(
    provider: &mut WindowProvider<WindowSystemDouble>,
    clock: TestClock,
    signalled: u64,
) -> Vec<Outgoing> {
    provider.note_signals(
        vec![PlatformSignal::WindowsChanged(BROWSER)],
        clock.at(signalled),
    );
    provider.due_work(clock.at(signalled + 100))
}

fn minimised_value(thing: &ProvidedThing) -> String {
    as_json(thing)["details"]["metadata"][0]["value"]
        .as_str()
        .expect("every window says whether it is minimised")
        .to_owned()
}

/// Each added or changed window's minimised value, in order.
fn minimised_values_in(outgoing: &[Outgoing]) -> Vec<String> {
    let mut values = Vec::new();
    for message in outgoing {
        let Outgoing::Changes(changes) = message else {
            continue;
        };
        for change in changes {
            if let ProviderChange::Added { thing } | ProviderChange::Changed { thing } = change {
                values.push(minimised_value(thing));
            }
        }
    }
    values
}

/// The browser with one standard window, "Reading list", published at the
/// start, with the provider, its clock and the window's local id.
fn reading_list_published() -> (
    WindowSystemDouble,
    WindowProvider<WindowSystemDouble>,
    TestClock,
    String,
) {
    let double = browser_with(vec![]);
    double.open(BROWSER, 1, "Reading list");
    let (provider, clock, snapshot) = started_with_snapshot(&double);
    let reading_list = local_id_titled(&snapshot, "Reading list");
    (double, provider, clock, reading_list)
}

/// As [`reading_list_published`], then minimised as the browser does and read
/// at 5 seconds.
fn reading_list_minimised_as_the_browser_does() -> (
    WindowSystemDouble,
    WindowProvider<WindowSystemDouble>,
    TestClock,
    String,
) {
    let (double, mut provider, clock, reading_list) = reading_list_published();
    minimise_as_the_browser_does(&double, 1);
    let _ = browser_read(&mut provider, clock, 5_000);
    (double, provider, clock, reading_list)
}

/// The messages publish exactly one change, to the window `local_id` titled
/// "Reading list", saying whether it is now `minimised`.
fn assert_reading_list_changed(outgoing: &[Outgoing], local_id: &str, minimised: &str) {
    assert_eq!(
        changes_in(outgoing),
        vec![ChangeSummary::Changed {
            local_id: local_id.to_owned(),
            title: "Reading list".to_owned(),
        }]
    );
    assert_eq!(minimised_values_in(outgoing), vec![minimised]);
}

/// The browser's observer reports a change at `signalled` and the read 100
/// milliseconds later publishes nothing.
fn assert_browser_read_publishes_nothing(
    provider: &mut WindowProvider<WindowSystemDouble>,
    clock: TestClock,
    signalled: u64,
) {
    assert_eq!(
        changes_in(&browser_read(provider, clock, signalled)),
        vec![]
    );
}

#[test]
fn a_titled_window_that_reports_itself_minimised_is_published_whatever_its_subrole() {
    let double = browser_with(vec![
        window_reporting(1, Some("Reading list"), Some(DIALOG_SUBROLE), true),
        window_reporting(2, Some("Recipes to try"), None, true),
        window_reporting(3, Some("Colour picker"), Some("AXFloatingWindow"), true),
        window_reporting(4, Some("Save changes?"), Some("AXSystemDialog"), true),
    ]);
    let (provider, _, snapshot) = started_with_snapshot(&double);
    assert_eq!(
        titles_of(&snapshot),
        vec![
            "Reading list",
            "Recipes to try",
            "Colour picker",
            "Save changes?"
        ]
    );
    assert!(
        snapshot.iter().all(|thing| minimised_value(thing) == "yes"),
        "each says it is minimised"
    );
    assert_eq!(
        provider
            .counters()
            .count(Unpublishable::NotAStandardWindow.category()),
        0
    );
}

#[test]
fn a_titled_window_of_another_subrole_that_is_not_minimised_is_still_withheld_and_counted() {
    let double = browser_with(vec![
        window_reporting(1, Some("Preferences"), Some(DIALOG_SUBROLE), false),
        window_reporting(2, Some("Palette"), None, false),
        window_reporting(3, Some("Reading list"), Some(DIALOG_SUBROLE), true),
    ]);
    let (provider, _, snapshot) = started_with_snapshot(&double);
    assert_eq!(titles_of(&snapshot), vec!["Reading list"]);
    assert_eq!(
        provider
            .counters()
            .count(Unpublishable::NotAStandardWindow.category()),
        2
    );
}

#[test]
fn an_untitled_or_blank_minimised_window_is_never_published_whatever_its_subrole() {
    let double = browser_with(vec![
        window_reporting(1, None, Some(DIALOG_SUBROLE), true),
        window_reporting(2, Some(" \u{200b} "), Some(DIALOG_SUBROLE), true),
        window_reporting(3, Some(""), None, true),
        window_reporting(4, None, Some(STANDARD_WINDOW_SUBROLE), true),
    ]);
    let (provider, _, snapshot) = started_with_snapshot(&double);
    assert_eq!(titles_of(&snapshot), Vec::<String>::new());
    assert_eq!(
        provider
            .counters()
            .count(Unpublishable::Untitled.category()),
        4
    );
}

#[test]
fn a_window_minimised_and_restored_as_the_browser_does_stays_published_and_says_which_it_is() {
    let (double, mut provider, clock, reading_list) = reading_list_published();

    minimise_as_the_browser_does(&double, 1);
    let minimised = browser_read(&mut provider, clock, 5_000);
    assert_reading_list_changed(&minimised, &reading_list, "yes");
    assert_eq!(
        changes_in(&provider.due_work(clock.at(7_000))),
        vec![],
        "no removal follows once the interval has passed"
    );

    restore_as_the_browser_does(&double, 1);
    let restored = browser_read(&mut provider, clock, 10_000);
    assert_reading_list_changed(&restored, &reading_list, "no");
    assert_eq!(changes_in(&provider.due_work(clock.at(12_000))), vec![]);
}

#[test]
fn a_restore_that_reports_the_dialog_subrole_for_a_moment_publishes_no_removal() {
    let (double, mut provider, clock, reading_list) = reading_list_minimised_as_the_browser_does();

    // Restored, but still a dialog for a moment before it says it is standard.
    double.set_minimised(1, false);
    assert_browser_read_publishes_nothing(&mut provider, clock, 10_000);
    set_subrole(&double, 1, Some(STANDARD_WINDOW_SUBROLE));
    let restored = browser_read(&mut provider, clock, 10_400);
    assert_reading_list_changed(&restored, &reading_list, "no");
    assert_eq!(changes_in(&provider.due_work(clock.at(12_000))), vec![]);
}

#[test]
fn a_minimise_that_reports_the_dialog_subrole_before_it_reports_minimised_publishes_no_removal() {
    let (double, mut provider, clock, reading_list) = reading_list_published();

    set_subrole(&double, 1, Some(DIALOG_SUBROLE));
    assert_browser_read_publishes_nothing(&mut provider, clock, 5_000);
    double.set_minimised(1, true);
    let minimised = browser_read(&mut provider, clock, 5_400);
    assert_reading_list_changed(&minimised, &reading_list, "yes");
    assert_eq!(changes_in(&provider.due_work(clock.at(7_000))), vec![]);
}

#[test]
fn a_window_restored_as_a_dialog_is_withdrawn_once_the_interval_passes() {
    let (double, mut provider, clock, reading_list) = reading_list_minimised_as_the_browser_does();

    double.set_minimised(1, false);
    assert_browser_read_publishes_nothing(&mut provider, clock, 10_000);
    assert_eq!(
        changes_in(&provider.due_work(clock.at(11_200))),
        vec![ChangeSummary::Removed {
            local_id: reading_list
        }],
        "a dialog that is not minimised is withheld, as before"
    );
}

#[test]
fn a_window_first_seen_minimised_as_a_dialog_keeps_its_local_id_when_restored() {
    let double = browser_with(vec![window_reporting(
        1,
        Some("Reading list"),
        Some(DIALOG_SUBROLE),
        true,
    )]);
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    let reading_list = local_id_titled(&snapshot, "Reading list");
    restore_as_the_browser_does(&double, 1);
    let restored = browser_read(&mut provider, clock, 5_000);
    assert_reading_list_changed(&restored, &reading_list, "no");
}

#[test]
fn focusing_a_minimised_window_of_another_subrole_unminimises_raises_then_activates() {
    let double = browser_with(vec![window_reporting(
        1,
        Some("Reading list"),
        Some(DIALOG_SUBROLE),
        true,
    )]);
    let (mut provider, _, snapshot) = started_with_snapshot(&double);
    let reading_list =
        LocalId::try_from(local_id_titled(&snapshot, "Reading list")).expect("a short local id");
    let outcome = provider.focus(&reading_list);
    assert!(matches!(outcome, FocusOutcome::Focused), "{outcome:?}");
    assert_eq!(
        double.focus_steps(),
        vec![
            FocusStep::Unminimised(1),
            FocusStep::Raised(1),
            FocusStep::Activated(BROWSER),
            FocusStep::AwaitedActivation(BROWSER),
        ]
    );
    assert!(!double.minimised(1), "the minimised window is restored");
}

/// A browser titles its window after the page in front, so nothing sent about
/// one holds any of its title, whichever browser it is and however its
/// identifier is written.
#[test]
fn a_browser_s_window_is_published_without_its_title() {
    for bundle_identifier in BROWSER_BUNDLE_IDENTIFIERS
        .iter()
        .map(|identifier| (*identifier).to_owned())
        .chain(["ORG.MOZILLA.FIREFOX".to_owned()])
    {
        let double = WindowSystemDouble::trusted();
        double.launch(BROWSER, &bundle_identifier, "Fjord");
        double.open(BROWSER, 1, "Savings at Example Bank (Private Browsing)");
        double.open(BROWSER, 2, "Weather");
        double.set_minimised(2, true);
        let (_, _, snapshot) = started_with_snapshot(&double);
        assert_eq!(
            titles_of(&snapshot),
            ["Fjord window", "Fjord window"],
            "{bundle_identifier}"
        );
        let sent = serde_json::to_string(&snapshot).expect("JSON");
        assert!(
            !sent.contains("Savings") && !sent.contains("Weather"),
            "{sent}"
        );
        for thing in &snapshot {
            let anchors = thing.details.anchors.as_ref().expect("anchors");
            assert_eq!(anchors.window_title, None, "a withheld title is no anchor");
            assert!(anchors.process_id.is_some());
        }
    }
}

/// Named here one by one, so that none leaves the list unnoticed.
#[test]
fn the_browsers_most_used_are_listed() {
    for browser in [
        "com.apple.Safari",
        "com.brave.Browser",
        "com.google.Chrome",
        "com.microsoft.edgemac",
        "com.operasoftware.Opera",
        "com.vivaldi.Vivaldi",
        "company.thebrowser.Browser",
        "net.librewolf.librewolf",
        "org.chromium.Chromium",
        "org.mozilla.firefox",
        "org.torproject.torbrowser",
    ] {
        assert!(BROWSER_BUNDLE_IDENTIFIERS.contains(&browser), "{browser}");
    }
}

/// The bound is on what is sent, and a withheld title is not.
#[test]
fn a_browser_s_window_whose_own_title_is_past_the_bound_is_published() {
    let double = WindowSystemDouble::trusted();
    double.launch(BROWSER, "org.mozilla.firefox", "Fjord");
    double.open(BROWSER, 1, &"p".repeat(5_000));
    assert_eq!(published_titles(&double), ["Fjord window"]);
}

/// The page in front changing is not a change to what is published.
#[test]
fn a_browser_s_window_whose_page_changes_sends_nothing() {
    let double = WindowSystemDouble::trusted();
    double.launch(BROWSER, "org.mozilla.firefox", "Fjord");
    double.open(BROWSER, 1, "Weather");
    let (mut provider, clock, _) = started_with_snapshot(&double);
    double.retitle(1, Some("Savings at Example Bank"));
    provider.note_signals(
        vec![PlatformSignal::WindowsChanged(BROWSER)],
        clock.at(5_000),
    );
    assert_eq!(changes_in(&provider.due_work(clock.at(5_200))), vec![]);
    assert_eq!(changes_in(&provider.due_work(clock.at(25_000))), vec![]);
}

/// An application whose identifier only starts like a browser's keeps its
/// title, which is an anchor too.
#[test]
fn an_application_that_is_no_browser_keeps_its_titles() {
    let double = WindowSystemDouble::trusted();
    double.launch(EDITOR, "org.mozilla.firefox.notes", EDITOR_NAME);
    double.open(EDITOR, 1, "Plan of the week");
    let (_, _, snapshot) = started_with_snapshot(&double);
    assert_eq!(titles_of(&snapshot), ["Plan of the week"]);
    let anchors = snapshot[0].details.anchors.as_ref().expect("anchors");
    assert_eq!(
        anchors
            .window_title
            .as_ref()
            .map(|title| title.as_str().to_owned()),
        Some("Plan of the week".to_owned())
    );
}
