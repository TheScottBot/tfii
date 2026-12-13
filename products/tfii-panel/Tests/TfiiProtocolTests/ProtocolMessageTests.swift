// The Swift side of the protocol's strictness, matching tfii_protocol::codec's
// tests: every fixture round trips, and every kind of breach is refused.
import Foundation
import XCTest

@testable import TfiiProtocol

final class ProtocolMessageTests: XCTestCase {
  /// The repository root, five levels above this file:
  /// products/tfii-panel/Tests/TfiiProtocolTests/ProtocolMessageTests.swift.
  private static let repositoryRoot: URL = {
    var directory = URL(fileURLWithPath: #filePath)
    for _ in 0..<5 {
      directory.deleteLastPathComponent()
    }
    return directory
  }()

  private static let schemaURL = repositoryRoot.appendingPathComponent(
    "shared/protocol/tfii-protocol.schema.json")

  private static let validMessagesURL = repositoryRoot.appendingPathComponent(
    "shared/protocol/examples/valid-messages.ndjson")

  private func validLines() throws -> [String] {
    let contents = try String(contentsOf: Self.validMessagesURL, encoding: .utf8)
    return contents.split(separator: "\n").map(String.init).filter { line in !line.isEmpty }
  }

  /// Parsed JSON, compared as objects so key order and spacing do not matter.
  private func parsedJSON(_ encoded: Data) throws -> NSDictionary {
    let parsed = try JSONSerialization.jsonObject(with: encoded)
    return try XCTUnwrap(parsed as? NSDictionary, "a message is a JSON object")
  }

  private func decoded(_ line: String) throws -> ProtocolMessage {
    try decodeMessageLine(Data(line.utf8))
  }

  private func refusal(
    of line: String, file: StaticString = #filePath, line lineNumber: UInt = #line
  )
    -> MessageDecodeError?
  {
    do {
      let accepted = try decodeMessageLine(Data(line.utf8))
      XCTFail("\(line) decoded as \(accepted)", file: file, line: lineNumber)
      return nil
    } catch {
      return error
    }
  }

  private func assertRefused(
    _ line: String,
    as expectedFailure: MessageDecodeFailure,
    file: StaticString = #filePath,
    line lineNumber: UInt = #line
  ) {
    let found = refusal(of: line, file: file, line: lineNumber)
    XCTAssertEqual(found?.failure, expectedFailure, line, file: file, line: lineNumber)
  }

  private func helloResult(filterFieldCount: Int) -> String {
    let filterFields = Array(repeating: "\"kind\"", count: filterFieldCount).joined(separator: ",")
    return """
      {"jsonrpc":"2.0","id":1,"result":{"method":"hello","protocol":{"major":0,"minor":1},\
      "session":{"role":"consumer"},"operations":[],"filter_fields":[\(filterFields)],"kinds":[]}}
      """
  }

  private func consumerHello(clientName: String) -> String {
    """
    {"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer",\
    "protocol":{"major":0,"minor":1},"client_name":"\(clientName)"}}
    """
  }

  private func thingsList(limit: Int) -> String {
    #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":\#(limit)}}"#
  }

  func testEveryValidMessageRoundTrips() throws {
    let lines = try validLines()
    XCTAssertFalse(lines.isEmpty)
    for line in lines {
      let message = try decoded(line)
      let encoded = try encodeMessageLine(message)
      XCTAssertEqual(encoded.last, UInt8(ascii: "\n"), line)
      XCTAssertEqual(try parsedJSON(encoded), try parsedJSON(Data(line.utf8)), line)
    }
  }

  func testTheFixturesCoverEveryRequestAndNotificationMethod() throws {
    var requestsSeen: Set<String> = []
    var notificationsSeen: Set<String> = []
    for line in try validLines() {
      switch try decoded(line) {
      case .request:
        requestsSeen.insert(try XCTUnwrap(try parsedJSON(Data(line.utf8))["method"] as? String))
      case .notification:
        notificationsSeen.insert(
          try XCTUnwrap(try parsedJSON(Data(line.utf8))["method"] as? String))
      case .response:
        break
      }
    }
    XCTAssertEqual(requestsSeen, Set(requestMethods))
    XCTAssertEqual(notificationsSeen, Set(notificationMethods))
  }

  func testTheConstantsComeFromTheSchema() throws {
    let schema = try parsedJSON(try Data(contentsOf: Self.schemaURL))
    let version = try XCTUnwrap(schema["x-tfii-protocol-version"] as? NSDictionary)
    XCTAssertEqual(maximumMessageBytes, schema["x-tfii-max-message-bytes"] as? Int)
    XCTAssertEqual(protocolVersion.major.value, version["major"] as? Int)
    XCTAssertEqual(protocolVersion.minor.value, version["minor"] as? Int)
  }

  func testAnUnknownFieldIsRefusedAtTheTopLevelAndInsideParams() {
    assertRefused(
      #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":100},"extra":1}"#,
      as: .invalidParams)
    assertRefused(
      #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":100,"extra":1}}"#,
      as: .invalidParams)
  }

  func testAChangeSubscriptionCarriesAnOptionalQueryAndNothingElse() throws {
    let filtered = try decoded(
      #"{"jsonrpc":"2.0","id":9,"method":"changes.subscribe","params":{"query":"kind:browser.tab"}}"#
    )
    guard case .request(.changesSubscribe(_, let params)) = filtered else {
      return XCTFail("decoded as \(filtered)")
    }
    XCTAssertEqual(params.query?.value, "kind:browser.tab")
    let unfiltered = try decoded(#"{"jsonrpc":"2.0","id":9,"method":"changes.subscribe","params":{}}"#)
    guard case .request(.changesSubscribe(_, let emptyParams)) = unfiltered else {
      return XCTFail("decoded as \(unfiltered)")
    }
    XCTAssertNil(emptyParams.query)
    let encoded = try encodeMessageLine(unfiltered)
    XCTAssertEqual(
      try parsedJSON(encoded)["params"] as? NSDictionary, NSDictionary(),
      "an absent query is left out, never written as null")
    assertRefused(
      #"{"jsonrpc":"2.0","id":9,"method":"changes.subscribe","params":{"query":"a","extra":1}}"#,
      as: .invalidParams)
    assertRefused(
      #"{"jsonrpc":"2.0","id":9,"method":"changes.subscribe","params":{"query":null}}"#,
      as: .invalidParams)
    let pastTheBound = String(repeating: "q", count: 513)
    assertRefused(
      #"{"jsonrpc":"2.0","id":9,"method":"changes.subscribe","params":{"query":"\#(pastTheBound)"}}"#,
      as: .invalidParams)
  }

  func testAnUnknownMethodIsRefusedWithTheRequestId() {
    let found = refusal(of: #"{"jsonrpc":"2.0","id":7,"method":"things.delete","params":{}}"#)
    XCTAssertEqual(found?.failure, .methodNotFound)
    XCTAssertEqual(found?.requestId.value?.value, 7)
    XCTAssertEqual(found?.wasNotification, false)
  }

  func testAnUnknownNotificationMethodIsMarkedAsANotification() {
    let found = refusal(of: #"{"jsonrpc":"2.0","method":"provider.unknown","params":{}}"#)
    XCTAssertEqual(found?.failure, .methodNotFound)
    XCTAssertEqual(found?.wasNotification, true)
  }

  func testAMissingRequiredFieldIsRefused() {
    assertRefused(
      #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{}}"#, as: .invalidParams)
    assertRefused(
      #"{"jsonrpc":"2.0","method":"things.list","params":{"limit":1}}"#,
      as: .methodNotFound)
  }

  func testAStringOutsideItsLengthBoundsIsRefused() throws {
    _ = try decoded(consumerHello(clientName: String(repeating: "a", count: 64)))
    assertRefused(consumerHello(clientName: String(repeating: "a", count: 65)), as: .invalidParams)
    assertRefused(consumerHello(clientName: ""), as: .invalidParams)
  }

  func testAStringIsMeasuredInUnicodeScalarsNotGraphemeClusters() throws {
    // Each "e" with a combining acute accent is one grapheme cluster but two
    // Unicode scalars, and JSON Schema counts code points.
    let accented = "e\u{301}"
    _ = try decoded(consumerHello(clientName: String(repeating: accented, count: 32)))
    assertRefused(
      consumerHello(clientName: String(repeating: accented, count: 33)), as: .invalidParams)
  }

  func testAnIntegerOutsideItsRangeIsRefused() throws {
    _ = try decoded(thingsList(limit: 1))
    _ = try decoded(thingsList(limit: 1000))
    assertRefused(thingsList(limit: 0), as: .invalidParams)
    assertRefused(thingsList(limit: 1001), as: .invalidParams)
  }

  func testAListOverItsMaximumCountIsRefused() throws {
    _ = try decoded(helloResult(filterFieldCount: 16))
    assertRefused(helloResult(filterFieldCount: 17), as: .invalidParams)
  }

  func testAWrongJsonRpcVersionIsRefused() {
    assertRefused(
      #"{"jsonrpc":"1.0","id":2,"method":"things.list","params":{"limit":1}}"#, as: .invalidParams)
    assertRefused(#"{"id":2,"method":"things.list","params":{"limit":1}}"#, as: .invalidParams)
  }

  func testAnUnknownAlternativeOfAChoiceIsRefused() {
    assertRefused(
      #"{"jsonrpc":"2.0","id":5,"result":{"method":"things.focus","outcome":{"result":"exploded"}}}"#,
      as: .invalidParams)
  }

  func testALineOverTheLimitIsRefusedBeforeParsing() {
    let oversized = Data(repeating: UInt8(ascii: "x"), count: maximumMessageBytes + 1)
    XCTAssertThrowsError(try decodeMessageLine(oversized)) { error in
      XCTAssertEqual((error as? MessageDecodeError)?.failure, .oversized)
    }
  }

  func testTextThatIsNotJsonAndJsonThatIsNotAMessageAreToldApart() {
    assertRefused(#"{"jsonrpc":"2.0","#, as: .unparseable)
    assertRefused("[1, 2]", as: .invalidRequest)
    assertRefused(#"{"jsonrpc":"2.0","id":3}"#, as: .invalidRequest)
  }

  func testBoundedValuesAreCheckedWhenBuiltInCode() throws {
    XCTAssertThrowsError(try ClientName(String(repeating: "a", count: 65)))
    XCTAssertThrowsError(try ClientName(""))
    XCTAssertThrowsError(try SearchLimit(0))
    XCTAssertThrowsError(try SearchLimit(201))
    let kind = try FilterField("kind")
    XCTAssertThrowsError(try FilterFieldList(Array(repeating: kind, count: 17)))
    XCTAssertEqual(try FilterFieldList(Array(repeating: kind, count: 16)).elements.count, 16)
  }

  func testAnOptionalFieldThatIsNilIsOmittedWhenEncoded() throws {
    let parameters = ThingsListParams(limit: try ListLimit(10))
    let encoded = try parsedJSON(try JSONEncoder().encode(parameters))
    XCTAssertEqual(encoded, ["limit": 10] as NSDictionary)
  }

  func testAConstantIsWrittenWithItsExactValue() throws {
    let message = ProtocolMessage.request(
      .thingsGet(id: try RequestId(9), params: ThingsGetParams(id: try ThingId("thing"))))
    let encoded = try parsedJSON(try encodeMessageLine(message))
    XCTAssertEqual(encoded["jsonrpc"] as? String, "2.0")
    XCTAssertEqual(encoded["method"] as? String, "things.get")
  }
}

/// The strict text rules Foundation's JSONDecoder does not apply by itself.
/// Each expected failure is the one `tfii_protocol::codec::decode_line` gives,
/// so the panel and the daemon refuse the same lines in the same terms, except
/// where a test says otherwise.
final class StrictJsonTextTests: XCTestCase {
  private let goodbye = #"{"jsonrpc":"2.0","method":"goodbye","params":{}}"#

  private func thingsList(id: String = "2", parameters: String) -> String {
    #"{"jsonrpc":"2.0","id":"# + id + #","method":"things.list","params":"# + parameters + "}"
  }

  private func refusal(of line: Data) -> MessageDecodeError? {
    do {
      _ = try decodeMessageLine(line)
      return nil
    } catch {
      return error
    }
  }

  private func assertRefused(
    _ line: Data,
    as expectedFailure: MessageDecodeFailure,
    _ explanation: String,
    file: StaticString = #filePath,
    line lineNumber: UInt = #line
  ) {
    XCTAssertEqual(
      refusal(of: line)?.failure, expectedFailure, explanation, file: file, line: lineNumber)
  }

  private func assertRefused(
    _ line: String,
    as expectedFailure: MessageDecodeFailure,
    file: StaticString = #filePath,
    line lineNumber: UInt = #line
  ) {
    assertRefused(Data(line.utf8), as: expectedFailure, line, file: file, line: lineNumber)
  }

  func testTextInAnotherEncodingOrWithAByteOrderMarkIsUnparseable() throws {
    let wideEncodings: [String.Encoding] = [
      .utf16LittleEndian, .utf16BigEndian, .utf32LittleEndian,
    ]
    for encoding in wideEncodings {
      assertRefused(
        try XCTUnwrap(goodbye.data(using: encoding)), as: .unparseable, "\(encoding)")
    }
    assertRefused(
      Data([0xEF, 0xBB, 0xBF]) + Data(goodbye.utf8), as: .unparseable, "byte order mark")
    assertRefused(goodbye + "\u{0}", as: .unparseable)
  }

  func testTextThatBreaksTheJsonGrammarIsUnparseableWhereverItSits() {
    assertRefused(String(goodbye.dropLast()) + ",}", as: .unparseable)
    assertRefused(thingsList(parameters: #"{"limit":1,}"#), as: .unparseable)
    assertRefused(thingsList(parameters: #"{"limit":01}"#), as: .unparseable)
    assertRefused(thingsList(parameters: #"{"limit":1,"limit":"\q"}"#), as: .unparseable)
    assertRefused(thingsList(parameters: "{\"limit\":1,\"cursor\":\"a\tb\"}"), as: .unparseable)
    assertRefused(thingsList(id: "1.", parameters: #"{"limit":1}"#), as: .unparseable)
  }

  func testARepeatedKeyIsRefusedAsTheRustEnvelopeOrSchemaRefusesIt() {
    assertRefused(
      #"{"jsonrpc":"2.0","id":1,"id":2,"method":"providers.list","params":{}}"#,
      as: .invalidRequest)
    assertRefused(
      #"{"jsonrpc":"2.0","id":1,"result":{"method":"changes.subscribe"},"result":null}"#,
      as: .invalidRequest)
    assertRefused(thingsList(parameters: #"{"limit":1,"limit":2}"#), as: .invalidParams)
    // The same key spelt once plainly and once with an escape is still repeated.
    assertRefused(thingsList(parameters: #"{"limit":1,"\u006cimit":2}"#), as: .invalidParams)
    assertRefused(
      #"{"jsonrpc":"2.0","jsonrpc":"1.0","id":7,"method":"providers.list","params":{}}"#,
      as: .invalidParams)
  }

  func testAnEnvelopeErrorBeforeASyntaxErrorIsReportedFirstAsRustReportsIt() {
    assertRefused(
      #"{"jsonrpc":"2.0","id":1,"id":2,"method":"providers.list","params":{"a":01}}"#,
      as: .invalidRequest)
    assertRefused(
      #"{"jsonrpc":"2.0","id":1,"method":[01],"params":{}}"#, as: .invalidRequest)
  }

  func testAnIntegerWrittenAnyOtherWayIsOutsideTheSchema() {
    for spelling in ["1.0", "1e2", "1E2", "-0", "10.0e1", "1.0000000000000001"] {
      assertRefused(thingsList(parameters: #"{"limit":"# + spelling + "}"), as: .invalidParams)
    }
  }

  func testAnInexactIdIsNotReportedAsTheRequestId() {
    let found = refusal(of: Data(thingsList(id: "1.0", parameters: #"{"limit":1}"#).utf8))
    XCTAssertEqual(found?.failure, .invalidParams)
    XCTAssertNil(found?.requestId.value)
  }

  func testANumberTooLargeForAnyReaderIsUnparseableOnlyWhereRustParsesIt() {
    assertRefused(thingsList(id: "1e400", parameters: #"{"limit":1}"#), as: .unparseable)
    assertRefused(thingsList(parameters: #"{"limit":1e400}"#), as: .invalidParams)
  }

  func testNullIsRefusedForAnOptionalField() {
    assertRefused(thingsList(parameters: #"{"limit":1,"cursor":null}"#), as: .invalidParams)
    assertRefused(
      #"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"m","data":null}}"#,
      as: .invalidParams)
  }

  // Decided for both codecs: a null id is valid only in an error response. In
  // a request or notification shape it is an envelope error, answered with
  // the null id, never read as a notification and left unanswered.
  func testANullIdWithAMethodIsAnInvalidRequestNotANotification() throws {
    let lines = [
      #"{"jsonrpc":"2.0","id":null,"method":"providers.list","params":{}}"#,
      #"{"jsonrpc":"2.0","id":null,"method":"goodbye","params":{}}"#,
      #"{"jsonrpc":"2.0","id":null,"method":"things.delete","params":{}}"#,
    ]
    for line in lines {
      let found = refusal(of: Data(line.utf8))
      XCTAssertEqual(found?.failure, .invalidRequest, line)
      XCTAssertEqual(found?.wasNotification, false, line)
      XCTAssertNil(found?.requestId.value, line)
    }
    _ = try decodeMessageLine(
      Data(#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"m"}}"#.utf8))
  }

  // The verdicts tfii_protocol::codec's own tests give for the null id and for
  // equivalent spellings, so the two codecs agree line for line.
  func testNullIdsAndEquivalentSpellingsMatchTheRustCodec() throws {
    assertRefused(
      #"{"jsonrpc":"2.0","id":null,"method":"providers.list","params":{}}"#, as: .invalidRequest)
    assertRefused(
      #"{"jsonrpc":"2.0","id":null,"result":{"method":"changes.subscribe"}}"#, as: .invalidParams)
    assertRefused(#"{"jsonrpc":"2.0","error":{"code":-32700,"message":"m"}}"#, as: .invalidParams)
    let spellings = [
      #"{"params":{"limit":100,"cursor":"page-2"},"method":"things.list","id":3,"jsonrpc":"2.0"}"#,
      "{ \"jsonrpc\" : \"2.0\" ,\t\"id\" : 3 , \"method\" : \"things.list\" , \"params\" : { \"limit\" : 100 } }",
      #"{"jsonrpc":"2.0","id":5,"method":"things.get","params":{"id":"café\/\"x\"\n"}}"#,
      #"{"jsonrpc":"2.0","id":9007199254740991,"method":"providers.list","params":{}}"#,
      #"{"jsonrpc":"2.0","id":6,"result":{"outcome":{"detail":"d","reason":"timed_out","result":"failed"},"method":"things.focus"}}"#,
      #"{"error":{"message":"m","code":-32768},"id":null,"jsonrpc":"2.0"}"#,
    ]
    for spelling in spellings {
      XCTAssertNoThrow(try decodeMessageLine(Data(spelling.utf8)), spelling)
    }
  }

  func testANullResultOrErrorIsNoResponse() {
    assertRefused(#"{"jsonrpc":"2.0","id":8,"result":null}"#, as: .invalidRequest)
    assertRefused(#"{"jsonrpc":"2.0","id":8,"error":null}"#, as: .invalidRequest)
  }

  /// A line whose unknown member `zz` nests arrays so the deepest one sits at
  /// `depth`, counting the message object as depth 1.
  private func goodbye(nestedTo depth: Int) -> String {
    let arrayCount = depth - 1
    let nested =
      String(repeating: "[", count: arrayCount) + String(repeating: "]", count: arrayCount)
    return String(goodbye.dropLast()) + #","zz":"# + nested + "}"
  }

  // Not a match with Rust: past the bound Rust still names the unknown member,
  // -32602, where this names a parse error, -32700. Both refuse; the
  // difference is recorded in shared/protocol/README.md.
  func testNestingIsBoundedAtExactlyTheMaximumDepth() {
    XCTAssertEqual(maximumNestingDepth, 512)
    assertRefused(goodbye(nestedTo: maximumNestingDepth), as: .invalidParams)
    assertRefused(goodbye(nestedTo: maximumNestingDepth + 1), as: .unparseable)
  }

  // serde_json checks surrogate escapes in what the Rust envelope parses (the
  // id, the method and the envelope's own keys) and skips them elsewhere,
  // where the typed decode then refuses an unpaired one.
  func testAnUnpairedSurrogateIsAParseErrorOnlyWhereTheRustEnvelopeParsesIt() {
    let unpaired = [#"\uD800"#, #"\uDC00"#, #"\uD800\u0041"#]
    for escape in unpaired {
      assertRefused(
        thingsList(id: #"""# + escape + #"""#, parameters: #"{"limit":1}"#), as: .unparseable)
      assertRefused(
        #"{"jsonrpc":"2.0","id":7,"method":""# + escape + #"","params":{}}"#, as: .unparseable)
      assertRefused(
        #"{""# + escape + #"":1,"jsonrpc":"2.0","id":7,"method":"providers.list","params":{}}"#,
        as: .unparseable)
      assertRefused(
        thingsList(parameters: #"{"limit":1,"cursor":""# + escape + #""}"#), as: .invalidParams)
      assertRefused(
        thingsList(parameters: #"{"limit":1,""# + escape + #"":1}"#), as: .invalidParams)
      assertRefused(
        #"{"jsonrpc":"2.0","id":2,"result":{"method":"things.list","things":[],"next_cursor":""#
          + escape + #""}}"#, as: .invalidParams)
    }
  }

  func testAPairedSurrogateEscapeIsOneCharacterWhereverItSits() throws {
    let pair = #"\uD83D\uDE00"#
    _ = try decodeMessageLine(
      Data(thingsList(parameters: #"{"limit":1,"cursor":""# + pair + #""}"#).utf8))
    // A string id is outside the schema, but the pair itself is read.
    assertRefused(
      thingsList(id: #"""# + pair + #"""#, parameters: #"{"limit":1}"#), as: .invalidParams)
  }
}
