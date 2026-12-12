//! The Swift every generated type relies on, written once at the top of the
//! generated file so the per type code stays short (datum 0.7). It is emitted
//! with the types rather than written by hand beside them, because section 3
//! allows no hand-written cross boundary types.

pub const SWIFT_PRELUDE: &str = r#"
/// Why a value was refused: it lies outside a bound the schema sets.
public struct ProtocolBoundError: Error, Sendable, Hashable, CustomStringConvertible {
  /// The schema definition whose bound was broken.
  public let typeName: String
  public let explanation: String

  public var description: String { "\(typeName): \(explanation)" }
}

/// Any key of a JSON object, so a decoder can list every key present,
/// including the unknown ones it must refuse.
struct ProtocolCodingKey: CodingKey {
  let stringValue: String
  let intValue: Int?

  init(stringValue: String) {
    self.stringValue = stringValue
    self.intValue = nil
  }

  init?(intValue: Int) {
    self.stringValue = String(intValue)
    self.intValue = intValue
  }
}

/// JSON Schema counts a string's length in code points, so this counts Unicode
/// scalars, not the grapheme clusters Swift's `count` gives.
func checkLength(of value: String, minimum: Int, maximum: Int, in typeName: String)
  throws(ProtocolBoundError)
{
  let scalarCount = value.unicodeScalars.count
  guard scalarCount >= minimum, scalarCount <= maximum else {
    throw ProtocolBoundError(
      typeName: typeName,
      explanation: "a length of \(scalarCount) is outside \(minimum) to \(maximum)")
  }
}

func checkRange(of value: Int, minimum: Int, maximum: Int, in typeName: String)
  throws(ProtocolBoundError)
{
  guard value >= minimum, value <= maximum else {
    throw ProtocolBoundError(
      typeName: typeName, explanation: "\(value) is outside \(minimum) to \(maximum)")
  }
}

func checkCount<Element>(of elements: [Element], maximum: Int, in typeName: String)
  throws(ProtocolBoundError)
{
  try checkElementCount(elements.count, maximum: maximum, in: typeName)
}

func checkElementCount(_ elementCount: Int, maximum: Int, in typeName: String)
  throws(ProtocolBoundError)
{
  guard elementCount <= maximum else {
    throw ProtocolBoundError(
      typeName: typeName, explanation: "\(elementCount) elements is over the maximum of \(maximum)")
  }
}

/// Decodes a single value and checks it with the bounded type's own throwing
/// initialiser, so decoding and construction in code share one check.
func decodeBounded<Decoded: Decodable, Bounded>(
  from decoder: any Decoder,
  as decodedType: Decoded.Type,
  validate: (Decoded) throws(ProtocolBoundError) -> Bounded
) throws -> Bounded {
  let container = try decoder.singleValueContainer()
  let decoded = try container.decode(decodedType)
  do {
    return try validate(decoded)
  } catch {
    throw DecodingError.dataCorruptedError(in: container, debugDescription: error.description)
  }
}

/// Refuses an over long list from its element count, before any element is
/// decoded.
func decodeBoundedList<Element: Decodable>(
  from decoder: any Decoder,
  maximumCount: Int,
  in typeName: String
) throws -> [Element] {
  var container = try decoder.unkeyedContainer()
  if let elementCount = container.count, elementCount > maximumCount {
    do {
      try checkElementCount(elementCount, maximum: maximumCount, in: typeName)
    } catch {
      throw DecodingError.dataCorruptedError(in: container, debugDescription: error.description)
    }
  }
  var elements: [Element] = []
  while !container.isAtEnd {
    elements.append(try container.decode(Element.self))
  }
  return elements
}

func encodeSingleValue<Value: Encodable>(_ value: Value, to encoder: any Encoder) throws {
  var container = encoder.singleValueContainer()
  try container.encode(value)
}

/// Every object in the protocol refuses keys it does not declare (datum 0.10).
func refuseUnknownKeys<Keys: CodingKey & CaseIterable>(
  in decoder: any Decoder,
  allowed keyType: Keys.Type
) throws {
  try refuseUnknownKeys(in: decoder, allowedNames: Set(keyType.allCases.map(\.stringValue)))
}

func refuseUnknownKeys(in decoder: any Decoder, allowedNames: Set<String>) throws {
  let container = try decoder.container(keyedBy: ProtocolCodingKey.self)
  for key in container.allKeys where !allowedNames.contains(key.stringValue) {
    throw DecodingError.dataCorruptedError(
      forKey: key, in: container, debugDescription: "unknown field \(key.stringValue)")
  }
}

/// The value of the constant that says which alternative of a choice an
/// object is.
func decodeDiscriminator(from decoder: any Decoder, key: String, in typeName: String) throws
  -> String
{
  let container = try decoder.container(keyedBy: ProtocolCodingKey.self)
  let discriminatorKey = ProtocolCodingKey(stringValue: key)
  guard container.contains(discriminatorKey) else {
    throw DecodingError.keyNotFound(
      discriminatorKey,
      DecodingError.Context(
        codingPath: decoder.codingPath, debugDescription: "\(typeName) needs \(key)"))
  }
  return try container.decode(String.self, forKey: discriminatorKey)
}

/// A constant field, such as `jsonrpc`, must hold exactly its schema value.
func checkConstant<Keys: CodingKey>(
  in container: KeyedDecodingContainer<Keys>,
  key: Keys,
  expected: String
) throws {
  let found = try container.decode(String.self, forKey: key)
  guard found == expected else {
    throw DecodingError.dataCorruptedError(
      forKey: key, in: container, debugDescription: "\(key.stringValue) must be \(expected)")
  }
}

func presentKeyNames(in decoder: any Decoder) throws -> Set<String> {
  let container = try decoder.container(keyedBy: ProtocolCodingKey.self)
  return Set(container.allKeys.map(\.stringValue))
}

func unknownAlternative(in decoder: any Decoder, typeName: String) -> DecodingError {
  DecodingError.dataCorrupted(
    DecodingError.Context(
      codingPath: decoder.codingPath, debugDescription: "no alternative of \(typeName) matches"))
}
"#;
