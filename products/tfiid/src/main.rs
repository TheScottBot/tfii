//! The tfii daemon. It runs under its `LaunchAgent`, which restarts it; it
//! never starts a process itself (WD2). It runs on one thread: its work is
//! small, local and bounded, and one thread keeps its order easy to reason
//! about. It writes one structured line when it starts listening, and one
//! with a category if it cannot start.

use std::process::ExitCode;
use std::sync::Arc;

use tfii_client::DaemonEndpoint;
use tfiid::{StartError, compose, start_failed_line, started_line};
use tfiid_ipc::events::StandardErrorEventLog;

fn main() -> ExitCode {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
    else {
        return failed(&StartError::RuntimeUnavailable);
    };
    runtime.block_on(serve())
}

fn failed(failure: &StartError) -> ExitCode {
    eprintln!("{}", start_failed_line(failure));
    ExitCode::FAILURE
}

async fn serve() -> ExitCode {
    let Ok(endpoint) = DaemonEndpoint::for_current_user() else {
        return failed(&StartError::EndpointUnknown);
    };
    let Ok(daemon_user) = daemon_user() else {
        return failed(&StartError::UserUnknown);
    };
    match compose(&endpoint, daemon_user, Arc::new(StandardErrorEventLog)) {
        Ok((daemon, listener)) => {
            eprintln!("{}", started_line());
            daemon.serve(listener).await;
            ExitCode::SUCCESS
        }
        Err(start_error) => failed(&start_error),
    }
}

#[cfg(unix)]
fn daemon_user() -> std::io::Result<tfiid_ipc::peer::PeerUser> {
    tfiid_ipc::peer::current_user()
}

/// On Windows the user is a security identifier from the process token,
/// read once the named pipe is built (WD15, experiment 11).
#[cfg(windows)]
fn daemon_user() -> std::io::Result<tfiid_ipc::peer::PeerUser> {
    Err(std::io::Error::other(
        "the Windows transport is not built: it awaits experiment 11 (WD15)",
    ))
}
