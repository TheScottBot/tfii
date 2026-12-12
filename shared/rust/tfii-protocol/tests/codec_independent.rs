//! Independent tests of the codec's round trip rule (T16): a decoded line must
//! encode back to the same JSON value. They look for valid messages the rule
//! refuses wrongly, and for lines the schema forbids that are still accepted.
//!
//! Valid messages are generated from the schema itself rather than written by
//! hand, so every alternative, bound and optional field is reached without
//! this file restating the schema. Each is then spelt in many equivalent ways
//! (key order, white space, every escape form), since the round trip compares
//! JSON values and none of those may change the verdict.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::{Map, Value, json};
use tfii_protocol::codec::{DecodeError, DecodeFailure, ProtocolMessage, decode_line, encode_line};
use tfii_protocol::generated::MAX_MESSAGE_BYTES;

const SCHEMA_TEXT: &str = include_str!("../../../protocol/tfii-protocol.schema.json");
const EXAMPLES_TEXT: &str = include_str!("../../../protocol/examples/valid-messages.ndjson");

/// The three kinds of message, by their schema definitions.
const MESSAGE_DEFINITIONS: [&str; 3] = ["Request", "Notification", "Response"];

/// Under Miri every decode is thousands of times slower, so each property
/// visits a small sample; memory safety needs breadth of paths, not volume.
const fn under_miri_or(full_count: u64, miri_count: u64) -> u64 {
    if cfg!(miri) { miri_count } else { full_count }
}

fn schema_definitions() -> Map<String, Value> {
    let schema: Value = serde_json::from_str(SCHEMA_TEXT).expect("the schema is JSON");
    schema
        .get("$defs")
        .and_then(Value::as_object)
        .cloned()
        .expect("the schema has definitions")
}

fn example_lines() -> Vec<&'static str> {
    EXAMPLES_TEXT
        .lines()
        .filter(|line| !line.is_empty())
        .collect()
}

fn definition_name(reference: &str) -> &str {
    reference
        .strip_prefix("#/$defs/")
        .expect("every reference names a definition")
}

/// A small deterministic generator, so a failure names a seed that repeats it.
struct SplitMix(u64);

impl SplitMix {
    fn next_number(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next_number() % u64::try_from(bound).expect("a small bound"))
            .expect("below a usize bound")
    }

    fn one_in(&mut self, odds: usize) -> bool {
        self.below(odds) == 0
    }

    fn pick<'pool, Choice>(&mut self, pool: &'pool [Choice]) -> &'pool Choice {
        &pool[self.below(pool.len())]
    }
}

/// How large each generated value is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Extent {
    Random,
    /// Every optional field left out, lists empty, strings and integers at
    /// their minimum.
    Smallest,
    /// Every optional field present, lists of one, strings and integers at
    /// their maximum.
    Largest,
}

/// What a generated message must contain.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Goal<'schema> {
    Anything,
    ListAtMaximum(&'schema str),
    Alternative(&'schema str, usize),
}

impl<'schema> Goal<'schema> {
    fn target(self) -> Option<&'schema str> {
        match self {
            Goal::Anything => None,
            Goal::ListAtMaximum(target) | Goal::Alternative(target, _) => Some(target),
        }
    }
}

/// One way of breaking the schema at one generated node.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Breach {
    node_position: usize,
    choice: usize,
}

/// Characters that stress the measuring and escaping of strings: quotes and
/// backslashes, control characters, a combining mark, characters outside the
/// basic plane, a byte order mark and the separators JavaScript treats as
/// line ends.
const CHARACTER_POOL: [char; 22] = [
    'a',
    'Z',
    '0',
    ' ',
    '"',
    '\\',
    '/',
    '\u{0}',
    '\u{1f}',
    '\u{7f}',
    '\t',
    '\n',
    '\u{e9}',
    '\u{301}',
    '\u{4e2d}',
    '\u{2028}',
    '\u{feff}',
    '\u{fffd}',
    '\u{1f600}',
    '\u{10ffff}',
    '\u{e000}',
    '\u{1f1ec}',
];

struct MessageGenerator<'schema> {
    definitions: &'schema Map<String, Value>,
    random: SplitMix,
    extent: Extent,
    goal: Goal<'schema>,
    /// Definitions from which the goal's target can be reached.
    reaching_target: BTreeSet<String>,
    breach: Option<Breach>,
    node_count: usize,
    /// Where the breach landed, as a JSON pointer, once it has.
    breach_path: Option<String>,
}

impl<'schema> MessageGenerator<'schema> {
    fn new(
        definitions: &'schema Map<String, Value>,
        seed: u64,
        extent: Extent,
        goal: Goal<'schema>,
    ) -> Self {
        let mut reaching_target = BTreeSet::new();
        if let Some(target) = goal.target() {
            // A fixed point: a definition reaches the target when any
            // reference inside it is the target or already reaches it.
            loop {
                let before = reaching_target.len();
                for (name, body) in definitions {
                    if local_references(body)
                        .iter()
                        .any(|reference| reference == target || reaching_target.contains(reference))
                    {
                        reaching_target.insert(name.clone());
                    }
                }
                if reaching_target.len() == before {
                    break;
                }
            }
        }
        Self {
            definitions,
            random: SplitMix(seed),
            extent,
            goal,
            reaching_target,
            breach: None,
            node_count: 0,
            breach_path: None,
        }
    }

    fn reaches_target(&self, node: &Value) -> bool {
        self.goal.target().is_some_and(|target| {
            local_references(node)
                .iter()
                .any(|reference| reference == target || self.reaching_target.contains(reference))
        })
    }

    fn can_reach(&self, definition: &str) -> bool {
        self.goal.target() == Some(definition) || self.reaching_target.contains(definition)
    }

    fn message(&mut self, definition: &str) -> Value {
        let node = json!({ "$ref": format!("#/$defs/{definition}") });
        self.value_for(&node, "", false)
    }

    /// A value for one schema node. `within_nullable` is true inside
    /// `NullableRequestId`, where null is a valid value, not a breach.
    fn value_for(&mut self, node: &Value, path: &str, within_nullable: bool) -> Value {
        let position = self.node_count;
        self.node_count += 1;
        if let Some(breach) = self.breach
            && breach.node_position == position
            && let Some(broken) = self.broken_value_for(node, breach.choice, within_nullable)
        {
            self.breach_path = Some(path.to_owned());
            return broken;
        }
        if let Some(reference) = node.get("$ref").and_then(Value::as_str) {
            let name = definition_name(reference);
            let body = &self.definitions[name];
            let within_nullable = within_nullable || name == "NullableRequestId";
            return match self.goal {
                Goal::ListAtMaximum(target) if target == name => self.full_list(body, path),
                Goal::Alternative(target, index) if target == name => {
                    let alternative = body["oneOf"][index].clone();
                    self.value_for(&alternative, path, within_nullable)
                }
                _ => self.value_for(body, path, within_nullable),
            };
        }
        if let Some(constant) = node.get("const") {
            return constant.clone();
        }
        if let Some(values) = node.get("enum").and_then(Value::as_array) {
            return self.random.pick(values).clone();
        }
        if let Some(alternatives) = node.get("oneOf").and_then(Value::as_array) {
            let towards_goal = alternatives
                .iter()
                .position(|alternative| self.reaches_target(alternative));
            let index = towards_goal.unwrap_or_else(|| self.random.below(alternatives.len()));
            let alternative = alternatives[index].clone();
            return self.value_for(&alternative, path, within_nullable);
        }
        match node.get("type").and_then(Value::as_str) {
            Some("object") => self.object_for(node, path, within_nullable),
            Some("array") => self.list_for(node, path, within_nullable),
            Some("string") => Value::String(self.string_for(node)),
            Some("integer") => self.integer_for(node),
            Some("boolean") => Value::Bool(self.random.one_in(2)),
            Some("null") => Value::Null,
            other => panic!("the generator does not know the schema node type {other:?}"),
        }
    }

    fn object_for(&mut self, node: &Value, path: &str, within_nullable: bool) -> Value {
        let required = required_names(node);
        let mut members = Map::new();
        let properties = node["properties"].as_object().cloned().unwrap_or_default();
        for (name, property) in &properties {
            let present = required.contains(&name.as_str())
                || self.reaches_target(property)
                || match self.extent {
                    Extent::Random => self.random.one_in(2),
                    Extent::Smallest => false,
                    Extent::Largest => true,
                };
            if present {
                let member_path = format!("{path}/{name}");
                members.insert(
                    name.clone(),
                    self.value_for(property, &member_path, within_nullable),
                );
            }
        }
        Value::Object(members)
    }

    fn list_for(&mut self, node: &Value, path: &str, within_nullable: bool) -> Value {
        let maximum = node["maxItems"].as_u64().expect("every list is bounded");
        let maximum = usize::try_from(maximum).expect("a list bound fits a usize");
        let length = if self.reaches_target(&node["items"]) {
            1
        } else {
            match self.extent {
                Extent::Random => self.random.below(maximum.min(3) + 1),
                Extent::Smallest => 0,
                Extent::Largest => maximum.min(1),
            }
        };
        let elements = (0..length)
            .map(|position| {
                self.value_for(
                    &node["items"],
                    &format!("{path}/{position}"),
                    within_nullable,
                )
            })
            .collect();
        Value::Array(elements)
    }

    /// A list definition filled to its maximum, with the smallest elements
    /// so the line stays within the message limit wherever it can.
    fn full_list(&mut self, body: &Value, path: &str) -> Value {
        let maximum = body["maxItems"].as_u64().expect("every list is bounded");
        self.smallest_elements(&body["items"], maximum, path)
    }

    fn string_for(&mut self, node: &Value) -> String {
        let minimum = string_bound(node, "minLength").unwrap_or(0);
        let maximum = string_bound(node, "maxLength").expect("every string is bounded");
        let length = match self.extent {
            Extent::Smallest => minimum,
            Extent::Largest => maximum,
            Extent::Random => match self.random.below(4) {
                0 => minimum,
                1 => maximum,
                _ => minimum + self.random.below(maximum.min(minimum + 16) - minimum + 1),
            },
        };
        (0..length)
            .map(|_| *self.random.pick(&CHARACTER_POOL))
            .collect()
    }

    fn integer_for(&mut self, node: &Value) -> Value {
        let minimum = node["minimum"]
            .as_i64()
            .expect("every integer has a minimum");
        let maximum = node["maximum"]
            .as_i64()
            .expect("every integer has a maximum");
        let chosen = match self.extent {
            Extent::Smallest => minimum,
            Extent::Largest => maximum,
            Extent::Random => match self.random.below(5) {
                0 => minimum,
                1 => maximum,
                2 => minimum.saturating_add(1).min(maximum),
                3 => maximum.saturating_sub(1).max(minimum),
                _ => {
                    let span = u64::try_from(i128::from(maximum) - i128::from(minimum) + 1)
                        .expect("an integer range fits a u64");
                    let offset = i64::try_from(self.random.next_number() % span)
                        .expect("within 2^53 of the minimum");
                    minimum + offset
                }
            },
        };
        json!(chosen)
    }

    /// A value the schema forbids in place of this node, or None when the
    /// choice does not apply to it.
    fn broken_value_for(
        &mut self,
        node: &Value,
        choice: usize,
        within_nullable: bool,
    ) -> Option<Value> {
        if let Some(reference) = node.get("$ref").and_then(Value::as_str) {
            let name = definition_name(reference);
            // Null is a valid id in NullableRequestId, so only its parts are
            // broken, never the definition as a whole with null.
            if name == "NullableRequestId" {
                return None;
            }
            let body = self.definitions[name].clone();
            return self.broken_value_for(&body, choice, within_nullable);
        }
        let null_allowed = within_nullable;
        if node.get("const").is_some() || node.get("enum").is_some() {
            return match choice {
                0 => Some(json!("zz_not_in_the_schema")),
                1 => Some(json!(0)),
                2 if !null_allowed => Some(Value::Null),
                _ => None,
            };
        }
        if node.get("oneOf").is_some() {
            return match choice {
                0 => Some(json!({})),
                1 => Some(json!([])),
                2 => Some(json!("zz_not_in_the_schema")),
                _ => None,
            };
        }
        match node.get("type").and_then(Value::as_str) {
            Some("object") => self.broken_object(node, choice, within_nullable),
            Some("array") => match choice {
                0 => {
                    let maximum = node["maxItems"].as_u64().expect("every list is bounded");
                    Some(self.smallest_elements(&node["items"], maximum + 1, ""))
                }
                1 => Some(json!({})),
                2 if !null_allowed => Some(Value::Null),
                _ => None,
            },
            Some("string") => {
                let minimum = string_bound(node, "minLength").unwrap_or(0);
                let maximum = string_bound(node, "maxLength").expect("every string is bounded");
                match choice {
                    0 => Some(Value::String("a".repeat(maximum + 1))),
                    1 if minimum > 0 => Some(Value::String("a".repeat(minimum - 1))),
                    2 => Some(json!(1)),
                    3 if !null_allowed => Some(Value::Null),
                    _ => None,
                }
            }
            Some("integer") => {
                let minimum = node["minimum"]
                    .as_i64()
                    .expect("every integer has a minimum");
                let maximum = node["maximum"]
                    .as_i64()
                    .expect("every integer has a maximum");
                match choice {
                    0 => Some(json!(maximum + 1)),
                    1 => Some(json!(minimum - 1)),
                    2 => Some(json!(minimum.to_string())),
                    3 => Some(json!(0.5)),
                    4 if !null_allowed => Some(Value::Null),
                    _ => None,
                }
            }
            Some("boolean") => match choice {
                0 => Some(json!(0)),
                1 => Some(json!("true")),
                2 => Some(Value::Null),
                _ => None,
            },
            Some("null") => match choice {
                0 => Some(json!("null")),
                1 => Some(json!(false)),
                _ => None,
            },
            _ => None,
        }
    }
}

impl MessageGenerator<'_> {
    fn broken_object(
        &mut self,
        node: &Value,
        choice: usize,
        within_nullable: bool,
    ) -> Option<Value> {
        let mut valid = self.object_for(node, "", within_nullable);
        let members = valid.as_object_mut().expect("an object");
        let required = required_names(node);
        match choice {
            0 => {
                members.insert("zz_unknown".to_owned(), json!(1));
                Some(valid)
            }
            1 if !required.is_empty() => {
                members.remove(*self.random.pick(&required));
                Some(valid)
            }
            2 => Some(json!([])),
            3 if !within_nullable => Some(Value::Null),
            _ => None,
        }
    }

    /// A list of `count` elements of the smallest extent, whatever the
    /// generator's own extent and goal, so a long list stays small.
    fn smallest_elements(&mut self, items: &Value, count: u64, path: &str) -> Value {
        let saved_extent = self.extent;
        let saved_goal = self.goal;
        self.extent = Extent::Smallest;
        self.goal = Goal::Anything;
        let elements = (0..count)
            .map(|position| self.value_for(items, &format!("{path}/{position}"), false))
            .collect();
        self.extent = saved_extent;
        self.goal = saved_goal;
        Value::Array(elements)
    }
}

fn required_names(node: &Value) -> Vec<&str> {
    node["required"].as_array().map_or_else(Vec::new, |names| {
        names.iter().filter_map(Value::as_str).collect()
    })
}

/// The definitions a node names directly, without following them.
fn local_references(node: &Value) -> Vec<String> {
    let mut found = Vec::new();
    let mut pending = vec![node];
    while let Some(current) = pending.pop() {
        match current {
            Value::Object(members) => {
                if let Some(reference) = members.get("$ref").and_then(Value::as_str) {
                    found.push(definition_name(reference).to_owned());
                }
                pending.extend(members.values());
            }
            Value::Array(elements) => pending.extend(elements),
            _ => {}
        }
    }
    found
}

fn string_bound(node: &Value, keyword: &str) -> Option<usize> {
    node.get(keyword)
        .and_then(Value::as_u64)
        .map(|bound| usize::try_from(bound).expect("a string bound fits a usize"))
}

/// Writes a JSON value in a randomly chosen but equivalent spelling.
struct Speller(SplitMix);

impl Speller {
    /// Line feeds are left out: a line feed ends a line before the codec
    /// ever sees it (WD4).
    const WHITE_SPACE: [&'static str; 5] = ["", " ", "\t", "\r", " \t "];

    fn spell(&mut self, value: &Value) -> String {
        let mut spelt = String::new();
        self.space(&mut spelt);
        self.write(value, &mut spelt);
        self.space(&mut spelt);
        spelt
    }

    fn space(&mut self, spelt: &mut String) {
        spelt.push_str(self.0.pick(&Self::WHITE_SPACE));
    }

    fn write(&mut self, value: &Value, spelt: &mut String) {
        match value {
            Value::Object(members) => {
                let mut entries: Vec<(&String, &Value)> = members.iter().collect();
                for position in (1..entries.len()).rev() {
                    entries.swap(position, self.0.below(position + 1));
                }
                spelt.push('{');
                for (position, (key, member)) in entries.into_iter().enumerate() {
                    if position > 0 {
                        spelt.push(',');
                    }
                    self.space(spelt);
                    self.write_string(key, spelt);
                    self.space(spelt);
                    spelt.push(':');
                    self.space(spelt);
                    self.write(member, spelt);
                    self.space(spelt);
                }
                spelt.push('}');
            }
            Value::Array(elements) => {
                spelt.push('[');
                for (position, element) in elements.iter().enumerate() {
                    if position > 0 {
                        spelt.push(',');
                    }
                    self.space(spelt);
                    self.write(element, spelt);
                    self.space(spelt);
                }
                spelt.push(']');
            }
            Value::String(text) => self.write_string(text, spelt),
            other => spelt.push_str(&other.to_string()),
        }
    }

    fn write_unicode_escape(&mut self, unit: u32, spelt: &mut String) {
        if self.0.one_in(2) {
            write!(spelt, "\\u{unit:04x}").expect("writing to a String never fails");
        } else {
            write!(spelt, "\\u{unit:04X}").expect("writing to a String never fails");
        }
    }

    fn write_string(&mut self, text: &str, spelt: &mut String) {
        spelt.push('"');
        for character in text.chars() {
            let scalar = u32::from(character);
            let short_escape = match character {
                '"' => Some("\\\""),
                '\\' => Some("\\\\"),
                '/' => Some("\\/"),
                '\u{8}' => Some("\\b"),
                '\u{c}' => Some("\\f"),
                '\n' => Some("\\n"),
                '\r' => Some("\\r"),
                '\t' => Some("\\t"),
                _ => None,
            };
            let must_escape = character == '"' || character == '\\' || scalar < 0x20;
            match self.0.below(3) {
                0 if !must_escape => spelt.push(character),
                1 if short_escape.is_some() => spelt.push_str(short_escape.unwrap_or_default()),
                _ if scalar > 0xffff => {
                    let mut units = [0_u16; 2];
                    for unit in character.encode_utf16(&mut units) {
                        self.write_unicode_escape(u32::from(*unit), spelt);
                    }
                }
                _ => self.write_unicode_escape(scalar, spelt),
            }
        }
        spelt.push('"');
    }
}

fn kind_of(message: &ProtocolMessage) -> &'static str {
    match message {
        ProtocolMessage::Request(_) => "Request",
        ProtocolMessage::Notification(_) => "Notification",
        ProtocolMessage::Response(_) => "Response",
    }
}

/// Decodes a valid line, checks its kind, and checks that its encoding is the
/// same JSON value and decodes again. Returns why it failed, if it did.
fn round_trip_problem(expected: &Value, kind: &str, line: &str) -> Option<String> {
    let decoded = match decode_line(line.as_bytes()) {
        Ok(decoded) => decoded,
        Err(refusal) => {
            return Some(format!(
                "refused as {:?} ({}): {}",
                refusal.failure,
                refusal.detail,
                abbreviated(line)
            ));
        }
    };
    if kind_of(&decoded) != kind {
        return Some(format!(
            "decoded as a {} not a {kind}: {}",
            kind_of(&decoded),
            abbreviated(line)
        ));
    }
    let encoded = match encode_line(&decoded) {
        Ok(encoded) => encoded,
        Err(encode_error) => return Some(format!("{encode_error:?}: {}", abbreviated(line))),
    };
    let reencoded: Value = serde_json::from_slice(&encoded).expect("an encoding is JSON");
    if &reencoded != expected {
        return Some(format!("encoded as something else: {}", abbreviated(line)));
    }
    let (_, without_line_break) = encoded.split_last().expect("not empty");
    if decode_line(without_line_break).is_err() {
        return Some(format!("its encoding was refused: {}", abbreviated(line)));
    }
    None
}

fn abbreviated(line: &str) -> String {
    if line.chars().count() <= 400 {
        line.to_owned()
    } else {
        let start: String = line.chars().take(400).collect();
        format!("{start}... ({} bytes)", line.len())
    }
}

fn assert_no_problems(problems: &[String]) {
    assert!(
        problems.is_empty(),
        "{} problems, the first ones: {:#?}",
        problems.len(),
        problems.iter().take(12).collect::<Vec<_>>()
    );
}

#[test]
fn every_example_in_any_spelling_decodes_and_encodes_back() {
    let spellings_per_example = under_miri_or(200, 1);
    let mut problems = Vec::new();
    for (position, line) in example_lines().into_iter().enumerate() {
        let example: Value = serde_json::from_str(line).expect("examples are JSON");
        let kind = MESSAGE_DEFINITIONS
            .into_iter()
            .find(|kind| match decode_line(line.as_bytes()) {
                Ok(decoded) => kind_of(&decoded) == *kind,
                Err(_) => false,
            })
            .unwrap_or("an accepted message");
        for seed in 0..spellings_per_example {
            let spelt = Speller(SplitMix(seed * 1000 + position as u64)).spell(&example);
            if let Some(problem) = round_trip_problem(&example, kind, &spelt) {
                problems.push(format!("example {position} seed {seed}: {problem}"));
            }
        }
    }
    assert_no_problems(&problems);
}

/// Generates messages of one kind and checks each decodes in a random
/// spelling.
fn generated_problems(extent: Extent, seeds: u64) -> Vec<String> {
    let definitions = schema_definitions();
    let mut problems = Vec::new();
    for kind in MESSAGE_DEFINITIONS {
        for seed in 0..seeds {
            let message =
                MessageGenerator::new(&definitions, seed, extent, Goal::Anything).message(kind);
            let spelt = Speller(SplitMix(seed ^ 0x5eed)).spell(&message);
            if spelt.len() > MAX_MESSAGE_BYTES {
                continue;
            }
            if let Some(problem) = round_trip_problem(&message, kind, &spelt) {
                problems.push(format!("{kind} {extent:?} seed {seed}: {problem}"));
            }
        }
    }
    problems
}

#[test]
#[cfg_attr(
    miri,
    ignore = "thousands of generated lines; property coverage, not memory safety"
)]
fn generated_messages_of_every_kind_decode_and_encode_back() {
    assert_no_problems(&generated_problems(Extent::Random, under_miri_or(4000, 2)));
}

#[test]
#[cfg_attr(
    miri,
    ignore = "thousands of generated lines; property coverage, not memory safety"
)]
fn every_value_at_its_smallest_and_at_its_largest_decodes() {
    let seeds = under_miri_or(300, 1);
    let mut problems = generated_problems(Extent::Smallest, seeds);
    problems.extend(generated_problems(Extent::Largest, seeds));
    assert_no_problems(&problems);
}

/// Every definition matching a predicate, with the message kinds that can
/// carry it.
fn definitions_with_carriers(
    definitions: &Map<String, Value>,
    wanted: impl Fn(&Value) -> bool,
) -> Vec<(String, Vec<&'static str>)> {
    definitions
        .iter()
        .filter(|(_, body)| wanted(body))
        .map(|(name, _)| {
            let probe = MessageGenerator::new(
                definitions,
                0,
                Extent::Smallest,
                Goal::ListAtMaximum(name.as_str()),
            );
            let carriers = MESSAGE_DEFINITIONS
                .into_iter()
                .filter(|kind| probe.can_reach(kind))
                .collect();
            (name.clone(), carriers)
        })
        .collect()
}

#[test]
#[cfg_attr(
    miri,
    ignore = "thousands of generated lines; property coverage, not memory safety"
)]
fn every_alternative_of_every_choice_decodes() {
    let definitions = schema_definitions();
    let choices = definitions_with_carriers(&definitions, |body| body.get("oneOf").is_some());
    assert!(choices.len() >= 13, "the schema has at least 13 choices");
    let seeds = under_miri_or(40, 1);
    let mut problems = Vec::new();
    for (name, carriers) in &choices {
        let alternatives = definitions[name]["oneOf"].as_array().map_or(0, Vec::len);
        assert!(!carriers.is_empty(), "no message carries {name}");
        for index in 0..alternatives {
            for kind in carriers {
                for seed in 0..seeds {
                    let goal = Goal::Alternative(name.as_str(), index);
                    let message = MessageGenerator::new(&definitions, seed, Extent::Random, goal)
                        .message(kind);
                    let spelt = Speller(SplitMix(seed)).spell(&message);
                    if let Some(problem) = round_trip_problem(&message, kind, &spelt) {
                        problems.push(format!("{name} alternative {index} in a {kind}: {problem}"));
                    }
                }
            }
        }
    }
    assert_no_problems(&problems);
}

#[test]
#[cfg_attr(miri, ignore = "lists of a thousand values; bounds, not memory safety")]
fn every_list_at_its_maximum_decodes() {
    let definitions = schema_definitions();
    let lists = definitions_with_carriers(&definitions, |body| body.get("maxItems").is_some());
    assert!(lists.len() >= 11, "the schema has at least 11 lists");
    let mut problems = Vec::new();
    let mut fitted = Vec::new();
    for (name, carriers) in &lists {
        for kind in carriers {
            let goal = Goal::ListAtMaximum(name.as_str());
            let message =
                MessageGenerator::new(&definitions, 7, Extent::Smallest, goal).message(kind);
            let spelt = Speller(SplitMix(7)).spell(&message);
            if spelt.len() > MAX_MESSAGE_BYTES {
                continue;
            }
            fitted.push(name.clone());
            if let Some(problem) = round_trip_problem(&message, kind, &spelt) {
                problems.push(format!("{name} at its maximum in a {kind}: {problem}"));
            }
        }
    }
    // A definition no message carries (AliasNameList, used by the registry
    // alone) has nothing to put on the wire.
    for (name, carriers) in &lists {
        assert!(
            carriers.is_empty() || fitted.contains(name),
            "{name} at its maximum never fits in a line"
        );
    }
    assert_no_problems(&problems);
}

#[test]
fn integers_at_both_bounds_and_astral_text_as_surrogate_escapes_decode() {
    let lines = [
        // The largest id every JSON reader holds exactly, and the smallest.
        r#"{"jsonrpc":"2.0","id":9007199254740991,"method":"providers.list","params":{}}"#,
        r#"{"jsonrpc":"2.0","id":0,"method":"providers.list","params":{}}"#,
        // The lowest and highest error codes, with an id of null.
        r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32768,"message":"m","data":{"reason":"oversized"}}}"#,
        // An astral character written as escapes in upper and lower case.
        r#"{"jsonrpc":"2.0","id":3,"method":"things.list","params":{"limit":1,"cursor":"😀😀"}}"#,
        // An escaped NUL, an escaped solidus and the highest scalar.
        r#"{"jsonrpc":"2.0","id":3,"method":"things.list","params":{"limit":1,"cursor":"\u0000\/􏿿"}}"#,
    ];
    let mut problems = Vec::new();
    for line in lines {
        let expected: Value = serde_json::from_str(line).expect("JSON");
        let kind = if expected.get("method").is_none() {
            "Response"
        } else {
            "Request"
        };
        if let Some(problem) = round_trip_problem(&expected, kind, line) {
            problems.push(problem);
        }
    }
    assert_no_problems(&problems);
}

/// The id a refusal should carry: the line's integer id, otherwise null.
fn expected_refusal_id(message: &Value) -> Value {
    match message.get("id") {
        Some(Value::Number(number)) => Value::Number(number.clone()),
        _ => Value::Null,
    }
}

fn refusal_id(refusal: &DecodeError) -> Value {
    serde_json::to_value(&refusal.request_id).expect("an id encodes")
}

/// Every node of generated messages broken in every applicable way, one at a
/// time. Each line must be refused. A breach inside `params`, `result` or
/// `error` leaves the line a known kind of message, so it must be refused as
/// -32602 with the line's id and notification flag (README error codes).
#[test]
#[cfg_attr(
    miri,
    ignore = "thousands of generated lines; property coverage, not memory safety"
)]
fn every_breach_of_the_schema_in_a_generated_message_is_refused() {
    let definitions = schema_definitions();
    let seeds = under_miri_or(25, 1);
    let node_stride = if cfg!(miri) { 41 } else { 1 };
    let mut problems = Vec::new();
    let mut breaches_tried = 0_usize;
    for kind in MESSAGE_DEFINITIONS {
        for seed in 0..seeds {
            let mut counter =
                MessageGenerator::new(&definitions, seed, Extent::Random, Goal::Anything);
            counter.message(kind);
            for node_position in (0..counter.node_count).step_by(node_stride) {
                for choice in 0..5 {
                    let mut generator =
                        MessageGenerator::new(&definitions, seed, Extent::Random, Goal::Anything);
                    generator.breach = Some(Breach {
                        node_position,
                        choice,
                    });
                    let message = generator.message(kind);
                    let Some(path) = generator.breach_path.clone() else {
                        continue;
                    };
                    breaches_tried += 1;
                    if let Some(problem) = breach_problem(&message, kind, &path) {
                        problems.push(format!(
                            "{kind} seed {seed} node {node_position} choice {choice} at {path}: {problem}"
                        ));
                    }
                }
            }
        }
    }
    assert!(breaches_tried > 0, "no breach was planted");
    assert_no_problems(&problems);
}

/// What is wrong with the codec's verdict on a message broken at `path`.
fn breach_problem(message: &Value, kind: &str, path: &str) -> Option<String> {
    let line = serde_json::to_string(message).expect("JSON encodes");
    let Err(refusal) = decode_line(line.as_bytes()) else {
        return Some(format!("accepted {}", abbreviated(&line)));
    };
    let inside_body = ["/params/", "/result/", "/error/"]
        .iter()
        .any(|body| path.starts_with(body))
        && path != "/result/method";
    if !inside_body || line.len() > MAX_MESSAGE_BYTES {
        return None;
    }
    let expected_id = expected_refusal_id(message);
    let is_notification = kind == "Notification";
    let verdict = (
        refusal.failure,
        refusal_id(&refusal),
        refusal.was_notification,
    );
    (verdict != (DecodeFailure::InvalidParams, expected_id.clone(), is_notification)).then(|| {
        format!(
            "refused as {verdict:?}, expected InvalidParams, {expected_id}, {is_notification}: {}",
            abbreviated(&line)
        )
    })
}

/// An `id` member makes a line a request in JSON-RPC 2.0, even when its
/// value is null; only a line with no `id` is a notification. A present null
/// id beside a method is an envelope error, decided as -32600: it is refused
/// before the method is looked up, whether the method is a request, a
/// notification or unknown, and is answered with the null id.
#[test]
fn a_request_with_a_null_id_is_an_invalid_request_not_an_unknown_method_or_a_notification() {
    for method in ["providers.list", "goodbye", "things.delete"] {
        let line = format!(r#"{{"jsonrpc":"2.0","id":null,"method":"{method}","params":{{}}}}"#);
        let refusal = decode_line(line.as_bytes()).expect_err("ids are integers");
        assert_eq!(
            (
                refusal.failure,
                refusal_id(&refusal),
                refusal.was_notification
            ),
            (DecodeFailure::InvalidRequest, Value::Null, false),
            "{line}: {refusal:?}"
        );
    }
    let error_response = r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"m"}}"#;
    assert!(decode_line(error_response.as_bytes()).is_ok());
}

/// JSON Schema's integer type admits `1.0`, `1e0` and `-0`, but the codec
/// refuses them as -32602, and so does the Swift codec. The README says ids
/// are integers but not how they must be written; this pins the behaviour
/// both codecs share so that a change to it is deliberate.
#[test]
fn an_integer_written_with_a_fraction_or_an_exponent_is_refused_with_its_id_unread() {
    for spelling in ["1.0", "1e0", "-0", "1E0"] {
        let line = format!(
            r#"{{"jsonrpc":"2.0","id":{spelling},"method":"providers.list","params":{{}}}}"#
        );
        let refusal = decode_line(line.as_bytes()).expect_err("not written as an integer");
        assert_eq!(refusal.failure, DecodeFailure::InvalidParams, "{line}");
        assert_eq!(refusal_id(&refusal), Value::Null, "{line}");
    }
    let limit = r#"{"jsonrpc":"2.0","id":7,"method":"things.list","params":{"limit":1.0}}"#;
    let refusal = decode_line(limit.as_bytes()).expect_err("not written as an integer");
    assert_eq!(refusal.failure, DecodeFailure::InvalidParams);
    assert_eq!(refusal_id(&refusal), json!(7));
}

/// A repeated key would survive a comparison of JSON values, which keeps the
/// last, so it must be refused before the round trip, at every level.
#[test]
#[cfg_attr(
    miri,
    ignore = "thousands of generated lines; property coverage, not memory safety"
)]
fn a_repeated_key_is_refused_at_every_level_of_every_example() {
    let mut accepted = Vec::new();
    for (position, line) in example_lines().into_iter().enumerate() {
        let example: Value = serde_json::from_str(line).expect("JSON");
        let mut pending = vec![(String::new(), &example)];
        while let Some((path, node)) = pending.pop() {
            match node {
                Value::Object(members) => {
                    for (key, member) in members {
                        let repeated = format!("\"{key}\":{member}");
                        let spelt = repeat_member_in(&example, &path, &repeated);
                        if decode_line(spelt.as_bytes()).is_ok() {
                            accepted.push(format!("example {position} {path}/{key}"));
                        }
                        pending.push((format!("{path}/{key}"), member));
                    }
                }
                Value::Array(elements) => {
                    for (index, element) in elements.iter().enumerate() {
                        pending.push((format!("{path}/{index}"), element));
                    }
                }
                _ => {}
            }
        }
    }
    assert!(accepted.is_empty(), "repeated keys accepted: {accepted:?}");
}

/// The example written compactly, with one more member appended to the
/// object at `object_path`.
fn repeat_member_in(example: &Value, object_path: &str, extra_member: &str) -> String {
    fn write(node: &Value, path: &str, object_path: &str, extra_member: &str) -> String {
        match node {
            Value::Object(members) => {
                let mut parts: Vec<String> = members
                    .iter()
                    .map(|(key, member)| {
                        format!(
                            "{}:{}",
                            Value::String(key.clone()),
                            write(member, &format!("{path}/{key}"), object_path, extra_member)
                        )
                    })
                    .collect();
                if path == object_path {
                    parts.push(extra_member.to_owned());
                }
                format!("{{{}}}", parts.join(","))
            }
            Value::Array(elements) => {
                let parts: Vec<String> = elements
                    .iter()
                    .enumerate()
                    .map(|(index, element)| {
                        write(
                            element,
                            &format!("{path}/{index}"),
                            object_path,
                            extra_member,
                        )
                    })
                    .collect();
                format!("[{}]", parts.join(","))
            }
            other => other.to_string(),
        }
    }
    write(example, "", object_path, extra_member)
}
