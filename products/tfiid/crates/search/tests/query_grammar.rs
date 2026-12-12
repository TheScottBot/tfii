//! WE4 tests first: grammar acceptance and rejection, plus a property test
//! that fuzzes the grammar under plain `cargo test` (the cargo-fuzz harness
//! under `fuzz/` runs the same properties for longer).

use std::fmt::Write as _;

use proptest::prelude::*;
use tfiid_search::grammar::{MAX_FILTERS, MAX_TERMS};
use tfiid_search::{Filter, FilterFieldName, QueryRefusal, filter_fields, parse_query};

fn filter(field: FilterFieldName, value: &str) -> Filter {
    Filter {
        field,
        value: value.to_owned(),
    }
}

/// Each accepted query with the terms and filters it must parse to.
fn acceptance_table() -> Vec<(&'static str, Vec<&'static str>, Vec<Filter>)> {
    use FilterFieldName::{Application, Kind, Provider};
    vec![
        ("", vec![], vec![]),
        ("   ", vec![], vec![]),
        ("stopbath", vec!["stopbath"], vec![]),
        ("  spec   stopbath ", vec!["spec", "stopbath"], vec![]),
        ("spec\tstopbath", vec!["spec", "stopbath"], vec![]),
        (
            "kind:browser.tab",
            vec![],
            vec![filter(Kind, "browser.tab")],
        ),
        (
            "app:GoLand spec",
            vec!["spec"],
            vec![filter(Application, "GoLand")],
        ),
        (
            "provider:browser-bridge actions",
            vec!["actions"],
            vec![filter(Provider, "browser-bridge")],
        ),
        (
            "app:\"Visual Studio Code\" readme",
            vec!["readme"],
            vec![filter(Application, "Visual Studio Code")],
        ),
        ("\"stop bath\"", vec!["stop bath"], vec![]),
        ("\"https://github.com\"", vec!["https://github.com"], vec![]),
        ("\"kind:browser.tab\"", vec!["kind:browser.tab"], vec![]),
        ("kind:a:b", vec![], vec![filter(Kind, "a:b")]),
        (
            "kind:browser.tab kind:macos.window",
            vec![],
            vec![filter(Kind, "browser.tab"), filter(Kind, "macos.window")],
        ),
        ("!^foo$ 'bar", vec!["!^foo$", "'bar"], vec![]),
        ("Kind", vec!["Kind"], vec![]),
        ("stöpbåth \u{1F4F7}", vec!["stöpbåth", "\u{1F4F7}"], vec![]),
    ]
}

#[test]
fn every_query_in_the_acceptance_table_parses_to_its_terms_and_filters() {
    for (raw_text, expected_terms, expected_filters) in acceptance_table() {
        let parsed = parse_query(raw_text)
            .unwrap_or_else(|refusal| panic!("{raw_text:?} was refused: {refusal}"));
        assert_eq!(
            parsed.terms(),
            expected_terms.as_slice(),
            "terms of {raw_text:?}"
        );
        assert_eq!(
            parsed.filters(),
            expected_filters.as_slice(),
            "filters of {raw_text:?}"
        );
    }
}

/// Each refused query with the refusal it must give.
fn rejection_table() -> Vec<(String, QueryRefusal)> {
    use QueryRefusal as Refusal;
    vec![
        ("a".repeat(513), Refusal::TooLong),
        (
            "stop\u{7}bath".into(),
            Refusal::ControlCharacter { position: 4 },
        ),
        ("\u{0}".into(), Refusal::ControlCharacter { position: 0 }),
        (
            "https://github.com".into(),
            Refusal::UnknownFilterField {
                field: "https".into(),
            },
        ),
        (
            "Kind:browser.tab".into(),
            Refusal::UnknownFilterField {
                field: "Kind".into(),
            },
        ),
        (
            "spec application:GoLand".into(),
            Refusal::UnknownFilterField {
                field: "application".into(),
            },
        ),
        (
            ":stopbath".into(),
            Refusal::EmptyFilterField { position: 0 },
        ),
        (
            "stopbath kind:".into(),
            Refusal::EmptyFilterValue {
                field: FilterFieldName::Kind,
            },
        ),
        (
            "app:\"\"".into(),
            Refusal::EmptyFilterValue {
                field: FilterFieldName::Application,
            },
        ),
        (
            "\"stop bath".into(),
            Refusal::UnterminatedQuote { position: 0 },
        ),
        (
            "app:\"Visual".into(),
            Refusal::UnterminatedQuote { position: 4 },
        ),
        ("spec \"\"".into(), Refusal::EmptyQuotedText { position: 5 }),
        (
            "stop\"bath\"".into(),
            Refusal::QuoteInsideWord { position: 4 },
        ),
        (
            "kind:ab\"c\"".into(),
            Refusal::QuoteInsideWord { position: 7 },
        ),
        (
            "\"stop\"bath".into(),
            Refusal::TextAfterClosingQuote { position: 6 },
        ),
        (
            "app:\"Visual Studio\"Code".into(),
            Refusal::TextAfterClosingQuote { position: 19 },
        ),
        (vec!["term"; MAX_TERMS + 1].join(" "), Refusal::TooManyTerms),
        (
            vec!["kind:x"; MAX_FILTERS + 1].join(" "),
            Refusal::TooManyFilters,
        ),
    ]
}

#[test]
fn every_query_in_the_rejection_table_is_refused_with_its_reason() {
    for (raw_text, expected_refusal) in rejection_table() {
        assert_eq!(
            parse_query(&raw_text),
            Err(expected_refusal),
            "refusal of {raw_text:?}"
        );
    }
}

#[test]
fn a_query_at_the_protocol_bound_is_accepted_and_one_past_it_refused() {
    assert!(parse_query(&"a".repeat(512)).is_ok());
    assert!(
        parse_query(&"\u{e9}".repeat(512)).is_ok(),
        "the bound counts characters"
    );
    assert_eq!(parse_query(&"a".repeat(513)), Err(QueryRefusal::TooLong));
}

#[test]
fn the_term_and_filter_bounds_accept_exactly_their_maximum() {
    assert!(parse_query(&vec!["term"; MAX_TERMS].join(" ")).is_ok());
    assert!(parse_query(&vec!["kind:x"; MAX_FILTERS].join(" ")).is_ok());
}

#[test]
fn every_refusal_has_a_category_and_a_bounded_detail() {
    for (_, refusal) in rejection_table() {
        assert_ne!(refusal.category(), "");
        assert!(!refusal.detail().is_empty(), "{refusal:?} explains itself");
    }
    let long_field = QueryRefusal::UnknownFilterField {
        field: "f".repeat(511),
    };
    assert!(long_field.detail().chars().count() <= 512);
    assert!(
        !long_field.detail().contains(&"f".repeat(40)),
        "long names are not echoed"
    );
}

#[test]
fn the_filter_fields_offered_are_exactly_kind_app_and_provider() {
    let offered: Vec<String> = filter_fields().into_iter().map(String::from).collect();
    assert_eq!(offered, ["kind", "app", "provider"]);
    let names: Vec<&str> = FilterFieldName::ALL
        .iter()
        .map(|field| field.name())
        .collect();
    assert_eq!(offered, names);
}

#[test]
fn canonical_text_puts_filters_first_and_quotes_only_where_needed() {
    let parsed =
        parse_query("  readme   app:\"Visual Studio Code\"  \"stop bath\" \"plain\" kind:a:b")
            .expect("accepted");
    assert_eq!(
        parsed.canonical_text(),
        "app:\"Visual Studio Code\" kind:a:b readme \"stop bath\" plain"
    );
}

/// A word the grammar reads as a bare term: no blank, colon, quotation mark or
/// control character.
fn bare_word() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9._/!^$'\u{e9}\u{1F4F7}-]{1,12}"
}

/// Text that is only valid inside quotation marks.
fn quoted_text() -> impl Strategy<Value = String> {
    "[a-z :/]{0,10}[a-z:][a-z :/]{0,10}"
}

#[derive(Debug, Clone)]
enum GeneratedElement {
    BareTerm(String),
    QuotedTerm(String),
    BareFilter(FilterFieldName, String),
    QuotedFilter(FilterFieldName, String),
}

fn field_name() -> impl Strategy<Value = FilterFieldName> {
    prop_oneof![
        Just(FilterFieldName::Kind),
        Just(FilterFieldName::Application),
        Just(FilterFieldName::Provider),
    ]
}

fn generated_element() -> impl Strategy<Value = GeneratedElement> {
    prop_oneof![
        bare_word().prop_map(GeneratedElement::BareTerm),
        quoted_text().prop_map(GeneratedElement::QuotedTerm),
        (field_name(), "[a-zA-Z0-9.:-]{1,12}")
            .prop_map(|(field, value)| GeneratedElement::BareFilter(field, value)),
        (field_name(), quoted_text())
            .prop_map(|(field, value)| GeneratedElement::QuotedFilter(field, value)),
    ]
}

fn blank_run() -> impl Strategy<Value = String> {
    "[ \t\u{a0}\u{3000}]{1,3}"
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    /// Any text either is refused or parses to a query whose canonical text
    /// parses to the same query, is its own canonical text, and is no longer
    /// than the original.
    #[test]
    fn any_text_is_refused_or_round_trips_through_canonical_text(raw_text in "\\PC{0,80}|[ a-z:\"\\t]{0,40}") {
        if let Ok(parsed) = parse_query(&raw_text) {
            let canonical = parsed.canonical_text();
            prop_assert!(canonical.chars().count() <= raw_text.chars().count());
            let reparsed = parse_query(&canonical);
            prop_assert_eq!(reparsed.as_ref(), Ok(&parsed));
            prop_assert_eq!(reparsed.map(|query| query.canonical_text()), Ok(canonical));
        }
    }

    /// Text built from the documented grammar is accepted, and parses to
    /// exactly the elements it was built from.
    #[test]
    fn text_built_from_the_grammar_parses_to_its_elements(
        elements in prop::collection::vec((generated_element(), blank_run()), 0..8),
        leading_blank in "[ ]{0,2}",
    ) {
        let mut raw_text = leading_blank;
        let mut expected_terms = Vec::new();
        let mut expected_filters = Vec::new();
        for (element, blank) in &elements {
            match element {
                GeneratedElement::BareTerm(word) => {
                    raw_text.push_str(word);
                    expected_terms.push(word.clone());
                }
                GeneratedElement::QuotedTerm(text) => {
                    write!(raw_text, "\"{text}\"").expect("writing to a string succeeds");
                    expected_terms.push(text.clone());
                }
                GeneratedElement::BareFilter(field, value) => {
                    write!(raw_text, "{}:{value}", field.name()).expect("writing to a string succeeds");
                    expected_filters.push(filter(*field, value));
                }
                GeneratedElement::QuotedFilter(field, value) => {
                    write!(raw_text, "{}:\"{value}\"", field.name()).expect("writing to a string succeeds");
                    expected_filters.push(filter(*field, value));
                }
            }
            raw_text.push_str(blank);
        }
        let parsed = parse_query(&raw_text);
        prop_assert!(parsed.is_ok(), "{:?} refused: {:?}", raw_text, parsed);
        let parsed = parsed.expect("checked");
        prop_assert_eq!(parsed.terms(), expected_terms.as_slice());
        prop_assert_eq!(parsed.filters(), expected_filters.as_slice());
    }

    /// Corrupting accepted text by inserting a quotation mark or a control
    /// character never panics, and a control character is always refused.
    #[test]
    fn corrupted_text_is_refused_or_accepted_without_panicking(
        raw_text in "[a-z :\"]{0,30}",
        insert_at in 0usize..31,
        control in prop_oneof![Just('\u{0}'), Just('\u{7}'), Just('\u{1b}'), Just('\u{7f}')],
    ) {
        let characters: Vec<char> = raw_text.chars().collect();
        let split = insert_at.min(characters.len());
        let mut corrupted: String = characters[..split].iter().collect();
        corrupted.push(control);
        corrupted.extend(&characters[split..]);
        prop_assert_eq!(
            parse_query(&corrupted).err().map(|refusal| refusal.category()),
            Some(if corrupted.chars().count() > 512 { "too_long" } else { "control_character" })
        );
        let mut quoted: String = characters[..split].iter().collect();
        quoted.push('"');
        quoted.extend(&characters[split..]);
        let _ = parse_query(&quoted);
    }
}
