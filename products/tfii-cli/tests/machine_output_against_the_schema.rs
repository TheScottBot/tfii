//! The machine output, one JSON value per line, each checked against its
//! definition in the schema file itself (section 12, WE6).

mod common;

use common::{
    DaemonScript, SchemaDefinition, events_from, example_things, kinds_from, perform_against,
    providers_from, search_result, three_providers, window,
};
use serde_json::{Value, json};
use tfii_cli::command_outcome::CommandOutcome;

#[test]
fn the_validator_refuses_what_the_schema_forbids() {
    let thing = SchemaDefinition::named("Thing");
    let valid = serde_json::to_value(window("macos-windows:1:a", "Notes")).expect("JSON");
    assert_eq!(thing.breaches(&valid), Vec::<String>::new());
    let mut unknown_field = valid.clone();
    unknown_field["colour"] = json!("red");
    assert_ne!(thing.breaches(&unknown_field), Vec::<String>::new());
    let mut missing_field = valid.clone();
    missing_field
        .as_object_mut()
        .expect("an object")
        .remove("provider");
    assert_ne!(thing.breaches(&missing_field), Vec::<String>::new());
    let mut title_too_long = valid;
    title_too_long["details"]["title"] = json!("t".repeat(1025));
    assert_ne!(thing.breaches(&title_too_long), Vec::<String>::new());
}

#[tokio::test]
async fn list_writes_every_thing_of_every_page_as_a_thing() {
    let mut things = example_things();
    things.push(window("macos-windows:1:a", "Notes"));
    assert!(things.len() >= 3, "the examples hold Things");
    let script = DaemonScript {
        things: things.clone(),
        list_page_size: 2,
        ..DaemonScript::default()
    };
    let (performed, record) = perform_against(&["list", "--json"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    let written = SchemaDefinition::named("Thing").checked_lines(&performed.output);
    let expected: Vec<Value> = things
        .iter()
        .map(|thing| serde_json::to_value(thing).expect("JSON"))
        .collect();
    assert_eq!(written, expected);
    assert!(
        record.requests().len() > 2,
        "more than one page was asked for"
    );
}

#[tokio::test]
async fn list_with_a_filter_query_writes_the_things_the_daemon_matched() {
    let script = DaemonScript {
        search_results: vec![search_result(
            window("macos-windows:1:a", "Notes"),
            "Editor",
        )],
        ..DaemonScript::default()
    };
    let (performed, record) =
        perform_against(&["--json", "list", "kind:macos.window"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    let written = SchemaDefinition::named("Thing").checked_lines(&performed.output);
    assert_eq!(written.len(), 1);
    assert_eq!(written[0]["id"], "macos-windows:1:a");
    assert_eq!(record.search_queries(), ["kind:macos.window"]);
}

#[tokio::test]
async fn search_writes_each_result_with_its_context_as_a_search_result() {
    let results: Vec<_> = example_things()
        .into_iter()
        .map(|thing| search_result(thing, "GoLand · Project"))
        .collect();
    let script = DaemonScript {
        search_results: results.clone(),
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["search", "--json", "stopbath"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    let written = SchemaDefinition::named("SearchResult").checked_lines(&performed.output);
    let expected: Vec<Value> = results
        .iter()
        .map(|result| serde_json::to_value(result).expect("JSON"))
        .collect();
    assert_eq!(written, expected);
}

#[tokio::test]
async fn providers_writes_each_provider_as_a_provider_summary() {
    let providers = three_providers();
    let script = DaemonScript {
        providers: providers_from(providers.clone()),
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["--json", "providers"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    let written = SchemaDefinition::named("ProviderSummary").checked_lines(&performed.output);
    assert_eq!(Value::Array(written), providers);
}

#[tokio::test]
async fn kinds_writes_each_declared_kind_as_a_kind_declaration() {
    let kinds = json!([
        {"kind": "macos.window", "continuity": "session", "display_name": "Window"},
        {"kind": "jetbrains.project", "continuity": "durable"}
    ]);
    let script = DaemonScript {
        kinds: kinds_from(kinds.clone()),
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["--json", "kinds"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    let written = SchemaDefinition::named("KindDeclaration").checked_lines(&performed.output);
    assert_eq!(Value::Array(written), kinds);
}

#[tokio::test]
async fn watch_writes_the_snapshot_then_each_change_as_a_change_event() {
    let notes = serde_json::to_value(window("macos-windows:1:a", "Notes")).expect("JSON");
    let events = json!([
        {"sequence": 0, "change": {"change": "snapshot", "part": 0, "last": false,
            "things": [notes]}},
        {"sequence": 1, "change": {"change": "snapshot", "part": 1, "last": true,
            "things": []}},
        {"sequence": 2, "change": {"change": "added", "thing": notes}},
        {"sequence": 3, "change": {"change": "changed", "thing": notes}},
        {"sequence": 4, "change": {"change": "removed", "id": "macos-windows:1:a"}}
    ]);
    let script = DaemonScript {
        events: events_from(events.clone()),
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["watch", "--json"], script).await;
    // The scripted daemon leaves after its last event, which ends the watch.
    assert_eq!(
        performed.outcome,
        CommandOutcome::DaemonUnavailable,
        "{performed:?}"
    );
    let written = SchemaDefinition::named("ChangesEventParams").checked_lines(&performed.output);
    assert_eq!(Value::Array(written), events);
}

#[tokio::test]
async fn focus_writes_the_providers_outcome_as_a_focus_outcome() {
    let outcomes = [
        json!({"result": "focused"}),
        json!({"result": "not_found"}),
        json!({"result": "failed", "reason": "timed_out", "detail": "no answer"}),
        json!({"result": "failed", "reason": "elevated_target"}),
    ];
    for outcome in outcomes {
        let script = DaemonScript {
            focus_outcome: Some(serde_json::from_value(outcome.clone()).expect("valid")),
            ..DaemonScript::default()
        };
        let (performed, _) =
            perform_against(&["--json", "focus", "macos-windows:1:a"], script).await;
        let written = SchemaDefinition::named("FocusOutcome").checked_lines(&performed.output);
        assert_eq!(written, [outcome], "{performed:?}");
    }
}

#[tokio::test]
async fn help_with_machine_output_writes_the_usage_to_standard_error_only() {
    for arguments in [
        &["--json", "help"][..],
        &["--json", "--help"],
        &["help", "--json"],
    ] {
        let (performed, _) = perform_against(arguments, DaemonScript::default()).await;
        assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
        assert_eq!(performed.output, "", "{arguments:?}");
        assert!(performed.diagnostics.contains("Usage"), "{performed:?}");
    }
}
