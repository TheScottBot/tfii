//! Lending the foreground before `focus` (section 9, WD23, WE6): with a
//! lender, as on Windows, the command line reads the Thing's provider and the
//! `providers` result, lends to that provider's process alone just before it
//! sends `focus`, and sends `focus` whatever lending came to. Without one, as
//! on macOS, it asks the daemon for nothing more than `focus`.

mod common;

use std::sync::{Arc, Mutex, PoisonError};

use common::{
    CommandRun, DaemonScript, RecordingLinkOpener, RequestRecord, ScriptedConnector,
    perform_lending, perform_with, providers_from, search_result, thing_from,
};
use serde_json::json;
use tfii_cli::command_outcome::CommandOutcome;
use tfii_foreground_lending::{EVERY_PROCESS, ForegroundLender, LendingRefused};
use tfii_protocol::generated::{FocusFailure, FocusOutcome, RefusalReason, Request, Thing};

const WINDOW_ID: &str = "win32-windows:1:hwnd-1";

/// A window of the Windows window provider.
fn windows_window() -> Thing {
    thing_from(
        json!({"id": WINDOW_ID, "provider": "win32-windows", "details": {
        "title": "Notes", "kind": "windows.window", "application": {
            "bundle_identifier": "notepad.exe", "display_name": "Notepad"},
        "focusable": {"state": "focusable"}}}),
    )
}

/// The window provider's one session, at process `process_id` if given,
/// beside a browser bridge session of process 5200.
fn script_with_window_provider_at(process_id: Option<u32>) -> DaemonScript {
    let mut window_session = json!({"instance_label": "Windows", "status": {"state": "healthy"}});
    if let Some(process_id) = process_id {
        window_session["process_id"] = json!(process_id);
    }
    DaemonScript {
        things: vec![windows_window()],
        search_results: vec![search_result(windows_window(), "Notes · Window")],
        providers: providers_from(json!([
            {"provider_id": "browser-bridge", "display_name": "Browser bridge", "sessions": [
                {"instance_label": "Firefox", "status": {"state": "healthy"}, "process_id": 5_200}]},
            {"provider_id": "win32-windows", "display_name": "Windows",
             "sessions": [window_session]},
        ])),
        ..DaemonScript::default()
    }
}

/// Records each process id it is asked to allow, with the methods the
/// daemon had been sent by then, and answers as told.
struct LenderDouble {
    allows: bool,
    daemon_record: RequestRecord,
    asked: Mutex<Vec<(u32, Vec<String>)>>,
}

impl LenderDouble {
    fn new(allows: bool, daemon_record: &RequestRecord) -> Arc<Self> {
        Arc::new(Self {
            allows,
            daemon_record: daemon_record.clone(),
            asked: Mutex::default(),
        })
    }

    fn asked(&self) -> Vec<(u32, Vec<String>)> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl ForegroundLender for LenderDouble {
    fn allow_set_foreground_window(&self, process_id: u32) -> Result<(), LendingRefused> {
        let sent_so_far = method_names(&self.daemon_record.requests());
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((process_id, sent_so_far));
        if self.allows {
            Ok(())
        } else {
            Err(LendingRefused)
        }
    }
}

fn method_names(requests: &[Request]) -> Vec<String> {
    requests
        .iter()
        .map(|request| {
            serde_json::to_value(request).expect("a request is JSON")["method"]
                .as_str()
                .expect("a method name")
                .to_owned()
        })
        .collect()
}

fn names(methods: &[&str]) -> Vec<String> {
    methods.iter().map(|method| (*method).to_owned()).collect()
}

/// Every process id a lender was asked to allow, each with the methods the
/// daemon had been sent by then.
type LenderRequests = Vec<(u32, Vec<String>)>;

/// Performs `arguments` against `script` with a lender that allows or
/// refuses: what was performed, what the daemon was sent, and what the
/// lender was asked.
async fn performed_with_lender(
    arguments: &[&str],
    script: DaemonScript,
    allows: bool,
) -> (CommandRun, RequestRecord, LenderRequests) {
    let connector = ScriptedConnector::new(script);
    let lender = LenderDouble::new(allows, &connector.record);
    let performed = perform_lending(arguments, &connector, lender.as_ref()).await;
    (performed, connector.record, lender.asked())
}

/// Focuses the window with `arguments`, its provider at process 4100 and a
/// lender that allows: checks the window was focused, and gives what the
/// lender was asked and every method the daemon was sent.
async fn focused_after_lending(arguments: &[&str]) -> (LenderRequests, Vec<String>) {
    let (performed, record, asked) =
        performed_with_lender(arguments, script_with_window_provider_at(Some(4_100)), true).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_eq!(record.focused_ids(), vec![WINDOW_ID.to_owned()]);
    (asked, method_names(&record.requests()))
}

#[tokio::test]
async fn focus_by_id_lends_to_the_window_providers_process_just_before_focus() {
    let (asked, sent) = focused_after_lending(&["focus", WINDOW_ID]).await;
    assert_eq!(
        asked,
        vec![(4_100, names(&["hello", "things.get", "providers.list"]))],
        "lent once, to the provider's process alone, after the listing and before focus"
    );
    assert_eq!(
        sent,
        names(&["hello", "things.get", "providers.list", "things.focus"])
    );
}

#[tokio::test]
async fn focus_by_only_match_lends_from_the_match_without_asking_for_the_thing_again() {
    let (asked, sent) = focused_after_lending(&["focus", "--only-match", "notes"]).await;
    assert_eq!(
        asked,
        vec![(4_100, names(&["hello", "things.search", "providers.list"]))]
    );
    assert_eq!(
        sent,
        names(&["hello", "things.search", "providers.list", "things.focus"])
    );
}

#[tokio::test]
async fn no_process_id_for_the_provider_lends_nothing_and_still_focuses() {
    let (performed, record, asked) = performed_with_lender(
        &["focus", WINDOW_ID],
        script_with_window_provider_at(None),
        true,
    )
    .await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_eq!(asked, Vec::new(), "nothing lent, not even elsewhere");
    assert_eq!(record.focused_ids(), vec![WINDOW_ID.to_owned()]);
}

#[tokio::test]
async fn a_refused_lending_still_sends_focus_and_reports_its_refusal_with_the_focus_failed_code() {
    let script = DaemonScript {
        focus_outcome: Some(FocusOutcome::Failed {
            detail: None,
            reason: FocusFailure::ForegroundRefused,
        }),
        ..script_with_window_provider_at(Some(4_100))
    };
    let (performed, record, asked) =
        performed_with_lender(&["focus", WINDOW_ID], script, false).await;
    assert_eq!(asked.len(), 1);
    assert_eq!(record.focused_ids(), vec![WINDOW_ID.to_owned()]);
    assert_eq!(
        performed.outcome,
        CommandOutcome::FocusFailed,
        "{performed:?}"
    );
    assert!(
        performed.diagnostics.contains("foreground_refused"),
        "{performed:?}"
    );
}

#[tokio::test]
async fn a_thing_the_daemon_does_not_know_lends_nothing_and_still_sends_focus() {
    let (performed, record, asked) = performed_with_lender(
        &["focus", "win32-windows:1:gone"],
        script_with_window_provider_at(Some(4_100)),
        true,
    )
    .await;
    assert_eq!(asked, Vec::new());
    assert_eq!(
        record.focused_ids(),
        vec!["win32-windows:1:gone".to_owned()]
    );
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
}

#[tokio::test]
async fn a_failed_providers_listing_lends_nothing_and_still_sends_focus() {
    let script = DaemonScript {
        providers_refusal: Some((RefusalReason::InternalError, "listing failed".to_owned())),
        ..script_with_window_provider_at(Some(4_100))
    };
    let (performed, record, asked) =
        performed_with_lender(&["focus", WINDOW_ID], script, true).await;
    assert_eq!(asked, Vec::new());
    assert_eq!(
        method_names(&record.requests()),
        names(&["hello", "things.get", "providers.list", "things.focus"])
    );
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
}

#[tokio::test]
async fn the_lender_is_never_asked_for_every_process() {
    for process_id in [Some(4_100), Some(EVERY_PROCESS), None] {
        let (_, _, asked) = performed_with_lender(
            &["focus", WINDOW_ID],
            script_with_window_provider_at(process_id),
            true,
        )
        .await;
        assert!(
            asked.iter().all(|(lent_to, _)| *lent_to != EVERY_PROCESS),
            "{process_id:?}: {asked:?}"
        );
    }
}

#[tokio::test]
async fn without_a_lender_focus_asks_the_daemon_for_nothing_else() {
    let connector = ScriptedConnector::new(script_with_window_provider_at(Some(4_100)));
    let performed = perform_with(
        &["focus", WINDOW_ID],
        &connector,
        &RecordingLinkOpener::answering(),
    )
    .await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_eq!(
        method_names(&connector.record.requests()),
        names(&["hello", "things.focus"])
    );
}
