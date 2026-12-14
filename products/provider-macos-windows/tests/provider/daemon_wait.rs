//! The provider waits for a daemon that is not yet listening at its start,
//! as both `LaunchAgent`s start together at login (TRANSPORT.md, section 3):
//! a daemon that starts late is met, the wait is said once and never per
//! attempt, a refused hello is never tried again, a request to stop or the
//! logic stopping ends the wait at once, and the wait gives up at its bound.

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use tfii_client::DaemonWait;
use tfii_protocol::codec::ProtocolMessage;
use tfii_protocol::generated::{Notification, RefusalReason};
use tfii_provider_contract::daemon_double::{
    DaemonDouble, DoubleRecord, HelloAnswer, ObservedLine,
};
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_macos_windows::provider_session::{SessionEnd, link_pair, serve_session_waiting};
use tfii_provider_macos_windows::provider_values::DAEMON_WAIT;
use tfii_provider_macos_windows::window_system::WindowSystem;

use crate::fixtures::{desk_with_three_windows, provider_session_waiting};

/// Short pauses, so a daemon that starts late is met within milliseconds,
/// and a bound far past anything a test waits for unless it means to.
const QUICK_WAIT: DaemonWait = DaemonWait {
    first_pause: Duration::from_millis(5),
    longest_pause: Duration::from_millis(50),
    give_up_after: Duration::from_secs(10),
};

/// Far longer than any prompt end takes on a local socket, far shorter than
/// the standard wait's bound, so ending within it shows the wait was cut
/// short rather than run out.
const PROMPT: Duration = Duration::from_secs(2);

/// How long the provider is left waiting before something changes.
const WAITING_A_WHILE: Duration = Duration::from_millis(300);

const WAITING_EVENT: &str = "provider_waiting_for_daemon";
const WAIT_ENDED_EVENT: &str = "provider_daemon_wait_ended";

/// The lines written about waiting: that it started, and how it ended.
struct WaitLines {
    waiting: Vec<serde_json::Value>,
    ended: Vec<serde_json::Value>,
}

fn wait_lines(lines: &Receiver<String>) -> WaitLines {
    let written: Vec<serde_json::Value> = lines
        .try_iter()
        .map(|line| serde_json::from_str::<serde_json::Value>(&line).expect("a JSON line"))
        .collect();
    let with_event = |event: &str| -> Vec<serde_json::Value> {
        written
            .iter()
            .filter(|line| line["event"] == event)
            .cloned()
            .collect()
    };
    WaitLines {
        waiting: with_event(WAITING_EVENT),
        ended: with_event(WAIT_ENDED_EVENT),
    }
}

/// The one wait ended line, checked to carry its counts and no title.
fn the_end(wait_lines: &WaitLines, outcome: &str) -> serde_json::Value {
    assert_eq!(wait_lines.ended.len(), 1, "{:?}", wait_lines.ended);
    let ended = wait_lines.ended[0].clone();
    assert_eq!(ended["provider"], "macos-windows");
    assert_eq!(ended["outcome"], outcome, "{ended}");
    assert!(ended["attempts"].as_u64().is_some(), "{ended}");
    assert!(ended["waited_ms"].as_u64().is_some(), "{ended}");
    assert!(!ended.to_string().contains("Plan of the week"), "{ended}");
    ended
}

fn waited_at_least_a_while(ended: &serde_json::Value) -> bool {
    ended["waited_ms"]
        .as_u64()
        .is_some_and(|waited| u128::from(waited) >= WAITING_A_WHILE.as_millis())
}

fn snapshot_seen(record: &DoubleRecord) -> bool {
    record.observed.iter().any(|observed| {
        matches!(
            observed.line,
            ObservedLine::Message(ProtocolMessage::Notification(
                Notification::ProviderSnapshot { .. }
            ))
        )
    })
}

/// The provider over three windows, waiting as [`QUICK_WAIT`] says for a
/// daemon double in `scratch` that is not yet listening, with the lines its
/// session writes.
fn provider_waiting_in(
    scratch: &ScratchDirectory,
) -> (tokio::task::JoinHandle<SessionEnd>, Receiver<String>) {
    let endpoint = DaemonDouble::endpoint_in(scratch.path()).expect("a short path");
    let (line_sender, lines) = channel();
    let running = tokio::spawn(provider_session_waiting(
        desk_with_three_windows(),
        endpoint,
        std::future::pending(),
        QUICK_WAIT,
        line_sender,
    ));
    (running, lines)
}

#[tokio::test]
async fn a_daemon_that_starts_after_the_provider_is_waited_for_and_sent_the_snapshot() {
    let scratch = ScratchDirectory::new();
    let (running, _lines) = provider_waiting_in(&scratch);
    tokio::time::sleep(WAITING_A_WHILE).await;
    assert!(!running.is_finished(), "the provider gave up at once");
    let daemon = DaemonDouble::listen(scratch.path(), HelloAnswer::Welcome).expect("binds");
    assert!(daemon.wait_until(PROMPT, snapshot_seen).await);
    running.abort();
}

#[tokio::test]
async fn waiting_is_said_in_one_line_with_its_reason_and_bound_however_many_attempts_fail() {
    let scratch = ScratchDirectory::new();
    let (running, lines) = provider_waiting_in(&scratch);
    // Many attempts at QUICK_WAIT's pauses.
    tokio::time::sleep(WAITING_A_WHILE).await;
    let daemon = DaemonDouble::listen(scratch.path(), HelloAnswer::Welcome).expect("binds");
    assert!(daemon.wait_until(PROMPT, snapshot_seen).await);
    running.abort();
    let wait_lines = wait_lines(&lines);
    let waiting = &wait_lines.waiting;
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    assert_eq!(waiting[0]["provider"], "macos-windows");
    assert_eq!(waiting[0]["reason"], "socket_missing");
    assert_eq!(waiting[0]["give_up_after_ms"], 10_000);
    assert!(
        !waiting[0].to_string().contains("Plan of the week"),
        "a title in {waiting:?}"
    );
    let ended = the_end(&wait_lines, "connected");
    assert!(ended["attempts"].as_u64() > Some(1), "{ended}");
    assert!(waited_at_least_a_while(&ended), "{ended}");
}

#[tokio::test]
async fn a_refused_hello_ends_the_session_at_once_and_is_never_tried_again() {
    let double = desk_with_three_windows();
    let scratch = ScratchDirectory::new();
    let daemon = DaemonDouble::listen(
        scratch.path(),
        HelloAnswer::Refuse(RefusalReason::ProviderNotEnabled),
    )
    .expect("binds");
    let (line_sender, lines) = channel();
    // The standard wait: a retried hello would find the double gone and wait
    // out its whole bound.
    let session_end = tokio::time::timeout(
        PROMPT,
        provider_session_waiting(
            double,
            daemon.endpoint().clone(),
            std::future::pending(),
            DAEMON_WAIT,
            line_sender,
        ),
    )
    .await
    .expect("the session ends promptly");
    assert_eq!(session_end, SessionEnd::HelloRefused);
    let wait_lines = wait_lines(&lines);
    assert_eq!(wait_lines.waiting, Vec::<serde_json::Value>::new());
    assert_eq!(wait_lines.ended, Vec::<serde_json::Value>::new());
}

#[tokio::test]
async fn asked_to_stop_while_waiting_for_the_daemon_the_session_ends_at_once() {
    let double = desk_with_three_windows();
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonDouble::endpoint_in(scratch.path()).expect("a short path");
    let (line_sender, lines) = channel();
    let session_end = tokio::time::timeout(
        PROMPT,
        provider_session_waiting(
            double,
            endpoint,
            tokio::time::sleep(WAITING_A_WHILE),
            DAEMON_WAIT,
            line_sender,
        ),
    )
    .await
    .expect("the session ends promptly");
    assert_eq!(session_end, SessionEnd::Terminated);
    let ended = the_end(&wait_lines(&lines), "cancelled");
    assert!(waited_at_least_a_while(&ended), "{ended}");
}

#[tokio::test]
async fn the_logic_stopping_while_waiting_for_the_daemon_ends_the_session_at_once() {
    let double = desk_with_three_windows();
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonDouble::endpoint_in(scratch.path()).expect("a short path");
    let (session_link, engine_link) = link_pair(double.waker());
    let stopping = tokio::spawn(async move {
        tokio::time::sleep(WAITING_A_WHILE).await;
        drop(engine_link);
    });
    let session_end = tokio::time::timeout(
        PROMPT,
        serve_session_waiting(
            &endpoint,
            session_link,
            std::future::pending(),
            &DAEMON_WAIT,
            |_line| {},
        ),
    )
    .await
    .expect("the session ends promptly");
    assert_eq!(session_end, SessionEnd::EngineStopped);
    stopping.await.expect("the logic's stand in stops");
}

#[tokio::test]
async fn a_daemon_still_not_listening_at_the_bound_ends_the_session_unreachable() {
    let double = desk_with_three_windows();
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonDouble::endpoint_in(scratch.path()).expect("a short path");
    // A socket left by a daemon that ended: connects are refused.
    drop(std::os::unix::net::UnixListener::bind(endpoint.socket_path()).expect("binds"));
    let wait = DaemonWait {
        give_up_after: WAITING_A_WHILE,
        ..QUICK_WAIT
    };
    let (line_sender, lines) = channel();
    let started = Instant::now();
    let session_end = tokio::time::timeout(
        PROMPT,
        provider_session_waiting(double, endpoint, std::future::pending(), wait, line_sender),
    )
    .await
    .expect("the wait gives up at its bound");
    assert_eq!(session_end, SessionEnd::DaemonUnreachable);
    assert!(
        started.elapsed() >= WAITING_A_WHILE,
        "{:?}",
        started.elapsed()
    );
    let wait_lines = wait_lines(&lines);
    let waiting = &wait_lines.waiting;
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    assert_eq!(waiting[0]["reason"], "connect_refused");
    let ended = the_end(&wait_lines, "gave_up");
    assert!(ended["attempts"].as_u64() > Some(1), "{ended}");
    assert!(waited_at_least_a_while(&ended), "{ended}");
}

#[test]
fn the_standard_wait_starts_quickly_and_outlasts_launchd_s_restart_throttle() {
    // launchd restarts an ended agent at most once every ten seconds by
    // default (`packaging/macos/install.sh`); a daemon it restarts is met
    // within one wait.
    let launchd_throttle = Duration::from_secs(10);
    assert!(DAEMON_WAIT.first_pause <= Duration::from_millis(100));
    assert!(DAEMON_WAIT.first_pause <= DAEMON_WAIT.longest_pause);
    assert!(DAEMON_WAIT.longest_pause < launchd_throttle);
    assert!(DAEMON_WAIT.give_up_after > launchd_throttle * 2);
}
