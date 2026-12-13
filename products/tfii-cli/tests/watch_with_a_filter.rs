//! `tfii watch QUERY` (section 12, revision 22): the query is sent with the
//! subscription and applied by the daemon. The command line never parses
//! it, and a query the daemon refuses ends the watch with the usage code.

mod common;

use common::{DaemonScript, events_from, perform_against};
use serde_json::json;
use tfii_cli::arguments::END_OF_OPTIONS;
use tfii_cli::command_outcome::CommandOutcome;
use tfii_protocol::generated::RefusalReason;

fn one_snapshot_then_the_daemon_leaves() -> DaemonScript {
    DaemonScript {
        events: events_from(json!([
            {"sequence": 0, "change": {"change": "snapshot", "part": 0, "last": true,
                "things": []}}
        ])),
        ..DaemonScript::default()
    }
}

#[tokio::test]
async fn watch_with_a_query_sends_it_with_the_subscription_as_typed() {
    let (performed, record) = perform_against(
        &["watch", "kind:macos.window"],
        one_snapshot_then_the_daemon_leaves(),
    )
    .await;
    assert_eq!(
        performed.outcome,
        CommandOutcome::DaemonUnavailable,
        "{performed:?}"
    );
    assert_eq!(
        record.subscription_parameters(),
        vec![json!({"query": "kind:macos.window"})]
    );
}

#[tokio::test]
async fn watch_joins_the_words_of_its_query_as_search_does() {
    let (_, record) = perform_against(
        &["watch", "stop", "bath", "app:Firefox"],
        one_snapshot_then_the_daemon_leaves(),
    )
    .await;
    assert_eq!(
        record.subscription_parameters(),
        vec![json!({"query": "stop bath app:Firefox"})]
    );
}

#[tokio::test]
async fn watch_sends_text_the_grammar_would_refuse_unparsed_for_the_daemon_to_judge() {
    let (_, record) = perform_against(
        &["watch", END_OF_OPTIONS, "https://example.org"],
        one_snapshot_then_the_daemon_leaves(),
    )
    .await;
    assert_eq!(
        record.subscription_parameters(),
        vec![json!({"query": "https://example.org"})]
    );
}

#[tokio::test]
async fn watch_without_a_query_sends_a_subscription_with_no_query() {
    let (_, record) = perform_against(&["watch"], one_snapshot_then_the_daemon_leaves()).await;
    assert_eq!(record.subscription_parameters(), vec![json!({})]);
}

#[tokio::test]
async fn watch_with_a_query_past_the_schema_bound_is_a_usage_error_with_nothing_sent() {
    let too_long = "q".repeat(513);
    let (performed, record) = perform_against(
        &["watch", too_long.as_str()],
        one_snapshot_then_the_daemon_leaves(),
    )
    .await;
    assert_eq!(performed.outcome, CommandOutcome::Usage, "{performed:?}");
    assert!(record.requests().is_empty(), "nothing is sent");
    assert!(performed.output.is_empty(), "{performed:?}");
}

#[tokio::test]
async fn watch_whose_query_the_daemon_refuses_ends_with_the_usage_code_and_the_reason() {
    let script = DaemonScript {
        subscription_refusal: Some((
            RefusalReason::InvalidQuery,
            "colour is not a filter field".to_owned(),
        )),
        ..one_snapshot_then_the_daemon_leaves()
    };
    let (performed, record) = perform_against(&["watch", "colour:red"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Usage, "{performed:?}");
    assert!(performed.output.is_empty(), "{performed:?}");
    assert!(
        performed
            .diagnostics
            .contains("colour is not a filter field"),
        "{performed:?}"
    );
    assert_eq!(record.subscription_parameters().len(), 1);
}

#[tokio::test]
async fn watch_with_a_query_writes_machine_output_like_an_unfiltered_watch() {
    let (performed, _) = perform_against(
        &["--json", "watch", "kind:macos.window"],
        one_snapshot_then_the_daemon_leaves(),
    )
    .await;
    let written: serde_json::Value =
        serde_json::from_str(performed.output.trim_end()).expect("one JSON line");
    assert_eq!(written["change"]["change"], "snapshot");
}
