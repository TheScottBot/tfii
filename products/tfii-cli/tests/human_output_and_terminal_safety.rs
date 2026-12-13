//! The human output: what each command shows, and that provider supplied
//! text never reaches the terminal with a control character in it, because
//! a tab title holding escape sequences could otherwise rewrite the user's
//! terminal (section 12).

mod common;

use common::{
    DaemonScript, HOSTILE_TEXT, assert_hostile_text_shown_safely, assert_no_control_characters,
    events_from, kinds_from, perform_against, perform_failed_focus, providers_from, search_result,
    thing_from, three_providers, window,
};
use serde_json::json;
use tfii_cli::command_outcome::CommandOutcome;
use tfii_protocol::generated::{RefusalReason, Thing};

/// A Thing whose every provider supplied string is hostile.
fn hostile_thing() -> Thing {
    thing_from(
        json!({"id": format!("hostile:1:{HOSTILE_TEXT}"), "provider": "hostile",
        "details": {"title": HOSTILE_TEXT, "kind": "hostile.kind",
        "application": {"bundle_identifier": "org.example.hostile",
        "display_name": HOSTILE_TEXT}, "focusable": {"state": "focusable"}}}),
    )
}

#[tokio::test]
async fn list_shows_each_things_title_application_kind_and_id() {
    let script = DaemonScript {
        things: vec![
            window("macos-windows:1:a", "Notes"),
            window("macos-windows:1:b", "Plans"),
        ],
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["list"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    let lines: Vec<&str> = performed.output.lines().collect();
    assert_eq!(lines.len(), 2, "{performed:?}");
    for (line, (title, id)) in lines.iter().zip([
        ("Notes", "macos-windows:1:a"),
        ("Plans", "macos-windows:1:b"),
    ]) {
        for shown in [title, "Editor", "macos.window", id] {
            assert!(line.contains(shown), "{shown} in {line}");
        }
    }
}

#[tokio::test]
async fn a_hostile_title_in_a_listing_is_printed_without_its_control_characters() {
    let script = DaemonScript {
        things: vec![hostile_thing()],
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["list"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_hostile_text_shown_safely(&performed.output);
}

#[tokio::test]
async fn a_hostile_title_and_context_in_search_results_are_printed_safely() {
    let script = DaemonScript {
        search_results: vec![search_result(hostile_thing(), HOSTILE_TEXT)],
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["search", "evil"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_hostile_text_shown_safely(&performed.output);
}

#[tokio::test]
async fn hostile_matches_of_a_refused_focus_are_listed_safely() {
    let script = DaemonScript {
        search_results: vec![
            search_result(hostile_thing(), HOSTILE_TEXT),
            search_result(hostile_thing(), HOSTILE_TEXT),
        ],
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["focus", "--only-match", "evil"], script).await;
    assert_eq!(
        performed.outcome,
        CommandOutcome::Ambiguous,
        "{performed:?}"
    );
    assert_no_control_characters(&performed.output);
    assert_no_control_characters(&performed.diagnostics);
}

#[tokio::test]
async fn hostile_provider_names_labels_and_details_are_printed_safely() {
    let script = DaemonScript {
        providers: providers_from(json!([{"provider_id": "hostile",
            "display_name": HOSTILE_TEXT, "sessions": [{"instance_label": HOSTILE_TEXT,
            "status": {"state": "degraded", "reason": "other", "detail": HOSTILE_TEXT}}]}])),
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["providers"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_hostile_text_shown_safely(&performed.output);
    assert!(performed.output.contains("degraded"), "{performed:?}");
}

#[tokio::test]
async fn providers_shows_each_session_with_its_status_and_a_provider_with_none() {
    let script = DaemonScript {
        providers: providers_from(three_providers()),
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["providers"], script).await;
    for shown in [
        "macos-windows",
        "Main",
        "healthy",
        "Firefox",
        "permission_missing",
        "grant access",
        "win32-windows",
        "no live session",
    ] {
        assert!(performed.output.contains(shown), "{shown}: {performed:?}");
    }
}

#[tokio::test]
async fn kinds_shows_each_kind_with_its_continuity_and_hostile_names_safely() {
    let script = DaemonScript {
        kinds: kinds_from(json!([
            {"kind": "macos.window", "continuity": "session", "display_name": "Window"},
            {"kind": "hostile.kind", "continuity": "durable", "display_name": HOSTILE_TEXT}
        ])),
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["kinds"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_hostile_text_shown_safely(&performed.output);
    for shown in ["macos.window", "session", "Window", "durable"] {
        assert!(performed.output.contains(shown), "{shown}: {performed:?}");
    }
}

#[tokio::test]
async fn watch_shows_each_change_and_hostile_titles_safely() {
    let hostile = serde_json::to_value(hostile_thing()).expect("JSON");
    let script = DaemonScript {
        events: events_from(json!([
            {"sequence": 0, "change": {"change": "snapshot", "part": 0, "last": true,
                "things": [hostile]}},
            {"sequence": 1, "change": {"change": "added", "thing": hostile}},
            {"sequence": 2, "change": {"change": "changed", "thing": hostile}},
            {"sequence": 3, "change": {"change": "removed", "id": "macos-windows:1:gone"}}
        ])),
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["watch"], script).await;
    assert_hostile_text_shown_safely(&performed.output);
    assert_no_control_characters(&performed.diagnostics);
    for shown in [
        "snapshot",
        "added",
        "changed",
        "removed",
        "macos-windows:1:gone",
    ] {
        assert!(performed.output.contains(shown), "{shown}: {performed:?}");
    }
    assert!(performed.diagnostics.contains("ended"), "{performed:?}");
}

#[tokio::test]
async fn a_hostile_focus_failure_detail_is_reported_safely() {
    let performed = perform_failed_focus("other", HOSTILE_TEXT).await;
    assert_hostile_text_shown_safely(&performed.diagnostics);
}

#[tokio::test]
async fn a_hostile_refusal_message_is_reported_safely() {
    let script = DaemonScript {
        search_refusal: Some((RefusalReason::InvalidQuery, HOSTILE_TEXT.to_owned())),
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["search", "evil"], script).await;
    assert_hostile_text_shown_safely(&performed.diagnostics);
}

#[tokio::test]
async fn machine_output_keeps_a_hostile_title_exactly_with_every_control_character_escaped() {
    let script = DaemonScript {
        things: vec![hostile_thing()],
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["--json", "list"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_no_control_characters(&performed.output);
    let written: serde_json::Value =
        serde_json::from_str(performed.output.trim_end()).expect("one JSON line");
    assert_eq!(written["details"]["title"], HOSTILE_TEXT);
}

#[tokio::test]
async fn a_search_that_fills_the_schema_limit_says_there_may_be_more() {
    let results: Vec<_> = (0..200)
        .map(|index| {
            search_result(
                window(&format!("macos-windows:1:{index}"), "Notes"),
                "Editor",
            )
        })
        .collect();
    let script = DaemonScript {
        search_results: results,
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["search", "notes"], script).await;
    assert_eq!(performed.outcome, CommandOutcome::Success, "{performed:?}");
    assert_eq!(performed.output.lines().count(), 200);
    assert!(performed.diagnostics.contains("200"), "{performed:?}");
}

#[tokio::test]
async fn watch_with_a_filter_query_is_refused_rather_than_ignored() {
    let (performed, record) =
        perform_against(&["watch", "kind:macos.window"], DaemonScript::default()).await;
    assert_eq!(performed.outcome, CommandOutcome::Usage, "{performed:?}");
    assert_eq!(record.requests().len(), 0, "nothing is sent");
    assert!(performed.diagnostics.contains("filter"), "{performed:?}");
}
