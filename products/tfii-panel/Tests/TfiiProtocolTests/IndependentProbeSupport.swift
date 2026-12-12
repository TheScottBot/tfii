// What the independent probes share: the schema, the example lines, message
// templates and a verdict that compares with the one the Rust codec reaches.
import Foundation
import XCTest

@testable import TfiiProtocol

/// What a decoder made of one line, in the terms both codecs report.
enum ProbeVerdict: Equatable, CustomStringConvertible {
  case accepted
  case refused(MessageDecodeFailure)

  var isAccepted: Bool { self == .accepted }

  var description: String {
    switch self {
    case .accepted: "accepted"
    case .refused(let failure): "refused as \(failure)"
    }
  }
}

/// One line and the verdict `tfii_protocol::codec::decode_line` reached on it,
/// recorded by running the Rust codec on the same bytes (serde_json 1.0.157).
struct ProbeCase {
  let name: String
  let line: Data
  let rustVerdict: ProbeVerdict

  init(_ name: String, _ line: String, rust rustVerdict: ProbeVerdict) {
    self.init(name, Data(line.utf8), rust: rustVerdict)
  }

  init(_ name: String, _ line: Data, rust rustVerdict: ProbeVerdict) {
    self.name = name
    self.line = line
    self.rustVerdict = rustVerdict
  }
}

enum ProbeSupport {
  /// Five levels above this file is the repository root:
  /// products/tfii-panel/Tests/TfiiProtocolTests/IndependentProbeSupport.swift.
  static let repositoryRoot: URL = {
    var directory = URL(fileURLWithPath: #filePath)
    for _ in 0..<5 {
      directory.deleteLastPathComponent()
    }
    return directory
  }()

  static func schema() throws -> [String: Any] {
    let schemaURL = repositoryRoot.appendingPathComponent(
      "shared/protocol/tfii-protocol.schema.json")
    let parsed = try JSONSerialization.jsonObject(with: try Data(contentsOf: schemaURL))
    return try XCTUnwrap(parsed as? [String: Any])
  }

  static func schemaDefinitions() throws -> [String: [String: Any]] {
    let definitions = try XCTUnwrap(try schema()["$defs"] as? [String: Any])
    return definitions.compactMapValues { definition in definition as? [String: Any] }
  }

  static func exampleLines() throws -> [String] {
    let examplesURL = repositoryRoot.appendingPathComponent(
      "shared/protocol/examples/valid-messages.ndjson")
    let contents = try String(contentsOf: examplesURL, encoding: .utf8)
    return contents.split(separator: "\n").map(String.init).filter { line in !line.isEmpty }
  }

  static func verdict(of line: Data) -> ProbeVerdict {
    do {
      _ = try decodeMessageLine(line)
      return .accepted
    } catch {
      return .refused(error.failure)
    }
  }

  static func verdict(of line: String) -> ProbeVerdict {
    verdict(of: Data(line.utf8))
  }

  /// Asserts the Swift verdict on every case equals the recorded Rust one.
  static func assertSwiftAgreesWithRust(
    _ cases: [ProbeCase], file: StaticString = #filePath, line lineNumber: UInt = #line
  ) {
    for probe in cases {
      let swiftVerdict = verdict(of: probe.line)
      XCTAssertEqual(
        swiftVerdict, probe.rustVerdict,
        "\(probe.name): Swift \(swiftVerdict), Rust \(probe.rustVerdict)",
        file: file, line: lineNumber)
    }
  }

  /// Asserts Swift accepts exactly when Rust does, whatever error each names.
  static func assertSwiftAcceptsExactlyWhenRustDoes(
    _ cases: [ProbeCase], file: StaticString = #filePath, line lineNumber: UInt = #line
  ) {
    for probe in cases {
      let swiftVerdict = verdict(of: probe.line)
      XCTAssertEqual(
        swiftVerdict.isAccepted, probe.rustVerdict.isAccepted,
        "\(probe.name): Swift \(swiftVerdict), Rust \(probe.rustVerdict)",
        file: file, line: lineNumber)
    }
  }

  /// Serialises a mutated example back to one compact line.
  static func line(from object: Any) throws -> String {
    let encoded = try JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])
    return try XCTUnwrap(String(data: encoded, encoding: .utf8))
  }
}

/// Message templates. Each takes the JSON text of the value it varies, so a
/// probe can put any spelling on the wire, valid or not.
enum ProbeTemplate {
  static func consumerHello(clientName clientNameJSON: String) -> String {
    #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"#
      + clientNameJSON + "}}"
  }

  static func thingsList(id idJSON: String, limit limitJSON: String) -> String {
    #"{"jsonrpc":"2.0","id":"# + idJSON + #","method":"things.list","params":{"limit":"#
      + limitJSON + "}}"
  }

  static func snapshot(part partJSON: String, last lastJSON: String) -> String {
    #"{"jsonrpc":"2.0","method":"provider.snapshot","params":{"part":"# + partJSON
      + #","last":"# + lastJSON + #","things":[]}}"#
  }

  static func helloResult(session sessionJSON: String) -> String {
    #"{"jsonrpc":"2.0","id":1,"result":{"method":"hello","protocol":{"major":0,"minor":1},"session":"#
      + sessionJSON + #","operations":[],"filter_fields":[],"kinds":[]}}"#
  }

  static func helloResult(operations operationsJSON: String, filterFields filterFieldsJSON: String)
    -> String
  {
    #"{"jsonrpc":"2.0","id":1,"result":{"method":"hello","protocol":{"major":0,"minor":1},"session":{"role":"consumer"},"operations":["#
      + operationsJSON + #"],"filter_fields":["# + filterFieldsJSON + #"],"kinds":[]}}"#
  }

  static func focusResult(outcome outcomeJSON: String) -> String {
    #"{"jsonrpc":"2.0","id":6,"result":{"method":"things.focus","outcome":"# + outcomeJSON + "}}"
  }

  static func providerStatus(status statusJSON: String) -> String {
    #"{"jsonrpc":"2.0","method":"provider.status","params":{"status":"# + statusJSON + "}}"
  }

  static func feedEvent(change changeJSON: String) -> String {
    #"{"jsonrpc":"2.0","method":"changes.event","params":{"sequence":4,"change":"# + changeJSON
      + "}}"
  }

  static func providerChanges(change changeJSON: String) -> String {
    #"{"jsonrpc":"2.0","method":"provider.changes","params":{"changes":["# + changeJSON + "]}}"
  }

  /// A things.get result whose details take `focusable` and any further
  /// members, written with their leading comma.
  static func thingsGetResult(focusable focusableJSON: String, furtherDetails: String = "")
    -> String
  {
    #"{"jsonrpc":"2.0","id":1,"result":{"method":"things.get","thing":{"id":"x","provider":"p","details":{"title":"t","kind":"k","application":{"bundle_identifier":"b","display_name":"d"},"focusable":"#
      + focusableJSON + furtherDetails + "}}}}"
  }

  /// A things.get result whose anchors carry a window number and a
  /// horizontal coordinate, both as JSON text.
  static func thingsGetResult(
    windowNumber windowNumberJSON: String, horizontal horizontalJSON: String
  )
    -> String
  {
    thingsGetResult(
      focusable: #"{"state":"focusable"}"#,
      furtherDetails: #","anchors":{"window_number":"# + windowNumberJSON + #","bounds":{"x":"#
        + horizontalJSON + #","y":0,"width":1,"height":1}}"#)
  }

  static let minimalThing =
    #"{"id":"x","provider":"p","details":{"title":"t","kind":"k","application":{"bundle_identifier":"b","display_name":"d"},"focusable":{"state":"focusable"}}}"#

  static let goodbye = #"{"jsonrpc":"2.0","method":"goodbye","params":{}}"#

  static func repeated(_ element: String, count: Int) -> String {
    Array(repeating: element, count: count).joined(separator: ",")
  }
}
