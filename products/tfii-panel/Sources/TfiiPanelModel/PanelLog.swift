// Structured log lines (datum 0.15): an event name and named fields, written
// as one JSON object per line. Never a payload, a title, a query or a link's
// text: a verb, a reason category and a length (section 21).

import Foundation

public struct PanelLogLine: Equatable, Sendable {
  public let event: String
  public let fields: [String: String]

  public init(event: String, fields: [String: String]) {
    self.event = event
    self.fields = fields
  }

  /// The line as JSON, keys sorted so the same line always reads the same.
  public var json: String {
    var object = fields
    object["event"] = event
    guard
      let encoded = try? JSONSerialization.data(
        withJSONObject: object, options: [.sortedKeys, .withoutEscapingSlashes])
    else {
      // Only strings are held, which always encode; were one not to, the
      // line still says which event it was rather than vanishing.
      return "{\"event\":\"log_line_unencodable\"}"
    }
    return String(decoding: encoded, as: UTF8.self)
  }
}

/// Where the panel's log lines go: standard error in the app, a recorder in
/// the tests.
public final class PanelLog: Sendable {
  private let sink: @Sendable (PanelLogLine) -> Void

  public init(sink: @escaping @Sendable (PanelLogLine) -> Void) {
    self.sink = sink
  }

  /// Writes each line to standard error, where launchd's log collects it.
  public static let standardError = PanelLog { line in
    FileHandle.standardError.write(Data((line.json + "\n").utf8))
  }

  public func record(_ event: String, _ fields: [String: String] = [:]) {
    sink(PanelLogLine(event: event, fields: fields))
  }
}
