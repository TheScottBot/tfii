//! Focus by query with the only match flag: it focuses one match, and
//! refuses more than one, listing them, so a macro pad never focuses a guess
//! (section 12).

mod common;

use common::{DaemonScript, SchemaDefinition, perform_against, search_result, window};
use tfii_cli::arguments::END_OF_OPTIONS;
use tfii_cli::command_outcome::CommandOutcome;
use tfii_protocol::generated::SearchResult;

fn two_notes() -> Vec<SearchResult> {
    vec![
        search_result(window("macos-windows:1:a", "Notes one"), "Editor · Window"),
        search_result(window("macos-windows:1:b", "Notes two"), "Editor · Window"),
    ]
}

#[tokio::test]
async fn more_than_one_match_is_refused_focuses_nothing_and_lists_every_match() {
    let script = DaemonScript {
        search_results: two_notes(),
        ..DaemonScript::default()
    };
    let (performed, record) = perform_against(&["focus", "--only-match", "notes"], script).await;
    assert_eq!(
        performed.outcome,
        CommandOutcome::Ambiguous,
        "{performed:?}"
    );
    assert_eq!(
        record.focused_ids(),
        Vec::<String>::new(),
        "nothing is focused"
    );
    for listed in [
        "Notes one",
        "macos-windows:1:a",
        "Notes two",
        "macos-windows:1:b",
    ] {
        assert!(
            performed.output.contains(listed),
            "{listed} listed: {performed:?}"
        );
    }
    assert!(
        performed.diagnostics.contains("2 Things match"),
        "{performed:?}"
    );
}

#[tokio::test]
async fn the_matches_of_a_refused_focus_are_listed_as_search_results_in_machine_output() {
    let script = DaemonScript {
        search_results: two_notes(),
        ..DaemonScript::default()
    };
    let (performed, _) =
        perform_against(&["--json", "focus", "--only-match", "notes"], script).await;
    assert_eq!(
        performed.outcome,
        CommandOutcome::Ambiguous,
        "{performed:?}"
    );
    let listed = SchemaDefinition::named("SearchResult").checked_lines(&performed.output);
    let listed_ids: Vec<&str> = listed
        .iter()
        .map(|result| result["thing"]["id"].as_str().expect("an id"))
        .collect();
    assert_eq!(listed_ids, ["macos-windows:1:a", "macos-windows:1:b"]);
}

#[tokio::test]
async fn exactly_one_match_is_focused_by_its_id() {
    let script = DaemonScript {
        search_results: vec![search_result(
            window("macos-windows:1:a", "Notes one"),
            "Editor",
        )],
        ..DaemonScript::default()
    };
    let (performed, record) =
        perform_against(&["focus", "--only-match", "notes", "one"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_eq!(record.focused_ids(), ["macos-windows:1:a"]);
}

#[tokio::test]
async fn the_query_is_sent_as_typed_for_the_daemon_to_parse() {
    let (_, record) = perform_against(
        &["focus", "kind:browser.tab", "--only-match", "stop", "bath"],
        DaemonScript::default(),
    )
    .await;
    assert_eq!(record.search_queries(), ["kind:browser.tab stop bath"]);
}

#[tokio::test]
async fn text_after_the_end_of_options_marker_is_query_text_even_when_it_looks_like_a_flag() {
    let (performed, record) = perform_against(
        &["focus", "--only-match", END_OF_OPTIONS, "--json"],
        DaemonScript::default(),
    )
    .await;
    assert_eq!(performed.outcome, CommandOutcome::NotFound, "{performed:?}");
    assert_eq!(record.search_queries(), ["--json"]);
}

#[tokio::test]
async fn focus_by_id_sends_the_id_and_never_searches() {
    let (performed, record) = perform_against(
        &["focus", "browser-bridge:7:tab-31"],
        DaemonScript::default(),
    )
    .await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_eq!(record.focused_ids(), ["browser-bridge:7:tab-31"]);
    assert_eq!(record.search_queries(), Vec::<String>::new());
}
