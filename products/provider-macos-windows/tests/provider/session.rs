//! The session and driver together, against the daemon double: a platform
//! signal reaches the daemon as a change without waiting for the resync, a
//! degraded status reaches it, and a focus result goes back exactly as the
//! provider's logic decided it.

use std::pin::pin;
use std::time::Duration;

use tfii_protocol::codec::ProtocolMessage;
use tfii_protocol::generated::{
    DegradedReason, FocusFailure, FocusOutcome, LocalId, Notification, ProviderChange,
    ProviderStatus,
};
use tfii_provider_contract::daemon_double::{
    DaemonDouble, DoubleRecord, HelloAnswer, ObservedLine, timed_out,
};
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::waits::{HeldTime, within_backstop};
use tfii_provider_macos_windows::{
    observability::category,
    provider_session::{SessionEnd, link_pair},
    provider_values::{FOCUS_ANSWER_BUDGET, OUTGOING_QUEUE_BOUND, ProviderBounds, ProviderTimings},
    window_provider::WindowProvider,
    window_system::{PlatformSignal, WindowSystem},
};

use crate::fixtures::{
    EDITOR, desk_with_three_windows, drive_on_its_own_thread, provider_session,
    provider_session_until,
};
use crate::window_system_double::{DoublePermission, WindowSystemDouble};

fn notifications(record: &DoubleRecord) -> impl Iterator<Item = &Notification> {
    record
        .observed
        .iter()
        .filter_map(|observed| match observed {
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

/// A session the daemon double has welcomed. The daemon's clock is held, so
/// none of its timeouts decides anything; the provider's is the window
/// system double's.
async fn welcomed_session(
    double: &WindowSystemDouble,
    scratch: &ScratchDirectory,
) -> (DaemonDouble, tokio::task::JoinHandle<()>, HeldTime) {
    let time = HeldTime::hold();
    let daemon = DaemonDouble::listen(scratch.path(), HelloAnswer::Welcome).expect("binds");
    let running = tokio::spawn(provider_session(double.clone(), daemon.endpoint().clone()));
    daemon
        .wait_for("the first snapshot or status", |record| {
            snapshot_local_id_titled(record, "Plan of the week").is_some()
                || degraded_for_permission(record)
        })
        .await;
    (daemon, running, time)
}

#[tokio::test(start_paused = true)]
async fn a_window_opened_during_the_session_reaches_the_daemon_through_its_observer_signal() {
    let double = desk_with_three_windows();
    let scratch = ScratchDirectory::new();
    let (daemon, running, _time) = welcomed_session(&double, &scratch).await;
    double.open(EDITOR, 4, "New note");
    double.signal(PlatformSignal::WindowsChanged(EDITOR));
    // The clock goes no further than the read the signal makes due, so no
    // resync explains the change.
    double.run_to_next_deadline().await;
    daemon
        .wait_for("the new window", |record| added_titled(record, "New note"))
        .await;
    assert_eq!(
        double.inspect(|state| state.elapsed),
        ProviderTimings::STANDARD.signal_settle
    );
    running.abort();
}

#[tokio::test(start_paused = true)]
async fn a_missing_permission_reaches_the_daemon_as_degraded_status() {
    let double = desk_with_three_windows();
    double.change(|state| state.permission = DoublePermission::Missing);
    let scratch = ScratchDirectory::new();
    let (daemon, running, _time) = welcomed_session(&double, &scratch).await;
    assert!(degraded_for_permission(&daemon.record()));
    running.abort();
}

/// The local id published for the window titled Plan of the week.
fn the_plan(daemon: &DaemonDouble) -> LocalId {
    snapshot_local_id_titled(&daemon.record(), "Plan of the week").expect("published")
}

#[tokio::test(start_paused = true)]
async fn a_focus_result_reaches_the_daemon_exactly_as_the_provider_decided_it() {
    let double = desk_with_three_windows();
    double.change(|state| state.never_activate.insert(EDITOR));
    let scratch = ScratchDirectory::new();
    let (daemon, running, _time) = welcomed_session(&double, &scratch).await;
    let local_id = the_plan(&daemon);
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

/// One read takes longer than the whole focus budget and cannot be given up
/// part way, as one message stuck in a slow application. The session answers
/// at its own deadline, the budget from the request, which leaves the line
/// time to travel inside the daemon's focus timeout.
///
/// The provider's clock is moved by hand, so a busy machine makes nothing
/// late.
#[tokio::test(start_paused = true)]
async fn a_focus_held_up_by_one_long_read_is_answered_timed_out_by_its_deadline_and_never_performed()
 {
    let double = desk_with_three_windows();
    let scratch = ScratchDirectory::new();
    let (daemon, running, _time) = welcomed_session(&double, &scratch).await;
    let local_id = the_plan(&daemon);
    double
        .hold_the_read_after(PlatformSignal::WindowsChanged(EDITOR))
        .await;
    let wakes = double.inspect(|state| state.wakes);
    let mut asked = pin!(daemon.request_focus(local_id.clone()));
    let handed_over = double.wait_for("the focus to be handed to the provider", |state| {
        state.wakes > wakes
    });
    let early = tokio::select! {
        biased;
        answer = &mut asked => Some(answer),
        () = handed_over => None,
    };
    assert!(early.is_none(), "answered with no time passed: {early:?}");
    // A millisecond short of the budget the session still leaves it to the
    // provider: it is awake, since it hands over a second focus.
    let last_moment = Duration::from_millis(1);
    double.advance(FOCUS_ANSWER_BUDGET.saturating_sub(last_moment));
    let mut asked_later = pin!(daemon.request_focus(local_id));
    let handed_over = double.wait_for("the second focus to be handed over", |state| {
        state.wakes > wakes + 1
    });
    let early = tokio::select! {
        biased;
        answer = &mut asked => Some(answer),
        answer = &mut asked_later => Some(answer),
        () = handed_over => None,
    };
    assert!(early.is_none(), "answered before its deadline: {early:?}");
    double.advance(last_moment);
    let answer = within_backstop("the answer due at the deadline", asked).await;
    assert!(timed_out(answer.as_ref()), "{answer:?}");
    double.advance(FOCUS_ANSWER_BUDGET);
    let answer = within_backstop("the second answer", asked_later).await;
    assert!(timed_out(answer.as_ref()), "{answer:?}");
    // Past the read, the provider has taken both and performed neither.
    double.let_reads_go();
    assert!(double.wait_until_idle().await, "the provider goes on");
    assert_eq!(double.focus_steps(), vec![]);
    running.abort();
}

#[tokio::test(start_paused = true)]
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
        .wait_for("the first snapshot", |record| {
            snapshot_local_id_titled(record, "Plan of the week").is_some()
        })
        .await;
    let _ = stop.send(());
    let session_end = within_backstop("the session to end", running)
        .await
        .expect("the session task ends");
    assert_eq!(session_end, SessionEnd::Terminated);
    daemon
        .wait_for("the goodbye", |record| {
            notifications(record)
                .any(|notification| matches!(notification, Notification::Goodbye { .. }))
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn a_session_that_stops_taking_messages_ends_the_provider_with_a_counted_line() {
    let double = desk_with_three_windows();
    let (session_link, engine_link) = link_pair(double.waker(), double.clock());
    let timings = ProviderTimings {
        coalescing_interval: Duration::ZERO,
        signal_settle: Duration::from_millis(1),
        ..ProviderTimings::STANDARD
    };
    let provider = WindowProvider::new(
        double.clone(),
        double.clock(),
        timings,
        ProviderBounds::STANDARD,
    );
    drive_on_its_own_thread(&double, provider, engine_link);
    // The start's status and snapshot are in the queue; each round adds one
    // change, so the last finds it full.
    for round in 0..=OUTGOING_QUEUE_BOUND - 2 {
        assert!(
            double.wait_until_idle().await,
            "ended with room left in the queue, before round {round}"
        );
        double.retitle(1, Some(&format!("Draft {round}")));
        double.signal(PlatformSignal::WindowsChanged(EDITOR));
        double.run_to_next_deadline().await;
    }
    assert!(
        !double.wait_until_idle().await,
        "the provider still waits for room"
    );
    drop(session_link);
    let lines = double.inspect(|state| state.lines.clone());
    assert!(
        lines
            .iter()
            .any(|line| line.contains(category::OUTGOING_QUEUE_FULL)),
        "{lines:?}"
    );
}
