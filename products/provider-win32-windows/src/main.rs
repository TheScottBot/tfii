//! The Windows window provider's executable. It runs as its own process,
//! started at logon by the per user mechanism WD19 settles, never by the
//! daemon. One thread runs the session and the provider's logic; the event
//! hook runs on a thread of its own for its message loop. When the session
//! ends the process ends, to be started again. It writes structured lines to
//! standard error and never a window's title.
//!
//! It reaches the daemon on the per user, per session named pipe of WD15,
//! named from this process's user and session; if either cannot be read it
//! ends at once with `user_unknown` (TRANSPORT.md, section 1, Windows).

use std::process::ExitCode;

#[cfg(windows)]
fn main() -> ExitCode {
    use tfii_client::DaemonEndpoint;
    use tfii_provider_win32_windows::observability::{session_ended_line, start_failed_line};
    use tfii_provider_win32_windows::provider_session::{SessionEnd, serve_session_until};
    use tfii_provider_win32_windows::provider_values::{ProviderBounds, ProviderTimings};
    use tfii_provider_win32_windows::win32::Win32WindowSystem;
    use tfii_provider_win32_windows::window_provider::WindowProvider;

    let failed = |category: &str| {
        eprintln!("{}", start_failed_line(category));
        ExitCode::FAILURE
    };
    let endpoint = match DaemonEndpoint::for_current_user() {
        Ok(endpoint) => endpoint,
        Err(endpoint_error) => return failed(endpoint_error.category()),
    };
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
    else {
        return failed("runtime_unavailable");
    };
    // Created on this thread, which then runs the session, so the COM object
    // it holds is only ever used from the thread that made it.
    let (system, signals) = Win32WindowSystem::start();
    let provider = WindowProvider::new(system, ProviderTimings::STANDARD, ProviderBounds::STANDARD);
    let session_end = runtime.block_on(serve_session_until(
        &endpoint,
        provider,
        signals,
        termination(),
    ));
    eprintln!("{}", session_ended_line(session_end.category()));
    if matches!(
        session_end,
        SessionEnd::ConnectionEnded | SessionEnd::Terminated
    ) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Completes when the console asks the process to stop (Ctrl+C or Ctrl+Break),
/// so the session can say goodbye first. A process ended by Task Scheduler is
/// terminated without notice, and the daemon sees the connection end.
#[cfg(windows)]
async fn termination() {
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!(
        "{}",
        tfii_provider_win32_windows::observability::start_failed_line("not_windows")
    );
    ExitCode::FAILURE
}
