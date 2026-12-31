//! Asking macOS for the permission: once a run, only when told to by the
//! option the installed `LaunchAgent` passes, only with no permission at
//! all, and only once the daemon is met. The double counts what it is asked;
//! nothing here reaches macOS.

use tfii_protocol::generated::RefusalReason;
use tfii_provider_contract::daemon_double::{DaemonDouble, HelloAnswer};
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::waits::HeldTime;
use tfii_provider_macos_windows::provider_session::{SessionLink, link_pair, serve_session_until};
use tfii_provider_macos_windows::provider_values::told_to_ask_for_permission;
use tfii_provider_macos_windows::window_system::WindowSystem;

use crate::fixtures::{EDITOR, desk_with_three_windows, drive_on_its_own_thread, provider_over};
use crate::window_system_double::{DoublePermission, WindowSystemDouble};

#[test]
fn only_the_whole_option_tells_the_provider_to_ask() {
    let told = |arguments: &[&str]| told_to_ask_for_permission(arguments.iter().map(Into::into));
    assert!(told(&["provider", "--ask-for-permission"]));
    assert!(!told(&["provider"]));
    assert!(!told(&["provider", "--ask", "ask-for-permission"]));
}

fn driven(double: &WindowSystemDouble, told_to_ask: Option<bool>) -> SessionLink {
    let (session_link, engine_link) = link_pair(double.waker(), double.clock());
    let provider = match told_to_ask {
        Some(asking) => provider_over(double).asking_for_permission(asking),
        None => provider_over(double),
    };
    drive_on_its_own_thread(double, provider, engine_link);
    session_link
}

/// How many times macOS is asked over a session that meets the daemon and
/// goes on past a resync.
async fn requests_over_a_session(double: &WindowSystemDouble, told_to_ask: Option<bool>) -> usize {
    let _time = HeldTime::hold();
    let scratch = ScratchDirectory::new();
    let daemon = DaemonDouble::listen(scratch.path(), HelloAnswer::Welcome).expect("binds");
    let session_link = driven(double, told_to_ask);
    let endpoint = daemon.endpoint().clone();
    let running = tokio::spawn(async move {
        serve_session_until(&endpoint, session_link, std::future::pending()).await
    });
    // The session tells the provider it met the daemon before it sends
    // anything.
    daemon
        .wait_for("the hello and the first message", |record| {
            record.observed.len() > 1
        })
        .await;
    assert!(double.run_to_next_deadline().await, "still driven");
    assert!(double.wait_until_idle().await, "still driven");
    running.abort();
    double.inspect(|state| state.permission_requests)
}

fn desk_without_the_permission() -> WindowSystemDouble {
    let double = desk_with_three_windows();
    double.change(|state| state.permission = DoublePermission::Missing);
    double
}

#[tokio::test(start_paused = true)]
async fn told_to_ask_and_with_no_permission_it_asks_once() {
    let double = desk_without_the_permission();
    assert_eq!(requests_over_a_session(&double, Some(true)).await, 1);
}

#[tokio::test(start_paused = true)]
async fn not_told_to_ask_it_never_asks() {
    let double = desk_without_the_permission();
    assert_eq!(requests_over_a_session(&double, None).await, 0);
    let double = desk_without_the_permission();
    assert_eq!(requests_over_a_session(&double, Some(false)).await, 0);
}

#[tokio::test(start_paused = true)]
async fn told_to_ask_with_some_applications_allowed_it_does_not_ask() {
    let double = desk_with_three_windows();
    double.choose_all_but(&[EDITOR]);
    assert_eq!(requests_over_a_session(&double, Some(true)).await, 0);
}

/// `launchd` starts a provider that gives up on the daemon again and again.
#[tokio::test(start_paused = true)]
async fn told_to_ask_but_with_no_daemon_met_it_does_not_ask() {
    let double = desk_without_the_permission();
    let session_link = driven(&double, Some(true));
    assert!(double.run_to_next_deadline().await, "still driven");
    assert!(double.wait_until_idle().await, "still driven");
    drop(session_link);
    assert_eq!(double.inspect(|state| state.permission_requests), 0);
}

/// A daemon that is there but refuses the hello is not met either.
#[tokio::test(start_paused = true)]
async fn told_to_ask_but_refused_by_the_daemon_it_does_not_ask() {
    let _time = HeldTime::hold();
    let double = desk_without_the_permission();
    let scratch = ScratchDirectory::new();
    let answer = HelloAnswer::Refuse(RefusalReason::InternalError);
    let daemon = DaemonDouble::listen(scratch.path(), answer).expect("binds");
    let session_link = driven(&double, Some(true));
    // Past its first message, so that the end of the session finds it waiting.
    assert!(double.wait_until_idle().await, "still driven");
    let _ = serve_session_until(daemon.endpoint(), session_link, std::future::pending()).await;
    double
        .wait_for("the provider's driver to return", |state| {
            state.driver_ended
        })
        .await;
    assert_eq!(double.inspect(|state| state.permission_requests), 0);
}
