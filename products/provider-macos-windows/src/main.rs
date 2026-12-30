//! The macOS window provider's executable. It runs as its own `LaunchAgent`,
//! under its own signing identifier, so the Accessibility permission is
//! granted to it alone (WD2, WD12, experiment 3); the daemon never starts it.
//! The main thread runs the provider's logic and the run loop its
//! notifications need; a second thread runs the session with the daemon.
//! When the session ends the process ends, and `launchd` starts it again.
//! It writes structured lines to standard error and never a window's title.

use std::process::ExitCode;

#[cfg(target_os = "macos")]
fn main() -> ExitCode {
    use std::sync::Arc;

    use objc2::MainThreadMarker;
    use tfii_client::DaemonEndpoint;
    use tfii_provider_macos_windows::accessibility::AccessibilityWindowSystem;
    use tfii_provider_macos_windows::clock::SystemClock;
    use tfii_provider_macos_windows::observability::{session_ended_line, start_failed_line};
    use tfii_provider_macos_windows::provider_session::{
        SessionEnd, drive_provider, link_pair, serve_session_until,
    };
    use tfii_provider_macos_windows::provider_values::{
        ASK_FOR_PERMISSION_OPTION, ProviderBounds, ProviderTimings,
    };
    use tfii_provider_macos_windows::window_provider::WindowProvider;
    use tfii_provider_macos_windows::window_system::WindowSystem;

    let failed = |category: &str| {
        eprintln!("{}", start_failed_line(category));
        ExitCode::FAILURE
    };
    let Some(main_thread) = MainThreadMarker::new() else {
        return failed("not_main_thread");
    };
    let Ok(endpoint) = DaemonEndpoint::for_current_user() else {
        return failed("endpoint_unknown");
    };
    let timings = ProviderTimings::STANDARD;
    let system = match AccessibilityWindowSystem::new(main_thread, &timings) {
        Ok(system) => system,
        Err(start_failure) => return failed(start_failure.category()),
    };
    let (session_link, engine_link) = link_pair(system.waker(), Arc::new(SystemClock));
    let session_thread = std::thread::Builder::new()
        .name("provider-session".to_owned())
        .spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_io()
                .enable_time()
                .build()
            else {
                // The link drops here, which stops the logic.
                return None;
            };
            Some(runtime.block_on(async {
                serve_session_until(&endpoint, session_link, termination()).await
            }))
        });
    let Ok(session_thread) = session_thread else {
        return failed("session_thread_unavailable");
    };
    let told_to_ask = std::env::args_os().any(|argument| argument == ASK_FOR_PERMISSION_OPTION);
    let provider = WindowProvider::new(
        system,
        Arc::new(SystemClock),
        timings,
        ProviderBounds::STANDARD,
    )
    .asking_for_permission(told_to_ask);
    drive_provider(provider, engine_link, &mut |line| eprintln!("{line}"));
    let session_end = match session_thread.join() {
        Ok(Some(session_end)) => session_end,
        Ok(None) => return failed("runtime_unavailable"),
        Err(_) => return failed("session_thread_panicked"),
    };
    eprintln!("{}", session_ended_line(session_end.category()));
    // The daemon closing the session, or a request to stop, is an orderly
    // end; anything else is a failure, which `launchd` restarts after its
    // throttle interval.
    if matches!(
        session_end,
        SessionEnd::ConnectionEnded | SessionEnd::Terminated
    ) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Completes when the process is asked to stop, as `launchd` does with
/// `SIGTERM`, so the session can say goodbye first.
#[cfg(target_os = "macos")]
async fn termination() {
    use tokio::signal::unix::{SignalKind, signal};
    if let Ok(mut terminate) = signal(SignalKind::terminate()) {
        let _ = terminate.recv().await;
    } else {
        eprintln!(
            "{}",
            tfii_provider_macos_windows::observability::termination_unavailable_line()
        );
        std::future::pending::<()>().await;
    }
}

#[cfg(not(target_os = "macos"))]
fn main() -> ExitCode {
    eprintln!(
        "{}",
        tfii_provider_macos_windows::observability::start_failed_line("not_macos")
    );
    ExitCode::FAILURE
}
