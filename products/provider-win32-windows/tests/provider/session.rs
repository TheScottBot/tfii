//! The session against the daemon double: the event hook's signal reaches
//! the daemon as a change long before the resync, a focus result goes back
//! exactly as the provider's logic decided it, a stop says goodbye, and a
//! daemon that never listens ends the session with the wait said once.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tfii_client::connection::FOCUS_REQUEST_QUEUE_CAPACITY;
use tfii_client::{DaemonEndpoint, DaemonWait};
use tfii_protocol::codec::ProtocolMessage;
use tfii_protocol::generated::{FocusFailure, FocusOutcome, LocalId, Notification, ProviderChange};
use tfii_provider_contract::daemon_double::{
    DaemonDouble, DoubleRecord, HelloAnswer, ObservedLine,
};
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::waits::{HeldTime, within_backstop};
use tfii_provider_win32_windows::provider_session::{SessionEnd, serve_session_waiting};
use tfii_provider_win32_windows::provider_values::{
    DAEMON_WAIT, FOCUS_ANSWER_BUDGET, ProviderTimings,
};
use tfii_provider_win32_windows::window_system::PlatformSignal;
use tokio::sync::mpsc::Sender;
use tokio::task::JoinHandle;

use crate::double::{ForegroundAnswer, Win32Double};
use crate::fixtures::{NOTES, assert_none, desk_of_three, provider_for};

/// A session over the double, running on the test's runtime. Its clock is
/// held, so nothing falls due unless the test moves it.
struct RunningSession {
    time: HeldTime,
    signals: Sender<PlatformSignal>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    lines: Arc<Mutex<Vec<String>>>,
    task: JoinHandle<SessionEnd>,
}

fn spawn_session(
    double: &Win32Double,
    endpoint: DaemonEndpoint,
    wait: DaemonWait,
) -> RunningSession {
    let (signals, signal_receiver) = tokio::sync::mpsc::channel(16);
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let lines = Arc::new(Mutex::new(Vec::new()));
    let written = Arc::clone(&lines);
    let provider = provider_for(double);
    let task = tokio::spawn(async move {
        serve_session_waiting(
            &endpoint,
            provider,
            signal_receiver,
            async move {
                let _ = stopped.await;
            },
            &wait,
            move |line| {
                written
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(line);
            },
        )
        .await
    });
    RunningSession {
        time: HeldTime::hold(),
        signals,
        stop: Some(stop),
        lines,
        task,
    }
}

/// Every Thing message the provider sent: snapshots and changes, flattened to
/// `(local id, title)` for additions and snapshot entries.
fn things_sent(record: &DoubleRecord) -> Vec<(LocalId, String)> {
    let mut things = Vec::new();
    for observed in &record.observed {
        let ObservedLine::Message(ProtocolMessage::Notification(notification)) = observed else {
            continue;
        };
        match notification {
            Notification::ProviderSnapshot { params, .. } => things.extend(
                params
                    .things
                    .iter()
                    .map(|thing| (thing.local_id.clone(), thing.details.title.to_string())),
            ),
            Notification::ProviderChanges { params, .. } => {
                for change in params.changes.iter() {
                    if let ProviderChange::Added { thing } = change {
                        things.push((thing.local_id.clone(), thing.details.title.to_string()));
                    }
                }
            }
            _ => {}
        }
    }
    things
}

fn sent_titled(record: &DoubleRecord, title: &str) -> Option<LocalId> {
    things_sent(record)
        .into_iter()
        .find(|(_, sent)| sent == title)
        .map(|(local_id, _)| local_id)
}

fn said_goodbye(record: &DoubleRecord) -> bool {
    record.observed.iter().any(|observed| {
        matches!(
            observed,
            ObservedLine::Message(ProtocolMessage::Notification(Notification::Goodbye { .. }))
        )
    })
}

/// A welcomed session whose Windows refuses to bring `Garden plan` forward,
/// with that window's id.
async fn refusing_session(
    scratch: &ScratchDirectory,
) -> (Win32Double, DaemonDouble, RunningSession, LocalId) {
    let double = desk_of_three();
    double.desk().foreground = Some(21);
    double.desk().foreground_answer = ForegroundAnswer::Refuse;
    let (daemon, session) = welcomed(&double, scratch).await;
    let local_id = sent_titled(&daemon.record(), "Garden plan").expect("published");
    (double, daemon, session, local_id)
}

async fn welcomed(
    double: &Win32Double,
    scratch: &ScratchDirectory,
) -> (DaemonDouble, RunningSession) {
    let daemon = DaemonDouble::listen(scratch.path(), HelloAnswer::Welcome).expect("binds");
    let session = spawn_session(double, daemon.endpoint().clone(), DAEMON_WAIT);
    daemon
        .wait_for("the snapshot", |record| {
            sent_titled(record, "Garden plan").is_some()
        })
        .await;
    (daemon, session)
}

#[tokio::test(start_paused = true)]
async fn a_window_signalled_by_the_event_hook_reaches_the_daemon_before_any_resync() {
    let double = desk_of_three();
    let scratch = ScratchDirectory::new();
    let (daemon, session) = welcomed(&double, &scratch).await;
    double.open(13, NOTES, "Seed order");
    session
        .signals
        .send(PlatformSignal::WindowChanged(13))
        .await
        .expect("the session takes signals");
    // All its room is free again once the session has taken the signal.
    let room = session.signals.max_capacity();
    within_backstop("the signal to be taken", session.signals.reserve_many(room))
        .await
        .expect("the session takes signals");
    // The settle time and no more, so no resync explains the change.
    session
        .time
        .advance(ProviderTimings::STANDARD.signal_settle)
        .await;
    daemon
        .wait_for("the new window", |record| {
            sent_titled(record, "Seed order").is_some()
        })
        .await;
    session.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_refused_foreground_change_reaches_the_daemon_as_that_failure_within_the_budget() {
    let scratch = ScratchDirectory::new();
    let (_double, daemon, session, local_id) = refusing_session(&scratch).await;
    // Let go, the paused clock runs on through the looks for confirmation:
    // both ends are on this runtime, so it moves only when neither has
    // anything to do.
    drop(session.time);
    let answer = daemon.request_focus(local_id).await;
    let Some((outcome, took)) = answer else {
        panic!("no answer within the focus timeout");
    };
    assert!(
        matches!(
            outcome,
            FocusOutcome::Failed {
                reason: FocusFailure::ForegroundRefused,
                ..
            }
        ),
        "{outcome:?}"
    );
    assert_eq!(took, ProviderTimings::STANDARD.focus_confirmation);
    assert!(took < FOCUS_ANSWER_BUDGET, "{took:?}");
    let lines = session
        .lines
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("provider_focus") && line.contains("foreground_refused")),
        "{lines:?}"
    );
    session.task.abort();
}

/// A focus waits its turn behind another, and its time runs from when it
/// arrived: past it, it is answered as timed out and Windows is never asked,
/// since the person was told long ago that it failed.
#[tokio::test(start_paused = true)]
async fn a_focus_past_its_time_when_its_turn_comes_is_never_performed() {
    let scratch = ScratchDirectory::new();
    let (double, daemon, session, local_id) = refusing_session(&scratch).await;
    drop(session.time);
    let focus = || daemon.request_focus(local_id.clone());
    // Six waits for confirmation fill the budget, so the seventh is past it.
    let answers = tokio::join!(
        focus(),
        focus(),
        focus(),
        focus(),
        focus(),
        focus(),
        focus()
    );
    let asked = double.desk().foreground_requests.len();
    let Some((
        FocusOutcome::Failed {
            reason: FocusFailure::TimedOut,
            ..
        },
        took,
    )) = answers.6
    else {
        panic!("not timed out: {:?}", answers.6);
    };
    assert!(took <= FOCUS_ANSWER_BUDGET, "{took:?}");
    assert_eq!(asked, 6, "{answers:?}");
    session.task.abort();
}

/// One in hand and a full queue behind it: the rest are dropped, and the log
/// says how many.
#[tokio::test(start_paused = true)]
async fn focus_requests_past_the_queue_are_counted_in_the_log() {
    let scratch = ScratchDirectory::new();
    let (_double, daemon, session, local_id) = refusing_session(&scratch).await;
    drop(session.time);
    let daemon = Arc::new(daemon);
    let mut asking = tokio::task::JoinSet::new();
    for _ in 0..FOCUS_REQUEST_QUEUE_CAPACITY + 8 {
        let (daemon, local_id) = (Arc::clone(&daemon), local_id.clone());
        asking.spawn(async move { daemon.request_focus(local_id).await });
    }
    asking.join_all().await;
    let lines = session
        .lines
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("focus_requests_dropped")),
        "{lines:?}"
    );
    session.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_focus_that_takes_is_answered_focused() {
    let double = desk_of_three();
    double.change(12, |reading| reading.minimised = true);
    let scratch = ScratchDirectory::new();
    let (daemon, session) = welcomed(&double, &scratch).await;
    let local_id = sent_titled(&daemon.record(), "Reading list").expect("published");
    let answer = daemon.request_focus(local_id).await;
    assert!(
        matches!(answer, Some((FocusOutcome::Focused, _))),
        "{answer:?}"
    );
    assert_eq!(double.desk().foreground, Some(12));
    session.task.abort();
}

#[tokio::test(start_paused = true)]
async fn a_provider_asked_to_stop_says_goodbye_and_ends_terminated() {
    let double = desk_of_three();
    let scratch = ScratchDirectory::new();
    let (daemon, mut session) = welcomed(&double, &scratch).await;
    let _ = session.stop.take().map(|stop| stop.send(()));
    let ended = within_backstop("the stopped session to end", session.task)
        .await
        .expect("the task ends");
    assert_eq!(ended, SessionEnd::Terminated);
    daemon.wait_for("the goodbye", said_goodbye).await;
}

#[tokio::test(start_paused = true)]
async fn a_daemon_that_never_listens_ends_the_session_unreachable_having_said_so_once() {
    let double = desk_of_three();
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonDouble::endpoint_in(scratch.path()).expect("a short path");
    let short_wait = DaemonWait {
        first_pause: Duration::from_millis(5),
        longest_pause: Duration::from_millis(20),
        give_up_after: Duration::from_millis(150),
    };
    let session = spawn_session(&double, endpoint, short_wait);
    // Nothing but the wait's own pauses can happen, so the paused clock is
    // let go, to run straight through them.
    drop(session.time);
    let started = tokio::time::Instant::now();
    let ended = within_backstop("the wait to give up", session.task)
        .await
        .expect("the task ends");
    assert_eq!(ended, SessionEnd::DaemonUnreachable);
    assert_eq!(started.elapsed(), short_wait.give_up_after);
    let lines = session
        .lines
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let waiting: Vec<&String> = lines
        .iter()
        .filter(|line| line.contains("provider_waiting_for_daemon"))
        .collect();
    assert_eq!(waiting.len(), 1, "{lines:?}");
    assert!(
        lines
            .iter()
            .any(|line| line.contains("provider_daemon_wait_ended") && line.contains("gave_up")),
        "{lines:?}"
    );
    assert_none(&double.desk().foreground_requests);
}
