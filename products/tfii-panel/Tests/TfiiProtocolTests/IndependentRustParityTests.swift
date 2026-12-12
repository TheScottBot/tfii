// Lines on which the Swift codec must reach the verdict the Rust codec reaches
// (decision D1: the Swift types keep the schema's strictness). Each Rust
// verdict was recorded on 12 December 2026 by decoding the same bytes with
// tfii_protocol::codec::decode_line from a scratch crate outside the
// repository, and rechecked after item T16 changed the Rust codec (only the
// three null-id lines changed, to invalidRequest).
import Foundation
import XCTest

@testable import TfiiProtocol

final class IndependentRustParityTests: XCTestCase {
  private typealias Template = ProbeTemplate

  private let invalidParams = ProbeVerdict.refused(.invalidParams)

  func testEveryExampleLineIsAcceptedAsRustAcceptsIt() throws {
    let lines = try ProbeSupport.exampleLines()
    XCTAssertEqual(lines.count, 34)
    ProbeSupport.assertSwiftAgreesWithRust(
      lines.enumerated().map { position, line in
        ProbeCase("example \(position)", line, rust: .accepted)
      })
  }

  func testStringsAreMeasuredInUnicodeScalarsAsRustMeasuresThem() {
    let hello = Template.consumerHello
    func quoted(_ text: String) -> String { "\"" + text + "\"" }
    let emoji = "\u{1F600}"
    let flag = "\u{1F1EC}\u{1F1E7}"
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "client_name 64 ascii", hello(quoted(String(repeating: "a", count: 64))), rust: .accepted),
      ProbeCase(
        "client_name 65 ascii", hello(quoted(String(repeating: "a", count: 65))),
        rust: invalidParams),
      ProbeCase("client_name empty", hello(quoted("")), rust: invalidParams),
      ProbeCase(
        "client_name 32 e+combining (64 scalars)",
        hello(quoted(String(repeating: "e\u{301}", count: 32))),
        rust: .accepted),
      ProbeCase(
        "client_name 33 e+combining (66 scalars)",
        hello(quoted(String(repeating: "e\u{301}", count: 33))),
        rust: invalidParams),
      ProbeCase(
        "client_name 64 combining escaped", hello(quoted(String(repeating: #"́"#, count: 64))),
        rust: .accepted),
      ProbeCase(
        "client_name 65 combining escaped", hello(quoted(String(repeating: #"́"#, count: 65))),
        rust: invalidParams),
      ProbeCase(
        "client_name 64 emoji literal", hello(quoted(String(repeating: emoji, count: 64))),
        rust: .accepted),
      ProbeCase(
        "client_name 65 emoji literal", hello(quoted(String(repeating: emoji, count: 65))),
        rust: invalidParams),
      ProbeCase(
        "client_name 64 surrogate pair escapes",
        hello(quoted(String(repeating: #"😀"#, count: 64))), rust: .accepted),
      ProbeCase(
        "client_name 65 surrogate pair escapes",
        hello(quoted(String(repeating: #"😀"#, count: 65))), rust: invalidParams),
      ProbeCase(
        "client_name 32 flags (64 scalars)", hello(quoted(String(repeating: flag, count: 32))),
        rust: .accepted),
      ProbeCase(
        "client_name 33 flags (66 scalars)", hello(quoted(String(repeating: flag, count: 33))),
        rust: invalidParams),
      ProbeCase(
        "client_name 62 a + CRLF grapheme (64 scalars)",
        hello(quoted(String(repeating: "a", count: 62) + #"\r\n"#)), rust: .accepted),
      ProbeCase(
        "client_name 63 a + CRLF grapheme (65 scalars)",
        hello(quoted(String(repeating: "a", count: 63) + #"\r\n"#)), rust: invalidParams),
      ProbeCase("client_name lone high surrogate", hello(#""a\ud800b""#), rust: invalidParams),
      ProbeCase("client_name lone low surrogate", hello(#""a\udc00b""#), rust: invalidParams),
      ProbeCase("client_name reversed surrogates", hello(#""\ude00\ud83d""#), rust: invalidParams),
      ProbeCase("client_name escaped NUL", hello(#""a\u0000b""#), rust: .accepted),
      ProbeCase("client_name U+FEFF inside", hello(quoted("a\u{FEFF}b")), rust: .accepted),
      ProbeCase("x U+2028 raw in string", hello(quoted("a\u{2028}b")), rust: .accepted),
      ProbeCase("client_name escaped solidus", hello(#""a\/b""#), rust: .accepted),
    ])
  }

  func testOtherStringBoundsMatchRust() {
    let title = { (text: String) in
      Template.thingsGetResult(focusable: #"{"state":"focusable"}"#)
        .replacingOccurrences(of: #""title":"t""#, with: #""title":""# + text + "\"")
    }
    let image = { (length: Int) in
      Template.thingsGetResult(
        focusable: #"{"state":"focusable"}"#,
        furtherDetails: #","icon":{"source":"image","png_base64":""#
          + String(repeating: "A", count: length) + "\"}")
    }
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase("title empty (no minLength)", title(""), rust: .accepted),
      ProbeCase("title 1024", title(String(repeating: "t", count: 1024)), rust: .accepted),
      ProbeCase("title 1025", title(String(repeating: "t", count: 1025)), rust: invalidParams),
      ProbeCase("image 22000", image(22000), rust: .accepted),
      ProbeCase("image 22001", image(22001), rust: invalidParams),
    ])
  }

  func testIntegersAtAndPastTheirBoundsMatchRust() {
    let id = { (spelling: String) in Template.thingsList(id: spelling, limit: "1") }
    let limit = { (spelling: String) in Template.thingsList(id: "2", limit: spelling) }
    let part = { (spelling: String) in Template.snapshot(part: spelling, last: "true") }
    let epoch = { (spelling: String) in
      Template.helloResult(session: #"{"role":"provider","epoch":"# + spelling + "}")
    }
    let code = { (spelling: String) in
      #"{"jsonrpc":"2.0","id":1,"error":{"code":"# + spelling + #","message":"m"}}"#
    }
    let anchors = Template.thingsGetResult(windowNumber:horizontal:)
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase("request id 0", id("0"), rust: .accepted),
      ProbeCase("request id 9007199254740991", id("9007199254740991"), rust: .accepted),
      ProbeCase("request id 9007199254740992", id("9007199254740992"), rust: invalidParams),
      ProbeCase("request id -1", id("-1"), rust: invalidParams),
      ProbeCase("request id -9007199254740991", id("-9007199254740991"), rust: invalidParams),
      ProbeCase("request id 18446744073709551616", id("18446744073709551616"), rust: invalidParams),
      ProbeCase("request id 1.5", id("1.5"), rust: invalidParams),
      ProbeCase("request id true", id("true"), rust: invalidParams),
      ProbeCase("request id \"1\"", id(#""1""#), rust: invalidParams),
      ProbeCase("request id null", id("null"), rust: .refused(.invalidRequest)),
      ProbeCase("request id +1", id("+1"), rust: .refused(.unparseable)),
      ProbeCase("request id 0x10", id("0x10"), rust: .refused(.unparseable)),
      ProbeCase("request id NaN", id("NaN"), rust: .refused(.unparseable)),
      ProbeCase("request id Infinity", id("Infinity"), rust: .refused(.unparseable)),
      ProbeCase("list limit 1", limit("1"), rust: .accepted),
      ProbeCase("list limit 1000", limit("1000"), rust: .accepted),
      ProbeCase("list limit 0", limit("0"), rust: invalidParams),
      ProbeCase("list limit 1001", limit("1001"), rust: invalidParams),
      ProbeCase("list limit -0", limit("-0"), rust: invalidParams),
      ProbeCase("list limit true", limit("true"), rust: invalidParams),
      ProbeCase("snapshot part 0", part("0"), rust: .accepted),
      ProbeCase("snapshot part 9999", part("9999"), rust: .accepted),
      ProbeCase("snapshot part 10000", part("10000"), rust: invalidParams),
      ProbeCase("snapshot part -1", part("-1"), rust: invalidParams),
      ProbeCase("epoch 1", epoch("1"), rust: .accepted),
      ProbeCase("epoch 0", epoch("0"), rust: invalidParams),
      ProbeCase("epoch 9007199254740991", epoch("9007199254740991"), rust: .accepted),
      ProbeCase("epoch 9007199254740992", epoch("9007199254740992"), rust: invalidParams),
      ProbeCase("epoch -9007199254740992", epoch("-9007199254740992"), rust: invalidParams),
      ProbeCase("error code -32768", code("-32768"), rust: .accepted),
      ProbeCase("error code -32769", code("-32769"), rust: invalidParams),
      ProbeCase("error code 32767", code("32767"), rust: .accepted),
      ProbeCase("error code 32768", code("32768"), rust: invalidParams),
      ProbeCase(
        "window_number 9007199254740991 x -1000000", anchors("9007199254740991", "-1000000"),
        rust: .accepted),
      ProbeCase(
        "window_number 9007199254740992 x 0", anchors("9007199254740992", "0"), rust: invalidParams),
      ProbeCase("window_number 0 x -1000001", anchors("0", "-1000001"), rust: invalidParams),
      ProbeCase("window_number 0 x 1000000", anchors("0", "1000000"), rust: .accepted),
      ProbeCase("window_number 0 x 1000001", anchors("0", "1000001"), rust: invalidParams),
      ProbeCase(
        "window_number -9007199254740991 x 0", anchors("-9007199254740991", "0"),
        rust: invalidParams),
    ])
  }

  func testBooleansMatchRust() {
    let last = { (spelling: String) in Template.snapshot(part: "0", last: spelling) }
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase("snapshot last true", last("true"), rust: .accepted),
      ProbeCase("snapshot last false", last("false"), rust: .accepted),
      ProbeCase("snapshot last 1", last("1"), rust: invalidParams),
      ProbeCase("snapshot last 0", last("0"), rust: invalidParams),
      ProbeCase("snapshot last \"true\"", last(#""true""#), rust: invalidParams),
      ProbeCase("snapshot last null", last("null"), rust: invalidParams),
    ])
  }

  func testListsAtAndPastTheirMaximumMatchRust() {
    let lists = Template.helloResult(operations:filterFields:)
    let metadataEntry = #"{"name":"n","value":"v","searchable":false}"#
    let metadata = { (entries: String) in
      Template.thingsGetResult(
        focusable: #"{"state":"focusable"}"#, furtherDetails: #","metadata":["# + entries + "]")
    }
    let things = { (count: Int) in
      #"{"jsonrpc":"2.0","id":2,"result":{"method":"things.list","things":["#
        + Template.repeated(Template.minimalThing, count: count) + "]}}"
    }
    let session = #"{"instance_label":"i","status":{"state":"healthy"}}"#
    let sessions = { (count: Int) in
      #"{"jsonrpc":"2.0","id":7,"result":{"method":"providers.list","providers":[{"provider_id":"p","display_name":"d","sessions":["#
        + Template.repeated(session, count: count) + "]}]}}"
    }
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "filter_fields 16", lists("", Template.repeated(#""kind""#, count: 16)), rust: .accepted),
      ProbeCase(
        "filter_fields 17", lists("", Template.repeated(#""kind""#, count: 17)), rust: invalidParams
      ),
      ProbeCase(
        "operations 32", lists(Template.repeated(#""things.list""#, count: 32), ""), rust: .accepted
      ),
      ProbeCase(
        "operations 33", lists(Template.repeated(#""things.list""#, count: 33), ""),
        rust: invalidParams),
      ProbeCase("metadata 0", metadata(""), rust: .accepted),
      ProbeCase(
        "metadata 32", metadata(Template.repeated(metadataEntry, count: 32)), rust: .accepted),
      ProbeCase(
        "metadata 33", metadata(Template.repeated(metadataEntry, count: 33)), rust: invalidParams),
      ProbeCase("things.list result 1000 things", things(1000), rust: .accepted),
      ProbeCase("things.list result 1001 things", things(1001), rust: invalidParams),
      ProbeCase("sessions 16", sessions(16), rust: .accepted),
      ProbeCase("sessions 17", sessions(17), rust: invalidParams),
      ProbeCase(
        "list where object expected (metadata entry as array)", metadata(#"["n","v",false]"#),
        rust: invalidParams),
      ProbeCase(
        "params as array", #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":[100]}"#,
        rust: invalidParams),
    ])
  }

  func testChoicesWithBorrowedFieldsOrWrongDiscriminatorsMatchRust() {
    let session = Template.helloResult(session:)
    let focus = Template.focusResult(outcome:)
    let details = { (focusable: String) in Template.thingsGetResult(focusable: focusable) }
    let icon = { (iconJSON: String) in
      Template.thingsGetResult(
        focusable: #"{"state":"focusable"}"#, furtherDetails: #","icon":"# + iconJSON)
    }
    let status = Template.providerStatus(status:)
    let feed = Template.feedEvent(change:)
    let change = Template.providerChanges(change:)
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "session consumer with epoch", session(#"{"role":"consumer","epoch":7}"#),
        rust: invalidParams),
      ProbeCase(
        "session provider without epoch", session(#"{"role":"provider"}"#), rust: invalidParams),
      ProbeCase("session role unknown", session(#"{"role":"admin"}"#), rust: invalidParams),
      ProbeCase("session role number", session(#"{"role":1}"#), rust: invalidParams),
      ProbeCase("session role missing", session(#"{"epoch":7}"#), rust: invalidParams),
      ProbeCase("session role null", session(#"{"role":null}"#), rust: invalidParams),
      ProbeCase("session role capitalised", session(#"{"role":"Consumer"}"#), rust: invalidParams),
      ProbeCase("focus failed without reason", focus(#"{"result":"failed"}"#), rust: invalidParams),
      ProbeCase(
        "focus unknown discriminator", focus(#"{"result":"exploded"}"#), rust: invalidParams),
      ProbeCase("focus discriminator missing", focus(#"{"reason":"other"}"#), rust: invalidParams),
      ProbeCase(
        "focusable with reason", details(#"{"state":"focusable","reason":"other"}"#),
        rust: invalidParams),
      ProbeCase(
        "not_focusable without reason", details(#"{"state":"not_focusable"}"#), rust: invalidParams),
      ProbeCase(
        "not_focusable with null reason", details(#"{"state":"not_focusable","reason":null}"#),
        rust: invalidParams),
      ProbeCase(
        "not_focusable reason before state",
        details(#"{"reason":"other","state":"not_focusable"}"#),
        rust: .accepted),
      ProbeCase("focusability unknown state", details(#"{"state":"maybe"}"#), rust: invalidParams),
      ProbeCase("focusability empty object", details("{}"), rust: invalidParams),
      ProbeCase("focusability as string", details(#""focusable""#), rust: invalidParams),
      ProbeCase(
        "icon bundle with symbol_name",
        icon(#"{"source":"bundle","bundle_identifier":"b","symbol_name":"s"}"#),
        rust: invalidParams),
      ProbeCase(
        "icon symbol with bundle_identifier only",
        icon(#"{"source":"symbol","bundle_identifier":"b"}"#),
        rust: invalidParams),
      ProbeCase("icon unknown source", icon(#"{"source":"url","url":"x"}"#), rust: invalidParams),
      ProbeCase("icon without source", icon(#"{"symbol_name":"s"}"#), rust: invalidParams),
      ProbeCase(
        "status degraded without reason", status(#"{"state":"degraded"}"#), rust: invalidParams),
      ProbeCase(
        "status degraded with unknown reason", status(#"{"state":"degraded","reason":"sleepy"}"#),
        rust: invalidParams),
      ProbeCase("status unknown state", status(#"{"state":"dead"}"#), rust: invalidParams),
      ProbeCase(
        "feed removed with thing",
        feed(#"{"change":"removed","id":"x","thing":"# + Template.minimalThing + "}"),
        rust: invalidParams),
      ProbeCase(
        "feed added with id instead of thing", feed(#"{"change":"added","id":"x"}"#),
        rust: invalidParams),
      ProbeCase(
        "feed snapshot without last", feed(#"{"change":"snapshot","part":0,"things":[]}"#),
        rust: invalidParams),
      ProbeCase("feed unknown change", feed(#"{"change":"moved","id":"x"}"#), rust: invalidParams),
      ProbeCase(
        "feed change uses provider shape (local_id)", feed(#"{"change":"removed","local_id":"x"}"#),
        rust: invalidParams),
      ProbeCase(
        "provider change removed with id instead of local_id",
        change(#"{"change":"removed","id":"x"}"#),
        rust: invalidParams),
      ProbeCase(
        "provider change snapshot alternative",
        change(#"{"change":"snapshot","part":0,"last":true,"things":[]}"#),
        rust: invalidParams),
      ProbeCase(
        "provider change thing as consumer Thing",
        change(#"{"change":"added","thing":"# + Template.minimalThing + "}"), rust: invalidParams),
      ProbeCase(
        "hello consumer with provider_id",
        Template.consumerHello(clientName: #""c","provider_id":"p""#),
        rust: invalidParams),
      ProbeCase(
        "hello provider without can_focus",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"provider","protocol":{"major":0,"minor":1},"provider_id":"p","display_name":"d","instance_label":"i","kinds":[]}}"#,
        rust: invalidParams),
      ProbeCase(
        "hello role unknown",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"observer","protocol":{"major":0,"minor":1},"client_name":"c"}}"#,
        rust: invalidParams),
    ])
  }

  func testResponsesMatchRust() {
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "result unknown method", #"{"jsonrpc":"2.0","id":2,"result":{"method":"things.delete"}}"#,
        rust: invalidParams),
      ProbeCase(
        "result method mismatched shape (things.get with things)",
        #"{"jsonrpc":"2.0","id":2,"result":{"method":"things.get","things":[]}}"#,
        rust: invalidParams),
      ProbeCase(
        "result method missing", #"{"jsonrpc":"2.0","id":2,"result":{"things":[]}}"#,
        rust: invalidParams),
      ProbeCase(
        "result and error both",
        #"{"jsonrpc":"2.0","id":8,"result":{"method":"changes.subscribe"},"error":{"code":1,"message":"m"}}"#,
        rust: invalidParams),
      ProbeCase(
        "result and error null",
        #"{"jsonrpc":"2.0","id":8,"result":{"method":"changes.subscribe"},"error":null}"#,
        rust: invalidParams),
      ProbeCase(
        "success with null id",
        #"{"jsonrpc":"2.0","id":null,"result":{"method":"changes.subscribe"}}"#,
        rust: invalidParams),
      ProbeCase(
        "success without id", #"{"jsonrpc":"2.0","result":{"method":"changes.subscribe"}}"#,
        rust: invalidParams),
      ProbeCase(
        "failure with string id",
        #"{"jsonrpc":"2.0","id":"1","error":{"code":-32700,"message":"m"}}"#,
        rust: invalidParams),
      ProbeCase(
        "failure data unknown reason",
        #"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"m","data":{"reason":"bored"}}}"#,
        rust: invalidParams),
      ProbeCase(
        "response with method too",
        #"{"jsonrpc":"2.0","id":8,"method":"changes.subscribe","result":{"method":"changes.subscribe"}}"#,
        rust: invalidParams),
      ProbeCase(
        "jsonrpc missing on response", #"{"id":8,"result":{"method":"changes.subscribe"}}"#,
        rust: invalidParams),
    ])
  }

  func testEnvelopesMatchRust() {
    let providersList = { (prefix: String) in prefix + #""method":"providers.list","params":{}}"# }
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "jsonrpc 2.0 as number", providersList(#"{"jsonrpc":2.0,"id":7,"#), rust: invalidParams),
      ProbeCase("jsonrpc 2", providersList(#"{"jsonrpc":"2","id":7,"#), rust: invalidParams),
      ProbeCase("jsonrpc null", providersList(#"{"jsonrpc":null,"id":7,"#), rust: invalidParams),
      ProbeCase(
        "request with null id", providersList(#"{"jsonrpc":"2.0","id":null,"#),
        rust: .refused(.invalidRequest)),
      ProbeCase(
        "notification with id", #"{"jsonrpc":"2.0","id":3,"method":"goodbye","params":{}}"#,
        rust: .refused(.methodNotFound)),
      ProbeCase(
        "notification with null id", #"{"jsonrpc":"2.0","id":null,"method":"goodbye","params":{}}"#,
        rust: .refused(.invalidRequest)),
      ProbeCase(
        "method null", #"{"jsonrpc":"2.0","id":7,"method":null,"params":{}}"#,
        rust: .refused(.invalidRequest)),
      ProbeCase(
        "method number", #"{"jsonrpc":"2.0","id":7,"method":7,"params":{}}"#,
        rust: .refused(.invalidRequest)),
      ProbeCase(
        "method with trailing space",
        #"{"jsonrpc":"2.0","id":7,"method":"providers.list ","params":{}}"#,
        rust: .refused(.methodNotFound)),
      ProbeCase(
        "method capitalised", #"{"jsonrpc":"2.0","id":7,"method":"Providers.list","params":{}}"#,
        rust: .refused(.methodNotFound)),
      ProbeCase(
        "method escaped", #"{"jsonrpc":"2.0","id":7,"method":"providers.list","params":{}}"#,
        rust: .accepted),
      ProbeCase(
        "key escaped", #"{"jsonrpc":"2.0","id":7,"method":"providers.list","params":{}}"#,
        rust: .accepted),
      ProbeCase(
        "params missing on empty-params method",
        #"{"jsonrpc":"2.0","id":7,"method":"providers.list"}"#,
        rust: invalidParams),
      ProbeCase(
        "params null on empty-params method",
        #"{"jsonrpc":"2.0","id":7,"method":"providers.list","params":null}"#,
        rust: invalidParams),
      ProbeCase(
        "goodbye params with key", #"{"jsonrpc":"2.0","method":"goodbye","params":{"a":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "repeated jsonrpc bad then good",
        providersList(#"{"jsonrpc":"1.0","jsonrpc":"2.0","id":7,"#), rust: invalidParams),
      ProbeCase(
        "repeated key inside params out of bounds first",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":5000,"limit":2}}"#,
        rust: invalidParams),
    ])
  }

  func testWholeLineFramingMatchesRust() {
    let goodbye = Template.goodbye
    let unparseable = ProbeVerdict.refused(.unparseable)
    let maximum = maximumMessageBytes
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase("whitespace leading space", " " + goodbye, rust: .accepted),
      ProbeCase("whitespace trailing space", goodbye + " ", rust: .accepted),
      ProbeCase("whitespace both tabs", "\t" + goodbye + "\t", rust: .accepted),
      ProbeCase("whitespace trailing CR", goodbye + "\r", rust: .accepted),
      ProbeCase("whitespace leading CR LF", "\r\n" + goodbye, rust: .accepted),
      ProbeCase(
        "internal newline between tokens",
        goodbye.replacingOccurrences(of: "2.0\",", with: "2.0\",\n"), rust: .accepted),
      ProbeCase("whitespace leading form feed", "\u{0C}" + goodbye, rust: unparseable),
      ProbeCase("whitespace trailing form feed", goodbye + "\u{0C}", rust: unparseable),
      ProbeCase("whitespace leading vertical tab", "\u{0B}" + goodbye, rust: unparseable),
      ProbeCase("whitespace NBSP leading", "\u{A0}" + goodbye, rust: unparseable),
      ProbeCase("two objects on one line", goodbye + goodbye, rust: unparseable),
      ProbeCase("trailing garbage", goodbye + "x", rust: unparseable),
      ProbeCase("trailing NUL", goodbye + "\u{0}", rust: unparseable),
      ProbeCase("comment", "// x\n" + goodbye, rust: unparseable),
      ProbeCase(
        "single quotes", goodbye.replacingOccurrences(of: "\"", with: "'"), rust: unparseable),
      ProbeCase(
        "x leading comma in array", Template.helloResult(operations: "", filterFields: #","kind""#),
        rust: unparseable),
      ProbeCase(
        "x double comma in object", #"{"jsonrpc":"2.0",,"method":"goodbye","params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "x missing colon", #"{"jsonrpc" "2.0","method":"goodbye","params":{}}"#, rust: unparseable),
      ProbeCase(
        "x unquoted key", #"{jsonrpc:"2.0","method":"goodbye","params":{}}"#, rust: unparseable),
      ProbeCase("x unterminated object", String(goodbye.dropLast()), rust: unparseable),
      ProbeCase("empty object", "{}", rust: .refused(.invalidRequest)),
      ProbeCase("empty line", "", rust: unparseable),
      ProbeCase("only whitespace", "   ", rust: unparseable),
      ProbeCase("empty array", "[]", rust: .refused(.invalidRequest)),
      ProbeCase("string", #""goodbye""#, rust: .refused(.invalidRequest)),
      ProbeCase("number", "1", rust: .refused(.invalidRequest)),
      ProbeCase("null", "null", rust: .refused(.invalidRequest)),
      ProbeCase("true", "true", rust: .refused(.invalidRequest)),
      ProbeCase(
        "deeply nested unknown value 200",
        String(goodbye.dropLast()) + #","zz":"# + String(repeating: "[", count: 200)
          + String(repeating: "]", count: 200) + "}", rust: invalidParams),
      ProbeCase(
        "exactly max bytes, padded with spaces",
        goodbye + String(repeating: " ", count: maximum - goodbye.utf8.count), rust: .accepted),
      ProbeCase(
        "max plus one, padded with spaces",
        goodbye + String(repeating: " ", count: maximum + 1 - goodbye.utf8.count),
        rust: .refused(.oversized)),
    ])
  }

  func testInvalidUtf8IsUnparseableAsInRust() {
    func bytes(_ prefix: String, _ invalid: [UInt8], _ suffix: String) -> Data {
      Data(prefix.utf8) + Data(invalid) + Data(suffix.utf8)
    }
    let hello = Template.consumerHello(clientName: "\"\u{1}\"").components(separatedBy: "\u{1}")
    let unparseable = ProbeVerdict.refused(.unparseable)
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "invalid utf8 in known string", bytes(hello[0], [0xFF], hello[1]), rust: unparseable),
      ProbeCase(
        "invalid utf8 overlong slash", bytes(hello[0], [0xC0, 0xAF], hello[1]), rust: unparseable),
      ProbeCase(
        "invalid utf8 encoded surrogate", bytes(hello[0], [0xED, 0xA0, 0x80], hello[1]),
        rust: unparseable),
      ProbeCase(
        "invalid utf8 above U+10FFFF", bytes(hello[0], [0xF4, 0x90, 0x80, 0x80], hello[1]),
        rust: unparseable),
      ProbeCase(
        "CESU-8 emoji", bytes(hello[0], [0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80], hello[1]),
        rust: unparseable),
      ProbeCase(
        "invalid utf8 lone continuation in string",
        bytes(String(Template.goodbye.dropLast()) + #","x":""#, [0x80], "\"}"), rust: unparseable),
      ProbeCase(
        "invalid utf8 truncated sequence at end", bytes(Template.goodbye, [0xE2, 0x82], ""),
        rust: unparseable),
      ProbeCase(
        "UTF-16LE BOM", Data([0xFF, 0xFE]) + Template.goodbye.data(using: .utf16LittleEndian)!,
        rust: unparseable),
    ])
  }
}
