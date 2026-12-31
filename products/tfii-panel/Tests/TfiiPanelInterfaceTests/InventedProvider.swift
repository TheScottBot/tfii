import Foundation
import TfiiPanelModel

/// The windows and tabs of the demonstration. Every name is made up.
enum InventedThings {
  static let invoiceTab = 18
  static let tabTitles = [
    "Weekend in Lisbon", "Flights to Lisbon in March", "Tram 28 timetable",
    "Hotel Miradouro, two nights", "Best custard tarts, ranked", "Packing light: a checklist",
    "harbour-api: open pull requests", "harbour-api: build history",
    "Postgres index types explained", "Rust error handling patterns", "Team rota, January",
    "Moss & Fern: spring catalogue", "Sourdough starter guide", "How long to prove dough",
    "Oven temperature converter", "Bike repair: gear cable", "Library: books due back",
    "Community garden sign-up", "Moss & Fern: invoice 0042", "Colour contrast checker",
    "Train times to the coast", "Tide tables, this week", "Weather: rain until Thursday",
    "Podcast: slow travel",
  ]

  static let browser = InventedProvider(
    identifier: "browser-bridge", displayName: "Browser bridge",
    kinds: ["browser.window": "Browser window", "browser.tab": "Browser tab"],
    things: [
      InventedThing(
        localId: "window-1", title: tabTitles[0], kind: "browser.window",
        bundleIdentifier: "org.mozilla.firefox", applicationName: "Firefox")
    ]
      + tabTitles.enumerated().map { index, title in
        InventedThing(
          localId: "tab-\(index)", title: title, kind: "browser.tab",
          bundleIdentifier: "org.mozilla.firefox", applicationName: "Firefox",
          parent: "window-1", position: index)
      })

  static let windows = InventedProvider(
    identifier: "macos-windows", displayName: "macOS windows",
    kinds: ["macos.window": "Window"],
    things: [
      window("mail", "Inbox", "com.apple.mail", "Mail"),
      window("notes", "Packing list", "com.apple.Notes", "Notes"),
      window("terminal", "harbour-api: deploy", "com.apple.Terminal", "Terminal"),
      window("calendar", "January", "com.apple.iCal", "Calendar"),
      window("preview", "Garden plan.pdf", "com.apple.Preview", "Preview"),
    ])

  private static func window(
    _ localId: String, _ title: String, _ bundleIdentifier: String, _ applicationName: String
  ) -> InventedThing {
    InventedThing(
      localId: localId, title: title, kind: "macos.window", bundleIdentifier: bundleIdentifier,
      applicationName: applicationName)
  }
}

struct InventedThing: Sendable {
  let localId: String
  let title: String
  let kind: String
  let bundleIdentifier: String
  let applicationName: String
  var parent: String?
  var position: Int?

  fileprivate var fields: [String: Any] {
    var details: [String: Any] = [
      "title": title, "kind": kind, "focusable": ["state": "focusable"],
      "application": ["bundle_identifier": bundleIdentifier, "display_name": applicationName],
    ]
    details["position"] = position
    var thing: [String: Any] = ["local_id": localId, "details": details]
    thing["parent_local_id"] = parent
    return thing
  }
}

/// A provider of invented things, speaking the protocol to a real daemon as
/// TRANSPORT.md section 8 shows. It says every focus worked and notes it.
actor InventedProvider {
  struct Refused: Error { let answer: String }

  private let identifier: String
  private let displayName: String
  private let kinds: [String: String]
  let things: [InventedThing]
  private var received = Data()
  private(set) var focused: [String] = []
  private var answering: Task<Void, any Error>?

  init(
    identifier: String, displayName: String, kinds: [String: String], things: [InventedThing]
  ) {
    self.identifier = identifier
    self.displayName = displayName
    self.kinds = kinds
    self.things = things
  }

  /// Publishes the things, then answers until the stream is closed.
  func start(on stream: any DaemonByteStream) async throws {
    try await send(
      [
        "id": 1, "method": "hello",
        "params": [
          "role": "provider", "protocol": ["major": 0, "minor": 3], "provider_id": identifier,
          "display_name": displayName, "instance_label": "Demonstration", "can_focus": true,
          "kinds": kinds.map { kind, name in
            ["kind": kind, "continuity": "session", "display_name": name]
          },
        ],
      ], on: stream)
    let welcome = try await nextLine(from: stream) ?? Data()
    guard try fields(of: welcome)["result"] != nil else {
      throw Refused(answer: String(decoding: welcome, as: UTF8.self))
    }
    try await send(
      [
        "method": "provider.snapshot",
        "params": ["part": 0, "last": true, "things": things.map(\.fields)],
      ], on: stream)
    try await send(
      ["method": "provider.status", "params": ["status": ["state": "healthy"]]], on: stream)
    answering = Task { try await answerFocuses(on: stream) }
  }

  private func answerFocuses(on stream: any DaemonByteStream) async throws {
    while let line = try await nextLine(from: stream) {
      let request = try fields(of: line)
      guard request["method"] as? String == "provider.focus", let id = request["id"] as? Int,
        let localId = (request["params"] as? [String: Any])?["local_id"] as? String
      else { continue }
      focused.append(localId)
      try await send(
        ["id": id, "result": ["method": "provider.focus", "outcome": ["result": "focused"]]],
        on: stream)
    }
  }

  private func fields(of line: Data) throws -> [String: Any] {
    try JSONSerialization.jsonObject(with: line) as? [String: Any] ?? [:]
  }

  private func send(_ message: [String: Any], on stream: any DaemonByteStream) async throws {
    let versioned = message.merging(["jsonrpc": "2.0"]) { kept, _ in kept }
    try await stream.send(
      JSONSerialization.data(withJSONObject: versioned) + Data([UInt8(ascii: "\n")]))
  }

  private func nextLine(from stream: any DaemonByteStream) async throws -> Data? {
    while true {
      if let end = received.firstIndex(of: UInt8(ascii: "\n")) {
        let line = Data(received[..<end])
        received = Data(received[received.index(after: end)...])
        return line
      }
      guard let more = try await stream.receive() else { return nil }
      received += more
    }
  }
}
