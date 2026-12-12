//! The query grammar against the grammar documented in the crate root.

use tfiid_search::grammar::{MAX_FILTERS, MAX_TERMS};
use tfiid_search::{FilterFieldName, QueryRefusal, parse_query};

fn terms_of(raw_text: &str) -> Vec<String> {
    parse_query(raw_text)
        .unwrap_or_else(|refusal| panic!("{raw_text:?} refused: {refusal}"))
        .terms()
        .to_vec()
}

fn refusal_of(raw_text: &str) -> QueryRefusal {
    parse_query(raw_text).expect_err("the text must be refused")
}

#[test]
fn the_length_bound_counts_characters_not_bytes() {
    for wide_character in ['é', '東', '😀'] {
        let at_bound: String = std::iter::repeat_n(wide_character, 512).collect();
        assert!(parse_query(&at_bound).is_ok(), "{wide_character} at 512");
        let past_bound: String = std::iter::repeat_n(wide_character, 513).collect();
        assert_eq!(refusal_of(&past_bound), QueryRefusal::TooLong);
    }
}

#[test]
fn the_length_bound_is_checked_before_any_other_rule() {
    let mut text = "\u{7}".to_owned();
    text.push_str(&"a".repeat(600));
    assert_eq!(refusal_of(&text), QueryRefusal::TooLong);
}

#[test]
fn every_unicode_white_space_character_divides_elements() {
    for blank in [
        '\t', '\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{a0}', '\u{1680}', '\u{2000}', '\u{2009}',
        '\u{200a}', '\u{2028}', '\u{2029}', '\u{202f}', '\u{205f}', '\u{3000}',
    ] {
        let text = format!("{blank}alpha{blank}{blank}beta{blank}");
        assert_eq!(terms_of(&text), ["alpha", "beta"], "{blank:?}");
    }
}

#[test]
fn control_characters_that_are_not_white_space_are_refused_even_quoted() {
    for control in ['\u{0}', '\u{7}', '\u{1b}', '\u{7f}', '\u{80}', '\u{9f}'] {
        let quoted = format!("ab \"c{control}d\"");
        assert_eq!(
            refusal_of(&quoted),
            QueryRefusal::ControlCharacter { position: 5 },
            "{control:?}"
        );
        let in_filter = format!("kind:x{control}");
        assert_eq!(
            refusal_of(&in_filter),
            QueryRefusal::ControlCharacter { position: 6 },
            "{control:?}"
        );
    }
}

#[test]
fn refusal_positions_count_characters_not_bytes() {
    assert_eq!(
        refusal_of("éé😀\u{7}"),
        QueryRefusal::ControlCharacter { position: 3 }
    );
    assert_eq!(
        refusal_of("東京 a\"b"),
        QueryRefusal::QuoteInsideWord { position: 4 }
    );
    assert_eq!(
        refusal_of("東京 \"ab"),
        QueryRefusal::UnterminatedQuote { position: 3 }
    );
}

#[test]
fn quotation_rules_hold_at_their_edges() {
    let table: &[(&str, QueryRefusal)] = &[
        ("\"\"", QueryRefusal::EmptyQuotedText { position: 0 }),
        ("\"a", QueryRefusal::UnterminatedQuote { position: 0 }),
        ("a\"", QueryRefusal::QuoteInsideWord { position: 1 }),
        (
            "\"a\"b",
            QueryRefusal::TextAfterClosingQuote { position: 3 },
        ),
        (
            "\"a\"\"b\"",
            QueryRefusal::TextAfterClosingQuote { position: 3 },
        ),
        (
            "kind:\"\"",
            QueryRefusal::EmptyFilterValue {
                field: FilterFieldName::Kind,
            },
        ),
        (
            "kind:\"a\"b",
            QueryRefusal::TextAfterClosingQuote { position: 8 },
        ),
        ("kind:a\"b\"", QueryRefusal::QuoteInsideWord { position: 6 }),
        (
            "kind:a:\"b\"",
            QueryRefusal::QuoteInsideWord { position: 7 },
        ),
        (
            "kind:",
            QueryRefusal::EmptyFilterValue {
                field: FilterFieldName::Kind,
            },
        ),
        (":kind", QueryRefusal::EmptyFilterField { position: 0 }),
        (
            "Kind:x",
            QueryRefusal::UnknownFilterField {
                field: "Kind".to_owned(),
            },
        ),
        (
            "\"kind\":x",
            QueryRefusal::TextAfterClosingQuote { position: 6 },
        ),
        (
            "https://example.org",
            QueryRefusal::UnknownFilterField {
                field: "https".to_owned(),
            },
        ),
    ];
    for (raw_text, expected) in table {
        assert_eq!(&refusal_of(raw_text), expected, "{raw_text:?}");
    }
}

#[test]
fn quoted_text_keeps_colons_and_inner_white_space() {
    assert_eq!(terms_of("\"https://example.org\""), ["https://example.org"]);
    assert_eq!(terms_of("\"a\u{3000}b\""), ["a\u{3000}b"]);
    let parsed = parse_query("kind:a:b app:\"Visual Studio Code\"").expect("accepted");
    assert_eq!(parsed.filters()[0].value, "a:b");
    assert_eq!(parsed.filters()[1].value, "Visual Studio Code");
}

#[test]
fn meta_characters_of_other_matchers_are_ordinary() {
    assert_eq!(
        terms_of("!foo ^bar baz$ 'qux"),
        ["!foo", "^bar", "baz$", "'qux"]
    );
}

#[test]
fn exactly_the_maximum_terms_and_filters_together_are_accepted() {
    let mut words: Vec<String> = (0..MAX_FILTERS)
        .map(|index| format!("kind:k{index}"))
        .collect();
    words.extend((0..MAX_TERMS).map(|index| format!("t{index}")));
    let parsed = parse_query(&words.join(" ")).expect("accepted");
    assert_eq!(parsed.terms().len(), MAX_TERMS);
    assert_eq!(parsed.filters().len(), MAX_FILTERS);
    words.push("one_more".to_owned());
    assert_eq!(refusal_of(&words.join(" ")), QueryRefusal::TooManyTerms);
}

#[test]
fn every_refusal_detail_stays_within_its_bound_for_the_longest_field_names() {
    let long_field = format!("{}:x", "f".repeat(509));
    let refusal = refusal_of(&long_field);
    assert_eq!(refusal.category(), "unknown_filter_field");
    assert!(refusal.detail().as_str().chars().count() <= 512);
    let wide_field = format!("{}:x", "😀".repeat(32));
    assert!(refusal_of(&wide_field).detail().as_str().contains('😀'));
}

#[test]
fn canonical_text_round_trips_for_unicode_blanks_and_colons() {
    for raw_text in [
        "\"a\u{3000}b\" kind:x:y",
        "\"a:b\"  app:\"x\u{a0}y\"",
        "provider:p \"東京 タワー\"",
    ] {
        let parsed = parse_query(raw_text).expect("accepted");
        let canonical = parsed.canonical_text();
        assert!(canonical.chars().count() <= raw_text.chars().count());
        assert_eq!(parse_query(&canonical).expect("accepted"), parsed);
    }
}
