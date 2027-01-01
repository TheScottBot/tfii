//! Every exit code, each reached the way a script would meet it (section 12,
//! WE6).

mod common;

use common::{
    DaemonScript, RecordingLinkOpener, UnreachableConnector, perform_against, perform_failed_focus,
    perform_with, search_result, window,
};
use tfii_cli::command_outcome::CommandOutcome;
use tfii_cli::daemon_connector::{
    CLIENT_NAME, DaemonConnector, DaemonUnavailable, EndpointConnector,
};
use tfii_client::framing::{BoundedLineReader, LineRead};
use tfii_client::{ConsumerClient, DaemonEndpoint};
use tfii_protocol::generated::ClientName;
use tfii_protocol::generated::{FocusOutcome, RefusalReason};
use tokio::io::AsyncWriteExt;

#[test]
fn the_exit_codes_are_fixed_numbers_and_each_is_distinct() {
    let expected = [
        (CommandOutcome::Success, 0),
        (CommandOutcome::Failure, 1),
        (CommandOutcome::Usage, 2),
        (CommandOutcome::NotFound, 3),
        (CommandOutcome::Ambiguous, 4),
        (CommandOutcome::FocusFailed, 5),
        (CommandOutcome::DaemonUnavailable, 6),
        (CommandOutcome::PanelUnavailable, 7),
    ];
    for (outcome, code) in expected {
        assert_eq!(outcome.exit_code(), code, "{outcome:?}");
    }
    assert_eq!(CommandOutcome::ALL.len(), expected.len());
    let mut codes: Vec<u8> = CommandOutcome::ALL
        .iter()
        .map(|outcome| outcome.exit_code())
        .collect();
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(codes.len(), CommandOutcome::ALL.len());
}

#[tokio::test]
async fn a_command_the_daemon_answers_succeeds() {
    let script = DaemonScript {
        things: vec![window("macos-windows:1:a", "Notes")],
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["list"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
}

#[tokio::test]
async fn focusing_an_id_the_provider_no_longer_has_is_not_found() {
    let script = DaemonScript {
        focus_outcome: Some(FocusOutcome::NotFound),
        ..DaemonScript::default()
    };
    let (performed, record) = perform_against(&["focus", "macos-windows:1:gone"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::NotFound, "{performed:?}");
    assert_eq!(record.focused_ids(), ["macos-windows:1:gone"]);
}

#[tokio::test]
async fn focusing_an_id_the_daemon_refuses_as_not_found_is_not_found() {
    let script = DaemonScript {
        focus_refusal: Some((RefusalReason::NotFound, "no such Thing".to_owned())),
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["focus", "macos-windows:9:stale"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::NotFound, "{performed:?}");
}

#[tokio::test]
async fn focusing_the_only_match_of_a_query_nothing_matches_is_not_found() {
    let (performed, record) = perform_against(
        &["focus", "--only-match", "nothing"],
        DaemonScript::default(),
    )
    .await;
    assert_eq!(performed.outcome, CommandOutcome::NotFound, "{performed:?}");
    assert_eq!(record.focused_ids(), Vec::<String>::new());
}

#[tokio::test]
async fn focusing_the_only_match_of_a_query_two_things_match_is_ambiguous() {
    let script = DaemonScript {
        search_results: vec![
            search_result(window("macos-windows:1:a", "Notes one"), "Editor"),
            search_result(window("macos-windows:1:b", "Notes two"), "Editor"),
        ],
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["focus", "--only-match", "notes"], script).await;
    assert_eq!(
        performed.outcome,
        CommandOutcome::Ambiguous,
        "{performed:?}"
    );
}

#[tokio::test]
async fn a_focus_the_provider_reports_failed_is_focus_failed() {
    let performed = perform_failed_focus("foreground_refused", "another app kept focus").await;
    assert!(
        performed.diagnostics.contains("foreground_refused"),
        "{performed:?}"
    );
    assert!(
        performed.diagnostics.contains("another app kept focus"),
        "{performed:?}"
    );
}

#[tokio::test]
async fn every_command_that_needs_the_daemon_is_daemon_unavailable_when_it_cannot_connect() {
    let commands: [&[&str]; 8] = [
        &["list"],
        &["list", "kind:macos.window"],
        &["search", "notes"],
        &["focus", "macos-windows:1:a"],
        &["focus", "--only-match", "notes"],
        &["providers"],
        &["kinds"],
        &["watch"],
    ];
    for arguments in commands {
        let connector = UnreachableConnector::default();
        let performed =
            perform_with(arguments, &connector, &RecordingLinkOpener::answering()).await;
        assert_eq!(
            performed.outcome,
            CommandOutcome::DaemonUnavailable,
            "{arguments:?}: {performed:?}"
        );
        assert_eq!(*connector.attempts.borrow(), 1, "{arguments:?}");
        assert_ne!(performed.diagnostics, "", "{arguments:?} says why");
    }
}

/// An endpoint where no daemon listens: a socket path in a directory that
/// does not exist.
#[cfg(unix)]
fn absent_endpoint() -> DaemonEndpoint {
    let socket_path = std::env::temp_dir()
        .join(format!("tfii-cli-{}-absent", std::process::id()))
        .join("tfiid.sock");
    assert!(!socket_path.exists());
    DaemonEndpoint::at_socket_path(socket_path).expect("a short absolute path")
}

/// An endpoint where no daemon listens: a pipe name nothing has created.
#[cfg(windows)]
fn absent_endpoint() -> DaemonEndpoint {
    DaemonEndpoint::at_pipe_name(format!(r"\\.\pipe\tfii-cli-{}-absent", std::process::id()))
        .expect("a local pipe name")
}

#[tokio::test]
async fn no_daemon_listening_at_the_real_endpoint_is_daemon_unavailable() {
    let connector = EndpointConnector::at(absent_endpoint());
    let performed = perform_with(
        &["providers"],
        &connector,
        &RecordingLinkOpener::answering(),
    )
    .await;
    assert_eq!(
        performed.outcome,
        CommandOutcome::DaemonUnavailable,
        "{performed:?}"
    );
}

#[tokio::test]
async fn a_watch_whose_daemon_goes_away_is_daemon_unavailable() {
    let (performed, _) = perform_against(&["watch"], DaemonScript::default()).await;
    assert_eq!(
        performed.outcome,
        CommandOutcome::DaemonUnavailable,
        "{performed:?}"
    );
}

#[tokio::test]
async fn summon_with_nothing_answering_the_link_is_panel_unavailable() {
    let opener = RecordingLinkOpener::answering_with(Err(
        tfii_cli::summon_link::LinkOpenFailure::NothingAnswered {
            opener_exit_code: Some(1),
        },
    ));
    let performed = perform_with(&["summon"], &UnreachableConnector::default(), &opener).await;
    assert_eq!(
        performed.outcome,
        CommandOutcome::PanelUnavailable,
        "{performed:?}"
    );
}

#[tokio::test]
async fn a_command_line_that_cannot_be_understood_is_a_usage_error() {
    let command_lines: [&[&str]; 11] = [
        &[],
        &["frobnicate"],
        &["search"],
        &["focus"],
        &["focus", "one", "two"],
        &["focus", "--only-match"],
        &["list", "--only-match", "notes"],
        &["list", "--colour"],
        &["providers", "extra"],
        &["summon", "now"],
        &["--json"],
    ];
    for arguments in command_lines {
        let connector = UnreachableConnector::default();
        let performed =
            perform_with(arguments, &connector, &RecordingLinkOpener::answering()).await;
        assert_eq!(
            performed.outcome,
            CommandOutcome::Usage,
            "{arguments:?}: {performed:?}"
        );
        assert_eq!(*connector.attempts.borrow(), 0, "{arguments:?} connects");
        assert!(
            performed.diagnostics.contains("Usage"),
            "{arguments:?}: {performed:?}"
        );
    }
}

#[tokio::test]
async fn a_query_past_the_schema_bound_is_refused_before_anything_is_sent() {
    let too_long = "q".repeat(513);
    let connector = UnreachableConnector::default();
    let performed = perform_with(
        &["search", &too_long],
        &connector,
        &RecordingLinkOpener::answering(),
    )
    .await;
    assert_eq!(performed.outcome, CommandOutcome::Usage, "{performed:?}");
    assert_eq!(*connector.attempts.borrow(), 0);
    let at_bound = "q".repeat(512);
    let (performed, record) =
        perform_against(&["search", &at_bound], DaemonScript::default()).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_eq!(record.search_queries(), [at_bound]);
}

#[tokio::test]
async fn a_query_the_daemon_refuses_as_invalid_is_a_usage_error() {
    let script = DaemonScript {
        search_refusal: Some((
            RefusalReason::InvalidQuery,
            "unknown filter field".to_owned(),
        )),
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["search", "colour:red"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Usage, "{performed:?}");
    assert!(
        performed.diagnostics.contains("unknown filter field"),
        "{performed:?}"
    );
}

#[tokio::test]
async fn any_other_refusal_is_a_failure() {
    let script = DaemonScript {
        search_refusal: Some((RefusalReason::InternalError, "index unavailable".to_owned())),
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["search", "notes"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Failure, "{performed:?}");
    assert!(
        performed.diagnostics.contains("internal_error"),
        "{performed:?}"
    );
}

#[tokio::test]
async fn help_succeeds_and_prints_the_usage_on_standard_output() {
    for arguments in [["help"], ["--help"], ["-h"]] {
        let connector = UnreachableConnector::default();
        let performed =
            perform_with(&arguments, &connector, &RecordingLinkOpener::answering()).await;
        assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
        assert!(performed.output.contains("Usage"), "{performed:?}");
        assert!(performed.output.contains("Exit codes"), "{performed:?}");
        assert_eq!(*connector.attempts.borrow(), 0);
    }
}

#[tokio::test]
async fn a_usage_error_strips_control_characters_from_what_it_echoes() {
    for arguments in [["fr\u{1b}[2Job\u{202e}"], ["--x\u{1b}]0;owned\u{7}"]] {
        let performed = perform_with(
            &arguments,
            &UnreachableConnector::default(),
            &RecordingLinkOpener::answering(),
        )
        .await;
        assert_eq!(performed.outcome, CommandOutcome::Usage, "{performed:?}");
        common::assert_no_control_characters(&performed.diagnostics);
        assert!(!performed.diagnostics.contains('\u{202e}'), "{performed:?}");
    }
}

/// A writer every write to which fails.
struct FailingOutput(std::io::ErrorKind);

/// As standard output is once its reader, such as `head`, has gone.
const CLOSED_PIPE: FailingOutput = FailingOutput(std::io::ErrorKind::BrokenPipe);

/// As standard output is when it goes to a file on a full disk.
const FULL_DISK: FailingOutput = FailingOutput(std::io::ErrorKind::StorageFull);

impl std::io::Write for FailingOutput {
    fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::from(self.0))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::Error::from(self.0))
    }
}

#[tokio::test]
async fn output_to_a_closed_pipe_ends_quietly_with_success() {
    let script = DaemonScript {
        things: vec![window("macos-windows:1:a", "Notes")],
        ..DaemonScript::default()
    };
    for arguments in [["list"], ["help"]] {
        let arguments: Vec<std::ffi::OsString> =
            arguments.iter().map(std::ffi::OsString::from).collect();
        let mut diagnostics = Vec::new();
        let outcome = tfii_cli::commands::perform_command_line(
            &arguments,
            &common::ScriptedConnector::new(script.clone()),
            &RecordingLinkOpener::answering(),
            None,
            &mut { CLOSED_PIPE },
            &mut diagnostics,
        )
        .await;
        assert_eq!(outcome, CommandOutcome::Success, "{arguments:?}");
        assert_eq!(String::from_utf8_lossy(&diagnostics), "", "{arguments:?}");
    }
}

/// What became of a focus is its exit code, whether or not anyone reads the
/// output: a closed pipe never turns a focus that did not take into success.
/// One that took, with its result lost to anything but a closed pipe, is a
/// failure, as it is for every command.
#[tokio::test]
async fn a_focus_keeps_its_own_exit_code_when_its_output_is_closed() {
    let two_matches = || {
        ["a", "b"].map(|name| {
            search_result(
                window(&format!("macos-windows:1:{name}"), "Notes"),
                "Editor",
            )
        })
    };
    let failed: FocusOutcome = serde_json::from_value(
        serde_json::json!({"result": "failed", "reason": "foreground_refused"}),
    )
    .expect("a valid outcome");
    for (only_match, results, answer, expected) in [
        (
            false,
            Vec::new(),
            FocusOutcome::Focused,
            CommandOutcome::Success,
        ),
        (
            false,
            Vec::new(),
            FocusOutcome::NotFound,
            CommandOutcome::NotFound,
        ),
        (false, Vec::new(), failed, CommandOutcome::FocusFailed),
        (
            true,
            two_matches().to_vec(),
            FocusOutcome::Focused,
            CommandOutcome::Ambiguous,
        ),
    ] {
        let words: &[&str] = if only_match {
            &["focus", "--only-match", "notes"]
        } else {
            &["focus", "macos-windows:1:a"]
        };
        let script = DaemonScript {
            search_results: results,
            focus_outcome: Some(answer),
            ..DaemonScript::default()
        };
        let lost = match expected {
            CommandOutcome::Success => CommandOutcome::Failure,
            kept => kept,
        };
        for (mut output, format, expected) in [
            (CLOSED_PIPE, None, expected),
            (CLOSED_PIPE, Some("--json"), expected),
            (FULL_DISK, None, lost),
        ] {
            let arguments: Vec<std::ffi::OsString> = words
                .iter()
                .copied()
                .chain(format)
                .map(std::ffi::OsString::from)
                .collect();
            let outcome = tfii_cli::commands::perform_command_line(
                &arguments,
                &common::ScriptedConnector::new(script.clone()),
                &RecordingLinkOpener::answering(),
                None,
                &mut output,
                &mut Vec::new(),
            )
            .await;
            assert_eq!(outcome, expected, "{arguments:?} {:?}", output.0);
        }
    }
}

/// A daemon that welcomes the client and then never reads again, over a
/// stream whose buffer holds the hello but not a long search.
struct DaemonThatStopsReading;

impl DaemonConnector for DaemonThatStopsReading {
    async fn connect_consumer(&self) -> Result<ConsumerClient, DaemonUnavailable> {
        let (client_end, daemon_end) = tokio::io::duplex(256);
        tokio::spawn(async move {
            let (read_half, mut writer) = tokio::io::split(daemon_end);
            let mut lines = BoundedLineReader::new(read_half);
            let Ok(LineRead::Line(line)) = lines.read_line().await else {
                return;
            };
            let hello: serde_json::Value = serde_json::from_slice(&line).expect("JSON");
            let mut welcome = serde_json::to_vec(&serde_json::json!({"jsonrpc":"2.0",
                "id":hello["id"],"result":{"method":"hello","protocol":{"major":0,"minor":1},
                "session":{"role":"consumer"},"operations":[],"filter_fields":[],"kinds":[]}}))
            .expect("JSON");
            welcome.push(b'\n');
            writer.write_all(&welcome).await.expect("in memory");
            // Holds the stream open and never reads from it again.
            std::future::pending::<()>().await;
        });
        let client_name = ClientName::try_from(CLIENT_NAME).expect("valid");
        ConsumerClient::over_stream(client_end, client_name)
            .await
            .map_err(DaemonUnavailable::Session)
    }
}

/// All in memory, so the paused clock runs straight to the write timeout.
#[tokio::test(start_paused = true)]
async fn a_daemon_that_stops_reading_is_daemon_unavailable_at_the_write_timeout() {
    let started = tokio::time::Instant::now();
    let long_query = "q".repeat(512);
    let performed = perform_with(
        &["search", &long_query],
        &DaemonThatStopsReading,
        &RecordingLinkOpener::answering(),
    )
    .await;
    assert_eq!(
        started.elapsed(),
        tfii_client::contract_values::WRITE_TIMEOUT
    );
    assert_eq!(
        performed.outcome,
        CommandOutcome::DaemonUnavailable,
        "{performed:?}"
    );
}
