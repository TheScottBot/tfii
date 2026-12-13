//! `tfii summon` opens exactly `tfii://summon` through the platform's link
//! opener and needs no daemon (section 12, section 13 The summon link).

mod common;

use common::{RecordingLinkOpener, UnreachableConnector, perform_with};
use tfii_cli::arguments::END_OF_OPTIONS;
use tfii_cli::command_outcome::CommandOutcome;
use tfii_cli::summon_link::{LinkOpenFailure, LinkOpener, SUMMON_LINK, UnbuiltLinkOpener};

#[test]
fn the_summon_link_is_exactly_the_one_the_panels_register() {
    assert_eq!(SUMMON_LINK, "tfii://summon");
}

#[tokio::test]
async fn summon_opens_exactly_the_summon_link_once_and_never_contacts_the_daemon() {
    let connector = UnreachableConnector::default();
    let opener = RecordingLinkOpener::answering();
    let performed = perform_with(&["summon"], &connector, &opener).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_eq!(*opener.opened.borrow(), ["tfii://summon"]);
    assert_eq!(*connector.attempts.borrow(), 0);
    assert_eq!(performed.output, "", "{performed:?}");
}

#[tokio::test]
async fn summon_in_machine_output_mode_opens_the_same_link_and_prints_nothing() {
    let opener = RecordingLinkOpener::answering();
    let performed = perform_with(
        &["--json", "summon"],
        &UnreachableConnector::default(),
        &opener,
    )
    .await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_eq!(*opener.opened.borrow(), ["tfii://summon"]);
    assert_eq!(performed.output, "", "{performed:?}");
}

#[tokio::test]
async fn summon_with_nothing_answering_says_so_and_is_panel_unavailable() {
    let failures = [
        LinkOpenFailure::NothingAnswered {
            opener_exit_code: Some(1),
        },
        LinkOpenFailure::NothingAnswered {
            opener_exit_code: None,
        },
        LinkOpenFailure::OpenerNotStarted {
            error_kind: std::io::ErrorKind::NotFound,
        },
        LinkOpenFailure::NotBuiltForThisPlatform,
    ];
    for failure in failures {
        let opener = RecordingLinkOpener::answering_with(Err(failure.clone()));
        let performed = perform_with(&["summon"], &UnreachableConnector::default(), &opener).await;
        assert_eq!(
            performed.outcome,
            CommandOutcome::PanelUnavailable,
            "{failure:?}"
        );
        assert!(
            performed.diagnostics.contains("tfii://summon"),
            "{performed:?}"
        );
        assert_eq!(*opener.opened.borrow(), ["tfii://summon"]);
    }
}

#[tokio::test]
async fn summon_takes_nothing_else_and_opens_nothing_when_given_more() {
    for arguments in [
        &["summon", "notes"][..],
        &["summon", "--only-match"][..],
        &["summon", END_OF_OPTIONS, "tfii://other"][..],
    ] {
        let opener = RecordingLinkOpener::answering();
        let performed = perform_with(arguments, &UnreachableConnector::default(), &opener).await;
        assert_eq!(performed.outcome, CommandOutcome::Usage, "{arguments:?}");
        assert_eq!(
            *opener.opened.borrow(),
            Vec::<String>::new(),
            "{arguments:?}"
        );
    }
}

#[test]
fn a_platform_without_a_built_opener_refuses_loudly() {
    let refusal = UnbuiltLinkOpener.open_link(SUMMON_LINK);
    assert_eq!(refusal, Err(LinkOpenFailure::NotBuiltForThisPlatform));
    let explained = LinkOpenFailure::NotBuiltForThisPlatform.to_string();
    assert!(explained.contains("not built"), "{explained}");
}
