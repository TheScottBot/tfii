//! The bounded line codec (WD4). A message is one line of JSON-RPC 2.0. Its
//! length is checked before any parsing, and every message is decoded into the
//! generated types, which refuse unknown fields and enforce every bound.
//!
//! The generated types alone are more lenient than the schema in a few
//! places: serde drops unknown keys beside the tag of a unit alternative,
//! reads a tag written as an integer as the alternative at that index, reads
//! a struct from a list, reads null as an absent optional field, and reads an
//! absent error response id as the null id. So a decoded message is also
//! encoded again and must equal the line it came from, compared as JSON
//! values, which ignore key order and whitespace. The encoding is the schema's
//! canonical form, so any difference is something the types accepted but
//! could not have meant.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::generated::{
    MAX_MESSAGE_BYTES, NOTIFICATION_METHODS, Notification, NullableRequestId, REQUEST_METHODS,
    Request, Response,
};

/// One decoded message. It serialises as the message alone, with no tag of
/// its own, since each kind is already told apart by its fields.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum ProtocolMessage {
    Request(Request),
    Notification(Notification),
    Response(Response),
}

/// Why a line was refused, in the terms JSON-RPC 2.0 reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeFailure {
    /// Longer than `MAX_MESSAGE_BYTES`; refused before parsing.
    Oversized,
    /// Not UTF-8 JSON.
    Unparseable,
    /// JSON, but not a request, notification or response.
    InvalidRequest,
    /// A request or notification whose method the protocol does not have.
    MethodNotFound,
    /// A known method, or a response, whose message breaks the schema: an
    /// unknown or missing field, a value out of bounds, or anything that does
    /// not survive the round trip.
    InvalidParams,
}

#[derive(Debug, Clone)]
pub struct DecodeError {
    pub failure: DecodeFailure,
    /// The request's id when it could be read, so an error response can name
    /// it; otherwise the null id.
    pub request_id: NullableRequestId,
    /// True when the line was a notification, which JSON-RPC never answers.
    pub was_notification: bool,
    pub detail: String,
}

/// Decodes one line, without its line break.
///
/// # Errors
///
/// When the line is oversized, is not JSON, or breaks the schema.
pub fn decode_line(line: &[u8]) -> Result<ProtocolMessage, DecodeError> {
    let refuse = |failure, request_id, was_notification, detail: String| DecodeError {
        failure,
        request_id,
        was_notification,
        detail,
    };
    let null_id = || NullableRequestId(None);
    if line.len() > MAX_MESSAGE_BYTES {
        return Err(refuse(
            DecodeFailure::Oversized,
            null_id(),
            false,
            format!(
                "{} bytes is over the limit of {MAX_MESSAGE_BYTES}",
                line.len()
            ),
        ));
    }
    // serde_json does not check the UTF-8 of text it skips, so the whole line
    // is checked first.
    if let Err(utf8_error) = std::str::from_utf8(line) {
        return Err(refuse(
            DecodeFailure::Unparseable,
            null_id(),
            false,
            utf8_error.to_string(),
        ));
    }
    // A struct also deserializes from a JSON array, so anything but an object
    // is refused here, before the shape is read.
    if line.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
        let failure = match serde_json::from_slice::<serde::de::IgnoredAny>(line) {
            Ok(_) => DecodeFailure::InvalidRequest,
            Err(_) => DecodeFailure::Unparseable,
        };
        return Err(refuse(
            failure,
            null_id(),
            false,
            "a message is a JSON object".to_owned(),
        ));
    }
    let shape: EnvelopeShape = serde_json::from_slice(line).map_err(|parse_error| {
        let failure = match parse_error.classify() {
            serde_json::error::Category::Data => DecodeFailure::InvalidRequest,
            _ => DecodeFailure::Unparseable,
        };
        refuse(failure, null_id(), false, parse_error.to_string())
    })?;
    let request_id = shape
        .id
        .clone()
        .and_then(|id| serde_json::from_value(id).ok())
        .unwrap_or_else(null_id);
    let schema_refusal = |was_notification: bool| {
        let request_id = request_id.clone();
        move |schema_error: serde_json::Error| {
            refuse(
                DecodeFailure::InvalidParams,
                request_id,
                was_notification,
                schema_error.to_string(),
            )
        }
    };
    let decoded = match (shape.method.as_deref(), shape.id.is_some()) {
        // Only an error response may carry the null id. A request with one
        // is answered, so it is not a notification, and refused before its
        // method is looked up, since the envelope is already wrong.
        (Some(_), true) if shape.id == Some(Value::Null) => Err(refuse(
            DecodeFailure::InvalidRequest,
            null_id(),
            false,
            "only an error response may carry the null id".to_owned(),
        )),
        (Some(method), true) if REQUEST_METHODS.contains(&method) => serde_json::from_slice(line)
            .map(ProtocolMessage::Request)
            .map_err(schema_refusal(false)),
        (Some(method), false) if NOTIFICATION_METHODS.contains(&method) => {
            serde_json::from_slice(line)
                .map(ProtocolMessage::Notification)
                .map_err(schema_refusal(true))
        }
        (Some(method), has_id) => Err(refuse(
            DecodeFailure::MethodNotFound,
            request_id.clone(),
            !has_id,
            format!("the protocol has no method {method}"),
        )),
        (None, _) if shape.result.is_some() || shape.error.is_some() => {
            serde_json::from_slice(line)
                .map(ProtocolMessage::Response)
                .map_err(schema_refusal(false))
        }
        (None, _) => Err(refuse(
            DecodeFailure::InvalidRequest,
            request_id.clone(),
            false,
            "neither a method nor a result nor an error".to_owned(),
        )),
    }?;
    // The round trip belongs to the same stage as the generated types: the
    // line is already known to be a request, notification or response, so a
    // difference breaks the schema (-32602), never the envelope (-32600).
    let was_notification = matches!(decoded, ProtocolMessage::Notification(_));
    require_round_trip(line, decoded).map_err(schema_refusal(was_notification))
}

/// The decoded message, when encoding it again gives the line it came from.
fn require_round_trip(
    line: &[u8],
    decoded: ProtocolMessage,
) -> Result<ProtocolMessage, serde_json::Error> {
    let sent: Value = serde_json::from_slice(line)?;
    if serde_json::to_value(&decoded)? == sent {
        Ok(decoded)
    } else {
        Err(serde::de::Error::custom(
            "the message holds a key, a null or a shape the schema does not allow",
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    /// The encoded message would be longer than `MAX_MESSAGE_BYTES`.
    Oversized { encoded_bytes: usize },
}

/// Encodes one message as a line ending in a line break.
///
/// # Errors
///
/// When the encoded message would be oversized.
pub fn encode_line(message: &ProtocolMessage) -> Result<Vec<u8>, EncodeError> {
    // The generated types serialise only valid JSON, and compact JSON escapes
    // every line break inside a string, so the only failure is size.
    let mut encoded = serde_json::to_vec(message).unwrap_or_else(|_| {
        unreachable!("the generated types hold only strings, integers, booleans and nulls")
    });
    if encoded.len() > MAX_MESSAGE_BYTES {
        return Err(EncodeError::Oversized {
            encoded_bytes: encoded.len(),
        });
    }
    encoded.push(b'\n');
    Ok(encoded)
}

/// Reads only what classifies a line, so a refusal can say which JSON-RPC
/// error it is. Any other field is left to the generated types.
#[derive(Deserialize)]
struct EnvelopeShape {
    /// `None` only when the key is absent: a present null is kept as
    /// `Value::Null`, because a null id and no id mean different things.
    #[serde(default, deserialize_with = "present_value")]
    id: Option<Value>,
    method: Option<String>,
    result: Option<serde::de::IgnoredAny>,
    error: Option<serde::de::IgnoredAny>,
}

/// Reads a present key's value, null included. serde reads a null `Option`
/// as `None`, which would make a present null id look absent.
fn present_value<'de, ValueReader: serde::Deserializer<'de>>(
    reader: ValueReader,
) -> Result<Option<Value>, ValueReader::Error> {
    Value::deserialize(reader).map(Some)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{DecodeFailure, ProtocolMessage, decode_line, encode_line};
    use crate::generated::{MAX_MESSAGE_BYTES, NOTIFICATION_METHODS, REQUEST_METHODS};

    const VALID_MESSAGES: &str = include_str!("../../../protocol/examples/valid-messages.ndjson");

    fn valid_lines() -> impl Iterator<Item = &'static str> {
        VALID_MESSAGES.lines().filter(|line| !line.is_empty())
    }

    fn failure_of(line: &str) -> DecodeFailure {
        match decode_line(line.as_bytes()) {
            Ok(decoded) => panic!("{line} decoded as {decoded:?}"),
            Err(refusal) => refusal.failure,
        }
    }

    #[test]
    fn every_valid_message_round_trips() {
        for line in valid_lines() {
            let decoded = decode_line(line.as_bytes())
                .unwrap_or_else(|refusal| panic!("{line} was refused: {refusal:?}"));
            let encoded = encode_line(&decoded).expect("a decoded message encodes");
            let original: Value = serde_json::from_str(line).expect("fixtures are JSON");
            let reencoded: Value = serde_json::from_slice(&encoded).expect("encoding is JSON");
            assert_eq!(reencoded, original, "{line}");
        }
    }

    #[test]
    fn the_fixtures_cover_every_method_and_both_kinds_of_response() {
        let fixtures: Vec<Value> = valid_lines()
            .map(|line| serde_json::from_str(line).expect("JSON"))
            .collect();
        let methods_with = |key: &str, has_id: bool| -> Vec<String> {
            fixtures
                .iter()
                .filter(|fixture| fixture.get("id").is_some() == has_id)
                .filter_map(|fixture| fixture.pointer(key).and_then(Value::as_str))
                .map(str::to_owned)
                .collect()
        };
        let requests = methods_with("/method", true);
        let notifications = methods_with("/method", false);
        let results = methods_with("/result/method", true);
        for method in REQUEST_METHODS {
            assert!(
                requests.iter().any(|seen| seen == method),
                "no request fixture for {method}"
            );
            assert!(
                results.iter().any(|seen| seen == method),
                "no result fixture for {method}"
            );
        }
        for method in NOTIFICATION_METHODS {
            assert!(
                notifications.iter().any(|seen| seen == method),
                "no fixture for {method}"
            );
        }
        assert!(
            fixtures
                .iter()
                .any(|fixture| fixture.get("error").is_some())
        );
    }

    #[test]
    fn decoded_messages_are_the_right_kind() {
        let request = r#"{"jsonrpc":"2.0","id":2,"method":"providers.list","params":{}}"#;
        let notification = r#"{"jsonrpc":"2.0","method":"goodbye","params":{}}"#;
        let response = r#"{"jsonrpc":"2.0","id":8,"result":{"method":"changes.subscribe"}}"#;
        assert!(matches!(
            decode_line(request.as_bytes()),
            Ok(ProtocolMessage::Request(_))
        ));
        assert!(matches!(
            decode_line(notification.as_bytes()),
            Ok(ProtocolMessage::Notification(_))
        ));
        assert!(matches!(
            decode_line(response.as_bytes()),
            Ok(ProtocolMessage::Response(_))
        ));
    }

    /// A fuzz run in miniature that needs no nightly toolchain: every fixture
    /// cut short at each byte, and with each byte changed, never panics, and
    /// whatever still decodes encodes again.
    #[test]
    fn truncated_and_corrupted_fixtures_never_panic() {
        // Under Miri a run is far slower, so it visits fewer positions.
        let stride = if cfg!(miri) { 97 } else { 1 };
        for line in valid_lines() {
            let bytes = line.as_bytes();
            for position in (0..bytes.len()).step_by(stride) {
                let mut corrupted = bytes.to_vec();
                corrupted[position] ^= 0x5a;
                for candidate in [&bytes[..position], corrupted.as_slice()] {
                    if let Ok(decoded) = decode_line(candidate) {
                        assert!(encode_line(&decoded).is_ok());
                    }
                }
            }
        }
    }

    #[test]
    #[cfg_attr(miri, ignore = "a size limit, not memory safety; too slow under Miri")]
    fn a_line_over_the_limit_is_refused_before_parsing() {
        let oversized = " ".repeat(MAX_MESSAGE_BYTES + 1);
        assert_eq!(failure_of(&oversized), DecodeFailure::Oversized);
    }

    #[test]
    #[cfg_attr(miri, ignore = "a size limit, not memory safety; too slow under Miri")]
    fn a_line_exactly_at_the_limit_is_parsed() {
        let message = r#"{"jsonrpc":"2.0","method":"goodbye","params":{}}"#;
        let padded = format!("{message}{}", " ".repeat(MAX_MESSAGE_BYTES - message.len()));
        assert_eq!(padded.len(), MAX_MESSAGE_BYTES);
        assert!(decode_line(padded.as_bytes()).is_ok());
    }

    #[test]
    fn text_that_is_not_json_or_not_utf8_is_unparseable() {
        assert_eq!(failure_of("not json"), DecodeFailure::Unparseable);
        let not_utf8 = decode_line(&[b'"', 0xff, b'"']).expect_err("refused");
        assert_eq!(not_utf8.failure, DecodeFailure::Unparseable);
    }

    #[test]
    fn json_that_is_no_kind_of_message_is_an_invalid_request() {
        assert_eq!(failure_of("[1,2]"), DecodeFailure::InvalidRequest);
        assert_eq!(
            failure_of(r#"{"jsonrpc":"2.0","id":1}"#),
            DecodeFailure::InvalidRequest
        );
    }

    #[test]
    fn unknown_methods_are_refused_and_keep_the_request_id() {
        let refusal =
            decode_line(br#"{"jsonrpc":"2.0","id":41,"method":"things.delete","params":{}}"#)
                .expect_err("refused");
        assert_eq!(refusal.failure, DecodeFailure::MethodNotFound);
        assert_eq!(
            serde_json::to_value(&refusal.request_id).ok(),
            Some(json!(41))
        );
        assert!(!refusal.was_notification);
        let notification = decode_line(br#"{"jsonrpc":"2.0","method":"run.command","params":{}}"#)
            .expect_err("refused");
        assert_eq!(notification.failure, DecodeFailure::MethodNotFound);
        assert!(notification.was_notification);
    }

    #[test]
    fn unknown_fields_are_refused_at_every_level() {
        let in_params =
            r#"{"jsonrpc":"2.0","id":1,"method":"things.get","params":{"id":"x","extra":1}}"#;
        let in_envelope =
            r#"{"jsonrpc":"2.0","id":1,"method":"things.get","params":{"id":"x"},"extra":1}"#;
        let in_thing = r#"{"jsonrpc":"2.0","id":1,"result":{"method":"things.get","thing":{"id":"x","provider":"p","details":{"title":"t","kind":"k","application":{"bundle_identifier":"b","display_name":"d"},"focusable":{"state":"focusable"},"colour":"pink"}}}}"#;
        assert_eq!(failure_of(in_params), DecodeFailure::InvalidParams);
        assert_eq!(failure_of(in_envelope), DecodeFailure::InvalidParams);
        assert_eq!(failure_of(in_thing), DecodeFailure::InvalidParams);
    }

    #[test]
    fn missing_required_fields_are_refused() {
        let without_query =
            r#"{"jsonrpc":"2.0","id":1,"method":"things.search","params":{"limit":5}}"#;
        let without_params = r#"{"jsonrpc":"2.0","id":1,"method":"things.search"}"#;
        assert_eq!(failure_of(without_query), DecodeFailure::InvalidParams);
        assert_eq!(failure_of(without_params), DecodeFailure::InvalidParams);
    }

    #[test]
    fn values_out_of_bounds_are_refused() {
        let limit = r#"{"jsonrpc":"2.0","id":1,"method":"things.search","params":{"query":"a","limit":201}}"#;
        let long_query = format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"things.search","params":{{"query":"{}","limit":5}}}}"#,
            "q".repeat(513)
        );
        let negative_id = r#"{"jsonrpc":"2.0","id":-1,"method":"providers.list","params":{}}"#;
        assert_eq!(failure_of(limit), DecodeFailure::InvalidParams);
        assert_eq!(failure_of(&long_query), DecodeFailure::InvalidParams);
        assert_eq!(failure_of(negative_id), DecodeFailure::InvalidParams);
    }

    #[test]
    fn a_different_json_rpc_version_is_refused() {
        let line = r#"{"jsonrpc":"1.0","id":1,"method":"providers.list","params":{}}"#;
        assert_eq!(failure_of(line), DecodeFailure::InvalidParams);
    }

    #[test]
    fn duplicate_keys_are_refused() {
        let line = r#"{"jsonrpc":"2.0","id":1,"id":2,"method":"providers.list","params":{}}"#;
        assert!(decode_line(line.as_bytes()).is_err());
    }

    /// Lines the generated types read but the schema forbids, found by the
    /// independent parity test (T3). Each decoded, and re-encoded as something
    /// other than what was sent.
    const LINES_THE_TYPES_ALONE_ACCEPT: [(&str, &str); 17] = [
        (
            "focusable with an unknown key",
            r#"{"jsonrpc":"2.0","id":1,"result":{"method":"things.get","thing":{"id":"x","provider":"p","details":{"title":"t","kind":"k","application":{"bundle_identifier":"b","display_name":"d"},"focusable":{"state":"focusable","zz_unknown":1}}}}}"#,
        ),
        (
            "not_focusable with an unknown key",
            r#"{"jsonrpc":"2.0","id":1,"result":{"method":"things.get","thing":{"id":"x","provider":"p","details":{"title":"t","kind":"k","application":{"bundle_identifier":"b","display_name":"d"},"focusable":{"state":"not_focusable","reason":"other","zz_unknown":1}}}}}"#,
        ),
        (
            "focusable with a null reason",
            r#"{"jsonrpc":"2.0","id":1,"result":{"method":"things.get","thing":{"id":"x","provider":"p","details":{"title":"t","kind":"k","application":{"bundle_identifier":"b","display_name":"d"},"focusable":{"state":"focusable","reason":null}}}}}"#,
        ),
        (
            "focused with a reason",
            r#"{"jsonrpc":"2.0","id":6,"result":{"method":"things.focus","outcome":{"result":"focused","reason":"timed_out"}}}"#,
        ),
        (
            "focused with an unknown key",
            r#"{"jsonrpc":"2.0","id":6,"result":{"method":"things.focus","outcome":{"result":"focused","extra":1}}}"#,
        ),
        (
            "not_found with a detail",
            r#"{"jsonrpc":"2.0","id":6,"result":{"method":"things.focus","outcome":{"result":"not_found","detail":"x"}}}"#,
        ),
        (
            "an integer tag",
            r#"{"jsonrpc":"2.0","id":6,"result":{"method":"things.focus","outcome":{"result":0}}}"#,
        ),
        (
            "an integer tag for the provider",
            r#"{"jsonrpc":"2.0","id":9,"result":{"method":"provider.focus","outcome":{"result":1}}}"#,
        ),
        (
            "healthy with a reason",
            r#"{"jsonrpc":"2.0","method":"provider.status","params":{"status":{"state":"healthy","reason":"other"}}}"#,
        ),
        (
            "changes.subscribe result with an unknown key",
            r#"{"jsonrpc":"2.0","id":8,"result":{"method":"changes.subscribe","zz_unknown":1}}"#,
        ),
        (
            "changes.subscribe result with things",
            r#"{"jsonrpc":"2.0","id":8,"result":{"method":"changes.subscribe","things":[]}}"#,
        ),
        (
            "empty params as a list",
            r#"{"jsonrpc":"2.0","id":7,"method":"providers.list","params":[]}"#,
        ),
        (
            "empty params as a list in a notification",
            r#"{"jsonrpc":"2.0","method":"goodbye","params":[]}"#,
        ),
        (
            "an error response without an id",
            r#"{"jsonrpc":"2.0","error":{"code":-32700,"message":"m"}}"#,
        ),
        (
            "a consumer session with an unknown key",
            r#"{"jsonrpc":"2.0","id":1,"result":{"method":"hello","protocol":{"major":0,"minor":1},"session":{"role":"consumer","zz_unknown":1},"operations":[],"filter_fields":[],"kinds":[]}}"#,
        ),
        (
            "a null optional cursor",
            r#"{"jsonrpc":"2.0","id":3,"method":"things.list","params":{"limit":100,"cursor":null}}"#,
        ),
        (
            "a null optional error data",
            r#"{"jsonrpc":"2.0","id":10,"error":{"code":-32601,"message":"m","data":null}}"#,
        ),
    ];

    #[test]
    fn lines_the_schema_forbids_are_refused_as_invalid_params() {
        let wrong_verdicts: Vec<String> = LINES_THE_TYPES_ALONE_ACCEPT
            .iter()
            .filter_map(|(name, line)| match decode_line(line.as_bytes()) {
                Err(refusal) if refusal.failure == DecodeFailure::InvalidParams => None,
                Err(refusal) => Some(format!("{name}: {:?}", refusal.failure)),
                Ok(_) => Some(format!("{name}: accepted")),
            })
            .collect();
        assert!(wrong_verdicts.is_empty(), "{wrong_verdicts:#?}");
    }

    #[test]
    fn a_round_trip_refusal_keeps_the_request_id_and_the_notification_flag() {
        let request =
            decode_line(br#"{"jsonrpc":"2.0","id":7,"method":"providers.list","params":[]}"#)
                .expect_err("refused");
        assert_eq!(
            serde_json::to_value(&request.request_id).ok(),
            Some(json!(7))
        );
        assert!(!request.was_notification);
        let notification = decode_line(br#"{"jsonrpc":"2.0","method":"goodbye","params":[]}"#)
            .expect_err("refused");
        assert!(notification.was_notification);
    }

    /// Every member and list element of every example, one at a time,
    /// replaced with null.
    fn lines_with_one_null(example: &Value) -> Vec<(String, Value)> {
        fn visit(node: &Value, path: &str, root: &Value, found: &mut Vec<(String, Value)>) {
            let children: Vec<(String, &Value)> = match node {
                Value::Object(members) => members
                    .iter()
                    .map(|(key, child)| (format!("{path}/{key}"), child))
                    .collect(),
                Value::Array(elements) => elements
                    .iter()
                    .enumerate()
                    .map(|(position, child)| (format!("{path}/{position}"), child))
                    .collect(),
                _ => Vec::new(),
            };
            for (child_path, child) in children {
                let mut mutated = root.clone();
                if let Some(slot) = mutated.pointer_mut(&child_path) {
                    *slot = Value::Null;
                }
                found.push((child_path.clone(), mutated));
                visit(child, &child_path, root, found);
            }
        }
        let mut found = Vec::new();
        visit(example, "", example, &mut found);
        found
    }

    /// The schema allows null only for the id of an error response, where it
    /// means the request's id could not be read.
    #[test]
    fn null_is_refused_wherever_the_schema_does_not_allow_it() {
        // Under Miri a run is far slower, so it visits fewer paths.
        let stride = if cfg!(miri) { 13 } else { 1 };
        let mut accepted = Vec::new();
        for (position, line) in valid_lines().enumerate() {
            let example: Value = serde_json::from_str(line).expect("fixtures are JSON");
            for (path, mutated) in lines_with_one_null(&example).into_iter().step_by(stride) {
                if path == "/id" && example.get("error").is_some() {
                    continue;
                }
                let mutated_line = serde_json::to_vec(&mutated).expect("JSON encodes");
                if decode_line(&mutated_line).is_ok() {
                    accepted.push(format!("example {position} {path}"));
                }
            }
        }
        assert!(
            accepted.is_empty(),
            "{} nulls accepted: {accepted:?}",
            accepted.len()
        );
    }

    #[test]
    fn a_null_id_is_accepted_only_in_an_error_response() {
        let error = r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"m"}}"#;
        let success = r#"{"jsonrpc":"2.0","id":null,"result":{"method":"changes.subscribe"}}"#;
        assert!(decode_line(error.as_bytes()).is_ok());
        assert!(decode_line(success.as_bytes()).is_err());
    }

    /// A null id says the sender could not read a request's id, which only an
    /// error response can say. In a request it is neither an absent id, which
    /// would make the line a notification left unanswered, nor an unknown
    /// method: it is an envelope that is no kind of message.
    #[test]
    fn a_request_with_a_null_id_is_an_invalid_request_not_an_unknown_method_or_a_notification() {
        let lines = [
            r#"{"jsonrpc":"2.0","id":null,"method":"providers.list","params":{}}"#,
            r#"{"jsonrpc":"2.0","id":null,"method":"goodbye","params":{}}"#,
            r#"{"jsonrpc":"2.0","id":null,"method":"things.delete","params":{}}"#,
        ];
        for line in lines {
            let refusal = decode_line(line.as_bytes()).expect_err("refused");
            assert_eq!(refusal.failure, DecodeFailure::InvalidRequest, "{line}");
            assert!(!refusal.was_notification, "{line}");
            assert_eq!(
                serde_json::to_value(&refusal.request_id).ok(),
                Some(Value::Null),
                "{line}"
            );
        }
    }

    /// The round trip compares JSON values, so key order, whitespace, string
    /// escapes and the largest id never cause a refusal.
    #[test]
    fn equivalent_spellings_of_a_valid_message_still_decode() {
        let spellings = [
            r#"{"params":{"limit":100,"cursor":"page-2"},"method":"things.list","id":3,"jsonrpc":"2.0"}"#,
            "{ \"jsonrpc\" : \"2.0\" ,\t\"id\" : 3 , \"method\" : \"things.list\" , \"params\" : { \"limit\" : 100 } }",
            r#"{"jsonrpc":"2.0","id":5,"method":"things.get","params":{"id":"café\/\"x\"\n"}}"#,
            r#"{"jsonrpc":"2.0","id":9007199254740991,"method":"providers.list","params":{}}"#,
            r#"{"jsonrpc":"2.0","id":6,"result":{"outcome":{"detail":"d","reason":"timed_out","result":"failed"},"method":"things.focus"}}"#,
            r#"{"error":{"message":"m","code":-32768},"id":null,"jsonrpc":"2.0"}"#,
        ];
        for line in spellings {
            assert!(
                decode_line(line.as_bytes()).is_ok(),
                "{line}: {:?}",
                decode_line(line.as_bytes()).err()
            );
        }
    }

    #[test]
    fn an_encoded_message_is_one_line_ending_in_a_line_break() {
        let decoded =
            decode_line(br#"{"jsonrpc":"2.0","method":"goodbye","params":{}}"#).expect("valid");
        let encoded = encode_line(&decoded).expect("encodes");
        assert_eq!(encoded.last(), Some(&b'\n'));
        let (_, before_the_end) = encoded.split_last().expect("not empty");
        assert!(!before_the_end.contains(&b'\n'));
    }

    #[test]
    #[cfg_attr(miri, ignore = "a size limit, not memory safety; too slow under Miri")]
    fn a_message_too_large_to_send_is_refused_when_encoding() {
        let large_value = "v".repeat(4096);
        let metadata: Vec<Value> = (0..32)
            .map(|index| json!({"name": format!("m{index}"), "value": large_value, "searchable": false}))
            .collect();
        let thing = json!({"local_id": "x", "details": {"title": "t", "kind": "k",
            "application": {"bundle_identifier": "b", "display_name": "d"},
            "focusable": {"state": "focusable"}, "metadata": metadata}});
        let things: Vec<Value> = std::iter::repeat_n(thing, 40).collect();
        let notification = json!({"jsonrpc": "2.0", "method": "provider.snapshot",
            "params": {"part": 0, "last": true, "things": things}});
        let message = ProtocolMessage::Notification(
            serde_json::from_value(notification).expect("every value is within its bounds"),
        );
        assert!(encode_line(&message).is_err());
    }
}
