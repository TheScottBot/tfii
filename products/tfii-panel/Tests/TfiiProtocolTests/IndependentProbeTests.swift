// Independent probes of the generated Swift protocol types (test-T3,
// 12 December 2026): sweeps over every object of every example, the
// generated bounds and raw values read back against the schema, lines the
// Rust codec accepted before item T16, and what the encoder writes.
import Foundation
import XCTest

@testable import TfiiProtocol

/// Paths into parsed JSON, and copies with one member changed.
enum ProbeJSONPaths {
  /// Every object in `node`, as the path of keys and list positions to it.
  static func objectPaths(in node: Any, at path: [String] = []) -> [[String]] {
    switch node {
    case let object as [String: Any]:
      return [path]
        + object.keys.sorted().flatMap { key in objectPaths(in: object[key]!, at: path + [key]) }
    case let list as [Any]:
      return list.enumerated().flatMap { position, element in
        objectPaths(in: element, at: path + [String(position)])
      }
    default:
      return []
    }
  }

  /// Every member of every object and every element of every list.
  static func memberPaths(in node: Any, at path: [String] = []) -> [[String]] {
    switch node {
    case let object as [String: Any]:
      return object.keys.sorted().flatMap { key in
        [path + [key]] + memberPaths(in: object[key]!, at: path + [key])
      }
    case let list as [Any]:
      return list.enumerated().flatMap { position, element in
        [path + [String(position)]] + memberPaths(in: element, at: path + [String(position)])
      }
    default:
      return []
    }
  }

  /// A copy of `node` with the value at `path` replaced.
  static func replacing(_ path: [String], in node: Any, with replacement: Any) -> Any {
    guard let step = path.first else { return replacement }
    let rest = Array(path.dropFirst())
    if var object = node as? [String: Any], let child = object[step] {
      object[step] = replacing(rest, in: child, with: replacement)
      return object
    }
    if var list = node as? [Any], let position = Int(step), list.indices.contains(position) {
      list[position] = replacing(rest, in: list[position], with: replacement)
      return list
    }
    return node
  }

  /// A copy of `node` with `key` added to the object at `path`.
  static func adding(key: String, value: Any, toObjectAt path: [String], in node: Any) -> Any {
    guard let step = path.first else {
      guard var object = node as? [String: Any] else { return node }
      object[key] = value
      return object
    }
    let rest = Array(path.dropFirst())
    if var object = node as? [String: Any], let child = object[step] {
      object[step] = adding(key: key, value: value, toObjectAt: rest, in: child)
      return object
    }
    if var list = node as? [Any], let position = Int(step), list.indices.contains(position) {
      list[position] = adding(key: key, value: value, toObjectAt: rest, in: list[position])
      return list
    }
    return node
  }
}

final class IndependentProbeTests: XCTestCase {
  private typealias Template = ProbeTemplate

  // MARK: Every object refuses an unknown key (datum 0.10)

  /// The developer's tests cover the envelope and params only; a plant that
  /// let ThingDetails accept an unknown key passed all of them. This visits
  /// every object of every example, 179 in all.
  func testAnUnknownKeyIsRefusedInEveryObjectOfEveryExample() throws {
    var visited = 0
    for (position, line) in try ProbeSupport.exampleLines().enumerated() {
      let example = try JSONSerialization.jsonObject(with: Data(line.utf8))
      for path in ProbeJSONPaths.objectPaths(in: example) {
        visited += 1
        let mutated = ProbeJSONPaths.adding(
          key: "zz_unknown", value: 1, toObjectAt: path, in: example)
        let verdict = ProbeSupport.verdict(of: try ProbeSupport.line(from: mutated))
        XCTAssertEqual(
          verdict, .refused(.invalidParams),
          "example \(position) with an unknown key at /\(path.joined(separator: "/"))")
      }
    }
    XCTAssertEqual(visited, 179)
  }

  /// Before item T16 the Rust codec accepted each of these, against the
  /// schema: serde ignored unknown keys on a unit alternative of an
  /// internally tagged enum and on the adjacently tagged Focusability, read
  /// an integer tag as a variant index, read EmptyParams from an empty list,
  /// and treated a missing NullableRequestId as null. Since T16 it refuses
  /// each as -32602 (verdicts rechecked), and Swift must refuse them alike.
  func testLinesTheRustCodecUsedToAcceptAreRefusedAsRustNowRefusesThem() {
    let invalidParams = ProbeVerdict.refused(.invalidParams)
    let focusable = { (focusableJSON: String) in Template.thingsGetResult(focusable: focusableJSON)
    }
    let cases: [ProbeCase] = [
      ProbeCase(
        "focusable with unknown key", focusable(#"{"state":"focusable","zz_unknown":1}"#),
        rust: invalidParams),
      ProbeCase(
        "not_focusable with unknown key",
        focusable(#"{"state":"not_focusable","reason":"other","zz_unknown":1}"#),
        rust: invalidParams),
      ProbeCase(
        "focusable with null reason", focusable(#"{"state":"focusable","reason":null}"#),
        rust: invalidParams),
      ProbeCase(
        "focus focused with reason",
        Template.focusResult(outcome: #"{"result":"focused","reason":"timed_out"}"#),
        rust: invalidParams),
      ProbeCase(
        "focus not_found with detail",
        Template.focusResult(outcome: #"{"result":"not_found","detail":"x"}"#),
        rust: invalidParams),
      ProbeCase(
        "focus discriminator number", Template.focusResult(outcome: #"{"result":0}"#),
        rust: invalidParams),
      ProbeCase(
        "status healthy with reason",
        Template.providerStatus(status: #"{"state":"healthy","reason":"other"}"#),
        rust: invalidParams),
      ProbeCase(
        "changes.subscribe result with unknown key",
        #"{"jsonrpc":"2.0","id":8,"result":{"method":"changes.subscribe","zz_unknown":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "changes.subscribe result with things",
        #"{"jsonrpc":"2.0","id":8,"result":{"method":"changes.subscribe","things":[]}}"#,
        rust: invalidParams),
      ProbeCase(
        "empty params as array", #"{"jsonrpc":"2.0","id":7,"method":"providers.list","params":[]}"#,
        rust: invalidParams),
      ProbeCase(
        "failure without id", #"{"jsonrpc":"2.0","error":{"code":-32700,"message":"m"}}"#,
        rust: invalidParams),
      ProbeCase(
        "session consumer with unknown key",
        Template.helloResult(session: #"{"role":"consumer","zz_unknown":1}"#),
        rust: invalidParams),
    ]
    ProbeSupport.assertSwiftAgreesWithRust(cases)
  }

  // MARK: Generated bounds and raw values against the schema

  func testEveryStringBoundIsTheSchemasBound() throws {
    let generated: [String: (minimum: Int, maximum: Int)] = [
      "AliasName": (AliasName.minimumLength, AliasName.maximumLength),
      "BundleIdentifier": (BundleIdentifier.minimumLength, BundleIdentifier.maximumLength),
      "ClientName": (ClientName.minimumLength, ClientName.maximumLength),
      "ContextLine": (ContextLine.minimumLength, ContextLine.maximumLength),
      "Cursor": (Cursor.minimumLength, Cursor.maximumLength),
      "Detail": (Detail.minimumLength, Detail.maximumLength),
      "DisplayName": (DisplayName.minimumLength, DisplayName.maximumLength),
      "FilterField": (FilterField.minimumLength, FilterField.maximumLength),
      "ImageBase64": (ImageBase64.minimumLength, ImageBase64.maximumLength),
      "InstanceLabel": (InstanceLabel.minimumLength, InstanceLabel.maximumLength),
      "Kind": (Kind.minimumLength, Kind.maximumLength),
      "LocalId": (LocalId.minimumLength, LocalId.maximumLength),
      "MetadataName": (MetadataName.minimumLength, MetadataName.maximumLength),
      "MetadataValue": (MetadataValue.minimumLength, MetadataValue.maximumLength),
      "MethodName": (MethodName.minimumLength, MethodName.maximumLength),
      "ProviderId": (ProviderId.minimumLength, ProviderId.maximumLength),
      "Query": (Query.minimumLength, Query.maximumLength),
      "SymbolName": (SymbolName.minimumLength, SymbolName.maximumLength),
      "ThingId": (ThingId.minimumLength, ThingId.maximumLength),
      "Title": (Title.minimumLength, Title.maximumLength),
    ]
    let definitions = try ProbeSupport.schemaDefinitions()
    let bounded = definitions.filter { _, definition in definition["maxLength"] != nil }
    XCTAssertEqual(Set(generated.keys), Set(bounded.keys))
    for (name, definition) in bounded {
      XCTAssertEqual(generated[name]?.minimum, definition["minLength"] as? Int ?? 0, name)
      XCTAssertEqual(generated[name]?.maximum, definition["maxLength"] as? Int, name)
    }
  }

  func testEveryIntegerRangeIsTheSchemasRange() throws {
    let generated: [String: (minimum: Int, maximum: Int)] = [
      "Coordinate": (Coordinate.minimum, Coordinate.maximum),
      "Epoch": (Epoch.minimum, Epoch.maximum),
      "ErrorCode": (ErrorCode.minimum, ErrorCode.maximum),
      "Extent": (Extent.minimum, Extent.maximum),
      "ListLimit": (ListLimit.minimum, ListLimit.maximum),
      "Position": (Position.minimum, Position.maximum),
      "ProcessId": (ProcessId.minimum, ProcessId.maximum),
      "RequestId": (RequestId.minimum, RequestId.maximum),
      "SearchLimit": (SearchLimit.minimum, SearchLimit.maximum),
      "Sequence": (Sequence.minimum, Sequence.maximum),
      "SnapshotPart": (SnapshotPart.minimum, SnapshotPart.maximum),
      "VersionNumber": (VersionNumber.minimum, VersionNumber.maximum),
      "WindowNumber": (WindowNumber.minimum, WindowNumber.maximum),
    ]
    let definitions = try ProbeSupport.schemaDefinitions()
    let integers = definitions.filter { _, definition in definition["type"] as? String == "integer"
    }
    XCTAssertEqual(Set(generated.keys), Set(integers.keys))
    for (name, definition) in integers {
      XCTAssertEqual(generated[name]?.minimum, definition["minimum"] as? Int, name)
      XCTAssertEqual(generated[name]?.maximum, definition["maximum"] as? Int, name)
    }
  }

  func testEveryListMaximumIsTheSchemasMaximum() throws {
    let generated: [String: Int] = [
      "AliasNameList": AliasNameList.maximumCount,
      "FilterFieldList": FilterFieldList.maximumCount,
      "KindDeclarationList": KindDeclarationList.maximumCount,
      "MetadataList": MetadataList.maximumCount,
      "MethodNameList": MethodNameList.maximumCount,
      "ProviderChangeList": ProviderChangeList.maximumCount,
      "ProvidedThingList": ProvidedThingList.maximumCount,
      "ProviderSummaryList": ProviderSummaryList.maximumCount,
      "SearchResultList": SearchResultList.maximumCount,
      "SessionSummaryList": SessionSummaryList.maximumCount,
      "ThingList": ThingList.maximumCount,
    ]
    let definitions = try ProbeSupport.schemaDefinitions()
    let lists = definitions.filter { _, definition in definition["type"] as? String == "array" }
    XCTAssertEqual(Set(generated.keys), Set(lists.keys))
    for (name, definition) in lists {
      XCTAssertEqual(generated[name], definition["maxItems"] as? Int, name)
    }
  }

  /// A raw value the examples never use (NotFocusableReason.unsupported was
  /// planted as "unsuported") passed every developer test; this reads each
  /// enumeration back against the schema.
  func testEveryEnumerationsRawValuesAreTheSchemasValues() throws {
    let generated: [String: [String]] = [
      "Continuity": Continuity.allCases.map(\.rawValue),
      "DegradedReason": DegradedReason.allCases.map(\.rawValue),
      "FocusFailure": FocusFailure.allCases.map(\.rawValue),
      "NotFocusableReason": NotFocusableReason.allCases.map(\.rawValue),
      "RefusalReason": RefusalReason.allCases.map(\.rawValue),
      "Role": Role.allCases.map(\.rawValue),
    ]
    let definitions = try ProbeSupport.schemaDefinitions()
    let enumerations = definitions.compactMapValues { definition in definition["enum"] as? [String]
    }
    XCTAssertEqual(Set(generated.keys), Set(enumerations.keys))
    for (name, values) in enumerations {
      XCTAssertEqual(generated[name], values, name)
    }
  }

  /// Every value of every enumeration decodes on the wire, and its
  /// neighbours by case and spacing do not.
  func testEveryReasonOnTheWireDecodesAndNoNearMissDoes() throws {
    for reason in NotFocusableReason.allCases {
      let line = Template.thingsGetResult(
        focusable: #"{"state":"not_focusable","reason":""# + reason.rawValue + "\"}")
      XCTAssertEqual(ProbeSupport.verdict(of: line), .accepted, reason.rawValue)
      for nearMiss in [reason.rawValue.uppercased(), reason.rawValue + " ", " " + reason.rawValue] {
        let refused = Template.thingsGetResult(
          focusable: #"{"state":"not_focusable","reason":""# + nearMiss + "\"}")
        XCTAssertEqual(ProbeSupport.verdict(of: refused), .refused(.invalidParams), nearMiss)
      }
    }
    for failure in FocusFailure.allCases {
      let line = Template.focusResult(
        outcome: #"{"result":"failed","reason":""# + failure.rawValue + "\"}")
      XCTAssertEqual(ProbeSupport.verdict(of: line), .accepted, failure.rawValue)
    }
    for reason in DegradedReason.allCases {
      let line = Template.providerStatus(
        status: #"{"state":"degraded","reason":""# + reason.rawValue + "\"}")
      XCTAssertEqual(ProbeSupport.verdict(of: line), .accepted, reason.rawValue)
    }
    for reason in RefusalReason.allCases {
      let line =
        #"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"m","data":{"reason":""#
        + reason.rawValue + "\"}}}"
      XCTAssertEqual(ProbeSupport.verdict(of: line), .accepted, reason.rawValue)
    }
  }

  func testTheMethodListsAreTheSchemasMethods() throws {
    let definitions = try ProbeSupport.schemaDefinitions()
    func methods(of name: String) throws -> [String] {
      let alternatives = try XCTUnwrap(definitions[name]?["oneOf"] as? [[String: Any]])
      return try alternatives.map { alternative in
        let properties = try XCTUnwrap(alternative["properties"] as? [String: Any])
        let method = try XCTUnwrap(properties["method"] as? [String: Any])
        return try XCTUnwrap(method["const"] as? String)
      }
    }
    XCTAssertEqual(requestMethods, try methods(of: "Request"))
    XCTAssertEqual(notificationMethods, try methods(of: "Notification"))
  }

  // MARK: Encoding

  /// Every message built in code with each optional left nil: no null is
  /// written except the id of an error response, which the schema requires.
  func testNilOptionalsAreOmittedAndOnlyAnErrorsIdIsWrittenAsNull() throws {
    let details = ThingDetails(
      title: try Title("t"), kind: try Kind("k"),
      application: Application(
        bundleIdentifier: try BundleIdentifier("b"), displayName: try DisplayName("d")),
      focusable: .focusable)
    let thing = Thing(id: try ThingId("x"), provider: try ProviderId("p"), details: details)
    let provided = ProvidedThing(localId: try LocalId("l"), details: details)
    let messages: [ProtocolMessage] = [
      .response(.success(id: try RequestId(1), result: .thingsGet(thing: thing))),
      .response(
        .success(
          id: try RequestId(1), result: .thingsList(things: try ThingList([thing]), nextCursor: nil)
        )),
      .response(
        .success(
          id: try RequestId(1), result: .thingsFocus(outcome: .failed(reason: .other, detail: nil)))
      ),
      .response(
        .failure(
          id: NullableRequestId(nil),
          error: ErrorObject(code: try ErrorCode(-32700), message: try Detail("m")))),
      .request(
        .thingsList(id: try RequestId(2), params: ThingsListParams(limit: try ListLimit(5)))),
      .notification(
        .providerStatus(
          params: ProviderStatusParams(status: .degraded(reason: .other, detail: nil)))),
      .notification(
        .providerSnapshot(
          params: ProviderSnapshotParams(
            part: try SnapshotPart(0), last: true, things: try ProvidedThingList([provided])))),
      .request(
        .hello(
          id: try RequestId(1),
          params: .provider(
            protocol: protocolVersion, providerId: try ProviderId("p"),
            displayName: try DisplayName("d"),
            instanceLabel: try InstanceLabel("i"),
            kinds: try KindDeclarationList([
              KindDeclaration(kind: try Kind("k"), continuity: .session)
            ]),
            canFocus: false))),
    ]
    for message in messages {
      let encoded = try encodeMessageLine(message)
      let text = try XCTUnwrap(String(data: encoded, encoding: .utf8))
      let nullCount = text.components(separatedBy: "null").count - 1
      if case .response(.failure) = message {
        XCTAssertTrue(text.contains(#""id":null"#), text)
        XCTAssertEqual(nullCount, 1, text)
      } else {
        XCTAssertEqual(nullCount, 0, text)
      }
      XCTAssertEqual(try decodeMessageLine(encoded.dropLast()), message, text)
    }
  }

  /// jsonrpc is exactly "2.0" on every kind of message, written by the
  /// encoder rather than held in the value.
  func testEveryKindOfMessageIsWrittenWithJsonRpcTwoPointZero() throws {
    for line in try ProbeSupport.exampleLines() {
      let encoded = try encodeMessageLine(try decodeMessageLine(Data(line.utf8)))
      let parsed = try XCTUnwrap(try JSONSerialization.jsonObject(with: encoded) as? [String: Any])
      XCTAssertEqual(parsed["jsonrpc"] as? String, "2.0", line)
      XCTAssertEqual(encoded.filter { byte in byte == UInt8(ascii: "\n") }.count, 1, line)
      XCTAssertEqual(encoded.last, UInt8(ascii: "\n"), line)
    }
  }

  /// Characters JSON must escape, and line separators, stay on one line and
  /// read back exactly. The Rust codec accepted the same encoded bytes.
  func testStringsThatNeedEscapingStayOnOneLineAndReadBackExactly() throws {
    let awkward = "a\nb\rc\u{0}d\"e\\f/g\u{2028}h\u{2029}i\u{7F}j\u{1F600}k\u{301}"
    let message = ProtocolMessage.request(
      .hello(
        id: try RequestId(1),
        params: .consumer(protocol: protocolVersion, clientName: try ClientName(awkward))))
    let encoded = try encodeMessageLine(message)
    XCTAssertEqual(encoded.filter { byte in byte == UInt8(ascii: "\n") }.count, 1)
    XCTAssertFalse(try XCTUnwrap(String(data: encoded, encoding: .utf8)).contains(#"\/"#))
    XCTAssertEqual(try decodeMessageLine(encoded.dropLast()), message)
  }

  /// The encoder refuses a message over the limit, as the Rust codec does.
  func testAMessageTooLargeToSendIsRefusedWhenEncoding() throws {
    let entry = MetadataEntry(
      name: try MetadataName("m"), value: try MetadataValue(String(repeating: "v", count: 4096)),
      searchable: false)
    let details = ThingDetails(
      title: try Title("t"), kind: try Kind("k"),
      application: Application(
        bundleIdentifier: try BundleIdentifier("b"), displayName: try DisplayName("d")),
      focusable: .focusable, metadata: try MetadataList(Array(repeating: entry, count: 32)))
    let thing = ProvidedThing(localId: try LocalId("x"), details: details)
    func snapshot(thingCount: Int) throws -> ProtocolMessage {
      .notification(
        .providerSnapshot(
          params: ProviderSnapshotParams(
            part: try SnapshotPart(0), last: true,
            things: try ProvidedThingList(Array(repeating: thing, count: thingCount)))))
    }
    XCTAssertNoThrow(try encodeMessageLine(try snapshot(thingCount: 30)))
    XCTAssertThrowsError(try encodeMessageLine(try snapshot(thingCount: 40))) { error in
      guard case MessageEncodeError.oversized(let encodedBytes) = error else {
        return XCTFail("\(error)")
      }
      XCTAssertGreaterThan(encodedBytes, maximumMessageBytes)
    }
  }
}
