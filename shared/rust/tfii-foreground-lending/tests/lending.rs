//! Which process a consumer lends the foreground to before it sends `focus`,
//! and that it lends to that process alone (section 9, WD23): the process id
//! of the live session of the Thing's own provider, from the `providers`
//! result; never every process; and nothing when no process id is known.

use std::cell::RefCell;

use serde_json::{Value, json};
use tfii_foreground_lending::{
    EVERY_PROCESS, ForegroundLender, Lending, LendingRefused, lend_foreground, process_to_lend,
};
use tfii_protocol::generated::{ProviderId, ProviderSummary};

/// Records every process id it is asked to allow, and answers as told.
struct RecordingLender {
    allows: bool,
    asked: RefCell<Vec<u32>>,
}

impl RecordingLender {
    fn allowing() -> Self {
        Self {
            allows: true,
            asked: RefCell::new(Vec::new()),
        }
    }

    fn refusing() -> Self {
        Self {
            allows: false,
            ..Self::allowing()
        }
    }

    fn asked(&self) -> Vec<u32> {
        self.asked.borrow().clone()
    }
}

impl ForegroundLender for RecordingLender {
    fn allow_set_foreground_window(&self, process_id: u32) -> Result<(), LendingRefused> {
        self.asked.borrow_mut().push(process_id);
        if self.allows {
            Ok(())
        } else {
            Err(LendingRefused)
        }
    }
}

fn providers(value: Value) -> Vec<ProviderSummary> {
    serde_json::from_value(value).expect("valid provider summaries")
}

fn provider(id: &str) -> ProviderId {
    ProviderId::try_from(id).expect("a valid provider id")
}

fn session(label: &str, process_id: Option<u32>) -> Value {
    let mut session = json!({"instance_label": label, "status": {"state": "healthy"}});
    if let Some(process_id) = process_id {
        session["process_id"] = json!(process_id);
    }
    session
}

/// The window provider with one session of process 4100, and the browser
/// bridge with one of process 5200.
fn window_and_browser() -> Vec<ProviderSummary> {
    providers(json!([
        {"provider_id": "browser-bridge", "display_name": "Browser bridge",
         "sessions": [session("Firefox", Some(5_200))]},
        {"provider_id": "win32-windows", "display_name": "Windows",
         "sessions": [session("Windows", Some(4_100))]},
    ]))
}

#[test]
fn the_process_lent_is_that_of_the_live_session_of_the_things_own_provider() {
    let listed = window_and_browser();
    assert_eq!(
        process_to_lend(&provider("win32-windows"), &listed),
        Some(4_100)
    );
    assert_eq!(
        process_to_lend(&provider("browser-bridge"), &listed),
        Some(5_200)
    );
}

/// The window provider alone, its one session at `process_id` if given.
fn window_provider_alone(process_id: Option<u32>) -> Vec<ProviderSummary> {
    providers(json!([
        {"provider_id": "win32-windows", "display_name": "Windows",
         "sessions": [session("Windows", process_id)]},
    ]))
}

/// What lending for a window provider Thing came to, and every process id
/// the lender was asked to allow.
fn lending_for_a_window(
    lender: &RecordingLender,
    listed: &[ProviderSummary],
) -> (Lending, Vec<u32>) {
    let lending = lend_foreground(lender, &provider("win32-windows"), listed);
    (lending, lender.asked())
}

#[test]
fn a_provider_whose_session_has_no_process_id_lends_to_nobody_else() {
    let mut listed = window_provider_alone(None);
    listed.extend(providers(json!([
        {"provider_id": "browser-bridge", "display_name": "Browser bridge",
         "sessions": [session("Firefox", Some(5_200))]},
    ])));
    assert_eq!(process_to_lend(&provider("win32-windows"), &listed), None);
}

#[test]
fn a_provider_absent_or_with_no_live_session_has_no_process_to_lend() {
    let listed = providers(json!([
        {"provider_id": "win32-windows", "display_name": "Windows", "sessions": []},
    ]));
    assert_eq!(process_to_lend(&provider("win32-windows"), &listed), None);
    assert_eq!(process_to_lend(&provider("browser-bridge"), &listed), None);
}

#[test]
fn a_provider_with_several_live_sessions_has_no_one_process_to_lend() {
    // Which session holds the Thing is not in the listing, so none is
    // guessed: lending to each would open the foreground wider than needed.
    let listed = providers(json!([
        {"provider_id": "browser-bridge", "display_name": "Browser bridge",
         "sessions": [session("Firefox", Some(5_200)), session("Edge", Some(5_300))]},
    ]));
    assert_eq!(process_to_lend(&provider("browser-bridge"), &listed), None);
}

/// Checks a window provider session carrying `process_id` is never lent to.
fn assert_never_lent(process_id: u32) {
    let listed = window_provider_alone(Some(process_id));
    assert_eq!(process_to_lend(&provider("win32-windows"), &listed), None);
    assert_eq!(
        lending_for_a_window(&RecordingLender::allowing(), &listed),
        (Lending::NoProcessKnown, Vec::new())
    );
}

#[test]
fn a_session_claiming_the_every_process_value_is_never_lent_to() {
    assert_never_lent(EVERY_PROCESS);
}

#[test]
fn a_session_claiming_process_id_0_is_never_lent_to() {
    // Process 0 is the system idle process on Windows, never a provider:
    // a session carrying it carries no usable process id.
    assert_never_lent(0);
}

#[test]
fn lending_allows_exactly_the_providers_process_once_and_never_every_process() {
    assert_eq!(
        lending_for_a_window(&RecordingLender::allowing(), &window_and_browser()),
        (Lending::Lent { process_id: 4_100 }, vec![4_100])
    );
}

#[test]
fn lending_is_skipped_only_when_no_process_id_is_known() {
    assert_eq!(
        lending_for_a_window(&RecordingLender::allowing(), &window_provider_alone(None)),
        (Lending::NoProcessKnown, Vec::new())
    );
}

#[test]
fn a_refused_lending_names_the_process_it_tried() {
    assert_eq!(
        lending_for_a_window(&RecordingLender::refusing(), &window_and_browser()),
        (Lending::Refused { process_id: 4_100 }, vec![4_100])
    );
}

#[test]
fn the_every_process_value_is_the_one_the_schema_bound_ends_at() {
    // ProcessId's maximum is u32::MAX, so a session could carry the value
    // that means every process; the decision above is what refuses it.
    assert_eq!(EVERY_PROCESS, u32::MAX);
}

#[cfg(not(windows))]
#[test]
fn off_windows_there_is_no_platform_lender() {
    assert!(tfii_foreground_lending::platform_lender().is_none());
}
