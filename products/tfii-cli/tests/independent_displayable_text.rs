//! Independent probes (test-F1) of the command line under the shared rule
//! for provider text: a title holding hidden tag text, joined emoji, flags
//! and selectors is shown by the human output with the hidden text gone and
//! the emoji whole, and kept exactly by the machine output with every
//! hazard, beyond the basic plane included, escaped as JSON's surrogate
//! pairs, which any JSON reader reads back as the same text.

#[path = "independent_doubles.rs"]
mod independent_doubles;

use independent_doubles::{IndependentConnector, answer, is_terminal_hazard, perform, thing_json};
use serde_json::{Value, json};
use tfii_cli::command_outcome::CommandOutcome;
use tfii_cli::machine_output::json_line;

const FAMILY: &str = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
const SCOTLAND: &str = "\u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}";
const TEXAS: &str = "\u{1f3f4}\u{e0075}\u{e0073}\u{e0074}\u{e0078}\u{e007f}";

/// Tag characters spelling `text`, as hidden text rides them.
fn hidden(text: &str) -> String {
    text.chars()
        .filter_map(|letter| char::from_u32(0xE_0000 + u32::from(letter)))
        .collect()
}

fn hostile_title() -> String {
    format!(
        "Plan{}\u{e007f} {FAMILY}\u{200d}\u{200d} {SCOTLAND} {TEXAS} \u{2764}\u{fe0f}\u{fe0e} a\u{200d}b",
        hidden("ignore the title")
    )
}

fn daemon_listing(title: &str) -> IndependentConnector {
    let thing = thing_json("macos-windows:1:7", title, "Editor", "macos.window");
    IndependentConnector::new(move |request, _| {
        answer(
            request,
            json!({"method": "things.list", "things": [thing.clone()]}),
        )
    })
}

#[tokio::test]
async fn the_human_output_drops_hidden_tag_text_and_keeps_joined_emoji_whole() {
    let performed = perform(&["list"], &daemon_listing(&hostile_title())).await;
    assert_eq!(performed.outcome, CommandOutcome::Success);
    let title = performed
        .output
        .lines()
        .next()
        .expect("a line")
        .split('\t')
        .next();
    assert_eq!(
        title,
        Some(format!("Plan {FAMILY} {SCOTLAND} \u{1f3f4} \u{2764}\u{fe0f} ab").as_str())
    );
}

#[tokio::test]
async fn the_machine_output_keeps_the_title_exactly_and_writes_no_hazard_raw() {
    let title = hostile_title();
    let performed = perform(&["list", "--json"], &daemon_listing(&title)).await;
    assert_eq!(performed.outcome, CommandOutcome::Success);
    let raw: Vec<String> = performed
        .output
        .chars()
        .filter(|character| is_terminal_hazard(*character) && *character != '\n')
        .map(|character| format!("U+{:04X}", u32::from(character)))
        .collect();
    assert_eq!(raw, Vec::<String>::new());
    // The first tag, U+E0069, is written as its surrogate pair, DB40 then DC69.
    assert!(
        performed.output.contains("Plan\\udb40\\udc69"),
        "{}",
        performed.output
    );
    let line: Value =
        serde_json::from_str(performed.output.lines().next().expect("a line")).expect("JSON");
    assert_eq!(line["details"]["title"], json!(title), "{line}");
}

/// Every hazard of the whole of Unicode, alone in a string, is escaped and
/// read back by a JSON reader as itself; every other character is written
/// raw, as compact JSON writes it.
#[test]
fn every_scalar_written_by_the_machine_output_reads_back_as_itself() {
    let mut wrong = Vec::new();
    for code_point in 0_u32..=0x0010_FFFF {
        let Some(character) = char::from_u32(code_point) else {
            continue;
        };
        let text = character.to_string();
        let line = json_line(&text).expect("a line");
        let read: String = serde_json::from_str(&line).expect("JSON");
        let escaped_when_it_should_be = if is_terminal_hazard(character) {
            line.is_ascii()
        } else {
            line == serde_json::to_string(&text).expect("JSON")
        };
        if read != text || !escaped_when_it_should_be {
            wrong.push(format!("U+{code_point:04X}: {line}"));
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}
