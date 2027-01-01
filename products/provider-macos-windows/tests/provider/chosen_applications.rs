//! Applications chosen one at a time, as macOS 27.3 lets a person do. Each
//! one allowed works in full; each one refused is listed once, by its name
//! alone, and brought to the front when focused; the status says how many are
//! refused; and an application gained or lost is noticed while running.

use tfii_protocol::generated::{
    DegradedReason, FocusFailure, FocusOutcome, LocalId, ProvidedThing, ProviderStatus,
};
use tfii_provider_macos_windows::observability::category;
use tfii_provider_macos_windows::provider_values::BROWSER_BUNDLE_IDENTIFIERS;
use tfii_provider_macos_windows::window_provider::{Outgoing, WindowProvider};
use tfii_provider_macos_windows::window_system::{PlatformSignal, RunningApplication};

use crate::fixtures::{
    CHAT, CHAT_NAME, ChangeSummary, EDITOR, EDITOR_NAME, FILES, FILES_BUNDLE, FILES_NAME,
    StatusSummary, TestClock, as_json, changes_in, desk_with_three_windows, editor_signalled,
    local_id_titled, snapshot_in, started_over, started_with_snapshot, statuses_in, thing_titled,
    titles_of,
};
use crate::window_system_double::{
    DoublePermission, FocusStep, PermissionScope, WindowSystemDouble,
};

const RESYNC_MILLISECONDS: u64 = 15_000;

/// The desk with its three windows, the person having allowed every
/// application but `refused`.
fn desk_refusing(refused: &[u32]) -> WindowSystemDouble {
    let double = desk_with_three_windows();
    double.choose_all_but(refused);
    double
}

/// What each status in the messages says, healthy as nothing.
fn details_in(outgoing: &[Outgoing]) -> Vec<Option<String>> {
    outgoing
        .iter()
        .filter_map(|message| match message {
            Outgoing::Status(ProviderStatus::Healthy) => Some(None),
            Outgoing::Status(ProviderStatus::Degraded { detail, .. }) => {
                Some(detail.as_ref().map(|text| text.as_str().to_owned()))
            }
            _ => None,
        })
        .collect()
}

fn says(detail: &str) -> Vec<Option<String>> {
    vec![Some(detail.to_owned())]
}

fn titles_started_with(double: &WindowSystemDouble) -> Vec<String> {
    let (_, _, snapshot) = started_with_snapshot(double);
    titles_of(&snapshot)
}

fn focus_on(
    provider: &mut WindowProvider<WindowSystemDouble>,
    snapshot: &[ProvidedThing],
    title: &str,
) -> FocusOutcome {
    let local_id = LocalId::try_from(local_id_titled(snapshot, title)).expect("a local id");
    provider.focus(&local_id)
}

fn added(title: &str, serial: u32) -> ChangeSummary {
    ChangeSummary::Added {
        local_id: format!("window-{serial}"),
        title: title.to_owned(),
    }
}

fn removed(local_id: String) -> ChangeSummary {
    ChangeSummary::Removed { local_id }
}

fn resync(
    provider: &mut WindowProvider<WindowSystemDouble>,
    clock: TestClock,
    round: u64,
) -> Vec<Outgoing> {
    provider.due_work(clock.at(round * RESYNC_MILLISECONDS))
}

// All, some and none.

#[test]
fn with_every_application_allowed_nothing_is_different_and_nothing_more_is_asked() {
    let double = desk_refusing(&[]);
    let (mut provider, clock, started) = started_over(&double);
    assert_eq!(statuses_in(&started), vec![StatusSummary::Healthy]);
    assert_eq!(
        titles_of(&snapshot_in(&started).expect("a snapshot")),
        vec!["Plan of the week", "Shopping list", "General channel"]
    );
    assert!(resync(&mut provider, clock, 1).is_empty());
    assert_eq!(
        double.inspect(|state| state.permission_checks.len()),
        0,
        "a person who allowed everything pays for no check of one application"
    );
}

#[test]
fn one_refused_application_is_listed_by_its_name_and_the_others_work_in_full() {
    let double = desk_refusing(&[EDITOR]);
    let (provider, _, started) = started_over(&double);
    let snapshot = snapshot_in(&started).expect("a snapshot");
    assert_eq!(titles_of(&snapshot), vec![EDITOR_NAME, "General channel"]);
    assert_eq!(
        details_in(&started),
        says("tfii works, but macOS does not let it see the windows of 1 application")
    );
    assert!(double.inspect(|state| state.watched.contains(&CHAT)));
    assert_eq!(provider.counters().count(category::APPLICATIONS_REFUSED), 1);
}

#[test]
fn a_refused_application_s_thing_claims_nothing_the_provider_did_not_read() {
    let double = desk_refusing(&[EDITOR]);
    let (_, _, snapshot) = started_with_snapshot(&double);
    let thing = as_json(thing_titled(&snapshot, EDITOR_NAME));
    let details = &thing["details"];
    assert_eq!(details["kind"], "macos.window");
    assert_eq!(details["focusable"]["state"], "focusable");
    assert_eq!(
        details["anchors"],
        serde_json::json!({ "process_id": EDITOR })
    );
    assert!(details.get("metadata").is_none(), "{details}");
}

#[test]
fn every_application_refused_though_macos_says_the_process_is_trusted() {
    let double = desk_refusing(&[EDITOR, CHAT]);
    let (_, _, started) = started_over(&double);
    assert_eq!(
        titles_of(&snapshot_in(&started).expect("a snapshot")),
        vec![EDITOR_NAME, CHAT_NAME]
    );
    assert_eq!(
        details_in(&started),
        says(
            "macOS does not let tfii see the windows of any application open now \
             (2 applications)"
        )
    );
}

#[test]
fn with_no_permission_at_all_nothing_is_listed() {
    let double = desk_refusing(&[]);
    double.change(|state| state.permission = DoublePermission::Missing);
    let (_, _, started) = started_over(&double);
    assert_eq!(titles_of(&snapshot_in(&started).expect("sent")).len(), 0);
    assert_eq!(
        details_in(&started),
        says(
            "the window provider is not allowed in System Settings, under Accessibility \
             or System & App Protection Override"
        )
    );
}

#[test]
fn the_last_allowed_application_lost_with_the_whole_permission_withdraws_everything() {
    let double = desk_refusing(&[EDITOR]);
    let (mut provider, clock, _) = started_over(&double);
    double.change(|state| state.permission = DoublePermission::Missing);
    let resynced = resync(&mut provider, clock, 1);
    assert_eq!(snapshot_in(&resynced).map(|things| things.len()), Some(0));
    double.change(|state| state.permission = DoublePermission::Granted);
    let resynced = resync(&mut provider, clock, 2);
    assert_eq!(
        titles_of(&snapshot_in(&resynced).expect("a snapshot")),
        vec![EDITOR_NAME, "General channel"]
    );
}

/// Before macOS 27.3 there is no choosing, so a refusal is the whole
/// permission's, whatever the process is told of itself.
#[test]
fn where_the_permission_is_for_all_or_none_one_refusal_is_the_loss_of_it() {
    let double = desk_refusing(&[EDITOR]);
    double.change(|state| state.permission_scope = PermissionScope::AllOrNone);
    let (_, _, started) = started_over(&double);
    assert_eq!(snapshot_in(&started).map(|things| things.len()), Some(0));
    assert_eq!(double.inspect(|state| state.permission_checks.len()), 0);
}

// Gained and lost while running.

#[test]
fn an_application_allowed_while_running_is_read_and_watched_at_the_next_resync() {
    let double = desk_refusing(&[EDITOR]);
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    double.choose_all_but(&[]);
    let resynced = resync(&mut provider, clock, 1);
    assert_eq!(statuses_in(&resynced), vec![StatusSummary::Healthy]);
    assert_eq!(
        changes_in(&resynced),
        vec![
            removed(local_id_titled(&snapshot, EDITOR_NAME)),
            added("Plan of the week", 3),
            added("Shopping list", 4),
        ]
    );
    assert!(double.inspect(|state| state.watched.contains(&EDITOR)));
}

#[test]
fn an_application_lost_while_running_gives_way_to_its_name() {
    let double = desk_refusing(&[]);
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    double.choose_all_but(&[CHAT]);
    let resynced = resync(&mut provider, clock, 1);
    assert_eq!(
        details_in(&resynced),
        says("tfii works, but macOS does not let it see the windows of 1 application")
    );
    assert_eq!(
        changes_in(&resynced),
        vec![
            removed(local_id_titled(&snapshot, "General channel")),
            added(CHAT_NAME, 4),
        ]
    );
    assert!(!double.inspect(|state| state.watched.contains(&CHAT)));
}

#[test]
fn an_application_still_refused_is_only_asked_about_and_nothing_is_sent_again() {
    let double = desk_refusing(&[EDITOR]);
    let (mut provider, clock, _) = started_over(&double);
    double.change(|state| state.reads.clear());
    assert!(resync(&mut provider, clock, 1).is_empty());
    assert!(resync(&mut provider, clock, 2).is_empty());
    assert_eq!(double.reads(), vec![CHAT, CHAT]);
    assert_eq!(
        double.inspect(|state| state.permission_checks.clone()),
        vec![EDITOR, EDITOR]
    );
    assert_eq!(provider.counters().count(category::APPLICATIONS_REFUSED), 1);
}

#[test]
fn the_number_refused_follows_applications_that_start_and_quit() {
    let double = desk_refusing(&[EDITOR, FILES]);
    let (mut provider, clock, _) = started_over(&double);
    double.launch(FILES, FILES_BUNDLE, FILES_NAME);
    provider.note_signals(vec![PlatformSignal::ApplicationsChanged], clock.at(0));
    let launched = provider.due_work(clock.at(100));
    assert_eq!(
        details_in(&launched),
        says("tfii works, but macOS does not let it see the windows of 2 applications")
    );
    assert_eq!(changes_in(&launched), vec![added(FILES_NAME, 3)]);
    double.terminate(EDITOR);
    double.terminate(FILES);
    provider.note_signals(vec![PlatformSignal::ApplicationsChanged], clock.at(200));
    let quit = provider.due_work(clock.at(300));
    assert_eq!(statuses_in(&quit), vec![StatusSummary::Healthy]);
    assert_eq!(changes_in(&quit).len(), 2);
}

// Focus.

/// Finder may not be among the applications macOS offers to allow, and runs
/// always.
#[test]
fn a_refused_finder_is_listed_and_focused_by_coming_to_the_front() {
    let double = desk_refusing(&[FILES]);
    double.launch(FILES, "com.apple.finder", "Finder");
    double.open(FILES, 9, "A private folder");
    let (mut provider, _, snapshot) = started_with_snapshot(&double);
    assert!(!titles_of(&snapshot).contains(&"A private folder".to_owned()));
    let outcome = focus_on(&mut provider, &snapshot, "Finder");
    assert!(matches!(outcome, FocusOutcome::Focused), "{outcome:?}");
    assert_eq!(
        double.focus_steps(),
        vec![
            FocusStep::Activated(FILES),
            FocusStep::AwaitedActivation(FILES)
        ]
    );
}

#[test]
fn a_refused_application_that_does_not_come_forward_is_a_failed_focus() {
    let double = desk_refusing(&[EDITOR]);
    double.change(|state| state.never_activate.insert(EDITOR));
    let (mut provider, _, snapshot) = started_with_snapshot(&double);
    let outcome = focus_on(&mut provider, &snapshot, EDITOR_NAME);
    assert!(
        matches!(
            outcome,
            FocusOutcome::Failed {
                reason: FocusFailure::ApplicationNotActivated,
                ..
            }
        ),
        "{outcome:?}"
    );
}

#[test]
fn a_refused_application_whose_process_id_another_has_taken_is_not_found() {
    let double = desk_refusing(&[EDITOR]);
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    double.terminate(EDITOR);
    double.launch(EDITOR, FILES_BUNDLE, FILES_NAME);
    let outcome = focus_on(&mut provider, &snapshot, EDITOR_NAME);
    assert!(matches!(outcome, FocusOutcome::NotFound), "{outcome:?}");
    assert_eq!(double.focus_steps(), vec![], "the other is left alone");
    assert_eq!(
        changes_in(&provider.due_work(clock.at(0))),
        vec![
            removed(local_id_titled(&snapshot, EDITOR_NAME)),
            added(FILES_NAME, 3),
        ]
    );
}

#[test]
fn a_refusal_met_by_a_focus_is_that_application_s_and_the_others_stay() {
    let double = desk_refusing(&[]);
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    double.choose_all_but(&[EDITOR]);
    let outcome = focus_on(&mut provider, &snapshot, "Plan of the week");
    let FocusOutcome::Failed { detail, reason } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(reason, FocusFailure::PermissionMissing);
    assert_eq!(
        detail.as_ref().map(|text| text.as_str()),
        Some("macOS does not let tfii control this application")
    );
    let next = provider.due_work(clock.at(0));
    assert_eq!(
        details_in(&next),
        says("tfii works, but macOS does not let it see the windows of 1 application")
    );
    assert_eq!(
        changes_in(&next),
        vec![
            removed(local_id_titled(&snapshot, "Plan of the week")),
            removed(local_id_titled(&snapshot, "Shopping list")),
            added(EDITOR_NAME, 4),
        ]
    );
}

#[test]
fn a_whole_loss_met_by_a_focus_is_reported_at_once_too() {
    let double = desk_refusing(&[]);
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    double.change(|state| state.permission = DoublePermission::Missing);
    let _ = focus_on(&mut provider, &snapshot, "Plan of the week");
    let next = provider.due_work(clock.at(0));
    assert_eq!(snapshot_in(&next).map(|things| things.len()), Some(0));
}

// Names.

#[test]
fn a_refused_browser_is_listed_by_its_name_and_an_allowed_one_as_before() {
    const REFUSED: u32 = 201;
    const ALLOWED: u32 = 202;
    let double = desk_refusing(&[REFUSED]);
    double.launch(REFUSED, BROWSER_BUNDLE_IDENTIFIERS[0], "First Browser");
    double.open(REFUSED, 11, "A private page");
    double.launch(ALLOWED, BROWSER_BUNDLE_IDENTIFIERS[1], "Second Browser");
    double.open(ALLOWED, 12, "Another private page");
    assert_eq!(
        titles_started_with(&double),
        vec![
            "Plan of the week",
            "Shopping list",
            "General channel",
            "First Browser",
            "Second Browser window",
        ]
    );
}

/// Nothing can be asked about it by name, so its read is tried each time; it
/// is counted as refused, and as before never listed.
#[test]
fn a_refused_application_with_no_bundle_identifier_is_counted_but_not_listed() {
    let double = desk_refusing(&[FILES]);
    double.launch_application(RunningApplication {
        process_id: FILES,
        bundle_identifier: None,
        display_name: Some(FILES_NAME.to_owned()),
        launch_identity: 77,
    });
    let (mut provider, clock, started) = started_over(&double);
    assert_eq!(
        titles_of(&snapshot_in(&started).expect("a snapshot")),
        vec!["Plan of the week", "Shopping list", "General channel"]
    );
    assert_eq!(
        details_in(&started),
        says("tfii works, but macOS does not let it see the windows of 1 application")
    );
    assert!(resync(&mut provider, clock, 1).is_empty());
    double.choose_all_but(&[]);
    let resynced = resync(&mut provider, clock, 2);
    assert_eq!(statuses_in(&resynced), vec![StatusSummary::Healthy]);
}

#[test]
fn a_refused_application_s_new_name_is_followed() {
    let double = desk_refusing(&[EDITOR]);
    let (mut provider, clock, snapshot) = started_with_snapshot(&double);
    double.change(|state| {
        state.applications[0].application.display_name = Some("Editor Two".to_owned());
    });
    assert_eq!(
        changes_in(&resync(&mut provider, clock, 1)),
        vec![ChangeSummary::Changed {
            local_id: local_id_titled(&snapshot, EDITOR_NAME),
            title: "Editor Two".to_owned(),
        }]
    );
}

#[test]
fn an_unresponsive_application_is_not_taken_for_a_refused_one() {
    let double = desk_refusing(&[]);
    let (mut provider, clock, _) = started_over(&double);
    double.change(|state| state.applications[0].unresponsive = true);
    editor_signalled(&mut provider, clock.at(0));
    assert!(provider.due_work(clock.at(100)).is_empty());
}

/// Applications that never answer, `hung`, on a desk where macOS refuses
/// `refused`, started and then read again at the next resync.
fn desk_with_hung(
    refused: &[u32],
    hung: &[u32],
) -> (
    WindowSystemDouble,
    WindowProvider<WindowSystemDouble>,
    TestClock,
    Vec<Outgoing>,
) {
    let double = desk_refusing(refused);
    set_unresponsive(&double, hung, true);
    let (provider, clock, started) = started_over(&double);
    (double, provider, clock, started)
}

fn set_unresponsive(double: &WindowSystemDouble, hung: &[u32], unresponsive: bool) {
    double.change(|state| {
        for application in &mut state.applications {
            if hung.contains(&application.application.process_id) {
                application.unresponsive = unresponsive;
            }
        }
    });
}

#[test]
fn an_application_that_never_answers_is_reported_from_the_next_resync_until_it_does() {
    let (double, mut provider, clock, started) = desk_with_hung(&[], &[CHAT]);
    assert_eq!(statuses_in(&started), vec![StatusSummary::Healthy]);
    let hung = resync(&mut provider, clock, 1);
    assert_eq!(
        details_in(&hung),
        says("tfii works, but 1 application does not answer, so its windows are not listed")
    );
    assert_eq!(
        statuses_in(&hung),
        vec![StatusSummary::Degraded(DegradedReason::Other)]
    );
    assert!(resync(&mut provider, clock, 2).is_empty());
    set_unresponsive(&double, &[CHAT], false);
    let answered = resync(&mut provider, clock, 3);
    assert_eq!(statuses_in(&answered), vec![StatusSummary::Healthy]);
    assert_eq!(changes_in(&answered), vec![added("General channel", 3)]);
}

#[test]
fn an_application_that_answers_by_the_next_resync_is_never_reported() {
    let (double, mut provider, clock, _) = desk_with_hung(&[], &[CHAT]);
    set_unresponsive(&double, &[CHAT], false);
    assert_eq!(statuses_in(&resync(&mut provider, clock, 1)), vec![]);
}

#[test]
fn an_application_read_before_is_not_reported_while_it_does_not_answer() {
    let (double, mut provider, clock, _) = desk_with_hung(&[], &[]);
    set_unresponsive(&double, &[CHAT], true);
    for round in 1..4 {
        assert!(resync(&mut provider, clock, round).is_empty());
    }
}

#[test]
fn an_application_that_quits_unread_is_no_longer_reported() {
    let (double, mut provider, clock, _) = desk_with_hung(&[], &[CHAT]);
    resync(&mut provider, clock, 1);
    double.terminate(CHAT);
    assert_eq!(
        statuses_in(&resync(&mut provider, clock, 2)),
        vec![StatusSummary::Healthy]
    );
}

#[test]
fn refused_and_unanswering_applications_are_both_said_with_the_permission_as_the_reason() {
    let (_, mut provider, clock, _) = desk_with_hung(&[EDITOR], &[CHAT]);
    let both = resync(&mut provider, clock, 1);
    assert_eq!(
        details_in(&both),
        says(
            "tfii works, but macOS does not let it see the windows of 1 application, and 1 application does not answer, so its windows are not listed"
        )
    );
    assert_eq!(
        statuses_in(&both),
        vec![StatusSummary::Degraded(DegradedReason::PermissionMissing)]
    );
}

/// An application once read, then out of reach and hung when it is allowed
/// again: its windows went, so it counts as never read, and not as refused.
#[test]
fn an_application_allowed_again_but_hung_is_said_to_be_unread_alone() {
    let unread =
        says("tfii works, but 1 application does not answer, so its windows are not listed");
    let (double, mut provider, clock, _) = desk_with_hung(&[], &[]);
    double.choose_all_but(&[CHAT]);
    assert_eq!(statuses_in(&resync(&mut provider, clock, 1)).len(), 1);
    double.choose_all_but(&[]);
    set_unresponsive(&double, &[CHAT], true);
    assert_eq!(
        statuses_in(&resync(&mut provider, clock, 2)),
        vec![StatusSummary::Healthy]
    );
    assert_eq!(details_in(&resync(&mut provider, clock, 3)), unread);
    double.change(|state| state.permission = DoublePermission::Missing);
    assert_eq!(statuses_in(&resync(&mut provider, clock, 4)).len(), 1);
    double.change(|state| state.permission = DoublePermission::Granted);
    assert_eq!(
        statuses_in(&resync(&mut provider, clock, 5)),
        vec![StatusSummary::Healthy],
        "given one resync to answer, as at the start"
    );
    assert_eq!(details_in(&resync(&mut provider, clock, 6)), unread);
}

/// A process id macOS gives to another application starts afresh.
#[test]
fn an_application_under_a_reused_process_id_is_not_taken_for_one_read_before() {
    let (double, mut provider, clock, _) = desk_with_hung(&[], &[]);
    double.terminate(CHAT);
    double.launch(CHAT, "org.example.other", "Other");
    set_unresponsive(&double, &[CHAT], true);
    resync(&mut provider, clock, 1);
    assert_eq!(
        statuses_in(&resync(&mut provider, clock, 2)),
        vec![StatusSummary::Degraded(DegradedReason::Other)]
    );
}

/// Read before the whole permission went, hung when it came back.
#[test]
fn an_application_hung_since_the_permission_went_is_said_to_be_unread() {
    let (double, mut provider, clock, _) = desk_with_hung(&[], &[]);
    double.change(|state| state.permission = DoublePermission::Missing);
    resync(&mut provider, clock, 1);
    set_unresponsive(&double, &[CHAT], true);
    double.change(|state| state.permission = DoublePermission::Granted);
    resync(&mut provider, clock, 2);
    assert_eq!(
        statuses_in(&resync(&mut provider, clock, 3)),
        vec![StatusSummary::Degraded(DegradedReason::Other)]
    );
}

#[test]
fn no_line_names_a_refused_application() {
    let double = desk_refusing(&[EDITOR]);
    let (provider, _, started) = started_over(&double);
    let mut lines = vec![provider.counters().line()];
    lines.extend(started.iter().filter_map(|message| match message {
        Outgoing::Status(status) => Some(tfii_provider_macos_windows::observability::status_line(
            status,
        )),
        _ => None,
    }));
    assert_eq!(lines.len(), 2);
    for line in lines {
        assert!(!line.contains(EDITOR_NAME), "{line}");
        assert!(!line.contains("org.example"), "{line}");
    }
}
