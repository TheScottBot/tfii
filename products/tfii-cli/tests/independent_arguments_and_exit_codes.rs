//! Independent tests (T6): the command line grammar, and every exit code
//! from every path that should reach it, with no path giving an unlisted
//! code or panicking.

#[path = "independent_doubles.rs"]
mod independent_doubles;

use std::ffi::OsString;

use independent_doubles::{
    IndependentConnector, OpenerDouble, answer, perform, perform_os, plain_thing, refuse,
    search_result_json,
};
use serde_json::json;
use tfii_cli::arguments::{Command, OutputFormat, UsageError, parse_command_line};
use tfii_cli::command_outcome::CommandOutcome;
use tfii_cli::summon_link::LinkOpenFailure;
use tfii_protocol::generated::{RefusalReason, Request};

/// Every command that asks the daemon something.
const EVERY_DAEMON_COMMAND: [&[&str]; 6] = [
    &["list"],
    &["search", "x"],
    &["focus", "a"],
    &["focus", "--only-match", "x"],
    &["providers"],
    &["watch"],
];

/// The end of options marker, written as escapes for the typography check.
const END_OF_OPTIONS: &str = "\u{2d}\u{2d}";

fn parsed(arguments: &[&str]) -> Result<tfii_cli::arguments::Invocation, UsageError> {
    let arguments: Vec<OsString> = arguments.iter().map(OsString::from).collect();
    parse_command_line(&arguments)
}

/// A daemon that answers every request it could be asked, healthily.
fn healthy_daemon() -> IndependentConnector {
    IndependentConnector::new(|request, _| match request {
        Request::ThingsList { .. } => answer(
            request,
            json!({"method": "things.list", "things": [plain_thing(1)]}),
        ),
        Request::ThingsSearch { .. } => answer(
            request,
            json!({"method": "things.search",
                "results": [search_result_json(plain_thing(1), "Editor")]}),
        ),
        Request::ThingsFocus { .. } => answer(
            request,
            json!({"method": "things.focus", "outcome": {"result": "focused"}}),
        ),
        Request::ProvidersList { .. } => answer(
            request,
            json!({"method": "providers.list", "providers": []}),
        ),
        _ => refuse(request, RefusalReason::InternalError, "not scripted"),
    })
}

#[test]
fn every_unknown_flag_is_refused_wherever_it_stands() {
    for arguments in [
        &["-x", "list"][..],
        &["list", "-x"],
        &["list", "--JSON"],
        &["list", "--json=true"],
        &["list", "\u{2d}\u{2d}\u{2d}json"],
        &["focus", "-only-match", "a"],
        &["focus", "--only-match=yes", "a"],
        &["search", "-"],
    ] {
        let parsed = parsed(arguments);
        // A lone hyphen is a positional argument by convention.
        if arguments == ["search", "-"] {
            assert!(parsed.is_ok(), "{arguments:?}");
            continue;
        }
        assert!(
            matches!(parsed, Err(UsageError::UnknownFlag { .. })),
            "{arguments:?}: {parsed:?}"
        );
    }
}

#[test]
fn a_repeated_flag_means_the_same_as_one() {
    let once = parsed(&["--json", "focus", "--only-match", "a"]).expect("valid");
    let twice = parsed(&[
        "--json",
        "--json",
        "focus",
        "--only-match",
        "--only-match",
        "a",
    ])
    .expect("valid");
    assert_eq!(once, twice);
    assert_eq!(once.output_format, OutputFormat::Machine);
}

#[test]
fn the_end_of_options_marker_makes_every_later_word_query_text_and_is_itself_not_sent() {
    let invocation =
        parsed(&["search", END_OF_OPTIONS, "--json", "-x", END_OF_OPTIONS]).expect("valid");
    assert_eq!(invocation.output_format, OutputFormat::Human);
    let Command::Search { query } = invocation.command else {
        panic!("{invocation:?}")
    };
    assert_eq!(query.as_str(), format!("--json -x {END_OF_OPTIONS}"));
    // A flag before the marker still counts.
    let invocation = parsed(&["--json", "focus", END_OF_OPTIONS, "-id-"]).expect("valid");
    assert_eq!(invocation.output_format, OutputFormat::Machine);
    assert!(
        matches!(&invocation.command, Command::FocusById { thing_id } if thing_id.as_str() == "-id-")
    );
    // A command name after the marker is still a command name.
    assert!(matches!(
        parsed(&[END_OF_OPTIONS, "kinds"]).expect("valid").command,
        Command::Kinds
    ));
}

#[test]
fn empty_and_whitespace_queries_are_sent_as_typed_and_an_empty_id_is_refused() {
    for typed in ["", " ", "   ", "\t"] {
        let invocation = parsed(&["search", typed]).expect("the daemon owns empty queries");
        let Command::Search { query } = invocation.command else {
            panic!()
        };
        assert_eq!(query.as_str(), typed);
    }
    assert!(matches!(
        parsed(&["focus", ""]),
        Err(UsageError::OutOfBounds { .. })
    ));
    assert!(matches!(
        parsed(&["focus", "--only-match", ""]),
        Ok(tfii_cli::arguments::Invocation {
            command: Command::FocusOnlyMatch { .. },
            ..
        })
    ));
}

#[test]
fn the_query_bound_is_the_schemas_512_characters_counted_as_characters_not_bytes() {
    let at_bound = "é".repeat(512);
    assert!(parsed(&["search", &at_bound]).is_ok());
    let over_bound = "é".repeat(513);
    assert!(matches!(
        parsed(&["search", &over_bound]),
        Err(UsageError::OutOfBounds { what: "query", .. })
    ));
    // Words are joined with one space each, and the joined text is bounded.
    let two_words_at_bound = ["a".repeat(255), "b".repeat(256)];
    assert!(parsed(&["search", &two_words_at_bound[0], &two_words_at_bound[1]]).is_ok());
    let two_words_over = ["a".repeat(256), "b".repeat(256)];
    assert!(parsed(&["search", &two_words_over[0], &two_words_over[1]]).is_err());
    // Far past the bound, as a 64 KiB argument would be.
    let huge = "q".repeat(64 * 1024 + 1);
    assert!(parsed(&["list", &huge]).is_err());
    assert!(parsed(&["focus", "--only-match", &huge]).is_err());
    assert!(parsed(&["focus", &huge]).is_err());
}

#[tokio::test]
async fn a_query_past_the_bound_is_refused_with_the_usage_code_without_echoing_it_or_calling() {
    let connector = healthy_daemon();
    let huge = "q".repeat(64 * 1024 + 1);
    let performed = perform(&["search", &huge], &connector).await;
    assert_eq!(performed.outcome, CommandOutcome::Usage);
    assert!(!performed.diagnostics.contains(&"q".repeat(100)));
    assert_eq!(performed.output, "");
    assert_eq!(*connector.connections.lock().expect("lock"), 0);
}

#[cfg(unix)]
#[tokio::test]
async fn a_non_unicode_argument_anywhere_is_the_usage_code_with_no_daemon_contact() {
    use std::os::unix::ffi::OsStringExt;
    let not_unicode = OsString::from_vec(vec![0x66, 0xFF, 0xFE, 0x1B]);
    for position in 0..3 {
        let mut arguments: Vec<OsString> = ["search", "word"].iter().map(OsString::from).collect();
        arguments.insert(position, not_unicode.clone());
        let connector = healthy_daemon();
        let performed = perform_os(arguments, &connector, &OpenerDouble::answering(Ok(()))).await;
        assert_eq!(performed.outcome, CommandOutcome::Usage, "{position}");
        assert_eq!(*connector.connections.lock().expect("lock"), 0);
        assert!(!performed.diagnostics.contains('\u{1b}'));
    }
}

/// Pins the refusal made while the subscription could carry no filter.
/// Specification revision 22 gives the subscription a filter query the
/// daemon applies; once the schema carries it, this test is invalidated by
/// that change and is to be raised, not edited (datum 0.4).
#[tokio::test]
async fn watch_with_a_filter_is_refused_with_the_usage_code_before_any_daemon_contact() {
    for arguments in [
        &["watch", "kind:macos.window"][..],
        &["watch", ""],
        &["--json", "watch", END_OF_OPTIONS, "x"],
    ] {
        let connector = healthy_daemon();
        let performed = perform(arguments, &connector).await;
        assert_eq!(performed.outcome, CommandOutcome::Usage, "{arguments:?}");
        assert_eq!(*connector.connections.lock().expect("lock"), 0);
        assert!(performed.diagnostics.contains("watch"), "{performed:?}");
    }
}

#[tokio::test]
async fn every_usage_error_is_code_2_with_nothing_on_standard_output() {
    for arguments in [
        &[][..],
        &["bogus"],
        &["--bogus"],
        &["focus"],
        &["focus", "a", "b"],
        &["search"],
        &["focus", "--only-match"],
        &["providers", "x"],
        &["kinds", "x"],
        &["summon", "x"],
        &["help", "x"],
        &["--only-match", "list"],
        &["--only-match", "search", "x"],
        &["--only-match", "summon"],
        &[END_OF_OPTIONS],
    ] {
        let connector = healthy_daemon();
        let performed = perform(arguments, &connector).await;
        assert_eq!(performed.outcome, CommandOutcome::Usage, "{arguments:?}");
        assert_eq!(performed.output, "", "{arguments:?}");
        assert!(performed.diagnostics.starts_with("tfii: "), "{arguments:?}");
        assert_eq!(*connector.connections.lock().expect("lock"), 0);
    }
}

#[tokio::test]
async fn every_command_the_daemon_answers_is_code_0() {
    for arguments in [
        &["list"][..],
        &["list", "x"],
        &["search", "x"],
        &["focus", "macos-windows:1:1"],
        &["focus", "--only-match", "x"],
        &["providers"],
        &["kinds"],
        &["help"],
        &["--help"],
        &["-h"],
    ] {
        for machine in [false, true] {
            let mut full: Vec<&str> = if machine { vec!["--json"] } else { vec![] };
            full.extend_from_slice(arguments);
            let performed = perform(&full, &healthy_daemon()).await;
            assert_eq!(performed.outcome, CommandOutcome::Success, "{full:?}");
        }
    }
}

#[tokio::test]
async fn each_refusal_reason_maps_to_one_listed_code() {
    let expected = [
        (RefusalReason::NotFound, CommandOutcome::NotFound),
        (RefusalReason::InvalidQuery, CommandOutcome::Usage),
        (RefusalReason::Oversized, CommandOutcome::Failure),
        (RefusalReason::InternalError, CommandOutcome::Failure),
        (RefusalReason::HelloRequired, CommandOutcome::Failure),
        (RefusalReason::RoleNotPermitted, CommandOutcome::Failure),
        (RefusalReason::ProviderNotEnabled, CommandOutcome::Failure),
        (RefusalReason::TooManySessions, CommandOutcome::Failure),
        (RefusalReason::UnsupportedVersion, CommandOutcome::Failure),
    ];
    for (reason, outcome) in expected {
        for arguments in EVERY_DAEMON_COMMAND {
            let connector =
                IndependentConnector::new(move |request, _| refuse(request, reason, "refused"));
            let performed = perform(arguments, &connector).await;
            assert_eq!(performed.outcome, outcome, "{reason:?} {arguments:?}");
            assert_eq!(performed.output, "", "{reason:?} {arguments:?}");
        }
    }
}

#[tokio::test]
async fn a_result_for_another_method_is_failure_not_a_panic() {
    let connector = IndependentConnector::new(|request, _| {
        answer(
            request,
            json!({"method": "providers.list", "providers": []}),
        )
    });
    for arguments in [&["list"][..], &["search", "x"], &["focus", "a"], &["watch"]] {
        let performed = perform(arguments, &connector).await;
        assert_eq!(performed.outcome, CommandOutcome::Failure, "{arguments:?}");
    }
}

#[tokio::test]
async fn every_focus_failure_reason_is_code_5() {
    for reason in [
        "timed_out",
        "application_not_activated",
        "foreground_refused",
        "elevated_target",
        "permission_missing",
        "provider_unavailable",
        "other",
    ] {
        let connector = IndependentConnector::new(move |request, _| {
            answer(
                request,
                json!({"method": "things.focus",
                    "outcome": {"result": "failed", "reason": reason}}),
            )
        });
        let performed = perform(&["focus", "a"], &connector).await;
        assert_eq!(performed.outcome, CommandOutcome::FocusFailed, "{reason}");
        assert!(performed.diagnostics.contains(reason), "{performed:?}");
    }
}

#[tokio::test]
async fn the_daemon_leaving_mid_call_is_daemon_unavailable_for_every_command() {
    for arguments in EVERY_DAEMON_COMMAND {
        let connector = IndependentConnector::new(|_, _| vec![independent_doubles::Reply::Leave]);
        let performed = perform(arguments, &connector).await;
        assert_eq!(
            performed.outcome,
            CommandOutcome::DaemonUnavailable,
            "{arguments:?}"
        );
    }
}

/// A Unix domain socket file left behind is a Unix case: the Windows
/// transport is a named pipe (WD15), which leaves no file to go stale.
#[cfg(unix)]
#[tokio::test]
async fn a_socket_path_with_nothing_listening_and_a_stale_socket_file_are_daemon_unavailable() {
    use tfii_cli::daemon_connector::EndpointConnector;
    use tfii_client::DaemonEndpoint;
    let directory = std::path::PathBuf::from(format!("/tmp/tfii-t6-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("scratch directory");
    let missing = DaemonEndpoint::at_socket_path(directory.join("missing.sock")).expect("short");
    let stale_path = directory.join("stale.sock");
    let _ = std::fs::remove_file(&stale_path);
    // Bound then dropped: the file stays, and nothing listens on it.
    drop(std::os::unix::net::UnixListener::bind(&stale_path).expect("bind"));
    let stale = DaemonEndpoint::at_socket_path(stale_path.clone()).expect("short");
    let plain_file_path = directory.join("plain.sock");
    std::fs::write(&plain_file_path, b"").expect("a plain file");
    let plain_file = DaemonEndpoint::at_socket_path(plain_file_path).expect("short");
    for endpoint in [missing, stale, plain_file] {
        let connector = EndpointConnector::at(endpoint.clone());
        let performed = perform(&["list"], &connector).await;
        assert_eq!(
            performed.outcome,
            CommandOutcome::DaemonUnavailable,
            "{endpoint:?}"
        );
        assert_eq!(performed.output, "");
    }
    let _ = std::fs::remove_dir_all(&directory);
}

#[tokio::test]
async fn summon_reaches_only_success_or_panel_unavailable_whatever_the_opener_says() {
    for (answer, expected) in [
        (Ok(()), CommandOutcome::Success),
        (
            Err(LinkOpenFailure::NothingAnswered {
                opener_exit_code: Some(1),
            }),
            CommandOutcome::PanelUnavailable,
        ),
        (
            Err(LinkOpenFailure::NothingAnswered {
                opener_exit_code: None,
            }),
            CommandOutcome::PanelUnavailable,
        ),
        (
            Err(LinkOpenFailure::OpenerNotStarted {
                error_kind: std::io::ErrorKind::PermissionDenied,
            }),
            CommandOutcome::PanelUnavailable,
        ),
        (
            Err(LinkOpenFailure::NotBuiltForThisPlatform),
            CommandOutcome::PanelUnavailable,
        ),
    ] {
        let connector = healthy_daemon();
        let opener = OpenerDouble::answering(answer.clone());
        let performed = perform_os(vec![OsString::from("summon")], &connector, &opener).await;
        assert_eq!(performed.outcome, expected, "{answer:?}");
        assert_eq!(opener.opened(), ["tfii://summon"]);
        assert_eq!(*connector.connections.lock().expect("lock"), 0);
    }
}

/// Standard output that refuses every write with `failure`.
struct RefusingOutput {
    failure: std::io::ErrorKind,
}

impl std::io::Write for RefusingOutput {
    fn write(&mut self, _bytes: &[u8]) -> std::io::Result<usize> {
        Err(self.failure.into())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Performs `arguments` with standard output refusing every write.
async fn perform_into_refusing_output(
    arguments: &[&str],
    failure: std::io::ErrorKind,
) -> (CommandOutcome, String) {
    let arguments: Vec<OsString> = arguments.iter().map(OsString::from).collect();
    let mut diagnostics = Vec::new();
    let outcome = tfii_cli::commands::perform_command_line(
        &arguments,
        &healthy_daemon(),
        &OpenerDouble::answering(Ok(())),
        &mut RefusingOutput { failure },
        &mut diagnostics,
    )
    .await;
    (
        outcome,
        String::from_utf8(diagnostics).expect("standard error is UTF-8"),
    )
}

#[tokio::test]
async fn an_output_that_cannot_be_written_for_any_reason_but_a_closed_pipe_is_failure() {
    for failure in [
        std::io::ErrorKind::StorageFull,
        std::io::ErrorKind::PermissionDenied,
        std::io::ErrorKind::Other,
    ] {
        for arguments in [&["list"][..], &["--json", "search", "x"], &["help"]] {
            let (outcome, diagnostics) = perform_into_refusing_output(arguments, failure).await;
            assert_eq!(
                outcome,
                CommandOutcome::Failure,
                "{failure:?} {arguments:?}"
            );
            assert!(
                diagnostics.contains("could not write the output"),
                "{diagnostics}"
            );
        }
    }
}

/// A closed pipe, as `tfii list | head -1` leaves, ends quietly with
/// success: the reader wanted no more (adopted from the first test round).
#[tokio::test]
async fn an_output_closed_by_its_reader_ends_quietly_with_success() {
    for arguments in [&["list"][..], &["--json", "search", "x"], &["help"]] {
        let (outcome, diagnostics) =
            perform_into_refusing_output(arguments, std::io::ErrorKind::BrokenPipe).await;
        assert_eq!(outcome, CommandOutcome::Success, "{arguments:?}");
        assert_eq!(diagnostics, "", "{arguments:?}");
    }
}

#[tokio::test]
async fn each_path_reaches_the_shell_as_its_fixed_number() {
    let not_found = IndependentConnector::new(|request, _| {
        answer(
            request,
            json!({"method": "things.focus", "outcome": {"result": "not_found"}}),
        )
    });
    let two_matches = IndependentConnector::new(|request, _| {
        answer(
            request,
            json!({"method": "things.search", "results": [
                search_result_json(plain_thing(1), "Window"),
                search_result_json(plain_thing(2), "Window")]}),
        )
    });
    let focus_failed = IndependentConnector::new(|request, _| {
        answer(
            request,
            json!({"method": "things.focus",
                "outcome": {"result": "failed", "reason": "other"}}),
        )
    });
    let internal_error = IndependentConnector::new(|request, _| {
        refuse(request, RefusalReason::InternalError, "broken")
    });
    let gone = IndependentConnector::new(|_, _| vec![independent_doubles::Reply::Leave]);
    let checks: [(&[&str], &IndependentConnector, u8); 7] = [
        (&["list"], &healthy_daemon(), 0),
        (&["list"], &internal_error, 1),
        (&["bogus"], &healthy_daemon(), 2),
        (&["focus", "a"], &not_found, 3),
        (&["focus", "--only-match", "x"], &two_matches, 4),
        (&["focus", "a"], &focus_failed, 5),
        (&["list"], &gone, 6),
    ];
    for (arguments, connector, number) in checks {
        let performed = perform(arguments, connector).await;
        assert_eq!(performed.outcome.exit_code(), number, "{arguments:?}");
    }
    let opener = OpenerDouble::answering(Err(LinkOpenFailure::NotBuiltForThisPlatform));
    let performed = perform_os(vec![OsString::from("summon")], &healthy_daemon(), &opener).await;
    assert_eq!(performed.outcome.exit_code(), 7);
}
