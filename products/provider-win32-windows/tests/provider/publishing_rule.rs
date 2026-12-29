//! The publishing rule (section 9, specification revision 27): one test per exclusion, each through
//! the provider's snapshot and its count, beside the case each exclusion
//! makes an exception for.

use tfii_protocol::bounded::BoundedInteger;
use tfii_protocol::generated::Icon;
use tfii_provider_win32_windows::observability::category;
use tfii_provider_win32_windows::provider_values::{BROWSER_EXECUTABLES, TFII_EXECUTABLES};
use tfii_provider_win32_windows::publishing_rule::{Unpublishable, is_tfii_executable};
use tfii_provider_win32_windows::window_system::{
    APP_WINDOW_STYLE, CHILD_STYLE, Cloaking, Elevation, FrameHost, NO_ACTIVATE_STYLE,
    PlatformSignal, TOOL_WINDOW_STYLE, WindowReading, WindowRectangle,
};

use crate::double::Win32Double;
use crate::fixtures::{
    CHAT, CHAT_DESCRIPTION, CHAT_EXECUTABLE, NOTES, assert_none, change_lines, changed_things,
    desk_of_three, id_of, snapshot, started, titles,
};

const PROBE: u64 = 31;
const PROBE_TITLE: &str = "Window under test";

/// The titles published when the desk of three also holds the window under
/// test, shaped by `shape`, and how many windows were counted for `reason`.
fn published_with(
    shape: impl FnOnce(&mut WindowReading),
    reason: Unpublishable,
) -> (Vec<String>, u64) {
    let double = desk_of_three();
    double.open(PROBE, CHAT, PROBE_TITLE);
    double.change(PROBE, shape);
    let (provider, _, opening) = started(&double);
    (
        titles(&snapshot(&opening)),
        provider.counts().get(reason.category()),
    )
}

fn assert_withheld(shape: impl FnOnce(&mut WindowReading), reason: Unpublishable) {
    let (published, counted) = published_with(shape, reason);
    assert_eq!(
        published,
        ["Garden plan", "Reading list", "Lunch thread"],
        "withheld as {reason:?}"
    );
    assert_eq!(counted, 1, "counted once as {reason:?}");
}

fn assert_published(shape: impl FnOnce(&mut WindowReading)) {
    let (published, _) = published_with(shape, Unpublishable::Hidden);
    assert!(
        published.iter().any(|title| title == PROBE_TITLE),
        "{published:?}"
    );
}

#[test]
fn an_ordinary_visible_titled_top_level_window_is_published() {
    assert_published(|_| {});
}

#[test]
fn a_child_window_is_withheld() {
    assert_withheld(
        |reading| reading.styles.style |= CHILD_STYLE,
        Unpublishable::Child,
    );
}

#[test]
fn a_hidden_window_is_withheld() {
    assert_withheld(|reading| reading.visible = false, Unpublishable::Hidden);
}

#[test]
fn a_window_without_a_title_is_withheld() {
    assert_withheld(|reading| reading.title = None, Unpublishable::Untitled);
}

#[test]
fn a_window_titled_only_with_invisible_characters_is_withheld() {
    assert_withheld(
        |reading| reading.title = Some("\u{200B} \u{2060}".to_owned()),
        Unpublishable::Untitled,
    );
}

#[test]
fn a_tool_window_is_withheld() {
    assert_withheld(
        |reading| reading.styles.extended_style |= TOOL_WINDOW_STYLE,
        Unpublishable::ToolWindow,
    );
}

#[test]
fn a_tool_window_that_asks_for_the_taskbar_is_published() {
    assert_published(|reading| {
        reading.styles.extended_style |= TOOL_WINDOW_STYLE | APP_WINDOW_STYLE;
    });
}

#[test]
fn an_owned_window_is_withheld() {
    assert_withheld(|reading| reading.owned = true, Unpublishable::Owned);
}

#[test]
fn an_owned_window_that_asks_for_the_taskbar_is_published() {
    assert_published(|reading| {
        reading.owned = true;
        reading.styles.extended_style |= APP_WINDOW_STYLE;
    });
}

#[test]
fn a_window_that_never_activates_is_withheld() {
    assert_withheld(
        |reading| reading.styles.extended_style |= NO_ACTIVATE_STYLE,
        Unpublishable::NonActivating,
    );
}

#[test]
fn a_window_that_never_activates_but_asks_for_the_taskbar_is_published() {
    assert_published(|reading| {
        reading.styles.extended_style |= NO_ACTIVATE_STYLE | APP_WINDOW_STYLE;
    });
}

#[test]
fn a_window_with_no_width_is_withheld() {
    assert_withheld(
        |reading| {
            reading.rectangle = Some(WindowRectangle {
                left: 40,
                top: 40,
                right: 40,
                bottom: 400,
            });
        },
        Unpublishable::ZeroSized,
    );
}

#[test]
fn a_window_with_no_height_is_withheld() {
    assert_withheld(
        |reading| {
            reading.rectangle = Some(WindowRectangle {
                left: 40,
                top: 400,
                right: 400,
                bottom: 400,
            });
        },
        Unpublishable::ZeroSized,
    );
}

#[test]
fn a_minimised_window_of_no_size_is_published() {
    assert_published(|reading| {
        reading.minimised = true;
        reading.rectangle = Some(WindowRectangle {
            left: -32_000,
            top: -32_000,
            right: -32_000,
            bottom: -32_000,
        });
    });
}

#[test]
fn a_window_its_application_cloaks_is_withheld() {
    assert_withheld(
        |reading| reading.cloaking = Cloaking::ByOther,
        Unpublishable::Cloaked,
    );
}

#[test]
fn a_window_the_shell_cloaks_on_the_current_desktop_is_withheld() {
    assert_withheld(
        |reading| {
            reading.cloaking = Cloaking::ByShell {
                on_current_desktop: Some(true),
            };
        },
        Unpublishable::Cloaked,
    );
}

#[test]
fn a_window_the_shell_cloaks_where_the_desktop_cannot_be_asked_is_withheld() {
    assert_withheld(
        |reading| {
            reading.cloaking = Cloaking::ByShell {
                on_current_desktop: None,
            };
        },
        Unpublishable::Cloaked,
    );
}

#[test]
fn a_window_on_another_virtual_desktop_is_published() {
    assert_published(|reading| {
        reading.cloaking = Cloaking::ByShell {
            on_current_desktop: Some(false),
        };
    });
}

#[test]
fn a_window_whose_cloak_cannot_be_read_is_published() {
    assert_published(|reading| reading.cloaking = Cloaking::Unreadable);
}

#[test]
fn a_title_past_the_schema_bound_is_withheld_not_truncated() {
    assert_withheld(
        |reading| reading.title = Some("long ".repeat(300)),
        Unpublishable::TitlePastBound,
    );
}

#[test]
fn a_window_withheld_for_several_reasons_is_counted_once_under_the_first() {
    let (_, counted_hidden) = published_with(
        |reading| {
            reading.visible = false;
            reading.title = None;
            reading.owned = true;
        },
        Unpublishable::Hidden,
    );
    let (_, counted_untitled) = published_with(
        |reading| {
            reading.visible = false;
            reading.title = None;
        },
        Unpublishable::Untitled,
    );
    assert_eq!((counted_hidden, counted_untitled), (1, 0));
}

#[test]
fn the_process_of_a_window_the_rule_excludes_is_never_described() {
    let double = Win32Double::default();
    double.launch(NOTES, "quillnotes.exe", Some("Quill Notes"));
    double.open(PROBE, NOTES, PROBE_TITLE);
    double.change(PROBE, |reading| reading.visible = false);
    let _ = started(&double);
    assert_none(&double.desk().described);
}

#[test]
fn the_application_is_named_by_its_file_description_and_known_by_its_executable() {
    let double = desk_of_three();
    let (_, _, opening) = started(&double);
    let things = snapshot(&opening);
    let chat = things
        .iter()
        .find(|thing| thing.details.title.as_str() == "Lunch thread")
        .expect("the chat window is published");
    assert_eq!(
        chat.details.application.display_name.as_str(),
        CHAT_DESCRIPTION
    );
    assert_eq!(
        chat.details.application.bundle_identifier.as_str(),
        CHAT_EXECUTABLE
    );
    assert!(matches!(
        &chat.details.icon,
        Some(Icon::Bundle { bundle_identifier }) if bundle_identifier.as_str() == CHAT_EXECUTABLE
    ));
}

#[test]
fn an_executable_without_a_description_is_named_by_its_file_name() {
    for description in [None, Some(""), Some("\u{200B}")] {
        let double = Win32Double::default();
        double.launch(NOTES, "plainpad.exe", description);
        double.open(PROBE, NOTES, PROBE_TITLE);
        let (_, _, opening) = started(&double);
        let things = snapshot(&opening);
        assert_eq!(
            things[0].details.application.display_name.as_str(),
            "plainpad.exe",
            "{description:?}"
        );
    }
}

#[test]
fn a_window_whose_process_cannot_be_read_is_withheld_and_counted() {
    let double = Win32Double::default();
    double.desk().processes.insert(
        NOTES,
        Err(tfii_provider_win32_windows::window_system::DescribeFailure::Unreadable),
    );
    double.open(PROBE, NOTES, PROBE_TITLE);
    let (provider, _, opening) = started(&double);
    assert_none(&snapshot(&opening));
    assert_eq!(
        provider
            .counts()
            .get(Unpublishable::ProcessUnreadable.category()),
        1
    );
}

/// The process `ApplicationFrameHost.exe` runs as in these tests.
const FRAME_HOST: u32 = 4_900;

/// The desk of three with a Store application's frame, hosting the chat
/// application's process.
fn desk_with_store_frame() -> Win32Double {
    let double = desk_of_three();
    double.launch(
        FRAME_HOST,
        "ApplicationFrameHost.exe",
        Some("Application Frame Host"),
    );
    double.open(PROBE, FRAME_HOST, "Calculator of sums");
    double.change(PROBE, |reading| {
        reading.frame_host = Some(FrameHost {
            hosted_process_id: Some(CHAT),
        });
    });
    double
}

#[test]
fn a_store_application_frame_is_credited_to_the_process_it_hosts() {
    let double = desk_with_store_frame();
    let (_, _, opening) = started(&double);
    let things = snapshot(&opening);
    let frame = things
        .iter()
        .find(|thing| thing.details.title.as_str() == "Calculator of sums")
        .expect("the frame is published");
    assert_eq!(
        frame.details.application.bundle_identifier.as_str(),
        CHAT_EXECUTABLE
    );
    let anchors = frame.details.anchors.as_ref().expect("anchors");
    assert_eq!(
        anchors.process_id.map(BoundedInteger::get),
        Some(i64::from(CHAT))
    );
}

#[test]
fn a_store_frame_whose_core_window_has_left_stays_credited_to_the_process_it_hosted() {
    let double = desk_with_store_frame();
    let (mut provider, moments, _) = started(&double);
    // Minimised or suspended, the core window is no longer inside the frame.
    double.change(PROBE, |reading| {
        reading.frame_host = Some(FrameHost {
            hosted_process_id: None,
        });
        reading.title = Some("Calculator of sums, again".to_owned());
    });
    provider.note_signal(PlatformSignal::WindowChanged(PROBE), moments.after(2_000));
    let changed = provider.due_work(moments.after(2_200));
    assert_eq!(
        change_lines(&changed),
        ["changed window-4 Calculator of sums, again"]
    );
    assert_eq!(provider.counts().get(category::FRAME_HOST_UNRESOLVED), 0);
    let things = changed_things(&changed);
    assert_eq!(
        things[0].details.application.bundle_identifier.as_str(),
        CHAT_EXECUTABLE,
        "still the hosted application, not the frame host"
    );
}

#[test]
fn one_of_tfiis_own_windows_is_withheld_and_counted() {
    let double = desk_of_three();
    double.launch(4_300, "tfii-panel.exe", Some("tfii"));
    double.open(PROBE, 4_300, PROBE_TITLE);
    let (provider, _, opening) = started(&double);
    assert_eq!(
        titles(&snapshot(&opening)),
        ["Garden plan", "Reading list", "Lunch thread"]
    );
    assert_eq!(
        provider.counts().get(Unpublishable::TfiiWindow.category()),
        1
    );
}

#[test]
fn tfiis_own_executables_are_known_whatever_their_case_and_no_other_is() {
    for own in TFII_EXECUTABLES {
        assert!(is_tfii_executable(own), "{own}");
        assert!(is_tfii_executable(&own.to_ascii_uppercase()), "{own}");
    }
    assert!(!is_tfii_executable("tfii-notes.exe"));
    assert!(!is_tfii_executable(CHAT_EXECUTABLE));
}

#[test]
fn an_elevated_applications_window_is_published_like_any_other_with_the_elevated_mark() {
    let double = desk_of_three();
    double.desk().elevated.insert(CHAT);
    let (provider, _, opening) = started(&double);
    let things = snapshot(&opening);
    assert_eq!(
        titles(&things),
        ["Garden plan", "Reading list", "Lunch thread"]
    );
    assert_eq!(
        provider.elevation_mark(&id_of(&things, "Lunch thread")),
        Some(Elevation::Elevated)
    );
    assert_eq!(
        provider.elevation_mark(&id_of(&things, "Garden plan")),
        Some(Elevation::NotElevated)
    );
    assert_eq!(
        double.desk().elevation_reads,
        [NOTES, CHAT],
        "read once per process, when its first window is published"
    );
}

#[test]
fn every_anchor_is_sent_the_handle_as_the_window_number() {
    let double = desk_of_three();
    let (_, _, opening) = started(&double);
    let things = snapshot(&opening);
    let anchors = things[0].details.anchors.as_ref().expect("anchors");
    assert_eq!(anchors.window_number.map(BoundedInteger::get), Some(11));
    assert_eq!(
        anchors.process_id.map(BoundedInteger::get),
        Some(i64::from(NOTES))
    );
    assert_eq!(
        anchors.window_title.as_ref().map(|title| title.as_str()),
        Some("Garden plan")
    );
    let bounds = anchors.bounds.as_ref().expect("bounds");
    assert_eq!(
        (
            bounds.x.get(),
            bounds.y.get(),
            bounds.width.get(),
            bounds.height.get()
        ),
        (10, 20, 800, 600)
    );
}

#[test]
fn a_minimised_window_is_sent_without_bounds() {
    let double = desk_of_three();
    double.change(11, |reading| reading.minimised = true);
    let (_, _, opening) = started(&double);
    let things = snapshot(&opening);
    let anchors = things[0].details.anchors.as_ref().expect("anchors");
    assert!(anchors.bounds.is_none());
}

const BROWSER: u32 = 4_300;

/// A browser titles its window after the page in front, so nothing sent about
/// one holds any of its title, whichever browser it is and however its
/// executable's name is written.
#[test]
fn a_browser_s_window_is_published_without_its_title() {
    for executable in BROWSER_EXECUTABLES
        .iter()
        .map(|executable| (*executable).to_owned())
        .chain(["MSEdge.EXE".to_owned()])
    {
        let double = Win32Double::default();
        double.launch(BROWSER, &executable, Some("Fjord"));
        double.open(41, BROWSER, "Savings at Example Bank - InPrivate");
        double.open(42, BROWSER, "Weather");
        double.change(42, |reading| reading.minimised = true);
        let (_, _, opening) = started(&double);
        let things = snapshot(&opening);
        assert_eq!(
            titles(&things),
            ["Fjord window", "Fjord window"],
            "{executable}"
        );
        let sent = serde_json::to_string(&things).expect("JSON");
        assert!(
            !sent.contains("Savings") && !sent.contains("Weather"),
            "{sent}"
        );
        for thing in &things {
            let anchors = thing.details.anchors.as_ref().expect("anchors");
            assert_eq!(anchors.window_title, None, "a withheld title is no anchor");
            assert!(anchors.window_number.is_some());
        }
    }
}

/// Named here one by one, so that none leaves the list unnoticed.
#[test]
fn the_browsers_most_used_are_listed() {
    for browser in [
        "brave.exe",
        "chrome.exe",
        "firefox.exe",
        "msedge.exe",
        "opera.exe",
        "vivaldi.exe",
    ] {
        assert!(BROWSER_EXECUTABLES.contains(&browser), "{browser}");
    }
}

/// The page in front changing is not a change to what is published.
#[test]
fn a_browser_s_window_whose_page_changes_sends_nothing() {
    let double = Win32Double::default();
    double.launch(BROWSER, "msedge.exe", Some("Fjord"));
    double.open(41, BROWSER, "Weather");
    let (mut provider, moments, _) = started(&double);
    double.retitle(41, Some("Savings at Example Bank"));
    provider.note_signal(PlatformSignal::WindowChanged(41), moments.after(5_000));
    assert!(changed_things(&provider.due_work(moments.after(5_200))).is_empty());
    assert!(changed_things(&provider.due_work(moments.after(60_000))).is_empty());
}

/// An executable whose name only holds a browser's keeps its title, which is
/// an anchor too.
#[test]
fn an_application_that_is_no_browser_keeps_its_titles() {
    let double = Win32Double::default();
    double.launch(NOTES, "firefox.exe.notes.exe", None);
    double.open(41, NOTES, "Garden plan");
    let (_, _, opening) = started(&double);
    let things = snapshot(&opening);
    assert_eq!(titles(&things), ["Garden plan"]);
    let anchors = things[0].details.anchors.as_ref().expect("anchors");
    assert!(anchors.window_title.is_some());
}
