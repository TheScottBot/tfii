// Lines on which the Swift codec and the Rust codec disagree, or on which
// both break the schema. Each test asserts what the schema and the Rust codec
// require, so a failing test here is a finding of test-T3 (12 December 2026),
// not a broken test. The Rust verdicts were recorded as in
// IndependentRustParityTests. All eight failed on the first pass and pass
// since the rework that added StrictJsonText.swift; they now keep those
// findings fixed. Since item T16 the Rust codec refuses finding 7's lines too.
import Foundation
import XCTest

@testable import TfiiProtocol

final class IndependentFindingTests: XCTestCase {
  private typealias Template = ProbeTemplate

  // Finding 1 (breaks the protocol README and D1): "A line must be UTF-8".
  // The codec checks the bytes are valid UTF-8, but text that is all ASCII
  // in UTF-16 or UTF-32 is also valid UTF-8, since its zero bytes are NUL
  // characters, and JSONDecoder then detects the wider encoding and decodes
  // it. Rust refuses each as not JSON.
  func testALineInUtf16OrUtf32IsRefusedAsNotUtf8Json() throws {
    let goodbye = Template.goodbye
    let utf32LittleEndian = try XCTUnwrap(goodbye.data(using: .utf32LittleEndian))
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "UTF-16LE no BOM", try XCTUnwrap(goodbye.data(using: .utf16LittleEndian)),
        rust: .refused(.unparseable)),
      ProbeCase(
        "UTF-16BE no BOM", try XCTUnwrap(goodbye.data(using: .utf16BigEndian)),
        rust: .refused(.unparseable)),
      ProbeCase("UTF-32LE no BOM", utf32LittleEndian, rust: .refused(.unparseable)),
    ])
  }

  // Finding 2 (D1): a UTF-8 byte order mark before the object is skipped by
  // JSONDecoder and the line accepted; Rust refuses it as not JSON. RFC 8259
  // says senders must not add one, and the README says a line is one JSON
  // object.
  func testAByteOrderMarkBeforeTheObjectIsRefused() {
    let byteOrderMark = Data([0xEF, 0xBB, 0xBF])
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "BOM then object", byteOrderMark + Data(Template.goodbye.utf8), rust: .refused(.unparseable)
      ),
      ProbeCase(
        "BOM then space then object", byteOrderMark + Data((" " + Template.goodbye).utf8),
        rust: .refused(.unparseable)),
    ])
  }

  // Finding 3 (breaks the README, datum 0.10 and D1): JSONDecoder accepts
  // text that is not JSON. A trailing comma in an object or a list is
  // accepted, and so is any malformed value under a repeated key, because
  // the decoder reads only the first occurrence and never checks the rest.
  // Rust refuses every one as not JSON.
  func testTextThatIsNotJsonIsNeverAccepted() {
    let unparseable = ProbeVerdict.refused(.unparseable)
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase("trailing comma", String(Template.goodbye.dropLast()) + ",}", rust: unparseable),
      ProbeCase(
        "x trailing comma in params",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1,}}"#,
        rust: unparseable),
      ProbeCase(
        "x trailing comma in array",
        Template.helloResult(operations: "", filterFields: #""kind","#),
        rust: unparseable),
      ProbeCase(
        "x invalid escape in duplicate key value",
        Template.providerStatus(status: #"{"state":"healthy","state":"\q"}"#), rust: unparseable),
      ProbeCase(
        "x invalid number in duplicate key value",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1,"limit":01}}"#,
        rust: unparseable),
      ProbeCase(
        "x raw newline in duplicate key value",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"things.list\",\"params\":{\"limit\":1,\"limit\":\"a\tb\"}}",
        rust: unparseable),
    ])
  }

  // Finding 4 (D1; reported by dev-T3, confirmed): a repeated key is
  // accepted and its first value kept, so the second value is never checked
  // against the schema, not even a jsonrpc of "1.0" or a limit of 5000. Rust
  // refuses every repeated key.
  func testARepeatedKeyIsRefusedAtEveryLevel() {
    let invalidParams = ProbeVerdict.refused(.invalidParams)
    let invalidRequest = ProbeVerdict.refused(.invalidRequest)
    let providersList = { (members: String) in "{" + members + #","params":{}}"# }
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "repeated id", providersList(#""jsonrpc":"2.0","id":1,"id":2,"method":"providers.list""#),
        rust: invalidRequest),
      ProbeCase(
        "repeated method same value",
        providersList(
          #""jsonrpc":"2.0","id":1,"method":"providers.list","method":"providers.list""#),
        rust: invalidRequest),
      ProbeCase(
        "repeated method different value",
        providersList(
          #""jsonrpc":"2.0","id":1,"method":"providers.list","method":"changes.subscribe""#),
        rust: invalidRequest),
      ProbeCase(
        "repeated jsonrpc good then bad",
        providersList(#""jsonrpc":"2.0","jsonrpc":"1.0","id":7,"method":"providers.list""#),
        rust: invalidParams),
      ProbeCase(
        "repeated params",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1},"params":{"limit":2}}"#,
        rust: invalidParams),
      ProbeCase(
        "repeated key inside params",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1,"limit":2}}"#,
        rust: invalidParams),
      ProbeCase(
        "repeated key inside params out of bounds last",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":2,"limit":5000}}"#,
        rust: invalidParams),
      ProbeCase(
        "repeated discriminator inside choice",
        Template.providerStatus(
          status: #"{"state":"healthy","state":"degraded","reason":"other"}"#),
        rust: invalidParams),
      ProbeCase(
        "focus discriminator twice",
        Template.focusResult(outcome: #"{"result":"focused","result":"not_found"}"#),
        rust: invalidParams),
      ProbeCase(
        "changes.subscribe result method twice",
        #"{"jsonrpc":"2.0","id":8,"result":{"method":"changes.subscribe","method":"changes.subscribe"}}"#,
        rust: invalidParams),
      ProbeCase(
        "repeated key in empty params",
        #"{"jsonrpc":"2.0","id":7,"method":"providers.list","params":{},"params":{}}"#,
        rust: invalidParams),
      ProbeCase(
        "repeated result",
        #"{"jsonrpc":"2.0","id":8,"result":{"method":"changes.subscribe"},"result":{"method":"changes.subscribe"}}"#,
        rust: invalidRequest),
    ])
  }

  // Finding 5 (D1; reported by dev-T3 for 1.0 and 1e2, confirmed and
  // widened): a number written with a fraction, an exponent or a minus sign
  // on zero is accepted as an integer when its value is whole. Rust refuses
  // each, so the panel accepts lines the daemon would refuse.
  func testAnIntegerWrittenWithAFractionAnExponentOrNegativeZeroIsRefusedAsRustRefusesIt() {
    let invalidParams = ProbeVerdict.refused(.invalidParams)
    let id = { (spelling: String) in Template.thingsList(id: spelling, limit: "1") }
    let limit = { (spelling: String) in Template.thingsList(id: "2", limit: spelling) }
    let anchors = Template.thingsGetResult(windowNumber:horizontal:)
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase("request id 1.0", id("1.0"), rust: invalidParams),
      ProbeCase("request id 0.0", id("0.0"), rust: invalidParams),
      ProbeCase("request id 1e2", id("1e2"), rust: invalidParams),
      ProbeCase("request id 1E2", id("1E2"), rust: invalidParams),
      ProbeCase("request id 100e-2", id("100e-2"), rust: invalidParams),
      ProbeCase("x request id 0e0", id("0e0"), rust: invalidParams),
      ProbeCase("request id -0", id("-0"), rust: invalidParams),
      ProbeCase("list limit 1.0", limit("1.0"), rust: invalidParams),
      ProbeCase("list limit 1e3", limit("1e3"), rust: invalidParams),
      ProbeCase("list limit 10.0e1", limit("10.0e1"), rust: invalidParams),
      ProbeCase(
        "snapshot part -0", Template.snapshot(part: "-0", last: "true"), rust: invalidParams),
      ProbeCase(
        "snapshot part 0.0", Template.snapshot(part: "0.0", last: "true"), rust: invalidParams),
      ProbeCase(
        "epoch 1.0", Template.helloResult(session: #"{"role":"provider","epoch":1.0}"#),
        rust: invalidParams),
      ProbeCase(
        "error code -32700.0", #"{"jsonrpc":"2.0","id":1,"error":{"code":-32700.0,"message":"m"}}"#,
        rust: invalidParams),
      ProbeCase("window_number -0 x 0", anchors("-0", "0"), rust: invalidParams),
      ProbeCase("window_number 0 x -1e6", anchors("0", "-1e6"), rust: invalidParams),
      ProbeCase(
        "window_number 9.007199254740991e15 x 0", anchors("9.007199254740991e15", "0"),
        rust: invalidParams),
    ])
  }

  // Finding 6 (breaks the schema and D1): numbers that are not whole are
  // accepted as integers, because JSONDecoder reads them as Double first and
  // the nearest Double is whole. 1.0000000000000001 becomes a limit of 1 and
  // 999.9999999999999999 a limit of 1000. Rust refuses both.
  func testANumberThatIsNotWholeIsNeverAcceptedAsAnInteger() {
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "list limit 1.0000000000000001", Template.thingsList(id: "2", limit: "1.0000000000000001"),
        rust: .refused(.invalidParams)),
      ProbeCase(
        "list limit 999.9999999999999999",
        Template.thingsList(id: "2", limit: "999.9999999999999999"),
        rust: .refused(.invalidParams)),
    ])
  }

  // Finding 7 (breaks the schema, shared with Rust): an optional field set
  // to null is accepted, though the schema allows null only for the id of an
  // error response (every other optional property is a $ref with no null
  // alternative). The Rust codec accepted the same 58 lines until item T16;
  // it now refuses all of them as -32602, as Swift does.
  func testNullIsRefusedWhereverTheSchemaDoesNotAllowIt() throws {
    var acceptedNulls: [String] = []
    for (position, line) in try ProbeSupport.exampleLines().enumerated() {
      let example = try JSONSerialization.jsonObject(with: Data(line.utf8))
      for path in ProbeJSONPaths.memberPaths(in: example) where path != ["id"] {
        let mutated = ProbeJSONPaths.replacing(path, in: example, with: NSNull())
        if ProbeSupport.verdict(of: try ProbeSupport.line(from: mutated)).isAccepted {
          acceptedNulls.append("example \(position) /\(path.joined(separator: "/"))")
        }
      }
    }
    XCTAssertEqual(acceptedNulls, [], "\(acceptedNulls.count) lines with a null accepted")
  }

  // Finding 8 (suggestion; README error codes): when the defect that makes a
  // line not JSON sits inside a value, Swift reports invalidParams (-32602)
  // where the README and Rust say -32700, because JSONDecoder checks a
  // value's text only when it reads it. A null result or error is -32602
  // where Rust says -32600. Both still refuse, and the panel answers no
  // requests, so nothing is accepted wrongly.
  func testARefusalNamesTheSameJsonRpcErrorAsRust() {
    let unparseable = ProbeVerdict.refused(.unparseable)
    let id = { (spelling: String) in Template.thingsList(id: spelling, limit: "1") }
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "client_name raw control char", Template.consumerHello(clientName: "\"a\tb\""),
        rust: unparseable),
      ProbeCase(
        "client_name invalid escape", Template.consumerHello(clientName: #""a\qb""#),
        rust: unparseable),
      ProbeCase(
        "x invalid escape in known string",
        #"{"jsonrpc":"2.0","id":5,"method":"things.get","params":{"id":"a\x41"}}"#,
        rust: unparseable),
      ProbeCase("request id 01", id("01"), rust: unparseable),
      ProbeCase("x request id 1.", id("1."), rust: unparseable),
      ProbeCase("x request id 1e", id("1e"), rust: unparseable),
      ProbeCase("x request id -", id("-"), rust: unparseable),
      ProbeCase("request id 1e400", id("1e400"), rust: unparseable),
      ProbeCase(
        "result null", #"{"jsonrpc":"2.0","id":8,"result":null}"#, rust: .refused(.invalidRequest)),
      ProbeCase(
        "error null", #"{"jsonrpc":"2.0","id":8,"error":null}"#, rust: .refused(.invalidRequest)),
    ])
  }
}
