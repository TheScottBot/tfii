//! The `tfii` executable: the command line, the user's own daemon endpoint
//! and the platform's link opener, handed to [`perform_command_line`].
#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::io::Write;
use std::process::ExitCode;

use tfii_cli::command_outcome::CommandOutcome;
use tfii_cli::commands::perform_command_line;
use tfii_cli::daemon_connector::EndpointConnector;
use tfii_cli::summon_link::platform_link_opener;

fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    // One thread is enough: the client makes one call at a time, and its
    // reader task shares the thread while a call waits.
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(start_error) => {
            let _ = writeln!(
                std::io::stderr(),
                "tfii: could not start the async runtime: {start_error}"
            );
            return ExitCode::from(CommandOutcome::Failure.exit_code());
        }
    };
    let outcome = runtime.block_on(perform_command_line(
        &arguments,
        &EndpointConnector::for_current_user(),
        &platform_link_opener(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    ));
    ExitCode::from(outcome.exit_code())
}
