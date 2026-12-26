//! Independent tests (T6): the built `tfii` executable against what a shell
//! meets (signals, closed pipes, odd `HOME` values, sockets nobody serves),
//! and `summon` through an opener double and through the real macOS opener
//! with a scheme nothing claims. No test here opens `tfii://summon` for
//! real, since that would show the panel.
//!
//! Unix only: the shell it plays is a Unix shell, with `HOME`, signals, Unix
//! domain sockets and byte string arguments. The Windows transport and
//! opener are not built yet (WD15, WE13); the portable summon and closed
//! pipe cases are also in `summon.rs` and `the_tfii_executable.rs`.
#![cfg(unix)]

mod common;
#[path = "independent_doubles.rs"]
mod independent_doubles;

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::channel;

use independent_doubles::{OpenerDouble, perform_os, result};
use serde_json::json;
use tfii_cli::command_outcome::CommandOutcome;
use tfii_cli::summon_link::{CommandLinkOpener, LinkOpenFailure, LinkOpener, SUMMON_LINK};
use tfii_client::endpoint::{SOCKET_DIRECTORY_UNDER_HOME, SOCKET_FILE_NAME};
use tfii_protocol::codec::{ProtocolMessage, decode_line, encode_line};
use tfii_protocol::generated::{PROTOCOL_VERSION, Request, SessionGrant};
use tfii_provider_contract::spawned_child::SpawnedChild;
use tfii_provider_contract::waits::receive_within_backstop;

/// A home directory of this test's own, short enough for a socket path.
fn scratch_home(name: &str) -> PathBuf {
    let home = PathBuf::from(format!("/tmp/t6-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join(SOCKET_DIRECTORY_UNDER_HOME)).expect("scratch home");
    home
}

fn socket_in(home: &Path) -> PathBuf {
    home.join(SOCKET_DIRECTORY_UNDER_HOME)
        .join(SOCKET_FILE_NAME)
}

fn tfii(arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tfii"));
    command.args(arguments);
    command
}

fn finished(mut command: Command) -> Output {
    command.output().expect("the executable starts")
}

/// One line of a response, as the daemon writes it.
fn line_of(message: &ProtocolMessage) -> Vec<u8> {
    let mut line = encode_line(message).expect("encodes");
    if line.last() != Some(&b'\n') {
        line.push(b'\n');
    }
    line
}

/// Serves one consumer on `socket`: the hello, then a subscription with an
/// empty snapshot, then holds the connection open until it is closed.
fn serve_one_watcher(socket: &Path) -> std::thread::JoinHandle<()> {
    let listener = UnixListener::bind(socket).expect("bind");
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        let mut writer = stream.try_clone().expect("clone");
        let reader = BufReader::new(stream);
        for line in reader.lines() {
            let Ok(line) = line else { return };
            let Ok(ProtocolMessage::Request(request)) = decode_line(line.as_bytes()) else {
                continue;
            };
            let replies: Vec<Vec<u8>> = match request {
                Request::Hello { id, .. } => vec![line_of(&result(
                    id,
                    json!({"method": "hello", "protocol": PROTOCOL_VERSION,
                        "session": SessionGrant::Consumer, "operations": ["changes.subscribe"],
                        "filter_fields": [], "kinds": []}),
                ))],
                Request::ChangesSubscribe { id, .. } => vec![
                    line_of(&result(id, json!({"method": "changes.subscribe"}))),
                    b"{\"jsonrpc\":\"2.0\",\"method\":\"changes.event\",\"params\":{\"sequence\":0,\
                      \"change\":{\"change\":\"snapshot\",\"part\":0,\"last\":true,\"things\":[]}}}\n"
                        .to_vec(),
                ],
                _ => vec![],
            };
            for reply in replies {
                if writer.write_all(&reply).is_err() {
                    return;
                }
            }
        }
    })
}

#[test]
fn a_non_unicode_argument_reaches_the_shell_as_the_usage_code() {
    use std::os::unix::ffi::OsStrExt;
    let mut command = tfii(&["search"]);
    command.arg(std::ffi::OsStr::from_bytes(b"\xff\xfe"));
    command.env("HOME", "/nonexistent");
    let output = finished(command);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output.stdout, b"");
}

#[test]
fn an_empty_relative_or_overlong_home_is_daemon_unavailable_with_a_reason() {
    for home in ["", "relative/home", &format!("/{}", "h".repeat(120))] {
        let mut command = tfii(&["list"]);
        command.env("HOME", home);
        let output = finished(command);
        assert_eq!(output.status.code(), Some(6), "{home:?}");
        assert_eq!(output.stdout, b"", "{home:?}");
        assert!(!output.stderr.is_empty(), "{home:?}");
    }
}

#[test]
fn a_stale_socket_file_and_a_plain_file_are_daemon_unavailable() {
    let home = scratch_home("stale");
    let socket = socket_in(&home);
    drop(UnixListener::bind(&socket).expect("bind"));
    for _ in 0..2 {
        let mut command = tfii(&["--json", "providers"]);
        command.env("HOME", &home);
        let output = finished(command);
        assert_eq!(output.status.code(), Some(6));
        assert_eq!(output.stdout, b"");
        // Then a plain file in the socket's place.
        let _ = std::fs::remove_file(&socket);
        std::fs::write(&socket, b"").expect("a plain file");
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn watch_stopped_by_sigint_ends_promptly_by_that_signal_with_only_whole_lines_written() {
    use std::os::unix::process::ExitStatusExt;
    let home = scratch_home("sigint");
    let server = serve_one_watcher(&socket_in(&home));
    let mut command = tfii(&["--json", "watch"]);
    command
        .env("HOME", &home)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Held so a failing assertion before the signal stops it too.
    let mut child = SpawnedChild::spawn(&mut command);
    let mut stdout = BufReader::new(child.stdout.take().expect("piped"));
    let (written, output) = channel();
    std::thread::spawn(move || {
        let mut first_line = String::new();
        let _ = written.send(stdout.read_line(&mut first_line).map(|_| first_line));
        let mut rest = String::new();
        let _ = written.send(stdout.read_to_string(&mut rest).map(|_| rest));
    });
    let first_line = receive_within_backstop("the snapshot", &output).expect("readable");
    assert!(first_line.contains("\"snapshot\""), "{first_line}");
    let interrupted = Command::new("/bin/kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .expect("kill runs");
    assert!(interrupted.success());
    // Its output ends when it does.
    let rest = receive_within_backstop("watch to end on the signal", &output).expect("readable");
    let status = child.wait().expect("ends");
    // No handler is installed: the default action ends the process, which
    // a shell reports as 130. No listed code is given.
    assert_eq!(status.signal(), Some(2), "{status:?}");
    assert!(rest.is_empty() || rest.ends_with('\n'), "{rest:?}");
    drop(server);
    let _ = std::fs::remove_dir_all(&home);
}

/// Guards a suggestion adopted from the first test round: writing to a
/// closed pipe, as `tfii list | head -1` does once `head` has its line,
/// ends quietly.
#[test]
fn a_closed_pipe_ends_quietly() {
    let (reader, writer) = std::io::pipe().expect("a pipe");
    drop(reader);
    let mut command = tfii(&["--help"]);
    command.env("HOME", "/nonexistent").stdout(writer);
    let output = command.output().expect("starts");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        output.stderr,
        b"",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn summon_opens_exactly_the_summon_link_once_with_no_daemon_and_no_output() {
    for arguments in [&["summon"][..], &["--json", "summon"]] {
        let opener = OpenerDouble::answering(Ok(()));
        let no_daemon = common::UnreachableConnector::default();
        let performed = perform_os(
            arguments.iter().map(std::ffi::OsString::from).collect(),
            &no_daemon,
            &opener,
        )
        .await;
        assert_eq!(*no_daemon.attempts.borrow(), 0);
        assert_eq!(performed.outcome, CommandOutcome::Success);
        assert_eq!(opener.opened(), ["tfii://summon"]);
        assert_eq!(performed.output, "");
        assert_eq!(performed.diagnostics, "");
    }
    assert_eq!(SUMMON_LINK, "tfii://summon");
}

#[tokio::test]
async fn summon_with_an_opener_that_fails_is_panel_unavailable_with_a_reason() {
    let opener = OpenerDouble::answering(Err(LinkOpenFailure::NothingAnswered {
        opener_exit_code: Some(1),
    }));
    let no_daemon = common::UnreachableConnector::default();
    let performed = perform_os(
        vec![std::ffi::OsString::from("summon")],
        &no_daemon,
        &opener,
    )
    .await;
    assert_eq!(*no_daemon.attempts.borrow(), 0);
    assert_eq!(performed.outcome, CommandOutcome::PanelUnavailable);
    assert_eq!(performed.output, "");
    assert!(performed.diagnostics.contains("tfii://summon"));
}

#[test]
fn the_platform_opener_runs_open_directly_with_exactly_two_arguments() {
    let opening = CommandLinkOpener::macos().opening_command(SUMMON_LINK);
    let whole_command: Vec<String> = std::iter::once(opening.get_program())
        .chain(opening.get_args())
        .map(|part| part.to_string_lossy().into_owned())
        .collect();
    assert_eq!(whole_command, ["/usr/bin/open", "-u", "tfii://summon"]);
    // Nothing is set that could change what the opener does.
    assert_eq!(opening.get_envs().count(), 0);
    assert_eq!(opening.get_current_dir(), None);
}

#[cfg(target_os = "macos")]
#[test]
fn the_real_macos_opener_reports_a_link_nothing_claims_as_nothing_answered() {
    // A scheme of this test's own making, which no application claims.
    let unclaimed_link = "tfiitsixunclaimedzq://summon";
    let opened =
        CommandLinkOpener::with_program("/usr/bin/open", &["-u"]).open_link(unclaimed_link);
    let Err(LinkOpenFailure::NothingAnswered {
        opener_exit_code: Some(exit_code),
    }) = opened
    else {
        panic!("{opened:?}");
    };
    assert_ne!(exit_code, 0);
}
