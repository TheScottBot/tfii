//! The structured lines (datum 0.15, section 21): they name the provider,
//! events, categories and counts, and never a title or an executable.

use tfii_protocol::generated::{FocusFailure, FocusOutcome};
use tfii_provider_win32_windows::observability::{Counts, category, focus_line, start_failed_line};
use tfii_provider_win32_windows::provider_values::PROVIDER_ID;

use crate::fixtures::{NOTES_EXECUTABLE, desk_of_three, started};

#[test]
fn no_line_or_count_names_a_title_or_an_executable() {
    let double = desk_of_three();
    let (provider, _, _) = started(&double);
    let mut lines = vec![
        provider.counts().line(),
        focus_line(&FocusOutcome::Failed {
            detail: None,
            reason: FocusFailure::ElevatedTarget,
        }),
        start_failed_line("endpoint_unknown"),
    ];
    lines.push(focus_line(&FocusOutcome::Focused));
    for line in &lines {
        let parsed: serde_json::Value = serde_json::from_str(line).expect("one JSON object");
        assert_eq!(parsed["provider"], PROVIDER_ID, "{line}");
        for private in [
            "Garden plan",
            "Lunch thread",
            NOTES_EXECUTABLE,
            "Quill Notes",
        ] {
            assert!(!line.contains(private), "{line}");
        }
    }
}

#[test]
fn routine_counts_alone_are_not_worth_a_line_and_urgent_ones_are() {
    let written = Counts::default();
    let mut routine = Counts::default();
    routine.bump(category::RESYNCS);
    routine.add(category::CHANGES_PUBLISHED, 3);
    assert!(!routine.worth_a_line_since(&written));
    let mut urgent = routine.clone();
    urgent.bump(category::FOCUS_TIMED_OUT);
    assert!(urgent.worth_a_line_since(&routine));
    let mut withheld = routine.clone();
    withheld.bump("hidden");
    assert!(withheld.worth_a_line_since(&routine));
}
