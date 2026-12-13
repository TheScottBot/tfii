//! Independent tests (T6): every line of `--json` output, from every
//! command and every path, checked against the schema by a validator
//! written here from the schema file alone; field order stable; nothing but
//! JSON on standard output.

#[path = "independent_doubles.rs"]
mod independent_doubles;

use independent_doubles::{
    BIDI_AND_ZERO_WIDTH, IndependentConnector, IndependentSchema, Reply, RouteAnswers, answer,
    every_control_character, every_route_daemon, perform, plain_thing, search_result_json,
    thing_json,
};
use serde_json::{Value, json};
use tfii_cli::command_outcome::CommandOutcome;

fn rich_thing() -> Value {
    let hostile = every_control_character() + BIDI_AND_ZERO_WIDTH;
    let mut thing = thing_json("macos-windows:1:rich", &hostile, "Editor", "macos.window");
    thing["parent"] = json!("macos-windows:1:parent");
    thing["details"]["metadata"] =
        json!([{"name": "url", "value": "https://example.org", "searchable": true}]);
    thing["details"]["icon"] = json!({"source": "symbol", "symbol_name": "doc"});
    thing["details"]["focusable"] = json!({"state": "not_focusable", "reason": "unsupported"});
    thing
}

/// A daemon giving `results` to every search and the richest answers to
/// everything else.
fn daemon_with(results: Value) -> IndependentConnector {
    every_route_daemon(RouteAnswers {
        kinds: json!([{"kind": "macos.window", "continuity": "session",
            "display_name": "Window"}, {"kind": "browser.tab", "continuity": "durable"}]),
        things: json!([rich_thing(), plain_thing(2)]),
        results,
        focus_outcome: json!({"result": "failed", "reason": "foreground_refused",
            "detail": every_control_character()}),
        providers: json!([
            {"provider_id": "p", "display_name": "P", "sessions": [
                {"instance_label": "One", "status": {"state": "healthy"}},
                {"instance_label": "Two", "status": {"state": "degraded",
                    "reason": "api_unavailable", "detail": "d"}}]},
            {"provider_id": "q", "display_name": "Q", "sessions": []}]),
        changes: vec![
            json!({"change": "snapshot", "part": 0, "last": false, "things": [rich_thing()]}),
            json!({"change": "snapshot", "part": 1, "last": true, "things": []}),
            json!({"change": "added", "thing": plain_thing(3)}),
            json!({"change": "changed", "thing": rich_thing()}),
            json!({"change": "removed", "id": "macos-windows:1:3"}),
        ],
    })
}

fn two_results() -> Value {
    json!([
        search_result_json(rich_thing(), "Window, Editor"),
        search_result_json(plain_thing(2), "Window")
    ])
}

/// Each command, the schema definition every line of its output must meet,
/// and its expected outcome and line count.
fn every_machine_route() -> Vec<(
    Vec<&'static str>,
    Value,
    &'static str,
    CommandOutcome,
    usize,
)> {
    let one = json!([search_result_json(plain_thing(1), "Window")]);
    vec![
        (
            vec!["list"],
            two_results(),
            "Thing",
            CommandOutcome::Success,
            2,
        ),
        (
            vec!["list", "x"],
            two_results(),
            "Thing",
            CommandOutcome::Success,
            2,
        ),
        (
            vec!["search", "x"],
            two_results(),
            "SearchResult",
            CommandOutcome::Success,
            2,
        ),
        (
            vec!["focus", "a"],
            two_results(),
            "FocusOutcome",
            CommandOutcome::FocusFailed,
            1,
        ),
        (
            vec!["focus", "--only-match", "x"],
            two_results(),
            "SearchResult",
            CommandOutcome::Ambiguous,
            2,
        ),
        (
            vec!["focus", "--only-match", "x"],
            one,
            "FocusOutcome",
            CommandOutcome::FocusFailed,
            1,
        ),
        (
            vec!["focus", "--only-match", "x"],
            json!([]),
            "FocusOutcome",
            CommandOutcome::NotFound,
            0,
        ),
        (
            vec!["providers"],
            json!([]),
            "ProviderSummary",
            CommandOutcome::Success,
            2,
        ),
        (
            vec!["kinds"],
            json!([]),
            "KindDeclaration",
            CommandOutcome::Success,
            2,
        ),
        (
            vec!["watch"],
            json!([]),
            "ChangesEventParams",
            CommandOutcome::DaemonUnavailable,
            5,
        ),
    ]
}

#[tokio::test]
async fn every_line_of_every_machine_route_is_one_schema_value_and_nothing_else() {
    for (arguments, results, definition, outcome, lines) in every_machine_route() {
        let mut full = vec!["--json"];
        full.extend(arguments.iter());
        let performed = perform(&full, &daemon_with(results)).await;
        assert_eq!(performed.outcome, outcome, "{full:?}: {performed:?}");
        let values = IndependentSchema::named(definition).checked_lines(&performed.output);
        assert_eq!(values.len(), lines, "{full:?}: {}", performed.output);
        // No raw control character, DEL or C1 on standard output.
        assert!(
            !performed
                .output
                .chars()
                .any(|character| character.is_control() && character != '\n'),
            "{full:?}"
        );
        assert!(performed.output.is_empty() || performed.output.ends_with('\n'));
    }
}

#[tokio::test]
async fn provider_text_survives_the_machine_output_exactly() {
    let performed = perform(&["--json", "list"], &daemon_with(json!([]))).await;
    let first: Value =
        serde_json::from_str(performed.output.lines().next().expect("a line")).expect("JSON");
    assert_eq!(first, rich_thing());
}

#[tokio::test]
async fn the_machine_output_is_byte_for_byte_the_same_on_every_run() {
    let mut runs = Vec::new();
    for _ in 0..3 {
        let performed = perform(&["--json", "list"], &daemon_with(json!([]))).await;
        runs.push(performed.output);
    }
    assert_eq!(runs[0], runs[1]);
    assert_eq!(runs[1], runs[2]);
    // The fields are written in the generated types' order, whatever order
    // the daemon sent them in.
    let line = runs[0].lines().next().expect("a line");
    let positions: Vec<usize> = ["\"details\"", "\"id\"", "\"parent\"", "\"provider\""]
        .iter()
        .map(|key| line.find(key).expect("the key is written"))
        .collect();
    let mut sorted = positions.clone();
    sorted.sort_unstable();
    assert_eq!(positions, sorted, "{line}");
}

#[tokio::test]
async fn the_daemons_key_order_does_not_change_the_machine_output() {
    let reordered = IndependentConnector::new(|request, _| {
        let line = format!(
            "{{\"result\":{{\"things\":[{{\"provider\":\"macos-windows\",\"details\":\
             {{\"focusable\":{{\"state\":\"focusable\"}},\"application\":{{\"display_name\":\
             \"Editor\",\"bundle_identifier\":\"org.example.editor\"}},\"kind\":\"macos.window\",\
             \"title\":\"Window 1\"}},\"id\":\"macos-windows:1:1\"}}],\"method\":\"things.list\"}},\
             \"id\":{},\"jsonrpc\":\"2.0\"}}\n",
            independent_doubles::request_id(request).get()
        );
        vec![Reply::Raw(line.into_bytes())]
    });
    let ordered = IndependentConnector::new(|request, _| {
        answer(
            request,
            json!({"method": "things.list", "things": [plain_thing(1)]}),
        )
    });
    let from_reordered = perform(&["--json", "list"], &reordered).await;
    let from_ordered = perform(&["--json", "list"], &ordered).await;
    assert_eq!(
        from_reordered.outcome,
        CommandOutcome::Success,
        "{from_reordered:?}"
    );
    assert_eq!(from_reordered.output, from_ordered.output);
}

#[tokio::test]
async fn under_json_a_capacity_warning_goes_to_standard_error_not_standard_output() {
    let full: Vec<Value> = (0..200)
        .map(|index| search_result_json(plain_thing(index), "Window"))
        .collect();
    let performed = perform(&["--json", "search", "x"], &daemon_with(Value::Array(full))).await;
    assert_eq!(performed.outcome, CommandOutcome::Success);
    assert_eq!(
        IndependentSchema::named("SearchResult")
            .checked_lines(&performed.output)
            .len(),
        200
    );
    assert!(performed.diagnostics.contains("200"), "{performed:?}");
}

/// Guards a suggestion adopted from the first test round: with `--json`,
/// the usage goes to standard error, so standard output holds only JSON.
#[tokio::test]
async fn json_help_writes_nothing_that_is_not_json_to_standard_output() {
    for arguments in [&["--json", "help"][..], &["--json", "--help"]] {
        let performed = perform(arguments, &daemon_with(json!([]))).await;
        for line in performed.output.lines() {
            assert!(
                serde_json::from_str::<Value>(line).is_ok(),
                "{arguments:?}: {line:?}"
            );
        }
    }
}
