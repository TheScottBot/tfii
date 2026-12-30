//! The tfii daemon. It runs under its `LaunchAgent`, which restarts it; it
//! never starts a process itself (WD2). It runs on one thread: its work is
//! small, local and bounded, and one thread keeps its order easy to reason
//! about. It writes one structured line when it starts listening, and one
//! with a category if it cannot start.

use std::process::ExitCode;
use std::sync::Arc;

use tfii_client::DaemonEndpoint;
use tfiid::{StartError, compose, provider_programs, start_failed_line, started_line};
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
    // On Windows the pipe's name is formed from the user's security
    // identifier and the session id (TRANSPORT.md, section 1).
    let endpoint = match DaemonEndpoint::for_current_user() {
        Ok(endpoint) => endpoint,
        Err(endpoint_error) => return failed(&StartError::from_endpoint_error(&endpoint_error)),
    };
    let Ok(daemon_user) = tfiid_ipc::peer::current_user() else {
        return failed(&StartError::UserUnknown);
    };
    let provider_programs = match provider_programs() {
        Ok(provider_programs) => provider_programs,
        Err(start_error) => return failed(&start_error),
    };
    let started = started_line(&provider_programs);
    let event_log = Arc::new(StandardErrorEventLog);
    match compose(&endpoint, daemon_user, provider_programs, event_log).await {
        Ok((daemon, listener)) => {
            eprintln!("{started}");
            daemon.serve(listener).await;
            ExitCode::SUCCESS
        }
        Err(start_error) => failed(&start_error),
    }
}
