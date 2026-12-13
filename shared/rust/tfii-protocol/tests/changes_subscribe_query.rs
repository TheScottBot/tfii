//! A change subscription's optional filter query (section 6, revision 22):
//! accepted as the schema states it, left out when absent, and nothing else
//! accepted beside it.

use serde_json::Value;
use tfii_protocol::codec::{DecodeFailure, ProtocolMessage, decode_line, encode_line};

/// The line decoded as a request and encoded again, as JSON.
fn round_tripped(line: &str) -> Value {
    match decode_line(line.as_bytes()) {
        Ok(decoded @ ProtocolMessage::Request(_)) => {
            serde_json::from_slice(&encode_line(&decoded).expect("a decoded request encodes"))
                .expect("encoding is JSON")
        }
        other => panic!("{line} did not decode as a request: {other:?}"),
    }
}

/// Why the line was refused.
fn refusal_of(line: &str) -> DecodeFailure {
    decode_line(line.as_bytes()).map_or_else(
        |refusal| refusal.failure,
        |decoded| panic!("{line} decoded as {decoded:?}"),
    )
}

#[test]
fn a_subscription_with_a_query_round_trips_with_the_query_as_written() {
    let line = r#"{"jsonrpc":"2.0","id":9,"method":"changes.subscribe","params":{"query":"stopbath kind:browser.tab"}}"#;
    let reencoded = round_tripped(line);
    assert_eq!(
        reencoded,
        serde_json::from_str::<Value>(line).expect("JSON")
    );
}

#[test]
fn a_subscription_without_a_query_writes_no_query_at_all() {
    let line = r#"{"jsonrpc":"2.0","id":9,"method":"changes.subscribe","params":{}}"#;
    assert_eq!(round_tripped(line)["params"], serde_json::json!({}));
}

#[test]
fn a_subscription_refuses_a_null_query_an_overlong_one_and_any_other_key() {
    let overlong = "q".repeat(513);
    for line in [
        r#"{"jsonrpc":"2.0","id":9,"method":"changes.subscribe","params":{"query":null}}"#.to_owned(),
        r#"{"jsonrpc":"2.0","id":9,"method":"changes.subscribe","params":{"query":"a","zz_unknown":1}}"#
            .to_owned(),
        r#"{"jsonrpc":"2.0","id":9,"method":"changes.subscribe","params":{"query":7}}"#.to_owned(),
        format!(
            r#"{{"jsonrpc":"2.0","id":9,"method":"changes.subscribe","params":{{"query":"{overlong}"}}}}"#
        ),
    ] {
        assert_eq!(refusal_of(&line), DecodeFailure::InvalidParams, "{line}");
    }
}
