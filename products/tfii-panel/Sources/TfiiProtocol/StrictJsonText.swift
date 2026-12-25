// A strict lexical pass over one line, run before JSONDecoder sees it.
// Foundation's JSONDecoder accepts more than RFC 8259 allows (a byte order
// mark, UTF-16 and UTF-32 text, trailing commas, repeated keys) and reads 1.0,
// 1e2 and -0 as integers, so the panel would accept lines the daemon refuses.
// This pass refuses them in the terms tfii_protocol::codec uses, which follow
// serde_json 1.0.157: grammar errors are parse errors, except where serde_json
// skips a value without checking it, and a breach that only the typed decode
// would notice is left for that stage to report. No protocol type is written
// here.

/// Nesting deeper than this is refused as not JSON, so the recursive scan has
/// a fixed bound on its stack (datum 0.10). It matches the depth Foundation's
/// JSONDecoder itself accepts, and no protocol message nests beyond a dozen.
let maximumNestingDepth = 512

/// Why the strict pass refused a line outright.
enum StrictJsonRefusal: Error {
  /// Not UTF-8 JSON text: JSON-RPC's parse error.
  case notJsonText(String)
  /// JSON whose envelope the Rust codec cannot read: a repeated `id`,
  /// `method`, `result` or `error`, or a `method` that is not a string.
  case invalidEnvelope(String)
}

/// What the strict pass found in a line that is JSON text.
struct StrictJsonFindings {
  var topLevelIsObject = false
  /// The first breach that makes the typed decode fail whatever JSONDecoder
  /// makes of it: a repeated key, a number not written as an integer, a number
  /// too large for any reader, or an unpaired surrogate escape.
  var schemaBreach: String?
  /// True when the top level id is a number not written as an integer, which
  /// the Rust codec cannot read as a request id.
  var idIsInexact = false
  /// True when a null stands anywhere in the line. JSONDecoder reads one as an
  /// absent optional, so the typed decode alone cannot refuse it.
  var holdsNull = false
}

/// The envelope keys the Rust codec reads itself, where a repeat is an invalid
/// request rather than a schema breach.
private let envelopeKeys: Set<[UInt8]> = [
  Array("id".utf8), Array("method".utf8), Array("result".utf8), Array("error".utf8),
]

/// How serde_json treats a value: the Rust envelope parses `id` fully, and
/// skips every other value, checking only its grammar.
private enum ValueReading {
  case skipped
  case parsedForId
}

func scanStrictJson(_ lineBytes: [UInt8]) throws(StrictJsonRefusal) -> StrictJsonFindings {
  var scanner = StrictJsonScanner(lineBytes: lineBytes)
  return try scanner.scanLine()
}

private struct StrictJsonScanner {
  let lineBytes: [UInt8]
  var position = 0
  var findings = StrictJsonFindings()

  init(lineBytes: [UInt8]) {
    self.lineBytes = lineBytes
  }

  mutating func scanLine() throws(StrictJsonRefusal) -> StrictJsonFindings {
    skipWhitespace()
    if peek() == UInt8(ascii: "{") {
      findings.topLevelIsObject = true
      try scanObject(depth: 1, reading: .skipped, isEnvelope: true)
    } else {
      try scanValue(depth: 0, reading: .skipped)
    }
    skipWhitespace()
    guard position == lineBytes.count else {
      throw .notJsonText("text follows the JSON value at byte \(position)")
    }
    return findings
  }

  private func peek() -> UInt8? {
    position < lineBytes.count ? lineBytes[position] : nil
  }

  private mutating func next() throws(StrictJsonRefusal) -> UInt8 {
    guard let current = peek() else {
      throw .notJsonText("the line ends inside a JSON value")
    }
    position += 1
    return current
  }

  private mutating func expect(_ expected: UInt8) throws(StrictJsonRefusal) {
    guard try next() == expected else {
      throw .notJsonText("expected \(Character(Unicode.Scalar(expected))) at byte \(position - 1)")
    }
  }

  /// RFC 8259 whitespace only: no form feed, vertical tab or byte order mark.
  private mutating func skipWhitespace() {
    while let current = peek(),
      current == UInt8(ascii: " ") || current == UInt8(ascii: "\t")
        || current == UInt8(ascii: "\n") || current == UInt8(ascii: "\r")
    {
      position += 1
    }
  }

  private mutating func recordBreach(_ breach: String) {
    if findings.schemaBreach == nil {
      findings.schemaBreach = breach
    }
  }

  private mutating func scanValue(depth: Int, reading: ValueReading) throws(StrictJsonRefusal) {
    guard let current = peek() else {
      throw .notJsonText("the line ends where a JSON value should be")
    }
    switch current {
    case UInt8(ascii: "{"):
      try scanObject(depth: depth + 1, reading: reading, isEnvelope: false)
    case UInt8(ascii: "["):
      try scanArray(depth: depth + 1, reading: reading)
    case UInt8(ascii: "\""):
      _ = try scanString(validatingSurrogates: reading == .parsedForId)
    case UInt8(ascii: "t"):
      try scanLiteral("true")
    case UInt8(ascii: "f"):
      try scanLiteral("false")
    case UInt8(ascii: "n"):
      try scanNull()
    case UInt8(ascii: "-"), UInt8(ascii: "0")...UInt8(ascii: "9"):
      try scanNumber(rangeIsParseError: reading == .parsedForId, isId: reading == .parsedForId)
    default:
      throw .notJsonText("no JSON value at byte \(position)")
    }
  }

  private mutating func checkDepth(_ depth: Int) throws(StrictJsonRefusal) {
    guard depth <= maximumNestingDepth else {
      throw .notJsonText("nesting deeper than \(maximumNestingDepth)")
    }
  }

  private mutating func scanObject(depth: Int, reading: ValueReading, isEnvelope: Bool)
    throws(StrictJsonRefusal)
  {
    try checkDepth(depth)
    try expect(UInt8(ascii: "{"))
    skipWhitespace()
    if peek() == UInt8(ascii: "}") {
      position += 1
      return
    }
    var keysSeen: Set<[UInt8]> = []
    while true {
      skipWhitespace()
      guard peek() == UInt8(ascii: "\"") else {
        throw .notJsonText("expected a key at byte \(position)")
      }
      // The Rust envelope matches its own keys as validated strings.
      let key = try scanString(validatingSurrogates: isEnvelope || reading == .parsedForId)
      // serde reports a repeated field when it reads the key, before its value.
      if !keysSeen.insert(key).inserted {
        let keyText = String(decoding: key, as: UTF8.self)
        if isEnvelope && envelopeKeys.contains(key) {
          throw .invalidEnvelope("the key \(keyText) is repeated")
        }
        recordBreach("the key \(keyText) is repeated")
      }
      skipWhitespace()
      try expect(UInt8(ascii: ":"))
      skipWhitespace()
      if isEnvelope && key.elementsEqual("method".utf8) {
        try scanEnvelopeMethod()
      } else if isEnvelope && key.elementsEqual("id".utf8) {
        try scanValue(depth: depth, reading: .parsedForId)
      } else {
        try scanValue(depth: depth, reading: reading)
      }
      skipWhitespace()
      switch try next() {
      case UInt8(ascii: ","):
        continue
      case UInt8(ascii: "}"):
        return
      default:
        throw .notJsonText("expected , or } at byte \(position - 1)")
      }
    }
  }

  private mutating func scanArray(depth: Int, reading: ValueReading) throws(StrictJsonRefusal) {
    try checkDepth(depth)
    try expect(UInt8(ascii: "["))
    skipWhitespace()
    if peek() == UInt8(ascii: "]") {
      position += 1
      return
    }
    while true {
      skipWhitespace()
      try scanValue(depth: depth, reading: reading)
      skipWhitespace()
      switch try next() {
      case UInt8(ascii: ","):
        continue
      case UInt8(ascii: "]"):
        return
      default:
        throw .notJsonText("expected , or ] at byte \(position - 1)")
      }
    }
  }

  /// The Rust envelope reads `method` as an optional string. Any other value
  /// is an invalid request, found when serde_json sees its first byte; a
  /// literal or a number is read in full first, so a malformed one is still
  /// a parse error.
  private mutating func scanEnvelopeMethod() throws(StrictJsonRefusal) {
    guard let current = peek() else {
      throw .notJsonText("the line ends where a JSON value should be")
    }
    switch current {
    case UInt8(ascii: "\""):
      _ = try scanString(validatingSurrogates: true)
      return
    case UInt8(ascii: "n"):
      try scanNull()
      return
    case UInt8(ascii: "t"):
      try scanLiteral("true")
    case UInt8(ascii: "f"):
      try scanLiteral("false")
    case UInt8(ascii: "-"), UInt8(ascii: "0")...UInt8(ascii: "9"):
      try scanNumber(rangeIsParseError: true, isId: false)
    case UInt8(ascii: "["), UInt8(ascii: "{"):
      break
    default:
      throw .notJsonText("no JSON value at byte \(position)")
    }
    throw .invalidEnvelope("method is not a string")
  }

  private mutating func scanNull() throws(StrictJsonRefusal) {
    try scanLiteral("null")
    findings.holdsNull = true
  }

  private mutating func scanLiteral(_ literal: String) throws(StrictJsonRefusal) {
    for expected in literal.utf8 {
      try expect(expected)
    }
  }

  /// Every number in the schema is an integer, so a fraction, an exponent or
  /// negative zero breaks it, as serde_json reads each as a float. A number no
  /// reader holds is a parse error where serde_json parses the value, and a
  /// schema breach where it only skips it.
  private mutating func scanNumber(rangeIsParseError: Bool, isId: Bool)
    throws(StrictJsonRefusal)
  {
    let start = position
    var isWrittenAsInteger = true
    if peek() == UInt8(ascii: "-") {
      position += 1
    }
    switch try next() {
    case UInt8(ascii: "0"):
      if let following = peek(), isDigit(following) {
        throw .notJsonText("a number has a leading zero at byte \(position)")
      }
    case UInt8(ascii: "1")...UInt8(ascii: "9"):
      skipDigits()
    default:
      throw .notJsonText("a number needs a digit at byte \(position - 1)")
    }
    if peek() == UInt8(ascii: ".") {
      position += 1
      isWrittenAsInteger = false
      try requireDigits()
    }
    if peek() == UInt8(ascii: "e") || peek() == UInt8(ascii: "E") {
      position += 1
      isWrittenAsInteger = false
      if peek() == UInt8(ascii: "+") || peek() == UInt8(ascii: "-") {
        position += 1
      }
      try requireDigits()
    }
    let numberText = String(decoding: lineBytes[start..<position], as: UTF8.self)
    if numberText == "-0" {
      isWrittenAsInteger = false
    }
    if !(Double(numberText)?.isFinite ?? false) {
      if rangeIsParseError {
        throw .notJsonText("the number \(numberText) is out of range")
      }
      recordBreach("the number \(numberText) is out of range")
    }
    if !isWrittenAsInteger {
      recordBreach("the number \(numberText) is not written as an integer")
      if isId {
        findings.idIsInexact = true
      }
    }
  }

  private func isDigit(_ candidate: UInt8) -> Bool {
    candidate >= UInt8(ascii: "0") && candidate <= UInt8(ascii: "9")
  }

  private mutating func skipDigits() {
    while let current = peek(), isDigit(current) {
      position += 1
    }
  }

  private mutating func requireDigits() throws(StrictJsonRefusal) {
    guard let current = peek(), isDigit(current) else {
      throw .notJsonText("a number needs a digit at byte \(position)")
    }
    skipDigits()
  }

  /// Scans a string and returns its unescaped UTF-8, so a key spelt with an
  /// escape is still recognised as a repeat. serde_json checks surrogate
  /// escapes only in a string it parses; in one it skips, an unpaired
  /// surrogate is left for the typed decode, which refuses it.
  private mutating func scanString(validatingSurrogates: Bool) throws(StrictJsonRefusal)
    -> [UInt8]
  {
    try expect(UInt8(ascii: "\""))
    // Most strings hold no escape, so what stands before the first one is
    // copied in one piece.
    let start = position
    while let current = peek(), current != UInt8(ascii: "\""), current != UInt8(ascii: "\\"),
      current >= 0x20
    {
      position += 1
    }
    var unescaped = Array(lineBytes[start..<position])
    while true {
      let current = try next()
      switch current {
      case UInt8(ascii: "\""):
        return unescaped
      case UInt8(ascii: "\\"):
        try appendEscape(to: &unescaped, validatingSurrogates: validatingSurrogates)
      case 0x00..<0x20:
        throw .notJsonText("a control character inside a string at byte \(position - 1)")
      default:
        // The line was checked as UTF-8 before this pass.
        unescaped.append(current)
      }
    }
  }

  private mutating func appendEscape(to unescaped: inout [UInt8], validatingSurrogates: Bool)
    throws(StrictJsonRefusal)
  {
    let simpleEscapes: [UInt8: UInt8] = [
      UInt8(ascii: "\""): UInt8(ascii: "\""), UInt8(ascii: "\\"): UInt8(ascii: "\\"),
      UInt8(ascii: "/"): UInt8(ascii: "/"), UInt8(ascii: "b"): 0x08, UInt8(ascii: "f"): 0x0C,
      UInt8(ascii: "n"): 0x0A, UInt8(ascii: "r"): 0x0D, UInt8(ascii: "t"): 0x09,
    ]
    let escapeStart = position - 1
    let escaped = try next()
    if let replacement = simpleEscapes[escaped] {
      unescaped.append(replacement)
      return
    }
    guard escaped == UInt8(ascii: "u") else {
      throw .notJsonText("an invalid escape at byte \(escapeStart)")
    }
    let codeUnit = try hexCodeUnit()
    var scalarValue = UInt32(codeUnit)
    if (0xD800..<0xDC00).contains(codeUnit), let lowUnit = followingLowSurrogate() {
      position += 6
      scalarValue = 0x10000 + ((UInt32(codeUnit) - 0xD800) << 10) + (UInt32(lowUnit) - 0xDC00)
    }
    guard let scalar = Unicode.Scalar(scalarValue) else {
      if validatingSurrogates {
        throw .notJsonText("an unpaired surrogate escape at byte \(escapeStart)")
      }
      recordBreach("an unpaired surrogate escape at byte \(escapeStart)")
      // Kept as its escape text, so two different unpaired escapes stay
      // different keys.
      unescaped.append(contentsOf: lineBytes[escapeStart..<position])
      return
    }
    unescaped.append(contentsOf: Array(String(Character(scalar)).utf8))
  }

  private mutating func hexCodeUnit() throws(StrictJsonRefusal) -> UInt16 {
    guard let codeUnit = hexCodeUnit(at: position) else {
      throw .notJsonText("an invalid hexadecimal escape at byte \(position)")
    }
    position += 4
    return codeUnit
  }

  /// The four hexadecimal digits at `start`, or nil when they are not all
  /// there.
  private func hexCodeUnit(at start: Int) -> UInt16? {
    guard start + 4 <= lineBytes.count else {
      return nil
    }
    var codeUnit: UInt16 = 0
    for digit in lineBytes[start..<start + 4] {
      let digitValue: UInt8
      switch digit {
      case UInt8(ascii: "0")...UInt8(ascii: "9"):
        digitValue = digit - UInt8(ascii: "0")
      case UInt8(ascii: "a")...UInt8(ascii: "f"):
        digitValue = digit - UInt8(ascii: "a") + 10
      case UInt8(ascii: "A")...UInt8(ascii: "F"):
        digitValue = digit - UInt8(ascii: "A") + 10
      default:
        return nil
      }
      codeUnit = codeUnit << 4 | UInt16(digitValue)
    }
    return codeUnit
  }

  /// The low half of a surrogate pair escaped straight after a high half,
  /// without consuming it; anything else is left for the next escape.
  private func followingLowSurrogate() -> UInt16? {
    guard position + 2 <= lineBytes.count, lineBytes[position] == UInt8(ascii: "\\"),
      lineBytes[position + 1] == UInt8(ascii: "u"),
      let lowUnit = hexCodeUnit(at: position + 2), (0xDC00..<0xE000).contains(lowUnit)
    else {
      return nil
    }
    return lowUnit
  }
}
