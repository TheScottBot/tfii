//! Building JSON-RPC envelopes from the generated types, and the error codes
//! the protocol README names, held once for the daemon, the client and the
//! doubles (datum 0.7).

use tfii_protocol::codec::{DecodeError, DecodeFailure, ProtocolMessage};
use tfii_protocol::generated::{
    ChangesEventParams, Detail, ErrorCode, ErrorData, ErrorObject, FailureJsonrpc, Notification,
    NotificationJsonrpc, NullableRequestId, RefusalReason, RequestId, Response, ResultBody,
    SuccessJsonrpc,
};

/// A line that is not UTF-8 JSON.
pub const PARSE_ERROR: i64 = -32_700;
/// JSON that is no kind of message, or a line over the limit.
pub const INVALID_REQUEST: i64 = -32_600;
/// A method the protocol does not have.
pub const METHOD_NOT_FOUND: i64 = -32_601;
/// A known method whose message breaks the schema.
pub const INVALID_PARAMS: i64 = -32_602;
/// A refusal, with its `RefusalReason` in `data.reason`.
pub const REFUSAL: i64 = -32_000;

/// The JSON-RPC code for a codec refusal.
#[must_use]
pub const fn code_for_decode_failure(failure: DecodeFailure) -> i64 {
    match failure {
        DecodeFailure::Unparseable => PARSE_ERROR,
        DecodeFailure::Oversized | DecodeFailure::InvalidRequest => INVALID_REQUEST,
        DecodeFailure::MethodNotFound => METHOD_NOT_FOUND,
        DecodeFailure::InvalidParams => INVALID_PARAMS,
    }
}

/// The text of an error message. Every message this crate's callers send is
/// their own short sentence, never peer input, so it fits `Detail`; were one
/// ever too long, a fixed sentence is sent in its place rather than a cut one.
#[must_use]
pub fn detail_text(text: &str) -> Detail {
    Detail::try_from(text).unwrap_or_else(|_| {
        Detail::try_from("the reason is too long to send").unwrap_or_else(|_| {
            unreachable!("a fixed sentence of 30 characters fits the Detail bound")
        })
    })
}

/// An error response.
#[must_use]
pub fn error_response(
    request_id: NullableRequestId,
    code: i64,
    message: &str,
    reason: Option<RefusalReason>,
) -> ProtocolMessage {
    ProtocolMessage::Response(Response::Failure {
        error: ErrorObject {
            code: ErrorCode::new(code).unwrap_or_else(|| {
                unreachable!("every code this crate sends is a JSON-RPC code within the bound")
            }),
            data: reason.map(|reason| ErrorData { reason }),
            message: detail_text(message),
        },
        id: request_id,
        jsonrpc: FailureJsonrpc::X20,
    })
}

/// A refusal of a request: code `-32000` with its reason.
#[must_use]
pub fn refusal_response(
    request_id: RequestId,
    reason: RefusalReason,
    message: &str,
) -> ProtocolMessage {
    error_response(
        NullableRequestId(Some(request_id)),
        REFUSAL,
        message,
        Some(reason),
    )
}

/// The error response for a line the codec refused, or `None` for a
/// notification, which JSON-RPC never answers.
#[must_use]
pub fn decode_failure_response(refusal: &DecodeError) -> Option<ProtocolMessage> {
    if refusal.was_notification {
        return None;
    }
    let reason =
        matches!(refusal.failure, DecodeFailure::Oversized).then_some(RefusalReason::Oversized);
    Some(error_response(
        refusal.request_id.clone(),
        code_for_decode_failure(refusal.failure),
        decode_failure_text(refusal.failure),
        reason,
    ))
}

/// The error response for a line longer than the bound, whose id cannot be
/// read because the line was never kept.
#[must_use]
pub fn oversized_line_response() -> ProtocolMessage {
    error_response(
        NullableRequestId(None),
        INVALID_REQUEST,
        decode_failure_text(DecodeFailure::Oversized),
        Some(RefusalReason::Oversized),
    )
}

/// A fixed sentence per failure. The codec's own detail can quote the peer's
/// text, which is never echoed back or logged (section 21).
const fn decode_failure_text(failure: DecodeFailure) -> &'static str {
    match failure {
        DecodeFailure::Oversized => "the line is longer than the protocol allows",
        DecodeFailure::Unparseable => "the line is not JSON",
        DecodeFailure::InvalidRequest => "the line is not a JSON-RPC message",
        DecodeFailure::MethodNotFound => "the protocol has no such method",
        DecodeFailure::InvalidParams => "the message breaks the protocol schema",
    }
}

/// A successful response.
#[must_use]
pub fn success_response(request_id: RequestId, result: ResultBody) -> ProtocolMessage {
    ProtocolMessage::Response(Response::Success {
        id: request_id,
        jsonrpc: SuccessJsonrpc::X20,
        result,
    })
}

/// A change feed event for a subscriber.
#[must_use]
pub fn changes_event(params: ChangesEventParams) -> ProtocolMessage {
    ProtocolMessage::Notification(Notification::ChangesEvent {
        jsonrpc: NotificationJsonrpc::X20,
        params,
    })
}

#[cfg(test)]
mod tests {
    use tfii_protocol::codec::{DecodeFailure, ProtocolMessage, decode_line, encode_line};
    use tfii_protocol::generated::{RefusalReason, Response};

    use super::{
        INVALID_PARAMS, INVALID_REQUEST, METHOD_NOT_FOUND, PARSE_ERROR, code_for_decode_failure,
        decode_failure_response, oversized_line_response,
    };

    #[test]
    fn each_codec_refusal_has_the_code_the_protocol_readme_names() {
        assert_eq!(
            code_for_decode_failure(DecodeFailure::Unparseable),
            PARSE_ERROR
        );
        assert_eq!(
            code_for_decode_failure(DecodeFailure::Oversized),
            INVALID_REQUEST
        );
        assert_eq!(
            code_for_decode_failure(DecodeFailure::InvalidRequest),
            INVALID_REQUEST
        );
        assert_eq!(
            code_for_decode_failure(DecodeFailure::MethodNotFound),
            METHOD_NOT_FOUND
        );
        assert_eq!(
            code_for_decode_failure(DecodeFailure::InvalidParams),
            INVALID_PARAMS
        );
    }

    #[test]
    fn a_refused_request_is_answered_with_its_id_and_a_refused_notification_is_not() {
        let unknown_method = br#"{"jsonrpc":"2.0","id":41,"method":"things.delete","params":{}}"#;
        let refusal = decode_line(unknown_method).expect_err("no such method");
        let answer = decode_failure_response(&refusal).expect("a request is answered");
        let encoded = String::from_utf8(encode_line(&answer).expect("small")).expect("UTF-8");
        assert!(encoded.contains("\"id\":41"), "{encoded}");
        assert!(encoded.contains("-32601"), "{encoded}");
        let unknown_notification = br#"{"jsonrpc":"2.0","method":"things.deleted","params":{}}"#;
        let refusal = decode_line(unknown_notification).expect_err("no such method");
        assert!(decode_failure_response(&refusal).is_none());
    }

    #[test]
    fn the_answer_never_echoes_the_peers_text() {
        let line = br#"{"jsonrpc":"2.0","id":3,"method":"secret-window-title","params":{}}"#;
        let refusal = decode_line(line).expect_err("no such method");
        let answer = decode_failure_response(&refusal).expect("answered");
        let encoded = String::from_utf8(encode_line(&answer).expect("small")).expect("UTF-8");
        assert!(!encoded.contains("secret-window-title"), "{encoded}");
    }

    #[test]
    fn an_oversized_line_is_answered_with_a_null_id_and_the_oversized_reason() {
        let ProtocolMessage::Response(Response::Failure { error, id, .. }) =
            oversized_line_response()
        else {
            panic!("an error response");
        };
        assert!(id.0.is_none());
        assert_eq!(error.code.get(), INVALID_REQUEST);
        assert!(matches!(
            error.data.map(|error_data| error_data.reason),
            Some(RefusalReason::Oversized)
        ));
    }
}
