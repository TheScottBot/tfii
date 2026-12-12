//! The bounded line codec (WD4). A message is one line of JSON-RPC 2.0. Its
//! length is checked before any parsing, and every message is decoded into the
//! generated types, which refuse unknown fields and enforce every bound.

use serde::Deserialize;

use crate::generated::{
    MAX_MESSAGE_BYTES, NOTIFICATION_METHODS, Notification, NullableRequestId, REQUEST_METHODS,
    Request, Response,
};

/// One decoded message.
#[derive(Debug, Clone)]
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
    /// A known method whose message breaks the schema: an unknown or missing
    /// field, or a value out of bounds.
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
    match (shape.method.as_deref(), shape.id.is_some()) {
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
            request_id,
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
            request_id,
            false,
            "neither a method nor a result nor an error".to_owned(),
        )),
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
    let serialised = match message {
        ProtocolMessage::Request(request) => serde_json::to_vec(request),
        ProtocolMessage::Notification(notification) => serde_json::to_vec(notification),
        ProtocolMessage::Response(response) => serde_json::to_vec(response),
    };
    let mut encoded = serialised.unwrap_or_else(|_| {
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
    id: Option<serde_json::Value>,
    method: Option<String>,
    result: Option<serde::de::IgnoredAny>,
    error: Option<serde::de::IgnoredAny>,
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
