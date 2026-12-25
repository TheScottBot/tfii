// The bounded line codec (WD4), the Swift counterpart of tfii_protocol::codec.
// A message is one line of JSON-RPC 2.0. Its length is checked before any
// parsing, and every message is decoded into the generated types, which refuse
// unknown fields and enforce every bound. No protocol type is written here.

import Foundation

/// One decoded message.
public enum ProtocolMessage: Sendable, Hashable {
  case request(Request)
  case notification(Notification)
  case response(Response)
}

/// Why a line was refused, in the terms JSON-RPC 2.0 reports it.
public enum MessageDecodeFailure: Sendable, Hashable {
  /// Longer than `maximumMessageBytes`; refused before parsing.
  case oversized
  /// Not UTF-8 JSON.
  case unparseable
  /// JSON, but not a request, notification or response.
  case invalidRequest
  /// A request or notification whose method the protocol does not have.
  case methodNotFound
  /// A known method whose message breaks the schema: an unknown or missing
  /// field, or a value out of bounds.
  case invalidParams
}

public struct MessageDecodeError: Error, Sendable, Hashable {
  public let failure: MessageDecodeFailure
  /// The request's id when it could be read, so an error response can name it;
  /// otherwise the null id.
  public let requestId: NullableRequestId
  /// True when the line was a notification, which JSON-RPC never answers.
  public let wasNotification: Bool
  public let detail: String
}

public enum MessageEncodeError: Error, Sendable, Hashable {
  /// The encoded message would be longer than `maximumMessageBytes`.
  case oversized(encodedBytes: Int)
}

/// Decodes one line, without its line break.
public func decodeMessageLine(_ line: Data) throws(MessageDecodeError) -> ProtocolMessage {
  func refusal(
    _ failure: MessageDecodeFailure,
    requestId: NullableRequestId = NullableRequestId(nil),
    wasNotification: Bool = false,
    detail: String
  ) -> MessageDecodeError {
    MessageDecodeError(
      failure: failure, requestId: requestId, wasNotification: wasNotification, detail: detail)
  }
  guard line.count <= maximumMessageBytes else {
    throw refusal(
      .oversized, detail: "\(line.count) bytes is over the limit of \(maximumMessageBytes)")
  }
  guard String(validating: line, as: UTF8.self) != nil else {
    throw refusal(.unparseable, detail: "the line is not UTF-8")
  }
  let findings: StrictJsonFindings
  do {
    findings = try scanStrictJson(Array(line))
  } catch {
    switch error {
    case .notJsonText(let explanation):
      throw refusal(.unparseable, detail: explanation)
    case .invalidEnvelope(let explanation):
      throw refusal(.invalidRequest, detail: explanation)
    }
  }
  guard findings.topLevelIsObject else {
    throw refusal(.invalidRequest, detail: "a message is a JSON object")
  }
  let decoder = JSONDecoder()
  let envelope: MessageEnvelope
  do {
    envelope = try decoder.decode(MessageEnvelope.self, from: line)
  } catch {
    throw refusal(.invalidRequest, detail: String(describing: error))
  }
  // The Rust codec cannot read an id written as 1.0 or 1e0, so neither does this.
  let requestId = findings.idIsInexact ? NullableRequestId(nil) : envelope.requestId
  func decodeSchemaChecked<Decoded: Codable>(
    _ decodedType: Decoded.Type, wasNotification: Bool
  ) throws(MessageDecodeError) -> Decoded {
    func schemaRefusal(_ detail: String) -> MessageDecodeError {
      refusal(
        .invalidParams, requestId: requestId, wasNotification: wasNotification, detail: detail)
    }
    if let breach = findings.schemaBreach {
      throw schemaRefusal(breach)
    }
    let decodedMessage: Decoded
    do {
      decodedMessage = try decoder.decode(decodedType, from: line)
    } catch {
      throw schemaRefusal(String(describing: error))
    }
    // JSONDecoder reads null as an absent optional, so a message with a null
    // must encode back to exactly the JSON it came from. A difference is a
    // breach of the schema. Without a null there is none to find: the types
    // refuse every key they do not name and the scan every repeated key and
    // inexact number, so the costliest step of decoding is left out.
    guard !findings.holdsNull || reencodesToTheSameJson(decodedMessage, as: line) else {
      throw schemaRefusal("the message holds a value its types do not keep, such as a null")
    }
    return decodedMessage
  }
  // A null id is valid only in an error response; with a method it is neither
  // a request nor a notification (decided for both codecs).
  if envelope.method != nil && envelope.idIsPresentAndNull {
    throw refusal(.invalidRequest, detail: "a request or notification cannot have a null id")
  }
  switch (envelope.method, envelope.hasId) {
  case (let method?, true) where requestMethods.contains(method):
    return .request(try decodeSchemaChecked(Request.self, wasNotification: false))
  case (let method?, false) where notificationMethods.contains(method):
    return .notification(try decodeSchemaChecked(Notification.self, wasNotification: true))
  case (let method?, let hasId):
    throw refusal(
      .methodNotFound, requestId: requestId, wasNotification: !hasId,
      detail: "the protocol has no method \(method)")
  case (nil, _) where envelope.hasResultOrError:
    return .response(try decodeSchemaChecked(Response.self, wasNotification: false))
  case (nil, _):
    throw refusal(
      .invalidRequest, requestId: requestId,
      detail: "neither a method nor a result nor an error")
  }
}

/// Encodes one message as a line ending in a line break.
public func encodeMessageLine(_ message: ProtocolMessage) throws -> Data {
  // JSONEncoder escapes every line break inside a string, so the only line
  // break in the output is the one appended here.
  let encoder = lineEncoder()
  var encoded: Data
  switch message {
  case .request(let request):
    encoded = try encoder.encode(request)
  case .notification(let notification):
    encoded = try encoder.encode(notification)
  case .response(let response):
    encoded = try encoder.encode(response)
  }
  guard encoded.count <= maximumMessageBytes else {
    throw MessageEncodeError.oversized(encodedBytes: encoded.count)
  }
  encoded.append(UInt8(ascii: "\n"))
  return encoded
}

private func lineEncoder() -> JSONEncoder {
  let encoder = JSONEncoder()
  encoder.outputFormatting = [.withoutEscapingSlashes]
  return encoder
}

/// Compares as parsed JSON values, so key order and spelling do not matter.
private func reencodesToTheSameJson<Decoded: Encodable>(_ decodedMessage: Decoded, as line: Data)
  -> Bool
{
  guard let reencoded = try? lineEncoder().encode(decodedMessage),
    let original = try? JSONSerialization.jsonObject(with: line) as? NSDictionary,
    let roundTripped = try? JSONSerialization.jsonObject(with: reencoded) as? NSDictionary
  else {
    return false
  }
  return original == roundTripped
}

/// Reads only what classifies a line, so a refusal can say which JSON-RPC error
/// it is. Every other field is left to the generated types.
private struct MessageEnvelope: Decodable {
  let method: String?
  /// True when the id is present and not null; a null id reads as absent, as
  /// the Rust codec reads it.
  let hasId: Bool
  let idIsPresentAndNull: Bool
  let requestId: NullableRequestId
  let hasResultOrError: Bool

  private enum EnvelopeKeys: String, CodingKey {
    case id
    case method
    case result
    case error
  }

  init(from decoder: any Decoder) throws {
    let container = try decoder.container(keyedBy: EnvelopeKeys.self)
    method = try container.decodeIfPresent(String.self, forKey: .method)
    let idIsNull = (try? container.decodeNil(forKey: .id)) ?? true
    hasId = container.contains(.id) && !idIsNull
    idIsPresentAndNull = container.contains(.id) && idIsNull
    let readableId = try? container.decode(RequestId.self, forKey: .id)
    requestId = NullableRequestId(readableId)
    // A null result or error reads as absent, as the Rust codec reads it.
    let resultIsNull = (try? container.decodeNil(forKey: .result)) ?? true
    let errorIsNull = (try? container.decodeNil(forKey: .error)) ?? true
    hasResultOrError = !resultIsNull || !errorIsNull
  }
}
