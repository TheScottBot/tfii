//! The rules a protocol schema must meet before anything is generated from it.
//!
//! `typify` enforces string lengths, but not array lengths or integer ranges.
//! Those are enforced by `tfii_protocol::bounded`, whose types the generator
//! substitutes for every integer and array definition. That only works when
//! each integer and array is a named definition, so these rules require it.

use serde_json::Value;

/// The largest integer every JSON implementation reads exactly, including
/// JavaScript's.
pub const LARGEST_EXACT_INTEGER: i64 = 9_007_199_254_740_991;

/// The schema's protocol version, which the generator turns into a constant.
pub const PROTOCOL_VERSION_KEY: &str = "x-tfii-protocol-version";

/// The largest message in bytes, before parsing (WD4, Appendix A).
pub const MAX_MESSAGE_BYTES_KEY: &str = "x-tfii-max-message-bytes";

/// Every way the schema breaks the rules, each naming the place it was found.
#[must_use]
pub fn check(schema: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let version = schema.get(PROTOCOL_VERSION_KEY);
    let has_version = ["major", "minor"].iter().all(|part| {
        version
            .and_then(|value| value.get(part))
            .is_some_and(Value::is_u64)
    });
    if !has_version {
        problems.push(format!(
            "{PROTOCOL_VERSION_KEY} must hold a major and a minor number"
        ));
    }
    if schema
        .get(MAX_MESSAGE_BYTES_KEY)
        .and_then(Value::as_u64)
        .is_none_or(|bytes| bytes == 0)
    {
        problems.push(format!(
            "{MAX_MESSAGE_BYTES_KEY} must be a positive number of bytes"
        ));
    }
    match schema.get("$defs").and_then(Value::as_object) {
        Some(definitions) => {
            for (name, definition) in definitions {
                check_node(
                    definition,
                    &format!("$defs/{name}"),
                    Placement::Definition,
                    &mut problems,
                );
            }
        }
        None => problems.push("the schema needs a $defs object".to_owned()),
    }
    problems
}

/// Where a schema node sits. `typify` names a nested type after its parent and
/// property, and gave every inline `params` object one name, so nested types
/// must be named definitions. An object may also be a direct alternative of a
/// defined `oneOf`, where it becomes an enum variant.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Placement {
    Definition,
    Alternative,
    Nested,
}

fn check_node(node: &Value, path: &str, placement: Placement, problems: &mut Vec<String>) {
    let mut report = |rule: &str| problems.push(format!("{path}: {rule}"));
    if node.get("pattern").is_some() {
        report(
            "pattern is not allowed, because the generated Rust would need a regular expression engine",
        );
    }
    if node.get("$ref").is_some() || node.get("const").is_some() || node.get("enum").is_some() {
        return;
    }
    if let Some(alternatives) = node.get("oneOf").and_then(Value::as_array) {
        if placement != Placement::Definition {
            report("a oneOf must be its own definition in $defs");
        }
        for (index, alternative) in alternatives.iter().enumerate() {
            check_node(
                alternative,
                &format!("{path}/oneOf/{index}"),
                Placement::Alternative,
                problems,
            );
        }
        return;
    }
    let is_definition = placement == Placement::Definition;
    match node.get("type").and_then(Value::as_str) {
        Some("object") if placement == Placement::Nested => {
            report("an object inside another must be its own definition in $defs");
        }
        Some("object") => check_object(node, path, problems),
        Some("string") if node.get("maxLength").and_then(Value::as_u64).is_none() => {
            report("a string needs maxLength");
        }
        Some("integer") => check_integer(node, path, is_definition, problems),
        Some("array") => check_array(node, path, is_definition, problems),
        Some("number") => report("number is not allowed; use a bounded integer"),
        Some("string" | "boolean" | "null") => {}
        _ => report("a value needs a type, a $ref, a const, an enum or a oneOf"),
    }
}

fn check_object(node: &Value, path: &str, problems: &mut Vec<String>) {
    if node.get("additionalProperties") != Some(&Value::Bool(false)) {
        problems.push(format!(
            "{path}: an object must set additionalProperties to false"
        ));
    }
    if let Some(properties) = node.get("properties").and_then(Value::as_object) {
        for (name, property) in properties {
            check_node(
                property,
                &format!("{path}/properties/{name}"),
                Placement::Nested,
                problems,
            );
        }
    }
}

fn check_integer(node: &Value, path: &str, is_definition: bool, problems: &mut Vec<String>) {
    if !is_definition {
        problems.push(format!(
            "{path}: an integer must be its own definition in $defs"
        ));
        return;
    }
    let limit = |key: &str| node.get(key).map(Value::as_i64);
    match (limit("minimum"), limit("maximum")) {
        (Some(Some(minimum)), Some(Some(maximum)))
            if minimum >= -LARGEST_EXACT_INTEGER && maximum <= LARGEST_EXACT_INTEGER => {}
        (Some(_), Some(_)) => problems.push(format!(
            "{path}: integer limits must lie within plus or minus {LARGEST_EXACT_INTEGER}"
        )),
        _ => problems.push(format!("{path}: an integer needs minimum and maximum")),
    }
}

fn check_array(node: &Value, path: &str, is_definition: bool, problems: &mut Vec<String>) {
    if !is_definition {
        problems.push(format!(
            "{path}: an array must be its own definition in $defs"
        ));
        return;
    }
    if node.get("maxItems").and_then(Value::as_u64).is_none() {
        problems.push(format!("{path}: an array needs maxItems"));
    }
    if node
        .get("items")
        .and_then(|items| items.get("$ref"))
        .is_none()
    {
        problems.push(format!(
            "{path}: an array's items must be a $ref to a definition"
        ));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::check;

    fn schema_with(definitions: &Value) -> Value {
        json!({
            "x-tfii-protocol-version": {"major": 0, "minor": 1},
            "x-tfii-max-message-bytes": 1024,
            "$defs": definitions,
        })
    }

    fn problems_mentioning(definitions: &Value, expected: &str) -> bool {
        check(&schema_with(definitions))
            .iter()
            .any(|problem| problem.contains(expected))
    }

    #[test]
    fn the_committed_schema_meets_every_rule() {
        let committed = include_str!("../../../protocol/tfii-protocol.schema.json");
        let schema: Value = serde_json::from_str(committed).expect("the schema is JSON");
        assert_eq!(check(&schema), Vec::<String>::new());
    }

    #[test]
    fn an_object_that_allows_unknown_fields_is_reported() {
        let definitions = json!({"Open": {"type": "object", "properties": {}}});
        assert!(problems_mentioning(
            &definitions,
            "$defs/Open: an object must set additionalProperties to false"
        ));
    }

    #[test]
    fn a_string_without_a_maximum_length_is_reported() {
        let definitions = json!({"Name": {"type": "string"}});
        assert!(problems_mentioning(
            &definitions,
            "$defs/Name: a string needs maxLength"
        ));
    }

    #[test]
    fn constants_enumerations_and_booleans_need_no_bound() {
        let definitions = json!({
            "Tag": {"const": "fixed"},
            "Choice": {"enum": ["one", "two"]},
            "Flag": {"type": "boolean"},
        });
        assert_eq!(check(&schema_with(&definitions)), Vec::<String>::new());
    }

    #[test]
    fn an_integer_inside_an_object_is_reported() {
        let definitions = json!({"Holder": {
            "type": "object",
            "additionalProperties": false,
            "properties": {"count": {"type": "integer", "minimum": 0, "maximum": 5}},
        }});
        assert!(problems_mentioning(
            &definitions,
            "$defs/Holder/properties/count: an integer must be its own definition in $defs"
        ));
    }

    #[test]
    fn an_integer_without_both_limits_is_reported() {
        let definitions = json!({"Count": {"type": "integer", "minimum": 0}});
        assert!(problems_mentioning(
            &definitions,
            "$defs/Count: an integer needs minimum and maximum"
        ));
    }

    #[test]
    fn an_integer_beyond_exact_json_range_is_reported() {
        let definitions = json!({"Huge": {"type": "integer", "minimum": 0, "maximum": 9_007_199_254_740_992_u64}});
        assert!(problems_mentioning(
            &definitions,
            "$defs/Huge: integer limits must lie within"
        ));
    }

    #[test]
    fn an_array_inside_an_object_is_reported() {
        let definitions = json!({
            "Name": {"type": "string", "maxLength": 4},
            "Holder": {
                "type": "object",
                "additionalProperties": false,
                "properties": {"names": {"type": "array", "maxItems": 2, "items": {"$ref": "#/$defs/Name"}}},
            },
        });
        assert!(problems_mentioning(
            &definitions,
            "$defs/Holder/properties/names: an array must be its own definition in $defs"
        ));
    }

    #[test]
    fn an_array_without_a_maximum_or_named_items_is_reported() {
        let definitions = json!({
            "Unbounded": {"type": "array", "items": {"$ref": "#/$defs/Flag"}},
            "Inline": {"type": "array", "maxItems": 2, "items": {"type": "boolean"}},
            "Flag": {"type": "boolean"},
        });
        assert!(problems_mentioning(
            &definitions,
            "$defs/Unbounded: an array needs maxItems"
        ));
        assert!(problems_mentioning(
            &definitions,
            "$defs/Inline: an array's items must be a $ref"
        ));
    }

    #[test]
    fn an_object_or_choice_inside_an_object_is_reported() {
        let definitions = json!({
            "Flag": {"type": "boolean"},
            "Holder": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "inner": {"type": "object", "additionalProperties": false, "properties": {}},
                    "either": {"oneOf": [{"$ref": "#/$defs/Flag"}, {"type": "null"}]},
                },
            },
        });
        assert!(problems_mentioning(
            &definitions,
            "$defs/Holder/properties/inner: an object inside another must be its own definition in $defs"
        ));
        assert!(problems_mentioning(
            &definitions,
            "$defs/Holder/properties/either: a oneOf must be its own definition in $defs"
        ));
    }

    #[test]
    fn objects_directly_under_a_defined_choice_are_accepted() {
        let definitions = json!({"Choice": {"oneOf": [
            {"type": "object", "additionalProperties": false, "properties": {"tag": {"const": "first"}}},
            {"type": "object", "additionalProperties": false, "properties": {"tag": {"const": "second"}}},
        ]}});
        assert_eq!(check(&schema_with(&definitions)), Vec::<String>::new());
    }

    #[test]
    fn floating_point_numbers_and_patterns_are_reported() {
        let definitions = json!({
            "Ratio": {"type": "number"},
            "Code": {"type": "string", "maxLength": 4, "pattern": "^[a-z]+$"},
        });
        assert!(problems_mentioning(
            &definitions,
            "$defs/Ratio: number is not allowed"
        ));
        assert!(problems_mentioning(
            &definitions,
            "$defs/Code: pattern is not allowed"
        ));
    }

    #[test]
    fn a_schema_without_its_version_or_message_limit_is_reported() {
        let problems = check(&json!({"$defs": {}}));
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("x-tfii-protocol-version"))
        );
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("x-tfii-max-message-bytes"))
        );
    }
}
