//! The session and driver together, against the daemon double: a platform
//! signal reaches the daemon as a change without waiting for the resync, a
//! degraded status reaches it, and a focus result goes back exactly as the
//! provider's logic decided it.

use std::time::{Duration, Instant};

use tfii_protocol::codec::ProtocolMessage;
use tfii_protocol::generated::{
    DegradedReason, FocusFailure, FocusOutcome, LocalId, Notification, ProviderChange,
    ProviderStatus,
};
use tfii_provider_contract::daemon_double::{
    DaemonDouble, DoubleRecord, HelloAnswer, ObservedLine,
};
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_macos_windows::{
    observability::category,
    provider_session::{SessionEnd, drive_provider, link_pair},
    provider_values::{FOCUS_ANSWER_BUDGET, ProviderBounds, ProviderTimings},
    window_provider::WindowProvider,
    window_system::{PlatformSignal, WindowSystem},
};

use crate::fixtures::{EDITOR, desk_with_three_windows, provider_session, provider_session_until};
use crate::window_system_double::{DoublePermission, WindowSystemDouble};

/// Long enough for a signal's settle time and a local socket, far shorter
/// than the resync interval, so only the signal can explain a change.
const PROMPT: Duration = Duration::from_secs(2);

fn notifications(record: &DoubleRecord) -> impl Iterator<Item = &Notification> {
    record
        .observed
        .iter()
        .filter_map(|observed| match &observed.line {
            ObservedLine::Message(ProtocolMessage::Notification(notification)) => {
                Some(notification)
            }
            _ => None,
        })
}

fn snapshot_local_id_titled(record: &DoubleRecord, title: &str) -> Option<LocalId> {
    notifications(record).find_map(|notification| match notification {
        Notification::ProviderSnapshot { params, .. } => params
            .things
            .iter()
            .find(|thing| thing.details.title.as_str() == title)
            .map(|thing| thing.local_id.clone()),
        _ => None,
    })
}

fn added_titled(record: &DoubleRecord, title: &str) -> bool {
    notifications(record).any(|notification| match notification {
        Notification::ProviderChanges { params, .. } => params.changes.iter().any(|change| {
            matches!(change, ProviderChange::Added { thing } if thing.details.title.as_str() == title)
        }),
        _ => false,
    })
}

fn degraded_for_permission(record: &DoubleRecord) -> bool {
    notifications(record).any(|notification| {
        matches!(
            notification,
            Notification::ProviderStatus {
                params,
                ..
            } if matches!(
                params.status,
                ProviderStatus::Degraded { reason: DegradedReason::PermissionMissing, .. }
            )
        )
    })
}

async fn welcomed_session(
    double: &WindowSystemDouble,
    scratch: &ScratchDirectory,
) -> (DaemonDouble, tokio::task::JoinHandle<()>) {
    let daemon = DaemonDouble::listen(scratch.path(), HelloAnswer::Welcome).expect("binds");
    let running = tokio::spawn(provider_session(double.clone(), daemon.endpoint().clone()));
    daemon
        .wait_until(PROMPT, |record| {
            snapshot_local_id_titled(record, "Plan of the week").is_some()
                || degraded_for_permission(record)
        })
        .await;
    (daemon, running)
}

#[tokio::test]
async fn a_window_opened_during_the_session_reaches_the_daemon_through_its_observer_signal() {
    let double = desk_with_three_windows();
    let scratch = ScratchDirectory::new();
    let (daemon, running) = welcomed_session(&double, &scratch).await;
    double.open(EDITOR, 4, "New note");
    double.signal(PlatformSignal::WindowsChanged(EDITOR));
    daemon
        .wait_until(PROMPT, |record| added_titled(record, "New note"))
        .await;
    assert!(added_titled(&daemon.record(), "New note"));
    running.abort();
}

#[tokio::test]
async fn a_missing_permission_reaches_the_daemon_as_degraded_status() {
    let double = desk_with_three_windows();
    double.change(|state| state.permission = DoublePermission::Missing);
    let scratch = ScratchDirectory::new();
    let (daemon, running) = welcomed_session(&double, &scratch).await;
    assert!(degraded_for_permission(&daemon.record()));
    running.abort();
}

#[tokio::test]
async fn a_focus_result_reaches_the_daemon_exactly_as_the_provider_decided_it() {
    let double = desk_with_three_windows();
    double.change(|state| state.never_activate.insert(EDITOR));
    let scratch = ScratchDirectory::new();
    let (daemon, running) = welcomed_session(&double, &scratch).await;
    let local_id =
        snapshot_local_id_titled(&daemon.record(), "Plan of the week").expect("published");
    let answer = daemon.request_focus(local_id).await;
    assert!(
        matches!(
            answer,
            Some((
                FocusOutcome::Failed {
                    reason: FocusFailure::ApplicationNotActivated,
                    ..
                },
                _
            ))
        ),
        "{answer:?}"
    );
    running.abort();
}

#[tokio::test]
async fn a_focus_held_up_by_one_long_read_is_answered_timed_out_by_its_deadline_and_never_performed()
 {
    let double = desk_with_three_windows();
    let scratch = ScratchDirectory::new();
    let (daemon, running) = welcomed_session(&double, &scratch).await;
    let local_id =
        snapshot_local_id_titled(&daemon.record(), "Plan of the week").expect("published");
    // A machine busy with other work can hold up one answer past the bound, so
    // the bound may be met on any of three tries. An answer that is late by the
    // provider's own doing is late on all of them.
    let mut answers = Vec::new();
    for _ in 0..3 {
        let answer = focus_behind_a_long_read(&double, &daemon, local_id.clone()).await;
        // Past the read, the focus answered for it is not performed late.
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(double.focus_steps(), vec![], "{answer:?}");
        // The session answers at its own deadline, the budget from the
        // request, and the answer reaches the daemon inside its focus
        // timeout, which is the bound the contract sets; the budget leaves
        // the difference for the line to travel.
        let in_time = matches!(
            answer,
            Some((
                FocusOutcome::Failed {
                    reason: FocusFailure::TimedOut,
                    ..
                },
                elapsed
            )) if (FOCUS_ANSWER_BUDGET..tfii_client::contract_values::FOCUS_TIMEOUT)
                .contains(&elapsed)
        );
        if in_time {
            running.abort();
            return;
        }
        answers.push(answer);
    }
    panic!("no answer in time: {answers:?}");
}

/// Asks for a focus while one read takes longer than the whole focus budget,
/// and that the platform cannot give up part way, as one message stuck in a
/// slow application.
async fn focus_behind_a_long_read(
    double: &WindowSystemDouble,
    daemon: &DaemonDouble,
    local_id: LocalId,
) -> Option<(FocusOutcome, Duration)> {
    let begun = double.change(|state| {
        state.read_delay = Duration::from_millis(2_500);
        state.reads_begun
    });
    double.signal(PlatformSignal::WindowsChanged(EDITOR));
    // Wait until the slow read is under way, however busy the machine is, so
    // the focus request below is the one held up behind it.
    let started = Instant::now();
    while double.inspect(|state| state.reads_begun) == begun {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the slow read never began"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let answer = daemon.request_focus(local_id).await;
    double.change(|state| state.read_delay = Duration::ZERO);
    answer
}

#[tokio::test]
async fn a_provider_asked_to_stop_says_goodbye_and_ends_its_session() {
    let double = desk_with_three_windows();
    let scratch = ScratchDirectory::new();
    let daemon = DaemonDouble::listen(scratch.path(), HelloAnswer::Welcome).expect("binds");
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let running = tokio::spawn(provider_session_until(
        double.clone(),
        daemon.endpoint().clone(),
        async move {
            let _ = stopped.await;
        },
    ));
    daemon
        .wait_until(PROMPT, |record| {
            snapshot_local_id_titled(record, "Plan of the week").is_some()
        })
        .await;
    let _ = stop.send(());
    let session_end = tokio::time::timeout(PROMPT, running)
        .await
        .expect("the session ends promptly")
        .expect("the session task ends");
    assert_eq!(session_end, SessionEnd::Terminated);
    daemon
        .wait_until(PROMPT, |record| {
            notifications(record)
                .any(|notification| matches!(notification, Notification::Goodbye { .. }))
        })
        .await;
    assert!(
        notifications(&daemon.record())
            .any(|notification| matches!(notification, Notification::Goodbye { .. }))
    );
}

#[test]
fn a_session_that_stops_taking_messages_ends_the_provider_with_a_counted_line() {
    let double = desk_with_three_windows();
    let (session_link, engine_link) = link_pair(double.waker());
    let timings = ProviderTimings {
        coalescing_interval: Duration::ZERO,
        signal_settle: Duration::from_millis(1),
        ..ProviderTimings::STANDARD
    };
    let provider = WindowProvider::new(double.clone(), timings, ProviderBounds::STANDARD);
    let (line_sender, written_lines) = std::sync::mpsc::channel::<String>();
    let engine = std::thread::spawn(move || {
        drive_provider(provider, engine_link, &mut |line| {
            let _ = line_sender.send(line);
        });
    });
    let started = Instant::now();
    let mut round = 0_u64;
    while !engine.is_finished() && started.elapsed() < Duration::from_secs(10) {
        round += 1;
        double.retitle(1, Some(&format!("Draft {round}")));
        double.signal(PlatformSignal::WindowsChanged(EDITOR));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(engine.is_finished(), "the provider still waits for room");
    drop(session_link);
    let lines: Vec<String> = written_lines.try_iter().collect();
    assert!(
        lines
            .iter()
            .any(|line| line.contains(category::OUTGOING_QUEUE_FULL)),
        "{lines:?}"
    );
}
