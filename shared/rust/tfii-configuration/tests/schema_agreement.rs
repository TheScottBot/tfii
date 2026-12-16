//! The reader and `shared/configuration/tfii-configuration.schema.json`
//! agree (datum 0.7), as the theme readers are held to their schema: the
//! bounds are the schema's, the host rule pattern refuses exactly the
//! characters the reader does, and the schema, read by a small validator
//! of the keywords it uses, accepts and refuses the same sample files and
//! the same generated documents as the reader. The browser extension's
//! tests check the pattern in a JavaScript engine against the same rules
//! (`shared/configuration/examples/host-rules.json`).

use std::path::PathBuf;

use proptest::prelude::*;
use serde_json::Value;
use tfii_configuration::{
    HostRuleProblem, MAXIMUM_EXCLUDED_URL_HOSTS, MAXIMUM_FILE_BYTES, MAXIMUM_HOST_RULE_SCALARS,
    host_rule_problem, parse_configuration,
};

fn configuration_folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../configuration")
}

fn json_file(relative_path: &str) -> Value {
    let path = configuration_folder().join(relative_path);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|read_error| panic!("reading {}: {read_error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|parse_error| panic!("{}: {parse_error}", path.display()))
}

fn schema() -> Value {
    json_file("tfii-configuration.schema.json")
}

fn as_usize(value: &Value) -> usize {
    value
        .as_u64()
        .and_then(|number| usize::try_from(number).ok())
        .expect("a whole number")
}

#[test]
fn the_readers_bounds_are_the_schemas() {
    let schema = schema();
    assert_eq!(
        as_usize(&schema["x-tfii-max-file-bytes"]),
        MAXIMUM_FILE_BYTES
    );
    assert_eq!(
        as_usize(&schema["properties"]["browser"]["properties"]["excluded_url_hosts"]["maxItems"]),
        MAXIMUM_EXCLUDED_URL_HOSTS
    );
    assert_eq!(
        as_usize(&schema["$defs"]["host_rule"]["maxLength"]),
        MAXIMUM_HOST_RULE_SCALARS
    );
}

/// Scalar ranges read from a pattern's class: escapes `\xHH`, `\uHHHH` or
/// `\u{H...}`, singly or as `A-B`.
#[derive(Debug, Clone)]
struct ScalarRanges(Vec<(u32, u32)>);

impl ScalarRanges {
    fn holds(&self, character: char) -> bool {
        let scalar = u32::from(character);
        self.0
            .iter()
            .any(|(first, last)| (*first..=*last).contains(&scalar))
    }

    fn read(class_body: &str) -> Self {
        let mut text = class_body.chars().peekable();
        let mut ranges = Vec::new();
        while text.peek().is_some() {
            let first = read_escape(&mut text);
            let last = if text.peek() == Some(&'-') {
                text.next();
                read_escape(&mut text)
            } else {
                first
            };
            ranges.push((first, last));
        }
        Self(ranges)
    }
}

/// The two classes of the host rule pattern: what no label holds, and what
/// no label starts with.
#[derive(Debug, Clone)]
struct HostRuleClasses {
    forbidden: ScalarRanges,
    not_first: ScalarRanges,
}

/// The pattern's lookahead refusing a last label the URL parser reads as a
/// number.
const NUMERIC_LAST_LABEL: &str = r"(?!(?:.*\.)?(?:[0-9]+|0[xX][0-9A-Fa-f]*)$)";

/// What the lookahead's alternatives say: `[0-9]+`, or `0[xX][0-9A-Fa-f]*`.
fn is_numeric_label(label: &str) -> bool {
    let bytes = label.as_bytes();
    let decimal = !bytes.is_empty() && bytes.iter().all(u8::is_ascii_digit);
    let hexadecimal = bytes.len() >= 2
        && bytes[0] == b'0'
        && matches!(bytes[1], b'x' | b'X')
        && bytes[2..].iter().all(u8::is_ascii_hexdigit);
    decimal || hexadecimal
}

impl HostRuleClasses {
    /// Whether a rule matches the pattern, which the reading below has
    /// checked is `^N(?!M)C+(?:\.(?!M)C+)*$`.
    fn rule_matches(&self, rule: &str) -> bool {
        let labels_match = rule.split('.').all(|label| {
            !label.is_empty()
                && label
                    .chars()
                    .all(|character| !self.forbidden.holds(character))
                && label
                    .chars()
                    .next()
                    .is_some_and(|first| !self.not_first.holds(first))
        });
        labels_match && !rule.rsplit('.').next().is_some_and(is_numeric_label)
    }
}

fn read_escape(text: &mut std::iter::Peekable<std::str::Chars<'_>>) -> u32 {
    assert_eq!(text.next(), Some('\\'), "the class holds escapes only");
    let digits: String = match text.next() {
        Some('x') => text.by_ref().take(2).collect(),
        Some('u') if text.peek() == Some(&'{') => {
            text.next();
            text.by_ref()
                .take_while(|character| *character != '}')
                .collect()
        }
        Some('u') => text.by_ref().take(4).collect(),
        other => panic!("an escape the test does not read: {other:?}"),
    };
    u32::from_str_radix(&digits, 16).expect("hexadecimal")
}

fn host_rule_classes() -> HostRuleClasses {
    let pattern = schema()["$defs"]["host_rule"]["pattern"]
        .as_str()
        .expect("a pattern")
        .to_owned();
    let after_lookahead = pattern
        .strip_prefix('^')
        .and_then(|rest| rest.strip_prefix(NUMERIC_LAST_LABEL))
        .expect("the pattern opens with the numeric last label lookahead");
    let marks_end = after_lookahead.find("])").expect("a mark class") + 1;
    let marks = after_lookahead.get(3..marks_end).expect("a mark class");
    let rest = &after_lookahead[marks_end + 1..];
    let forbidden_end = rest.find(']').expect("a class") + 1;
    let forbidden = &rest[..forbidden_end];
    assert_eq!(
        pattern,
        format!("^{NUMERIC_LAST_LABEL}(?!{marks}){forbidden}+(?:\\.(?!{marks}){forbidden}+)*$"),
        "the pattern is labels of the class, none starting with a mark, joined by single dots"
    );
    HostRuleClasses {
        forbidden: ScalarRanges::read(
            forbidden
                .strip_prefix("[^")
                .and_then(|body| body.strip_suffix(']'))
                .expect("a negated class"),
        ),
        not_first: ScalarRanges::read(
            marks
                .strip_prefix('[')
                .and_then(|body| body.strip_suffix(']'))
                .expect("a class"),
        ),
    }
}

#[test]
fn the_pattern_refuses_exactly_the_characters_the_reader_refuses() {
    let classes = host_rule_classes();
    let mismatches: Vec<String> = (0..=u32::from(char::MAX))
        .filter_map(char::from_u32)
        .filter(|character| *character != '.')
        .filter(|character| {
            let within = host_rule_problem(&format!("a{character}b"))
                == Some(HostRuleProblem::ForbiddenCharacter);
            let first = host_rule_problem(&format!("a.{character}b"));
            let refused_first = first == Some(HostRuleProblem::MarkStartsLabel);
            within != classes.forbidden.holds(*character)
                || (!within && refused_first != classes.not_first.holds(*character))
        })
        .map(|character| format!("U+{:04X}", u32::from(character)))
        .collect();
    assert!(mismatches.is_empty(), "{mismatches:?}");
}

#[test]
fn a_last_label_is_refused_as_a_number_exactly_as_the_pattern_refuses_it() {
    let classes = host_rule_classes();
    for label in ["1", "0123", "0x", "0X1f", "0xg", "1a", "x1", "0x1g", "a"] {
        let rule = format!("bank.{label}");
        assert_eq!(
            host_rule_problem(&rule) == Some(HostRuleProblem::NumericLastLabel),
            !classes.rule_matches(&rule),
            "{rule}"
        );
    }
}

#[test]
fn the_shared_host_rules_are_judged_as_listed() {
    let rules = json_file("examples/host-rules.json");
    let class = host_rule_classes();
    for (list, accepted) in [
        ("accepted", true),
        ("accepted_but_unreadable", true),
        ("refused", false),
    ] {
        for rule in rules[list].as_array().expect("a list") {
            let rule = rule.as_str().expect("text");
            assert_eq!(host_rule_problem(rule).is_none(), accepted, "{rule:?}");
            let within_length = (1..=MAXIMUM_HOST_RULE_SCALARS).contains(&rule.chars().count());
            assert_eq!(
                class.rule_matches(rule) && within_length,
                accepted,
                "{rule:?}"
            );
        }
    }
}

/// A validator of exactly the keywords the schema uses; any other keyword
/// fails the test, so the schema cannot gain a rule this test skips.
struct SchemaReader {
    schema: Value,
    host_rule_class: HostRuleClasses,
}

const ANNOTATIONS: &[&str] = &["$schema", "$id", "title", "description", "default", "$defs"];

impl SchemaReader {
    fn new() -> Self {
        Self {
            schema: schema(),
            host_rule_class: host_rule_classes(),
        }
    }

    fn accepts(&self, document: &Value) -> bool {
        self.accepts_at(&self.schema, document)
    }

    fn accepts_at(&self, rule: &Value, value: &Value) -> bool {
        let rule = rule.as_object().expect("a schema object");
        rule.iter()
            .all(|(keyword, argument)| match keyword.as_str() {
                keyword if ANNOTATIONS.contains(&keyword) || keyword.starts_with("x-tfii-") => true,
                "$ref" => {
                    let name = argument
                        .as_str()
                        .and_then(|reference| reference.strip_prefix("#/$defs/"))
                        .expect("a local reference");
                    self.accepts_at(&self.schema["$defs"][name], value)
                }
                "type" => match argument.as_str().expect("one type") {
                    "object" => value.is_object(),
                    "array" => value.is_array(),
                    "string" => value.is_string(),
                    "boolean" => value.is_boolean(),
                    other => panic!("a type the test does not read: {other}"),
                },
                // JSON Schema compares numbers by value, so 1.0 is 1.
                "const" => match (argument.as_f64(), value.as_f64()) {
                    (Some(expected), Some(given)) => (expected - given).abs() < f64::EPSILON,
                    _ => argument == value,
                },
                "required" => argument
                    .as_array()
                    .expect("names")
                    .iter()
                    .all(|name| value.get(name.as_str().expect("a name")).is_some()),
                "properties" => value.as_object().is_none_or(|object| {
                    object.iter().all(|(name, member)| {
                        argument
                            .get(name)
                            .is_none_or(|member_rule| self.accepts_at(member_rule, member))
                    })
                }),
                "additionalProperties" => {
                    assert_eq!(argument, &Value::Bool(false), "objects are closed");
                    let known = rule["properties"].as_object().expect("properties");
                    value
                        .as_object()
                        .is_none_or(|object| object.keys().all(|name| known.contains_key(name)))
                }
                "items" => value.as_array().is_none_or(|members| {
                    members
                        .iter()
                        .all(|member| self.accepts_at(argument, member))
                }),
                "maxItems" => value
                    .as_array()
                    .is_none_or(|members| members.len() <= as_usize(argument)),
                "minLength" => value
                    .as_str()
                    .is_none_or(|text| text.chars().count() >= as_usize(argument)),
                "maxLength" => value
                    .as_str()
                    .is_none_or(|text| text.chars().count() <= as_usize(argument)),
                "pattern" => value
                    .as_str()
                    .is_none_or(|text| self.host_rule_class.rule_matches(text)),
                other => panic!("a keyword the test does not read: {other}"),
            })
    }
}

fn sample_files(verdict: &str) -> Vec<(String, Vec<u8>)> {
    let folder = configuration_folder().join("examples").join(verdict);
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(&folder)
        .unwrap_or_else(|read_error| panic!("{}: {read_error}", folder.display()))
        .map(|entry| {
            let path = entry.expect("an entry").path();
            let name = path
                .file_name()
                .expect("a name")
                .to_string_lossy()
                .into_owned();
            (name, std::fs::read(&path).expect("readable"))
        })
        .collect();
    files.sort();
    files
}

#[test]
fn the_schema_and_the_reader_accept_and_refuse_the_same_sample_files() {
    let reader = SchemaReader::new();
    let accepted = sample_files("accepted");
    let refused = sample_files("refused");
    assert!(accepted.len() >= 5 && refused.len() >= 20);
    for (files, expected) in [(accepted, true), (refused, false)] {
        for (name, bytes) in files {
            let document: Value = serde_json::from_slice(&bytes).expect("each sample is JSON");
            assert_eq!(reader.accepts(&document), expected, "the schema on {name}");
            assert_eq!(
                parse_configuration(&bytes).is_ok(),
                expected,
                "the reader on {name}"
            );
        }
    }
}

/// Values of the kinds the format has, and of the kinds it refuses.
fn any_value() -> impl Strategy<Value = Value> {
    let rule = prop_oneof![
        Just("bank.example".to_owned()),
        Just("b\u{E4}nk.example".to_owned()),
        Just(String::new()),
        Just(".a".to_owned()),
        Just("a b".to_owned()),
        "[a-z.:_é\u{200B}-]{0,12}",
    ];
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        prop_oneof![Just(1.0), Just(2.0), Just(1.5), Just(0.0)]
            .prop_map(|number| serde_json::json!(number)),
        Just(serde_json::json!(1)),
        rule.prop_map(Value::String),
    ];
    leaf.prop_recursive(3, 24, 6, |inner| {
        let name = prop_oneof![
            Just("format_version".to_owned()),
            Just("browser".to_owned()),
            Just("index_private_windows".to_owned()),
            Just("excluded_url_hosts".to_owned()),
            Just("theme".to_owned()),
        ];
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..4).prop_map(Value::Array),
            proptest::collection::btree_map(name, inner, 0..4)
                .prop_map(|members| Value::Object(members.into_iter().collect())),
        ]
    })
}

/// Documents close to valid ones, so most reach the deeper rules.
fn nearly_valid_document() -> impl Strategy<Value = Value> {
    let version = prop_oneof![Just(serde_json::json!(1)), any_value()];
    let browser = prop_oneof![
        Just(None),
        any_value().prop_map(Some),
        (
            prop_oneof![Just(None), any_value().prop_map(Some)],
            prop_oneof![
                Just(None),
                any_value().prop_map(Some),
                proptest::collection::vec(any_value(), 0..4)
                    .prop_map(|rules| Some(Value::Array(rules))),
            ],
        )
            .prop_map(|(private_windows, hosts)| {
                let mut browser = serde_json::Map::new();
                if let Some(private_windows) = private_windows {
                    browser.insert("index_private_windows".to_owned(), private_windows);
                }
                if let Some(hosts) = hosts {
                    browser.insert("excluded_url_hosts".to_owned(), hosts);
                }
                Some(Value::Object(browser))
            }),
    ];
    (prop_oneof![Just(None), version.prop_map(Some)], browser).prop_map(|(version, browser)| {
        let mut document = serde_json::Map::new();
        if let Some(version) = version {
            document.insert("format_version".to_owned(), version);
        }
        if let Some(browser) = browser {
            document.insert("browser".to_owned(), browser);
        }
        Value::Object(document)
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn the_schema_and_the_reader_agree_on_generated_documents(
        document in prop_oneof![nearly_valid_document(), any_value()]
    ) {
        let reader = SchemaReader::new();
        let bytes = serde_json::to_vec(&document).expect("JSON");
        prop_assert_eq!(reader.accepts(&document), parse_configuration(&bytes).is_ok(), "{}", document);
    }
}
