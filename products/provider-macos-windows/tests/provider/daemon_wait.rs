//! The provider waits for a daemon that is not yet listening at its start,
//! as both `LaunchAgent`s start together at login (TRANSPORT.md, section 3):
//! a daemon that starts late is met and nothing is said of it, a wait that
//! fails is said once and never per attempt, a refused hello is never tried
//! again, a request to stop or the logic stopping ends the wait at once, and
//! the wait gives up at its bound.

use std::future::Future;
use std::pin::Pin;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use tfii_client::DaemonEndpoint;
use tfii_client::DaemonWait;
use tfii_protocol::codec::ProtocolMessage;
use tfii_protocol::generated::{Notification, RefusalReason};
use tfii_provider_contract::daemon_double::{
    DaemonDouble, DoubleRecord, HelloAnswer, ObservedLine,
};
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::waits::{HeldTime, within_backstop};
use tfii_provider_macos_windows::provider_session::{SessionEnd, link_pair, serve_session_waiting};
use tfii_provider_macos_windows::provider_values::DAEMON_WAIT;
use tfii_provider_macos_windows::window_system::WindowSystem;

use crate::fixtures::{desk_with_three_windows, provider_session_waiting};
use crate::window_system_double::WindowSystemDouble;

/// Short pauses, for many attempts within a test, and a bound far past
/// anything a test waits for unless it means to.
const QUICK_WAIT: DaemonWait = DaemonWait {
    first_pause: Duration::from_millis(5),
    longest_pause: Duration::from_millis(50),
    give_up_after: Duration::from_secs(10),
};

/// No look but the first and those a change on the disk brings.
const ONLY_THE_CHANGE: DaemonWait = DaemonWait {
    first_pause: Duration::from_secs(3_600),
    longest_pause: Duration::from_secs(3_600),
    give_up_after: Duration::from_secs(7_200),
};

/// The bound of a wait that is meant to run out.
const SHORT_BOUND: Duration = Duration::from_millis(300);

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

fn assert_no_wait_line(lines: &Receiver<String>) {
    let wait_lines = wait_lines(lines);
    assert_eq!(wait_lines.waiting, Vec::<serde_json::Value>::new());
    assert_eq!(wait_lines.ended, Vec::<serde_json::Value>::new());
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

fn snapshot_seen(record: &DoubleRecord) -> bool {
    record.observed.iter().any(|observed| {
        matches!(
            observed,
            ObservedLine::Message(ProtocolMessage::Notification(
                Notification::ProviderSnapshot { .. }
            ))
        )
    })
}

/// Looks at `session` once. Connecting to a socket nobody serves fails at
/// once, so that one look leaves it waiting for the daemon.
async fn left_waiting(session: Pin<&mut impl Future<Output = SessionEnd>>) {
    tokio::select! {
        biased;
        ended = session => panic!("the provider gave up at once: {ended:?}"),
        () = std::future::ready(()) => {}
    }
}

/// The next look for the time alone is an hour away, so only the daemon's own
/// readiness can explain a snapshot.
#[tokio::test]
async fn a_daemon_that_starts_late_is_met_at_once_and_no_line_says_it_was_waited_for() {
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonDouble::endpoint_in(scratch.path()).expect("a short path");
    let (line_sender, lines) = channel();
    let mut running = Box::pin(provider_session_waiting(
        desk_with_three_windows(),
        endpoint,
        std::future::pending(),
        ONLY_THE_CHANGE,
        line_sender,
    ));
    left_waiting(running.as_mut()).await;
    let daemon = DaemonDouble::listen(scratch.path(), HelloAnswer::Welcome).expect("binds");
    tokio::select! {
        ended = &mut running => panic!("the session ended: {ended:?}"),
        () = daemon.wait_for("a snapshot, the daemon now listening", snapshot_seen) => {}
    }
    drop(running);
    assert_no_wait_line(&lines);
}

/// The clock is held: a retried hello would find the double gone and wait
/// for good.
#[tokio::test(start_paused = true)]
async fn a_refused_hello_ends_the_session_at_once_and_is_never_tried_again() {
    let _time = HeldTime::hold();
    let double = desk_with_three_windows();
    let scratch = ScratchDirectory::new();
    let daemon = DaemonDouble::listen(
        scratch.path(),
        HelloAnswer::Refuse(RefusalReason::ProviderNotEnabled),
    )
    .expect("binds");
    let (line_sender, lines) = channel();
    let session_end = within_backstop(
        "the refused session to end",
        provider_session_waiting(
            double,
            daemon.endpoint().clone(),
            std::future::pending(),
            DAEMON_WAIT,
            line_sender,
        ),
    )
    .await;
    assert_eq!(session_end, SessionEnd::HelloRefused);
    assert_no_wait_line(&lines);
}

/// A desk, held time, and an address no daemon listens at.
fn no_daemon_yet() -> (
    HeldTime,
    WindowSystemDouble,
    ScratchDirectory,
    DaemonEndpoint,
) {
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonDouble::endpoint_in(scratch.path()).expect("a short path");
    let time = HeldTime::hold();
    (time, desk_with_three_windows(), scratch, endpoint)
}

#[tokio::test(start_paused = true)]
async fn asked_to_stop_while_waiting_for_the_daemon_the_session_ends_at_once() {
    let (_time, double, _scratch, endpoint) = no_daemon_yet();
    let (line_sender, lines) = channel();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let mut running = Box::pin(provider_session_waiting(
        double,
        endpoint,
        async move {
            let _ = stopped.await;
        },
        DAEMON_WAIT,
        line_sender,
    ));
    left_waiting(running.as_mut()).await;
    stop.send(()).expect("the session listens for a stop");
    let session_end = within_backstop("the stopped session to end", running).await;
    assert_eq!(session_end, SessionEnd::Terminated);
    assert_no_wait_line(&lines);
}

#[tokio::test(start_paused = true)]
async fn the_logic_stopping_while_waiting_for_the_daemon_ends_the_session_at_once() {
    let (_time, double, _scratch, endpoint) = no_daemon_yet();
    let (session_link, engine_link) = link_pair(double.waker(), double.clock());
    let mut running = Box::pin(serve_session_waiting(
        &endpoint,
        session_link,
        std::future::pending(),
        &DAEMON_WAIT,
        |_line| {},
    ));
    left_waiting(running.as_mut()).await;
    drop(engine_link);
    let session_end = within_backstop("the session to end with the logic", running).await;
    assert_eq!(session_end, SessionEnd::EngineStopped);
}

/// Nothing but the wait's own pauses can happen, so the paused clock runs
/// straight through them.
#[tokio::test(start_paused = true)]
async fn a_daemon_still_not_listening_at_the_bound_ends_the_session_unreachable() {
    let double = desk_with_three_windows();
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonDouble::endpoint_in(scratch.path()).expect("a short path");
    // A socket left by a daemon that ended: connects are refused.
    drop(std::os::unix::net::UnixListener::bind(endpoint.socket_path()).expect("binds"));
    let wait = DaemonWait {
        give_up_after: SHORT_BOUND,
        ..QUICK_WAIT
    };
    let (line_sender, lines) = channel();
    let started = tokio::time::Instant::now();
    let session_end = within_backstop(
        "the wait to give up",
        provider_session_waiting(double, endpoint, std::future::pending(), wait, line_sender),
    )
    .await;
    assert_eq!(session_end, SessionEnd::DaemonUnreachable);
    assert_eq!(started.elapsed(), SHORT_BOUND);
    let wait_lines = wait_lines(&lines);
    let waiting = &wait_lines.waiting;
    assert_eq!(waiting.len(), 1, "{waiting:?}");
    assert_eq!(waiting[0]["provider"], "macos-windows");
    assert_eq!(waiting[0]["reason"], "connect_refused");
    assert_eq!(waiting[0]["give_up_after_ms"], 300);
    assert!(
        !waiting[0].to_string().contains("Plan of the week"),
        "a title in {waiting:?}"
    );
    let ended = the_end(&wait_lines, "gave_up");
    assert!(ended["attempts"].as_u64() > Some(1), "{ended}");
    assert_eq!(ended["waited_ms"], 300, "{ended}");
}

#[test]
fn the_standard_wait_outlasts_launchd_s_restart_throttle() {
    // launchd restarts an ended agent at most once every ten seconds by
    // default (`packaging/macos/install.sh`); a daemon it restarts is met
    // within one wait.
    let launchd_throttle = Duration::from_secs(10);
    assert!(DAEMON_WAIT.first_pause <= DAEMON_WAIT.longest_pause);
    assert!(DAEMON_WAIT.longest_pause < launchd_throttle);
    assert!(DAEMON_WAIT.give_up_after > launchd_throttle * 2);
}
