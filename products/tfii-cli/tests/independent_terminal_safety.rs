//! Independent tests (T6): no route from provider or daemon text to the
//! terminal passes a control character, in human output or on standard
//! error (section 12), nor any character that disguises text.

#[path = "independent_doubles.rs"]
mod independent_doubles;

use independent_doubles::{
    BIDI_AND_ZERO_WIDTH, IndependentConnector, Performed, Reply, RouteAnswers, answer,
    every_control_character, every_route_daemon, is_terminal_hazard, perform, refuse, request_id,
    search_result_json, thing_json,
};
use serde_json::{Value, json};
use tfii_cli::command_outcome::CommandOutcome;
use tfii_cli::terminal_text::printable;
use tfii_protocol::generated::RefusalReason;

/// `hostile` cut to fit a schema string bound of `characters`.
fn fitted(hostile: &str, characters: usize) -> String {
    hostile.chars().take(characters).collect()
}

/// A daemon whose every provider supplied string is `hostile`, cut to each
/// field's bound, on every route the human output has.
fn hostile_daemon(hostile: &str) -> IndependentConnector {
    let title = fitted(hostile, 1024);
    let short = fitted(hostile, 64);
    let name = fitted(hostile, 128);
    let detail = fitted(hostile, 512);
    let thing = thing_json(&fitted(hostile, 512), &title, &name, &short);
    let not_focusable = {
        let mut thing = thing.clone();
        thing["details"]["focusable"] = json!({"state": "not_focusable", "reason": "other"});
        thing
    };
    let results = json!([
        search_result_json(thing.clone(), &detail),
        search_result_json(not_focusable.clone(), &detail)
    ]);
    let providers = json!([{"provider_id": name, "display_name": name, "sessions": [
        {"instance_label": short, "status": {"state": "degraded", "reason": "other",
            "detail": detail}},
        {"instance_label": short, "status": {"state": "healthy"}}]},
        {"provider_id": name, "display_name": name, "sessions": []}]);
    let kinds = json!([{"kind": short, "continuity": "session", "display_name": name},
        {"kind": short, "continuity": "durable"}]);
    let removed_id = fitted(hostile, 512);
    every_route_daemon(RouteAnswers {
        kinds,
        things: json!([thing, not_focusable]),
        results,
        focus_outcome: json!({"result": "failed", "reason": "other", "detail": detail}),
        providers,
        changes: vec![
            json!({"change": "snapshot", "part": 0, "last": true,
                "things": [thing, not_focusable]}),
            json!({"change": "added", "thing": thing}),
            json!({"change": "changed", "thing": not_focusable}),
            json!({"change": "removed", "id": removed_id}),
        ],
    })
}

/// Every human route: each command, and each refusal on standard error.
async fn every_human_route(hostile: &str) -> Vec<(Vec<String>, Performed)> {
    let mut performed = Vec::new();
    let id = fitted(hostile, 512);
    for arguments in [
        vec!["list".to_owned()],
        vec!["list".to_owned(), "x".to_owned()],
        vec!["search".to_owned(), "x".to_owned()],
        vec!["focus".to_owned(), id],
        vec![
            "focus".to_owned(),
            "--only-match".to_owned(),
            "x".to_owned(),
        ],
        vec!["providers".to_owned()],
        vec!["kinds".to_owned()],
        vec!["watch".to_owned()],
    ] {
        let borrowed: Vec<&str> = arguments.iter().map(String::as_str).collect();
        performed.push((
            arguments.clone(),
            perform(&borrowed, &hostile_daemon(hostile)).await,
        ));
    }
    // A refusal's message is daemon text shown on standard error.
    let detail = fitted(hostile, 512);
    let refusing = IndependentConnector::new(move |request, _| {
        refuse(request, RefusalReason::InternalError, &detail)
    });
    performed.push((
        vec!["refused".to_owned()],
        perform(&["list"], &refusing).await,
    ));
    performed
}

fn controls_in(text: &str) -> Vec<String> {
    text.chars()
        .filter(|character| character.is_control() && !['\n', '\t'].contains(character))
        .map(|character| format!("U+{:04X}", u32::from(character)))
        .collect()
}

#[tokio::test]
async fn no_control_character_reaches_the_terminal_on_any_human_route() {
    let hostile = every_control_character();
    for (arguments, performed) in every_human_route(&hostile).await {
        assert_eq!(
            controls_in(&performed.output),
            Vec::<String>::new(),
            "standard output of {arguments:?}"
        );
        assert_eq!(
            controls_in(&performed.diagnostics),
            Vec::<String>::new(),
            "standard error of {arguments:?}"
        );
        assert_ne!(performed.outcome, CommandOutcome::Usage, "{arguments:?}");
    }
}

#[tokio::test]
async fn provider_text_never_adds_a_line_or_a_field_to_the_human_output() {
    let hostile = "a\nb\tc\rd\u{b}e\u{c}f\u{85}g";
    let performed = perform(&["list"], &hostile_daemon(hostile)).await;
    let lines: Vec<&str> = performed.output.lines().collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    // Title, application, kind and id; then the reason it cannot be focused.
    assert_eq!(lines[0].split('\t').count(), 4, "{lines:?}");
    assert_eq!(lines[1].split('\t').count(), 5, "{lines:?}");
}

/// Checked against this file's own definition of a hazard
/// ([`is_terminal_hazard`] in the independent doubles), written apart from
/// the product's table.
///
/// Re-aimed by test-F1 (14 December 2026, rounds 1 and 2): since F1 a
/// joiner or a variation selector may be kept where it joins or modifies a
/// character, so they are hazards here that `printable` may keep. In code
/// point order none is kept: both joiners follow U+200A, white space; and
/// each run of selectors follows a character no selector applies to, U+180A
/// (the Mongolian nirugu, punctuation rather than a letter), U+FDFF (an
/// Arabic ligature) and U+DFFFF (a noncharacter, every tag between being
/// removed). So every hazard goes.
#[test]
fn printable_strips_every_hazard_in_the_whole_of_unicode_and_keeps_the_rest() {
    let mut every_scalar = String::new();
    for code_point in 0_u32..=0x0010_FFFF {
        if let Some(character) = char::from_u32(code_point) {
            every_scalar.push(character);
        }
    }
    let shown = printable(&every_scalar);
    let kept: String = every_scalar
        .chars()
        .filter(|character| !is_terminal_hazard(*character))
        .collect();
    assert_eq!(shown, kept);
}

#[tokio::test]
async fn a_user_typed_id_with_escapes_is_shown_stripped_when_it_names_nothing() {
    let connector = IndependentConnector::new(|request, _| {
        answer(
            request,
            json!({"method": "things.focus", "outcome": {"result": "not_found"}}),
        )
    });
    let performed = perform(&["focus", "\u{1b}]0;owned\u{7}id"], &connector).await;
    assert_eq!(performed.outcome, CommandOutcome::NotFound);
    assert_eq!(controls_in(&performed.diagnostics), Vec::<String>::new());
}

#[tokio::test(start_paused = true)]
async fn a_lone_surrogate_from_the_daemon_is_never_printed_and_ends_in_a_listed_code() {
    // JSON can spell a lone surrogate; no Rust string can hold one, so the
    // codec refuses the line. The client then waits out its call timeout,
    // on a paused clock.
    let connector = IndependentConnector::new(|request, _| {
        let line = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{{\"method\":\"things.list\",\
             \"things\":[{{\"id\":\"a\",\"provider\":\"p\",\"details\":{{\"title\":\"\\ud800\",\
             \"kind\":\"k\",\"application\":{{\"bundle_identifier\":\"b\",\
             \"display_name\":\"d\"}},\"focusable\":{{\"state\":\"focusable\"}}}}}}]}}}}\n",
            request_id(request).get()
        );
        vec![Reply::Raw(line.into_bytes())]
    });
    let performed = perform(&["list"], &connector).await;
    assert_eq!(performed.outcome, CommandOutcome::DaemonUnavailable);
    assert_eq!(performed.output, "");
}

/// Guards a suggestion adopted from the first test round: bidirectional
/// overrides, isolates and marks, zero width characters, the byte order
/// mark and the line and paragraph separators never reach the terminal.
/// U+202E in a title can make `gnp.exe` read as `exe.png`, and zero width
/// characters can make two different titles look the same.
#[tokio::test]
async fn bidirectional_and_zero_width_characters_do_not_reach_the_terminal() {
    for (arguments, performed) in every_human_route(BIDI_AND_ZERO_WIDTH).await {
        let found: Vec<String> = performed
            .output
            .chars()
            .chain(performed.diagnostics.chars())
            .filter(|character| {
                is_terminal_hazard(*character) && *character != '\n' && *character != '\t'
            })
            .map(|character| format!("U+{:04X}", u32::from(character)))
            .collect();
        assert_eq!(found, Vec::<String>::new(), "{arguments:?}");
    }
}

/// Guards a suggestion adopted from the first test round: the text of an
/// unknown command or flag is echoed without its control characters, since
/// a script may pass a provider's title as an argument.
#[tokio::test]
async fn a_usage_error_never_echoes_a_control_character() {
    let hostile = every_control_character();
    for arguments in [vec![hostile.as_str()], vec!["--x\u{1b}[2J"]] {
        let performed = perform(&arguments, &hostile_daemon("x")).await;
        assert_eq!(performed.outcome, CommandOutcome::Usage);
        assert_eq!(controls_in(&performed.diagnostics), Vec::<String>::new());
    }
}

#[test]
fn every_human_route_is_exercised_with_text_at_each_bound() {
    // Guards the fixture: a hostile string cut to a bound stays valid.
    let hostile = every_control_character();
    assert!(hostile.chars().count() > 64);
    let value: Value = thing_json(&fitted(&hostile, 512), &hostile, "a", "k");
    assert_eq!(
        independent_doubles::IndependentSchema::named("Thing").breaches(&value),
        Vec::<String>::new()
    );
}

/// Suggestion from the second test round: invisible format characters
/// outside the disguising set still reach the terminal. U+180E and U+00AD
/// usually render as nothing; U+FFF9 to U+FFFB can hide the text between an
/// anchor and a separator; the deprecated U+206A to U+206F are invisible;
/// and the tag characters U+E0001 and U+E0020 to U+E007F can carry a whole
/// invisible ASCII string inside a title. Checked against the Unicode
/// format category with Python's `unicodedata` 17.0.0: every bidirectional
/// control class and both separators are covered, these are not.
#[tokio::test]
async fn invisible_format_characters_outside_the_disguising_set_do_not_reach_the_terminal() {
    let invisible: String = [
        0x00AD, 0x180E, 0x206A, 0x206F, 0xFFF9, 0xFFFA, 0xFFFB, 0xE0001, 0xE0041, 0xE007F,
    ]
    .iter()
    .filter_map(|code_point| char::from_u32(*code_point))
    .collect();
    let hostile = format!("gnp{invisible}.exe");
    let shown = printable(&hostile);
    assert_eq!(shown, "gnp.exe");
}
