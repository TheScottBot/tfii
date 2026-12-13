//! The built `tfii` executable itself: its exit codes reach the shell, and it
//! finds the daemon at the user's own endpoint. `summon` is never performed here,
//! because on a machine with the panel installed it would show the panel.

use std::process::{Command, Output};

fn tfii(arguments: &[&str], home: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tfii"));
    command.args(arguments);
    match home {
        Some(home) => command.env("HOME", home),
        None => command.env_remove("HOME"),
    };
    command.output().expect("the executable starts")
}

/// A home directory with nothing in it, so no daemon listens there. It is
/// never created; `/tmp` keeps the socket path inside the length bound.
fn empty_home() -> String {
    format!("/tmp/tfii-cli-{}-no-daemon", std::process::id())
}

#[test]
fn help_exits_zero_with_the_usage_on_standard_output() {
    let finished = tfii(&["--help"], Some(&empty_home()));
    assert_eq!(finished.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&finished.stdout).contains("Usage"));
}

#[test]
fn no_command_exits_with_the_usage_code_and_the_usage_on_standard_error() {
    let finished = tfii(&[], Some(&empty_home()));
    assert_eq!(finished.status.code(), Some(2));
    assert_eq!(finished.stdout, b"");
    assert!(String::from_utf8_lossy(&finished.stderr).contains("Usage"));
}

#[test]
fn no_daemon_at_the_users_endpoint_exits_with_the_daemon_unavailable_code() {
    for arguments in [&["list"][..], &["--json", "providers"][..], &["kinds"][..]] {
        let finished = tfii(arguments, Some(&empty_home()));
        assert_eq!(finished.status.code(), Some(6), "{arguments:?}");
        assert_eq!(finished.stdout, b"", "{arguments:?}");
        let explained = String::from_utf8_lossy(&finished.stderr);
        assert!(explained.contains("daemon"), "{arguments:?}: {explained}");
    }
}

/// `HOME` names the endpoint on Unix only; on Windows every daemon command
/// is refused first because the named pipe transport is not built (WD15).
#[cfg(unix)]
#[test]
fn no_home_directory_exits_with_the_daemon_unavailable_code() {
    let finished = tfii(&["providers"], None);
    assert_eq!(finished.status.code(), Some(6));
    assert!(String::from_utf8_lossy(&finished.stderr).contains("HOME"));
}

#[test]
fn a_closed_standard_output_ends_quietly_with_success() {
    let (reader, writer) = std::io::pipe().expect("a pipe");
    drop(reader);
    let mut command = Command::new(env!("CARGO_BIN_EXE_tfii"));
    command
        .arg("--help")
        .env("HOME", empty_home())
        .stdout(writer);
    let finished = command.output().expect("the executable starts");
    assert_eq!(finished.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&finished.stderr), "");
}
